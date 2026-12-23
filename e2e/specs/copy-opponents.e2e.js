// Copying computer opponents: a new one from a ready-made style, a variant
// from the editor, and both into another project.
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
  await el.waitForEnabled();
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
}
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
async function newProject(name) {
  await nav("Projects");
  await heading("Projects");
  await press(await $("button=New project"));
  const input = await $('[role="dialog"] input');
  await input.waitForDisplayed();
  await input.setValue(name);
  await press(await (await $('[role="dialog"]')).$("button=Create project"));
  await heading(name);
}
const mine = async () => (await invoke("get_setup", {})).ok.aiOpponents.filter((o) => !o.isDemo);

describe("Copying computer opponents", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("starts from a ready-made style and saves a variant", async () => {
    await heading("Welcome to Homebrew");
    await newProject("First Game");
    await nav("AI Opponents");
    await heading("AI Opponents");
    await press(await $("button=New opponent"));
    await (await $('select[aria-label="Start from"]')).selectByVisibleText("Rusher");
    await snap("opponent-new");
    await press(await $("button=Create and open"));
    await heading("Rusher");
    await press(await $("button=Save as new"));
    await (await $("div*=You are editing the new one now")).waitForDisplayed();
    const list = await mine();
    assert.deepEqual(list.map((o) => o.name), ["Rusher", "Rusher (copy)"]);
    assert.equal(list[1].data.style.aggression, 1.8);
    // A handicap in a resource only this game has.
    const res = await invoke("save_setup_item", { kind: "resource", item: { id: null, name: "Fury", data: {} } });
    assert.ok(res.ok, JSON.stringify(res.err));
    const data = { ...list[0].data, handicap: { start: { [res.ok.id]: 3 } } };
    const saved = await invoke("save_setup_item", { kind: "aiOpponent", item: { id: list[0].id, name: "Rusher", data } });
    assert.ok(saved.ok, JSON.stringify(saved.err));
  });

  it("copies them into another project and says what was left out", async () => {
    await newProject("Second Game");
    await nav("AI Opponents");
    await heading("AI Opponents");
    await press(await $("button=Copy from another project"));
    const project = await $('select[aria-label="Project"]');
    await project.waitForEnabled();
    await project.selectByVisibleText("First Game");
    const list = await $('ul[aria-label="Opponents to copy"]');
    await list.waitForDisplayed();
    await snap("opponent-copy");
    for (const label of await list.$$("label")) {
      if (!(await label.getText()).startsWith("Rusher")) await press(await label.$("input"));
    }
    await press(await $("button=Copy 2 opponents"));
    await (await $('li*=Handicaps: this game has no')).waitForDisplayed();
    await snap("opponent-copied");
    const copies = await mine();
    assert.deepEqual(copies.map((o) => o.name), ["Rusher", "Rusher (copy)"]);
    assert.equal(copies[0].data.style.aggression, 1.8);
    assert.equal(copies[0].data.handicap, undefined);
  });
});
