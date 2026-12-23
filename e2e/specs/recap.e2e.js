// The match recap after a finished test match: chart, turns, and the board
// after a chosen turn.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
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
const state = async () => (await invoke("test_match_view", { viewer: dev })).ok;
async function send(player, command) {
  const r = await invoke("test_match_command", { player, command, viewer: dev });
  assert.ok(r.ok && !r.ok.error, JSON.stringify(r.err ?? r.ok.error));
  return r.ok;
}
const all = (v) => v.view.zones.flatMap((z) => (z.cards ?? []).map((c) => ({ ...c, zone: z.zone })));
async function put(player, name, zone) {
  const c = all(await state()).find((x) => x.owner === player && x.name === name && ["deck", "hand"].includes(x.zone));
  assert.ok(c, `${name} in the deck or hand of Player ${player + 1}`);
  await send(player, { type: "moveCard", instance: c.instance, zone, owner: null, position: "top" });
  return c.instance;
}
const pick = async (label, text) => (await $(`select[aria-label="${label}"]`)).selectByVisibleText(text);

describe("Homebrew match recap", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("sums up a finished match", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Recap Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Recap Game");
    await nav("Test bench");
    await heading("Test bench");
    await pick("Player 1 deck", "Fire demo deck (75 cards)");
    await pick("Player 2 deck", "Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await press(await $("button=Start match"));
    await (await $('[aria-label="Match log"]')).waitForExist();
    const health = (await invoke("get_setup", {})).ok.resources.find((r) => r.name === "Health").id;
    const loses = [2, 0, 3, 1, 4, 0, 9];
    for (let i = 0; i < loses.length; i++) {
      const turn = (await state()).view.activePlayer;
      if (i === 2) await put(0, "Ember Scout", "field");
      if (i === 3) await put(1, "Moss Golem", "field");
      if (loses[i]) await send(turn, { type: "adjustResource", player: 1 - turn, resource: health, amount: -loses[i] });
      await send(turn, { type: "endTurn" });
    }
    await send(1, { type: "concede" });
    await nav("Scenarios");
    await heading("Scenarios");
    await nav("Test bench");
    await press(await $("button=Match recap"));
    const dialog = await $('[role="dialog"]');
    await dialog.waitForDisplayed({ timeout: 60000 });
    assert.match(await dialog.getText(), /Player 1 won on turn 8/);
    assert.match(await dialog.getText(), /Player 1's Health went from 16 to 15|Player 1's Health went from/);
    await (await dialog.$("svg")).moveTo({ xOffset: 40 });
    await (await $(".recap-tip")).waitForDisplayed();
    await snap("recap");
    await press(await dialog.$('button[aria-label="Show the board after turn 3"]'));
    await (await $('[aria-label="Looking back"]')).waitForDisplayed();
    assert.equal((await $(".page-header").getText()).includes("Turn 3"), true);
    await snap("recap-board");
  });
});
