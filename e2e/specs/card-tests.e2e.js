// Card tests: record a move on the test bench, change the card, and be told
// that the result is different without asking.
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

describe("Homebrew card tests", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("records what a move does", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Card Test Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Card Test Game");
    await nav("Test bench");
    await heading("Test bench");
    await pick("Player 1 deck", "Fire demo deck (75 cards)");
    await pick("Player 2 deck", "Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await press(await $("button=Start match"));
    await (await $('[aria-label="Match log"]')).waitForExist();
    await put(0, "Ember Scout", "field");
    await put(1, "Moss Golem", "field");
    // The screen follows commands it sent itself; open it again to see these.
    await nav("Scenarios");
    await heading("Scenarios");
    await nav("Test bench");
    await press(await $("button=Save as card test"));
    const form = await $('form[aria-label="Save as card test"]');
    await (await form.$("input")).setValue("Golem stays strong");
    await snap("card-test-save");
    await press(await form.$("button=Save"));
    await (await $("div*=Saved the card test")).waitForDisplayed();
  });

  it("notices by itself that a card changed", async () => {
    await nav("Cards");
    await heading("Cards");
    const cards = (await invoke("list_cards", { query: {} })).ok;
    const golem = cards.find((c) => c.name === "Moss Golem");
    const old = golem.values.health;
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), golem.id);
    const health = await $('//div[./span[normalize-space(.)="Health" or normalize-space(.)="Health *"]]//input');
    await health.waitForDisplayed();
    await health.setValue(String(old + 5));
    await press(await $("button=Save"));
    const toast = await $(".card-test-toast");
    await toast.waitForDisplayed({ timeout: 15000 });
    await snap("card-test-toast");
    await press(await toast.$("a=See what changed"));
    await heading("Card tests");
    const row = await $('li[aria-label="Golem stays strong"]');
    await row.waitForDisplayed();
    assert.match(await row.getText(), new RegExp(`Moss Golem \\(Player 2\\) has Health ${old + 5}, not ${old}\\.`));
    await snap("card-test-different");
  });

  it("opens on the bench, and the new result can be accepted", async () => {
    await press(await $("button=Watch"));
    await press(await $('[role="dialog"]').$("button=Watch the test"));
    await heading("Test bench");
    await browser.waitUntil(async () => (await state())?.tools.history.length === 1);
    await snap("card-test-watch");
    await nav("Card tests");
    await heading("Card tests");
    await press(await $("button=Accept new result"));
    await (await $("p=Every test gives its recorded result.")).waitForDisplayed();
    await snap("card-test-good");
  });
});
