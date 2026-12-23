// Scenarios: save a board from a running test match, change it in the editor,
// and start a match from it that has exactly that board.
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
const count = (v, player, zone) => all(v).filter((c) => c.owner === player && c.zone === zone).length;

describe("Homebrew scenarios", () => {
  let before0;

  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("saves the board of a running match", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Scenario Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Scenario Game");
    await nav("Test bench");
    await heading("Test bench");
    await pick("Player 1 deck", "Fire demo deck (75 cards)");
    await pick("Player 2 deck", "Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await press(await $("button=Start match"));
    await (await $('[aria-label="Match log"]')).waitForExist();
    await put(0, "Ember Scout", "field");
    await put(1, "Moss Golem", "field");
    before0 = all(await state()).filter((c) => c.owner === 0).length;
    await press(await $("button=Save as scenario"));
    const form = await $('form[aria-label="Save as scenario"]');
    await (await form.$("input")).setValue("Two on the field");
    await snap("scenario-save");
    await press(await form.$("button=Save"));
    await (await $("div*=Saved the board as")).waitForDisplayed();
  });

  it("changes the board in the editor and tests it", async () => {
    await nav("Scenarios");
    await heading("Scenarios");
    await press(await (await $('li[aria-label="Two on the field"]')).$("button=Edit"));
    await heading("Two on the field");
    const zone = await $('section[aria-label$=" of Player 1"].role-play');
    await press(await zone.$("button=Add cards"));
    const dialog = await $('[role="dialog"]');
    await (await dialog.$('input[aria-label="Find a card"]')).setValue("Tide Warden");
    await press(await dialog.$('button[aria-label="Add Tide Warden"]'));
    await snap("scenario-picker");
    await press(await dialog.$("button=Done"));
    await press(await zone.$('button[aria-label="Tide Warden"]'));
    const side = await $('[aria-label="Selected card"]');
    await press(await side.$("label*=Tapped").$("input"));
    await (await side.$('input[aria-label="New counter name"]')).setValue("charge");
    await press(await side.$("button=Add"));
    await (await $('input[aria-label="Turn"]')).setValue("6");
    await snap("scenario-editor");
    await press(await $("button=Save and test it"));
    await browser.waitUntil(async () => (await state())?.view.turn === 6, { timeoutMsg: "the match starts on turn 6" });
    const v = await state();
    const warden = all(v).find((c) => c.name === "Tide Warden" && c.zone === "field");
    assert.ok(warden?.tapped, "the added card is on the field, tapped");
    assert.equal(count(v, 0, "field"), 2);
    assert.equal(count(v, 1, "field"), 1);
    assert.equal(all(v).filter((c) => c.owner === 0).length, before0 + 1, "every card of the saved match is still there");
    await snap("scenario-match");
  });

  it("goes on from there, and starts again the same way", async () => {
    await press(await $("button=End turn"));
    await browser.waitUntil(async () => (await state()).view.turn === 7);
    await press(await $("button=Restart"));
    await browser.waitUntil(async () => (await state()).view.turn === 6);
    await press(await $("button=New match"));
    await heading("Test bench");
    assert.equal(await (await $('select[aria-label="Start from"]')).$("option:checked").getText(), "Two on the field");
    await snap("scenario-bench");
  });
});
