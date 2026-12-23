// Undo and redo of saved changes in the real app: a card from its own editor with
// the buttons and the keys, the card list, then the trash and a deck.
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

const undo = (label) => $(`button[aria-label="Undo: ${label}"]`);
const redo = (label) => $(`button[aria-label="Redo: ${label}"]`);
const names = async () => (await invoke("list_cards", { query: {} })).map((c) => c.name);

describe("undo everywhere", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Undo Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Undo Game");
    await invoke("add_demo_content", {});
  });

  it("takes back a saved card and does it again", async () => {
    const card = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
    await nav("Cards");
    await heading("Cards");
    await browser.execute((id) => (location.hash = `#/cards/${id}`), card.id);
    await heading("Ember Scout");
    const name = await $(`input[value="Ember Scout"]`);
    await name.setValue("Ember Captain");
    await (await $("button=Save")).click();
    await (await undo("Save card: Ember Captain")).waitForDisplayed();
    await browser.pause(400);
    await snap("undo-saved");
    assert.ok((await names()).includes("Ember Captain"));

    await (await undo("Save card: Ember Captain")).click();
    await (await redo("Save card: Ember Captain")).waitForDisplayed();
    // The editor shows the card as it was.
    await heading("Ember Scout");
    await browser.pause(400);
    await snap("undo-undone");
    assert.ok((await names()).includes("Ember Scout"));

    await (await $("h1")).click();
    await browser.keys(["Control", "y"]);
    await heading("Ember Captain");
    await browser.keys(["Control", "z"]);
    await heading("Ember Scout");
  });

  it("puts cards back from the trash and a deleted deck with them", async () => {
    const all = await invoke("list_cards", { query: {} });
    await nav("Cards");
    await heading("Cards");
    // The list on screen follows an undo.
    const count = (n) => browser.waitUntil(async () => (await $("main").getText()).includes(`${n} cards in this project`), { timeout: 10000, timeoutMsg: `${n} cards are listed` });
    await count(all.length);
    await browser.execute((id) => (location.hash = `#/cards/${id}`), all[0].id);
    await heading(all[0].name);
    await (await $("button=Move to trash")).click();
    await untilFresh(async () => (await $('[role="dialog"]')).$("button*=Move to trash").click(), "confirm the trash");
    await heading("Cards");
    await count(all.length - 1);
    await (await undo(`Move to trash: ${all[0].name}`)).waitForDisplayed();
    await (await $("h1")).click();
    await browser.keys(["Control", "z"]);
    await count(all.length);

    await invoke("trash_cards", { ids: all.slice(0, 5).map((c) => c.id) });
    const deck = (await invoke("list_decks"))[0];
    await invoke("delete_deck", { id: deck.id, confirmed: true });
    // Saved behind the screen's back: opening another one reads the list.
    await nav("Dashboard");
    await heading("Dashboard");
    await invoke("undo_change", { redo: false });
    assert.ok((await invoke("list_decks")).some((d) => d.id === deck.id && JSON.stringify(d.cards) === JSON.stringify(deck.cards)));
    await invoke("undo_change", { redo: false });
    assert.equal((await names()).length, all.length);
    assert.deepEqual((await invoke("undo_state")).redoSteps, 2);
  });
});
