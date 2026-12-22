// Match setup rules: mulligans, a going-second bonus, opening deals, words for
// card states and a turn limit, set in Rules and played on the test bench.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";


// Rules sections start collapsed: open one by its id.
async function openRulesSection(id) {
  const head = await $(`[data-section="${id}"] > button`);
  await head.waitForExist();
  if ((await head.getAttribute("aria-expanded")) !== "true") await head.click();
}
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
  await el.scrollIntoView({ block: "center" });
  await el.click();
}
/** Click a button in the choice panel, finding it again if the panel re-renders under us (stale element). */
async function clickChoice(button) {
  await browser.waitUntil(
    async () => {
      try {
        await click(await $('[role="region"][aria-label="Choice"]').$(button));
        return true;
      } catch (e) {
        if (/stale element|not interactable/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeout: 5000, interval: 200, timeoutMsg: `could not click ${button} in the choice panel` },
  );
}
async function setNumber(el, value) {
  await el.scrollIntoView({ block: "center" });
  await el.click();
  await browser.keys(["Control", "a"]);
  await browser.keys(String(value).split(""));
}
const HEALTH = "cf0de002-0000-4000-8000-000000000002";

describe("CardForge match setup rules", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("sets mulligans, a bonus, an opening deal, words and a turn limit in Rules", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Match Rules Game");
    await (await $('[role="dialog"]')).$("button=Create project").click();
    await heading("Match Rules Game");
    await nav("Game setup");
    await heading("Game setup");
    await (await $('button[role="tab"]=Rules')).click();
    for (const id of ["zones", "start", "cards", "winning"]) await openRulesSection(id);

    // A Prizes zone to deal into.
    await click(await $("button=Add zone"));
    const names = await $$('input[aria-label="Zone name"]');
    const last = names[names.length - 1];
    await last.clearValue();
    await last.setValue("Prizes");

    const start = await $('[data-testid="match-start"]');
    await start.waitForExist();
    await click(await start.$("label*=Players may mulligan").$("input"));
    await setNumber(await start.$("label*=Most mulligans per player").$("input"), 2);
    await setNumber(await start.$("label*=Cards fewer each time").$("input"), 1);
    await setNumber(await start.$("label*=Extra cards in the opening hand").$("input"), 1);
    await setNumber(await start.$("label*=Extra starting Health").$("input"), 2);
    await click(await start.$("button=Add opening deal"));
    await (await start.$('select[aria-label="Opening deal zone"]')).selectByVisibleText("Prizes");
    await setNumber(await start.$('[data-testid="opening-deal"]').$("label*=Cards").$("input"), 3);
    await click(await start.$('[data-testid="opening-deal"]').$("label*=Face down").$("input"));
    await start.scrollIntoView();
    await snap("1-rules-match-start");

    const terms = await $('[data-testid="game-terms"]');
    await (await terms.$('input[aria-label="Word for tapped"]')).setValue("Exhausted");
    await (await terms.$('input[aria-label="Word for face down"]')).setValue("Set");

    await click(await $("button=Add win condition"));
    const kinds = await $$("select*=The match ends after a number of turns");
    await kinds[kinds.length - 1].selectByAttribute("value", "turnLimit");
    await (await $('select[aria-label="Turn limit winner"]')).selectByVisibleText("The player with the most Health");
    await click(await $("button=Add win condition"));
    const kinds2 = await $$("select*=The match ends after a number of turns");
    await kinds2[kinds2.length - 1].selectByAttribute("value", "condition");
    await (await $("label*=Reason shown").$("input")).setValue("fills the field with five Units");
    await (await $(".win-condition-tree")).scrollIntoView({ block: "center" });
    await snap("2-rules-win-conditions");

    await click(await $("button=Save rules"));
    await browser.waitUntil(async () => !(await (await $("button=Save rules")).isEnabled()), { timeoutMsg: "rules saved" });
    const setup = await invoke("get_setup", {});
    const rules = setup.ok.rules;
    assert.deepEqual(rules.setup.mulligan, { max: 2, fewerEachTime: 1 });
    assert.equal(rules.setup.laterPlayerCards, 1);
    assert.deepEqual(rules.setup.laterPlayerResources, { [HEALTH]: 2 });
    assert.deepEqual(rules.setup.openingDeals, [{ zone: "prizes", count: 3, faceDown: true }]);
    assert.deepEqual(rules.terms, { tapped: "Exhausted", faceDown: "Set" });
    assert.deepEqual(rules.winConditions.find((w) => w.type === "turnLimit"), { type: "turnLimit", turns: 20, resourceId: HEALTH });
    assert.equal(rules.winConditions.find((w) => w.type === "condition").condition.type, "cardCount");
  });

  it("asks for mulligans on the test bench, then deals prizes and starts", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await (await $("button=Start match")).click();
    const choice = await $('[role="region"][aria-label="Choice"]');
    await choice.waitForDisplayed();
    assert.match(await choice.getText(), /Player 1: Keep this hand, or shuffle it into the Deck and draw 6 cards\?/);
    assert.match(await (await $("h1=Test bench").$("..")).getText(), /Before the first turn · Player 1 is deciding whether to mulligan/);
    await snap("3-bench-mulligan");

    await click(await choice.$("button*=Mulligan"));
    await browser.waitUntil(async () => /draw 5 cards/.test(await (await $('[role="region"][aria-label="Choice"]')).getText()), { timeoutMsg: "second mulligan offered" });
    let v = await invoke("test_match_view", { viewer: { type: "developer" } });
    const hand = (p) => v.ok.view.zones.find((z) => z.zone === "hand" && z.owner === p);
    assert.equal(hand(0).cards.length, 6);
    await clickChoice("button=Keep");
    await browser.waitUntil(async () => /Player 2: Keep this hand/.test(await (await $('[role="region"][aria-label="Choice"]')).getText()), { timeoutMsg: "player 2 asked" });
    await clickChoice("button=Keep");
    // Look the region up afresh each time: it is removed while being checked, and a held handle goes stale.
    await browser.waitUntil(async () => (await $$('[role="region"][aria-label="Choice"]')).length === 0, { timeoutMsg: "choice closed" });

    v = await invoke("test_match_view", { viewer: { type: "developer" } });
    assert.equal(v.ok.view.turn, 1);
    assert.equal(hand(0).cards.length, 6);
    assert.equal(hand(1).cards.length, 8);
    const prizes = (p) => v.ok.view.zones.find((z) => z.zone === "prizes" && z.owner === p);
    assert.equal(prizes(0).cards.length, 3);
    assert.ok(prizes(1).cards.every((c) => c.faceDown));
    const health = (p) => v.ok.view.players[p].resources.find((r) => r.id === HEALTH).value;
    assert.equal(health(1), health(0) + 2);
    await (await $('ol.bench-log')).$("li*=Player 1 takes a mulligan and draws 6 cards.").waitForExist();

    // The game's own word for tapped, in the log and on the card.
    const card = hand(0).cards[0];
    await click(await $(`button[aria-label="${card.name} (#${card.instance})"]`));
    await click(await $('aside[aria-label="Card details"]').$("summary=Developer tools"));
    await click(await $('aside[aria-label="Card details"]').$("button=Tap"));
    await (await $('ol.bench-log')).$(`li*=${card.name} is now Exhausted.`).waitForExist();
    await $("span.badge=Exhausted").waitForExist();
    await (await $(".bench-player")).scrollIntoView();
    await snap("4-bench-after-mulligans");
  });
});
