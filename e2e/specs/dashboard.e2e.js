// The dashboard in the real app: a healthy new game, then a rule change that
// breaks decks, a to-do and a status show up.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
// Retries a step that can hit an element React has just re-created.
const untilFresh = (step, timeoutMsg) =>
  browser.waitUntil(
    async () => {
      try {
        return (await step()) !== false;
      } catch (e) {
        if (/stale|not found|not interactable/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeoutMsg },
  );
const nav = (label) => untilFresh(async () => (await $(`nav[aria-label="Main"]`).$(`a=${label}`)).click(), `navigate to ${label}`);
async function heading(text) {
  const h = await $(`h1=${text}`);
  await h.waitForDisplayed();
  return h;
}
const invoke = async (cmd, args = {}) => {
  const r = await browser.executeAsync((cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((ok) => done({ ok }), (err) => done({ err })), cmd, args);
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
};

describe("dashboard", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Dash Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Dash Game");
  });

  it("shows how the game is coming along and what broke", async () => {
    await nav("Dashboard");
    await heading("Dashboard");
    await browser.waitUntil(async () => (await $("main").getText()).includes("Every card fits the game setup"), { timeout: 20000, timeoutMsg: "a new game has nothing to fix" });
    await browser.pause(400);
    await snap("dashboard");
    // A rule change that breaks a deck shows up, with a link to it.
    const { rules } = await invoke("get_setup");
    await invoke("save_rules", { rules: { ...rules, deck: { ...rules.deck, minSize: 90, maxSize: 99 } } });
    const card = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
    await invoke("save_card_notes", { id: card.id, notes: { text: "", todos: [{ text: "Find an artist", done: false }] } });
    await invoke("set_card_status", { ids: [card.id], status: (await invoke("card_board"))[0].id });
    await nav("Cards");
    await heading("Cards");
    await nav("Dashboard");
    const list = await $('[aria-label="Decks that need attention"]');
    await list.waitForDisplayed({ timeout: 20000 });
    assert.match(await list.getText(), /90/);
    assert.match(await $('[aria-label="Open to-dos"]').getText(), /Find an artist/);
    assert.match(await $('[aria-label="Cards by status"]').getText(), /1/);
    await browser.pause(400);
    await snap("dashboard-problems");
    await (await list.$("a")).click();
    await $('section[aria-label="Deck"]').waitForDisplayed();
  });
});
