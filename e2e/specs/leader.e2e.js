// The leader deck rule: turned on in Rules, a leader picked in the Deck Builder, element
// matching checked live, and the leader starting the test bench match in its zone.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}

const nav = (label) =>
  browser.waitUntil(
    async () => {
      try {
        await (await $(`nav[aria-label="Main"]`).$(`a=${label}`)).click();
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
async function click(el) {
  await el.scrollIntoView();
  await el.click();
}
const PYRA = "cf0de007-0000-4000-8000-000000000013";

describe("CardForge leader rule", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("sets a leader rule in Rules", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await (await $("button=New project")).click();
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Leader Game");
    await (await $('[role="dialog"]')).$("button=Create project").click();
    await heading("Leader Game");
    await nav("Game setup");
    await heading("Game setup");
    await (await $('button[role="tab"]=Rules')).click();
    const box = await $('[data-testid="leader-rule"]');
    await box.waitForExist();
    await box.scrollIntoView();
    await (await box.$("label*=Each deck has a leader card")).click();
    const name = await box.$("label*=Name for the leader").$("input");
    await name.clearValue();
    await name.setValue("Commander");
    const tags = await box.$("label*=Tags it must have").$("input");
    await tags.setValue("Legendary");
    await browser.keys("Enter");
    await (await box.$("label*=match the Commander's elements")).click();
    await (await box.$('[aria-label="Always allowed elements"]').$("label=Earth")).click();
    await snap("1-rules-leader");
    await (await $("button=Save rules")).click();
    await browser.waitUntil(async () => !(await (await $("button=Save rules")).isEnabled()), { timeoutMsg: "rules saved" });
    const setup = await invoke("get_setup", {});
    assert.deepEqual(setup.ok.rules.deck.leader, {
      label: "Commander",
      eligible: { tags: ["Legendary"] },
      matchElements: true,
      alwaysAllowedElements: ["cf0de003-0000-4000-8000-000000000003"],
    });
  });

  it("picks a leader in the Deck Builder and checks the elements", async () => {
    await nav("Deck Builder");
    await heading("Deck Builder");
    await (await $('aside[aria-label="Decks"]')).$("button=Fire demo deck").click();
    const deck = await $('section[aria-label="Deck"]');
    await deck.$("li*=choose a Commander for the deck").waitForDisplayed();
    // A card without the Legendary tag cannot lead.
    const collection = await $('section[aria-label="Collection"]');
    await click(await collection.$('button[aria-label="Make Ember Scout the Commander"]'));
    await deck.$("li*=Ember Scout cannot be the Commander").waitForDisplayed();
    await click(await collection.$('button[aria-label="Make Pyra, the Undying Flame the Commander"]'));
    await deck.$("p*=Cards must use only").waitForDisplayed();
    // A Water card breaks the rule; an Earth card is an allowed exception.
    const search = await collection.$('input[aria-label="Search cards"]');
    await search.setValue("Brook");
    await click(await collection.$('button[aria-label="Add Brook Sprite"]'));
    await search.setValue("Moss");
    await click(await collection.$('button[aria-label="Add Moss Golem"]'));
    await search.clearValue();
    await deck.$("li*=Brook Sprite is Water, which the Commander does not have").waitForDisplayed();
    assert.equal(await (await deck.$("li*=Moss Golem is")).isExisting(), false);
    await snap("2-deck-builder-leader");
    await click(await deck.$('button[aria-label="Remove one Brook Sprite"]'));
    await click(await deck.$('button[aria-label="Remove one Moss Golem"]'));
    await deck.$("span=Valid").waitForDisplayed();
    await (await deck.$("button=Save deck")).click();
    await browser.waitUntil(async () => (await invoke("list_decks", {})).ok.find((d) => d.name === "Fire demo deck").leaderId === PYRA, {
      timeoutMsg: "the deck is saved with its leader",
    });
  });

  it("starts the bench match with the leader in its zone", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (15 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (15 cards) – breaks the rules");
    await (await $('[aria-label="Player 1 Commander"]')).waitForDisplayed();
    await (await $("label*=Allow decks that break the rules")).click();
    await snap("3-bench-leader");
    await (await $("button=Start match")).click();
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    const r = await invoke("test_match_view", { viewer: { type: "developer" } });
    // The leader starts in the hand (no starting zone set) and is not part of the deck.
    assert.deepEqual(r.ok.decks.map((d) => d.length), [15, 15]);
    const hand = r.ok.view.zones.find((z) => z.role === "hand" && z.owner === 0);
    const leader = hand.cards.find((c) => c.leader);
    assert.equal(leader.cardId, PYRA);
    await $("span.badge=Commander").waitForDisplayed();
    await snap("4-bench-leader-match");
  });
});
