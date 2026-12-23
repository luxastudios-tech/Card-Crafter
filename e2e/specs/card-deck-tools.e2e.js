// Card and deck tools in the real app: private notes, where a card is used,
// saved searches, find and replace, deck versions, sample hands, decks as
// text and the deck picture.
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
const dialog = (title) => $(`[role="dialog"][aria-label="${title}"]`);
const press = (title, label) => untilFresh(async () => (await dialog(title)).$(`button=${label}`).click(), `${label} in ${title}`);
const closed = (title) => untilFresh(async () => !(await dialog(title).isExisting()), `${title} closes`);

describe("card and deck tools", () => {
  let scout;
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Tool Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Tool Game");
    scout = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
  });

  it("keeps private notes on a card and shows where it is used", async () => {
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), scout.id);
    await heading("Ember Scout");
    const used = await $(".where-used");
    await used.waitForExist();
    await (await used.$("summary")).click();
    await used.$("a=Fire demo deck").waitForDisplayed();
    const notes = await $(".card-notes");
    await (await notes.$("summary")).click();
    await notes.$("textarea").setValue("Maybe too strong");
    await notes.$('input[aria-label="New to-do"]').setValue("Better art");
    await notes.$("button=Add").click();
    await browser.waitUntil(async () => (await invoke("card_notes"))[scout.id]?.todos.length === 1, { timeoutMsg: "the to-do is saved" });
    assert.equal((await invoke("card_notes"))[scout.id].text, "Maybe too strong");
    await snap("tools-notes");
  });

  it("filters by notes and saves the search", async () => {
    await nav("Cards");
    await heading("Cards");
    await untilFresh(async () => {
      for (const l of await $$(".filters label")) {
        if ((await l.getText()).startsWith("Notes")) return void (await l.$("select").selectByAttribute("value", "todos"));
      }
      return false;
    }, "the notes filter");
    await browser.waitUntil(async () => (await $$('table[aria-label="Cards"] tbody tr')).length === 1, { timeoutMsg: "one card has a to-do" });
    await (await $(".saved-searches > button")).click();
    await (await $("button=Save this search…")).click();
    await (await dialog("Save this search")).$("input").setValue("To finish");
    await press("Save this search", "Save");
    await closed("Save this search");
    await (await $("button=Clear filters")).click();
    await browser.waitUntil(async () => (await $$('table[aria-label="Cards"] tbody tr')).length > 1);
    await (await $(".saved-searches > button")).click();
    await snap("tools-saved-search");
    await (await $(".saved-searches .menu")).$("button=To finish").click();
    await browser.waitUntil(async () => (await $$('table[aria-label="Cards"] tbody tr')).length === 1, { timeoutMsg: "the saved search filters again" });
    await (await $("button=Clear filters")).click();
  });

  it("finds and replaces across cards", async () => {
    await (await $("button=Find and replace…")).click();
    const [find, replace] = await (await dialog("Find and replace")).$$('.grid-2 input');
    await find.setValue("Ember");
    await replace.setValue("Cinder");
    await press("Find and replace", "Show matches");
    await (await dialog("Find and replace")).$('table[aria-label="Changes"]').waitForDisplayed();
    await snap("tools-find-replace");
    await untilFresh(async () => (await dialog("Find and replace")).$(".modal-actions .primary").click(), "replace");
    await closed("Find and replace");
    assert.equal((await invoke("get_card", { id: scout.id })).name, "Cinder Scout");
    assert.equal((await invoke("list_cards", { query: { search: "Ember" } })).length, 0);
  });

  it("deals sample hands and draws the deck picture", async () => {
    await nav("Deck Builder");
    await heading("Deck Builder");
    await untilFresh(async () => (await $('aside[aria-label="Decks"]')).$("button=Fire demo deck").click(), "open the deck");
    await (await $("button=Sample hands")).waitForEnabled();
    await (await $("button=Sample hands")).click();
    const hand = await (await dialog("Sample hands")).$('ul[aria-label="Hand"]');
    await hand.waitForDisplayed();
    const rules = (await invoke("get_setup")).rules;
    assert.equal((await hand.$$("li")).length, rules.setup.startingHand);
    await snap("tools-sample-hands");
    await press("Sample hands", "Close");
    await (await $("button=Deck picture")).click();
    const img = await (await dialog("Deck picture")).$("img");
    await img.waitForDisplayed({ timeout: 60000 });
    const [w, h] = await browser.execute(() => {
      const i = document.querySelector(".deck-picture img");
      return [i.naturalWidth, i.naturalHeight];
    });
    assert.equal(w, 1600);
    assert.ok(h > 400, `picture height ${h}`);
    await snap("tools-deck-picture");
    await press("Deck picture", "Cancel");
  });

  it("builds a deck from pasted text and puts an earlier version back", async () => {
    await (await $("button=Deck as text")).click();
    const box = await (await dialog("Deck as text")).$("textarea");
    // Pasted, not typed: this driver drops the line breaks of typed text.
    await browser.execute((el, text) => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(el, text);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }, box, "2 Fireball\n1 No Such Card");
    await snap("tools-deck-text");
    await untilFresh(async () => (await dialog("Deck as text")).$(".modal-actions .primary").click(), "use the list");
    await closed("Deck as text");
    await (await $("button=Save deck")).click();
    const deck = async () => (await invoke("list_decks")).find((d) => d.name === "Fire demo deck");
    await browser.waitUntil(async () => (await deck()).cards.length === 1, { timeoutMsg: "the pasted deck is saved" });
    const versions = await $("button=Versions");
    await browser.waitUntil(async () => !(await $("span=Unsaved changes").isExisting()));
    await versions.click();
    await (await dialog("Deck versions")).$('ul[aria-label="Differences"] li').waitForDisplayed();
    await snap("tools-deck-versions");
    await press("Deck versions", "Put this version back");
    await closed("Deck versions");
    assert.ok((await deck()).cards.length > 5, "the first version is back");
    assert.equal((await invoke("deck_versions", { deckId: (await deck()).id })).length, 3);
  });

  it("goes anywhere with quick open and explains the screen", async () => {
    await browser.keys(["Control", "k"]);
    const box = await $('input[role="combobox"][aria-label^="Find a card"]');
    await box.waitForDisplayed();
    await box.setValue("cinder scout");
    await (await $("#quick-0")).waitForDisplayed();
    await snap("tools-quick-open");
    await untilFresh(async () => (await $("#quick-0").getProperty("textContent")).includes("Cinder Scout"), "the card is the first result");
    await browser.keys("Enter");
    await heading("Cinder Scout");
    await browser.keys("F1");
    const help = await $(".help-panel");
    await help.waitForDisplayed();
    assert.equal(await help.$("h3").getText(), "The card editor");
    await snap("tools-help");
    await nav("Game setup");
    await browser.waitUntil(async () => (await help.$("h3").getText()) === "Game setup: the building blocks", { timeoutMsg: "help follows the screen" });
    await help.$('button[aria-label="Close help"]').click();
    await help.waitForExist({ reverse: true });
  });

  it("imports an Excel workbook with chosen columns", async () => {
    const file = path.resolve("../crates/cardforge-core/tests/fixtures/sheets/cards.xlsx");
    const sheet = await invoke("read_card_sheet", { file, sheet: 1, headerRow: null });
    assert.deepEqual([sheet.headerRow, sheet.headers[0], sheet.rows], [3, "Title", 5]);
    const targets = ["name", "type", "field:cost", "field:attack", "field:health", "field:rarity", "field:keywords", "field:text", null, "field:element"];
    const options = { sheet: 1, headerRow: 3, columns: targets.flatMap((target, column) => (target ? [{ column, target }] : [])), cardTypeId: null, existing: "update", commit: true };
    const refused = await browser.executeAsync((args, done) => window.__TAURI_INTERNALS__.invoke("import_card_sheet", args).then(() => done("imported"), () => done("refused")), { file, options, confirmed: false });
    assert.equal(refused, "refused", "changing cards needs a yes");
    await nav("Cards");
    await heading("Cards");
    // The system's file dialog can not be driven, so it answers by itself.
    await browser.execute((picked) => {
      const real = window.fetch;
      const answer = () => Promise.resolve(new Response(JSON.stringify(picked), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }));
      window.fetch = (url, ...rest) => (decodeURIComponent(String(url)).includes("plugin:dialog|open") ? answer() : real(url, ...rest));
    }, file);
    await (await $("button=Import…")).click();
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Choose file…").click(), "choose the file");
    const title = "Import a spreadsheet";
    await dialog(title).waitForExist();
    await untilFresh(async () => (await dialog(title).$(".sheet-import select")).selectByVisibleText("Cards"), "the Cards sheet");
    const becomes = (column) => dialog(title).$(`select[aria-label="${column} becomes"]`);
    await untilFresh(async () => (await becomes("Colour").getValue()) === "field:element", "the columns are guessed");
    await untilFresh(async () => (await becomes("Costs")).selectByAttribute("value", "field:cost"), "the cost column");
    await untilFresh(async () => (await becomes("How rare")).selectByAttribute("value", "field:rarity"), "the rarity column");
    await untilFresh(async () => (await becomes("Words")).selectByAttribute("value", "field:keywords"), "the keywords column");
    // The preview follows the choices after a moment.
    await browser.pause(400);
    await untilFresh(async () => (await dialog(title).$(".modal-actions .primary").getText()) === "Import 2 cards", "two rows are good");
    await snap("tools-sheet-import");
    await untilFresh(async () => dialog(title).$(".modal-actions .primary").click(), "import");
    await closed(title);
    assert.equal((await invoke("list_cards", { query: { search: "Lava Hound" } })).length, 1);
  });
});
