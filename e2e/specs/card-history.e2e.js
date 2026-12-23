// A card's history in the real app: kept by the database whatever changes the
// card, shown beside the card as it is now, and put back.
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

// Saves of the same second count as one, so changes are made apart.
const nextSecond = () => browser.pause(1100);

describe("card history", () => {
  let scout;
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("History Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("History Game");
    scout = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
  });

  it("keeps what the card was, from the editor and from find and replace", async () => {
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), scout.id);
    await heading("Ember Scout");
    await nextSecond();
    const name = await $('//label[contains(., "Name")]/input');
    await name.setValue("Ember Runner");
    await untilFresh(async () => (await $('form button[type="submit"]')).click(), "save");
    await heading("Ember Runner");
    await nextSecond();
    await invoke("find_replace_cards", { query: { find: "Runner", replace: "Racer", matchCase: true, wholeWords: false, names: true, ids: [] }, only: null, commit: true });
    assert.deepEqual((await invoke("card_history", { id: scout.id })).map((s) => s.card.name), ["Ember Runner", "Ember Scout"]);
  });

  it("compares, names and puts back an earlier one", async () => {
    await nav("Cards");
    await heading("Cards");
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), scout.id);
    await heading("Ember Racer");
    await nextSecond();
    await (await $("button=History")).click();
    const rows = () => $$('ul[aria-label="Earlier saves"] button');
    await browser.waitUntil(async () => (await rows()).length === 2);
    await (await rows())[1].click();
    const table = await $('table[aria-label="Differences"]');
    await browser.waitUntil(async () => (await table.getText()).includes("Ember Scout"));
    assert.match(await table.getText(), /Name\s*Ember Scout\s*Ember Racer/);
    const note = await $('//label[contains(., "Name this one")]/input');
    await note.setValue("The first scout");
    await (await $("button=Save name")).click();
    await browser.waitUntil(async () => (await (await rows())[1].getText()).includes("The first scout"));
    await browser.pause(400); // let the window finish drawing
    await snap("card-history");
    await (await $("button=Put this one back")).click();
    await heading("Ember Scout");
    assert.equal(await (await $('//label[contains(., "Name")]/input')).getValue(), "Ember Scout");
    const card = await invoke("get_card", { id: scout.id });
    assert.deepEqual([card.name, card.values], [scout.name, scout.values]);
    assert.deepEqual((await invoke("card_history", { id: scout.id })).map((s) => s.card.name), ["Ember Racer", "Ember Runner", "Ember Scout"]);
  });
});
