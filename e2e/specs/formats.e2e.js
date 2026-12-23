// Several formats in the real app: a quick mode with its own opening and deck
// rules, a deck built for it and a match played by it.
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

describe("formats", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Format Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Format Game");
  });

  it("adds a quick format, builds decks for it and plays a match by its rules", async () => {
    await nav("Game setup");
    await heading("Game setup");
    await (await $('button[role="tab"]=Rules')).click();
    await (await $("button=Add format")).click();
    const name = await $('//label[starts-with(normalize-space(.), "Format name")]/input');
    await name.waitForDisplayed();
    await name.setValue("Quick");
    const open = async (id) => {
      const head = await $(`[data-section="${id}"] .rules-section-head`);
      if ((await head.getAttribute("aria-expanded")) !== "true") await head.click();
    };
    const number = async (label, value) => {
      const input = await $(`//label[starts-with(normalize-space(.), "${label}")]/input`);
      await input.waitForDisplayed();
      await input.setValue(String(value));
    };
    await open("start");
    await (await $("label*=Quick has its own rules for how the match starts")).click();
    await number("Starting hand", 3);
    await open("deck");
    await (await $("label*=Quick has its own rules for building decks")).click();
    await number("Minimum deck size", 10);
    await number("Maximum deck size", 20);
    await number("Copies of a card", 20);
    await (await $("label*=Each deck has a leader card")).click();
    await browser.pause(400);
    await snap("formats-rules");
    await (await $("button=Save rules")).click();
    await browser.waitUntil(async () => !(await (await $("button=Save rules")).isEnabled()), { timeoutMsg: "the rules are saved" });
    const rules = (await invoke("get_setup")).rules;
    assert.equal(rules.formats.length, 1);
    const quick = rules.formats[0];
    assert.equal(quick.setup.startingHand, 3);
    assert.equal(quick.deck.maxSize, 20);
    assert.equal(quick.deck.leader, undefined);
    assert.notEqual(rules.setup.startingHand, 3);
    assert.ok(rules.deck.leader, "the main rules keep their leader");

    // A deck for it, in the Deck Builder.
    const scout = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
    await nav("Deck Builder");
    await heading("Deck Builder");
    await (await $("button=New deck")).click();
    const deck = await $('section[aria-label="Deck"]');
    await deck.waitForDisplayed();
    await (await deck.$('.//label[starts-with(normalize-space(.), "Deck name")]/input')).setValue("Scouts");
    await (await deck.$('select[aria-label="Format"]')).selectByVisibleText("Quick");
    await (await $('input[aria-label="Search cards"]')).setValue("Ember Scout");
    const add = await $('button[aria-label="Add Ember Scout"]');
    await add.waitForDisplayed();
    for (let i = 0; i < 12; i++) await add.click();
    await browser.waitUntil(async () => /Valid/.test(await (await $('[aria-label="Deck check"]')).getText()), { timeoutMsg: "12 cards are a Quick deck" });
    await browser.pause(400);
    await snap("formats-deck");
    await (await deck.$("button=Save deck")).click();
    let saved;
    await browser.waitUntil(async () => !!(saved = (await invoke("list_decks")).find((d) => d.name === "Scouts")), { timeoutMsg: "the deck is saved" });
    assert.equal(saved.formatId, quick.id);
    assert.deepEqual(saved.cards, [{ cardId: scout.id, count: 12 }]);

    // A match in it: only its deck is offered, and three cards are dealt.
    await nav("Test bench");
    await heading("Test bench");
    const select = await $('select[aria-label="Format"]');
    await select.waitForDisplayed();
    await select.selectByVisibleText("Quick");
    for (const p of [1, 2]) {
      const pick = await $(`select[aria-label="Player ${p} deck"]`);
      assert.equal((await pick.$$("option")).length, 2);
      await pick.selectByVisibleText("Scouts (12 cards)");
    }
    await browser.pause(400);
    await snap("formats-start");
    await (await $("button=Start match")).click();
    let view;
    await browser.waitUntil(async () => !!(view = await invoke("test_match_view", { viewer: { type: "developer" } })), { timeoutMsg: "the match runs" });
    assert.equal(view.format, quick.id);
    assert.equal(view.view.zones.find((z) => z.role === "hand" && z.owner === 1).count, 3);
  });
});
