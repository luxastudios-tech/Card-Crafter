// Finish my deck in the real app: suggestions fill a started deck, one is
// swapped, and the result saves as a legal deck.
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

describe("finish my deck", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Finish Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Finish Game");
  });

  it("fills a started deck up to a legal one that saves", async () => {
    const whole = (await invoke("list_decks")).find((d) => d.kind !== "secondary" && d.leaderId);
    const started = await invoke("save_deck", { input: { id: null, name: "Started", description: "", cards: whole.cards.slice(0, 5), leaderId: whole.leaderId, kind: "primary", formatId: null } });
    await nav("Deck Builder");
    await heading("Deck Builder");
    await browser.execute((id) => {
      window.location.hash = `#/decks/${id}`;
    }, started.id);
    const deck = await $('section[aria-label="Deck"]');
    await deck.waitForDisplayed();
    await (await $("button=Finish my deck")).click();
    const dialog = await $('[role="dialog"]');
    await dialog.waitForDisplayed();
    await browser.waitUntil(async () => (await dialog.getText()).includes("and follow the rules"), { timeout: 30000, timeoutMsg: "suggestions arrive" });
    await browser.pause(400);
    await snap("finish-deck");
    // Swap the first suggestion for something else.
    const first = await dialog.$(".finish-list li strong");
    const skipped = await first.getText();
    await (await dialog.$(`button[aria-label="Suggest something else for ${skipped}"]`)).click();
    await browser.waitUntil(async () => !(await dialog.$$(".finish-list li strong").map((e) => e.getText())).includes(skipped) && (await dialog.getText()).includes("skipped card"), { timeout: 30000, timeoutMsg: "another suggestion" });
    await untilFresh(async () => (await $("button*=Add ")).isExisting(), "the add button");
    await (await dialog.$(".actions button.primary")).click();
    await dialog.waitForExist({ reverse: true });
    await browser.pause(800);
    await snap("finish-deck-done");
    await (await deck.$("button=Save deck")).click();
    await browser.waitUntil(async () => (await invoke("list_decks")).find((d) => d.id === started.id).cards.length > 5, { timeout: 15000, timeoutMsg: "the deck is saved" });
    const report = await invoke("check_deck", { id: started.id });
    assert.equal(report.valid, true, JSON.stringify(report.problems));
    assert.equal(report.size, report.minSize);
  });
});
