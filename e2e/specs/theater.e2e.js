// The replay theater: watch a finished match like a video on the game's
// table, jump between turns, change sides, and watch a saved replay.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
};
const nav = (label) =>
  browser.waitUntil(
    async () => {
      try {
        await press(await $(`nav[aria-label="Main"]`).$(`a=${label}`));
        return true;
      } catch (e) {
        if (/stale/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeoutMsg: `navigate to ${label}` },
  );
async function heading(text) {
  const h = await $(`h1=${text}`);
  await h.waitForDisplayed();
  return h;
}
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const dev = { type: "developer" };
const button = async (text) => {
  const b = await $(`button=${text}`);
  await b.waitForEnabled({ timeout: 60000 });
  await press(b);
};

const theater = () => $('[role="dialog"][aria-label="Replay theater"]');
// The dialog is drawn again once the match is set up, so an element found
// just before that is looked for again.
const inTheater = async (selector) => {
  let el;
  await browser.waitUntil(
    async () => {
      try {
        el = await $('[role="dialog"][aria-label="Replay theater"]').$(selector);
        return await el.isDisplayed();
      } catch (e) {
        if (/stale/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeout: 20000, timeoutMsg: `${selector} in the theater` },
  );
  return el;
};
const position = async () => Number(await (await inTheater('input[type="range"]')).getValue());

describe("Homebrew replay theater", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("plays a finished match by itself", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await button("New project");
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Theater Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Theater Game");
    await invoke("add_demo_decks", {});
    const decks = (await invoke("list_decks", {})).ok;
    const deck = (d) => d.cards.flatMap((c) => Array(c.count).fill(c.cardId));
    let r = await invoke("start_test_match", { setup: { decks: [deck(decks[0]), deck(decks[1])], seed: 11, developer: true, seats: [{ ai: "easy", name: "Kim" }, { ai: "easy", name: "Sam" }] }, viewer: dev });
    assert.ok(r.ok, JSON.stringify(r.err));
    let v = r.ok;
    for (let n = 0; n < 400 && v.view.status.type === "playing"; n++) {
      r = v.view.turn >= 9 ? await invoke("test_match_command", { player: 0, command: { type: "concede" }, viewer: dev }) : await invoke("test_match_ai_step", { viewer: dev });
      assert.ok(r.ok && !r.ok.error, JSON.stringify(r.err ?? r.ok.error));
      v = r.ok;
    }
    assert.equal(v.view.status.type, "finished");
    await nav("Test bench");
    await heading("Test bench");
    await button("Watch the replay");
    await (await inTheater("span*=Kim's turn")).waitForDisplayed();
    await browser.waitUntil(async () => (await position()) >= 4, { timeout: 30000, timeoutMsg: "it plays on" });
    await snap("theater-playing");
  });

  it("pauses, jumps between turns and changes sides", async () => {
    await press(await inTheater("button=Pause"));
    const at = await position();
    await browser.pause(1500);
    assert.equal(await position(), at);
    for (let i = 0; i < 6; i++) {
      const was = await position();
      await press(await inTheater("button=Next turn"));
      await browser.waitUntil(async () => (await position()) > was);
    }
    // The whole table fits, so the watched player's hand is on screen.
    const fits = () => browser.execute(() => document.querySelector('.theater-table').getBoundingClientRect().bottom - document.querySelector('.theater-fit').getBoundingClientRect().bottom);
    await browser.waitUntil(async () => (await fits()) >= -1, { timeoutMsg: "the table fits" });
    await snap("theater-kim");
    await press(await (await inTheater('[aria-label="Whose side you see"]')).$("button=Sam"));
    await snap("theater-sam");
    await press(await (await inTheater("label*=Show every hand")).$("input"));
    await snap("theater-both");
    const was = await position();
    await press(await inTheater("button=Previous turn"));
    await browser.waitUntil(async () => (await position()) < was);
  });

  it("runs to the end at four times the speed", async () => {
    await press(await inTheater('button[aria-label="4 times speed"]'));
    await press(await inTheater("button=Play"));
    await browser.pause(1200);
    await snap("theater-fast");
    await $("strong=Sam won").waitForDisplayed({ timeout: 90000 });
    await snap("theater-end");
    await press(await inTheater("button=Close"));
    await theater().waitForExist({ reverse: true });
  });

  it("watches a saved replay without touching the running match", async () => {
    const saved = await invoke("save_test_replay", { name: "The big one" });
    assert.ok(saved.ok, JSON.stringify(saved.err));
    await invoke("end_test_match", {});
    await nav("Projects");
    await heading("Projects");
    await nav("Test bench");
    await heading("Test bench");
    const watch = await $('button[aria-label="Watch The big one"]');
    await watch.waitForDisplayed();
    await press(watch);
    await browser.waitUntil(async () => (await position()) >= 1, { timeout: 30000 });
    await press(await inTheater("button=Close"));
    assert.equal((await invoke("test_match_view", { viewer: dev })).ok, null);
  });
});
