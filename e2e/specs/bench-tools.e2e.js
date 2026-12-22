// Test bench tools: deck stats in the Deck Builder, undo and redo, looking
// back through the history, and saving and watching a replay.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}

const nav = (label) =>
  browser.waitUntil(
    async () => {
      try {
        await (await $(`nav[aria-label="Main"]`).$(`a=${label}`)).click();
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
const state = async () => (await invoke("test_match_view", { viewer: dev })).ok;
async function click(text) {
  const b = await $(`button=${text}`);
  await b.waitForEnabled();
  await b.click();
}

describe("CardForge test bench tools", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("shows deck stats in the Deck Builder", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    // The Projects screen can re-render while it loads; retry a stale button.
    await browser.waitUntil(
      async () => {
        try {
          await (await $("button=New project")).click();
          return true;
        } catch (e) {
          if (/stale/i.test(String(e))) return false;
          throw e;
        }
      },
      { timeoutMsg: "click New project" },
    );
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Tools Game");
    await (await $('[role="dialog"]')).$("button=Create project").click();
    await heading("Tools Game");
    await nav("Deck Builder");
    await heading("Deck Builder");
    await (await $('aside[aria-label="Decks"]')).$("button=Fire demo deck").click();
    const stats = await $('details[aria-label="Deck stats"]');
    await stats.waitForDisplayed();
    await stats.scrollIntoView();
    await snap("1-deck-stats");
    const curve = await stats.$('ol[aria-label="Cost curve"]');
    assert.ok((await curve.$$("li")).length >= 4);
    const elements = await stats.$('ul[aria-label="Element spread"]');
    assert.match(await elements.getProperty("textContent"), /Fire70 · 93%/);
  });

  it("undoes, redoes and looks back through a match", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await click("Start match");
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    // Settle the mulligans if the demo asks for them, then play a few turns.
    for (let i = 0; i < 6; i++) {
      const s = await state();
      if (s.view.mulligan === undefined) break;
      await invoke("test_match_command", { player: s.view.mulligan, command: { type: "choose", options: [0] }, viewer: dev });
    }
    await browser.refresh();
    await heading("Test bench");
    await click("End turn");
    await browser.waitUntil(async () => (await state()).view.activePlayer === 1);
    await click("End turn");
    await browser.waitUntil(async () => (await state()).view.activePlayer === 0);
    const before = await state();
    const n = before.tools.history.length;
    assert.ok(n >= 2);
    const turn = before.view.turn;

    await click("Undo");
    await browser.waitUntil(async () => (await state()).tools.history.length === n - 1);
    assert.equal((await state()).tools.redo, 1);
    assert.equal((await state()).view.turn, turn - 1);
    await click("Redo (1)");
    await browser.waitUntil(async () => (await state()).tools.history.length === n);
    assert.equal((await state()).view.turn, turn);

    // Look back at the start of the match.
    const history = await $('section[aria-label="History"]');
    await history.$("button=Start of the match").click();
    const banner = await $('[aria-label="Looking back"]');
    await banner.waitForDisplayed();
    assert.match(await banner.getText(), new RegExp(`step 0 of ${n}`));
    assert.equal(await (await $("button=End turn")).isEnabled(), false);
    await (await $('button[aria-label="Step forward"]')).click();
    await browser.waitUntil(async () => {
      try {
        return /step 1 of/.test(await (await $('[aria-label="Looking back"]')).getText());
      } catch {
        return false;
      }
    });
    await snap("2-looking-back");
    await click("Back to now");
    await browser.waitUntil(async () => (await $$('[aria-label="Looking back"]')).length === 0, { timeoutMsg: "back to now" });
    assert.equal((await state()).tools.history.length, n);
  });

  it("saves a replay and watches it from the setup", async () => {
    const n = (await state()).tools.history.length;
    await click("Save replay");
    const name = await $('form[aria-label="Save replay"] input');
    await name.waitForDisplayed();
    await name.clearValue();
    await name.setValue("Fire vs Earth");
    await (await $('form[aria-label="Save replay"]')).$("button=Save").click();
    await (await $("//*[contains(text(), 'Saved the replay')]")).waitForDisplayed();
    await snap("3-bench-tools");
    await click("New match");
    const list = await $('ul[aria-label="Saved replays"]');
    await list.waitForDisplayed();
    assert.match(await list.getText(), /Fire vs Earth/);
    assert.match(await list.getText(), new RegExp(`${n} steps · seed 7`));
    await snap("4-saved-replays");
    await list.$("button=Watch").click();
    const banner = await $('[aria-label="Looking back"]');
    await banner.waitForDisplayed();
    assert.match(await banner.getText(), new RegExp(`step 0 of ${n}`));
    await (await $('button[aria-label="Last step"]')).click();
    await browser.waitUntil(async () => (await $$('[aria-label="Looking back"]')).length === 0, { timeoutMsg: "back to the last step" });
    assert.equal((await state()).tools.history.length, n);
    // Undo works on a watched replay too, so a test can continue from any step.
    await click("Undo");
    await browser.waitUntil(async () => (await state()).tools.history.length === n - 1);
  });
});
