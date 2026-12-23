// Alternate versions of a card in the real app: made in the card editor,
// given to copies in a deck, and shown in a match beside plain and foil copies.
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

describe("card versions", () => {
  let scout;
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Version Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Version Game");
    scout = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
    // A foil kind, so all three looks can be in one deck.
    const setup = await invoke("get_setup");
    const look = { pattern: "rainbow", colors: ["#ff5ea8", "#5ec8ff", "#fff27a"], intensity: 0.8, speed: 0, angle: 30 };
    await invoke("save_rules", { rules: { ...setup.rules, packs: { ...setup.rules.packs, enabled: true, foils: [{ id: "holo", name: "Holo", area: "full", weight: 1, look }] } } });
  });

  it("makes a version with its own template and text", async () => {
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), scout.id);
    await heading("Ember Scout");
    await (await $('[role="tab"]*=Card configuration')).click();
    const section = await $('fieldset[aria-label="Versions"]');
    await section.waitForExist();
    await (await section.$("button=Add version")).click();
    const row = await section.$('[role="group"][aria-label="Version Full art"]');
    await row.waitForExist();
    await (await row.$('[aria-label="Full art: Rules text"]')).setValue("Seen only at dawn.");
    await row.scrollIntoView();
    await snap("versions-editor");
    await (await $('[role="tab"]*=Designer')).click();
    const template = await $("aside, [role=tabpanel]").$("select");
    await template.waitForExist();
    await snap("versions-designer");
    await (await $('[role="tab"]*=Card configuration')).click();
    await (await $("button=Save")).click();
    await browser.waitUntil(async () => (await invoke("get_card", { id: scout.id })).values.$versions?.length === 1, { timeoutMsg: "the version is saved" });
    // Its own template, as the Designer tab's picker sets it.
    const card = await invoke("get_card", { id: scout.id });
    const [v] = card.values.$versions;
    assert.deepEqual(v.values, { text: "Seen only at dawn." });
    const spell = (await invoke("get_setup")).templates.find((t) => t.name === "Spell frame").id;
    const saved = await invoke("save_card", { card: { id: card.id, cardTypeId: card.cardTypeId, name: card.name, values: { ...card.values, $versions: [{ ...v, templateId: spell }] }, templateId: card.templateId, layout: card.layout } });
    assert.ok(saved.values.$versions[0].templateVersion >= 1, "the template's version is pinned");
    scout = saved;
  });

  it("puts a normal, a foil and a full art copy in one deck", async () => {
    const deck = await invoke("save_deck", { input: { name: "Three looks", description: "", cards: [{ cardId: scout.id, count: 3 }], leaderId: null } });
    await nav("Deck Builder");
    await heading("Deck Builder");
    await untilFresh(async () => (await $('aside[aria-label="Decks"]')).$("button=Three looks").click(), "open the deck");
    const looks = () => $('button[aria-label="Versions and foils of Ember Scout"]');
    await untilFresh(async () => looks().click(), "open the looks");
    // The list can still move under the driver's pointer: press again if the press missed.
    const more = (label, before, after) =>
      untilFresh(async () => {
        if ((await looks().getText()) === before) await $(`button[aria-label="One ${label} more"]`).click();
        return (await looks().getText()) === after;
      }, `one ${label} copy`);
    await more("Full art", "Normal copies", "1 Full art, 2 normal");
    await more("Holo", "1 Full art, 2 normal", "1 Full art, 1 Holo, 1 normal");
    assert.equal(await looks().getText(), "1 Full art, 1 Holo, 1 normal");
    await snap("versions-deck");
    await (await $("button=Save deck")).click();
    const id = `v:${scout.values.$versions[0].id}`;
    await browser.waitUntil(async () => !!(await invoke("list_decks")).find((d) => d.id === deck.id).prints, { timeoutMsg: "the looks are saved" });
    assert.deepEqual((await invoke("list_decks")).find((d) => d.id === deck.id).prints, { [scout.id]: { holo: 1, [id]: 1 } });
  });

  it("shows all three in the hand", async () => {
    await nav("Game Studio");
    await heading("Play");
    await (await $("button=Developer testing")).click();
    const deck = (await invoke("list_decks")).find((d) => d.name === "Three looks").id;
    await untilFresh(async () => $('select[aria-label="Player 1 deck"]').selectByAttribute("value", deck), "deck 1");
    await untilFresh(async () => $('select[aria-label="Player 2 deck"]').selectByAttribute("value", deck), "deck 2");
    await (await $("label*=Allow decks that break the rules")).$("input").click();
    await untilFresh(async () => $("button=Start match").click(), "start");
    await $(".table-layout").waitForDisplayed();
    const mine = '[aria-label="Hand of Player 1"] [data-instance]';
    // Who goes first is random, and the table shows that player's hand.
    await untilFresh(async () => $("button=Player 1").click(), "Player 1's side");
    await browser.waitUntil(async () => (await $$(mine).length) === 3, { timeout: 15000, timeoutMsg: "three cards are dealt" });
    await browser.pause(500);
    await snap("versions-match");
    const seen = await browser.execute((sel) => [...document.querySelectorAll(sel)].map((c) => ({ dawn: /dawn/.test(c.textContent), foil: !!c.querySelector(".foil-card") })), mine);
    assert.equal(seen.filter((c) => c.dawn && !c.foil).length, 1, JSON.stringify(seen));
    assert.equal(seen.filter((c) => !c.dawn && c.foil).length, 1);
    assert.equal(seen.filter((c) => !c.dawn && !c.foil).length, 1);
  });
});
