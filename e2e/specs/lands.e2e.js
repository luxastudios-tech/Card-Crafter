// Lands and innate abilities in the demo game: the Land card type's innate
// "tap for an element" ability and one-per-turn limit, the Unit type's attack
// and block abilities, and a bench match where a land pays for a card and the
// defender blocks.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(400);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.waitForExist();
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
const view = async () => (await invoke("test_match_view", { viewer: dev })).ok.view;
const send = (player, command) => invoke("test_match_command", { player, command, viewer: dev });
const find = (v, owner, name, zone) => v.zones.filter((z) => z.owner === owner && (!zone || z.zone === zone)).flatMap((z) => z.cards ?? []).find((c) => c.name === name);
/** The bench redraws on its next command; switching the view refreshes it. */
async function refresh() {
  await press(await $("button=See as Player 1"));
  await press(await $("button=See everything"));
}

describe("CardForge lands and innate abilities", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("shows the Land and Unit types' innate abilities", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Lands Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Lands Game");
    await nav("Game setup");
    await heading("Game setup");
    await press(await $("button*=Land"));
    const legend = await $("legend=Innate abilities");
    await legend.waitForExist();
    await legend.scrollIntoView({ block: "start" });
    assert.equal(await (await $("label*=Plays per turn for each player").$("input")).getValue(), "1");
    await snap("1-land-type-innate");
    await press(await $("button*=Unit"));
    await (await $("legend=Innate abilities")).scrollIntoView({ block: "start" });
    await (await $("button*=Attack the player")).waitForExist();
    await press(await $("button*=Attack the player"));
    await (await $('p[aria-label="Ability preview"]')).waitForExist();
    await (await $("legend=Innate abilities")).scrollIntoView({ block: "start" });
    await snap("2-unit-type-attack-block");
  });

  it("lists the lands with the other cards", async () => {
    await nav("Cards");
    await heading("Cards");
    await press(await $("button=Grid"));
    await (await $('input[type="search"]')).setValue("your pool");
    await browser.waitUntil(async () => (await $$('ul[aria-label="Cards"] svg[role="img"]')).length === 13, { timeoutMsg: "11 lands, Mana Wisp and Mana Surge" });
    await snap("3-lands-in-the-library");
  });

  it("taps a land to pay for a card, then the defender blocks an attack", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Dawnstorm Crusade (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Veilborn Covenant (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("11");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    for (let i = 0; i < 2; i++) await press(await $("button=Next phase"));
    await browser.waitUntil(async () => (await $("h1=Test bench").$("..").getText()).includes("Main"), { timeoutMsg: "Main phase" });

    // Put an Ember Crag and an Ember Scout in Player 1's hand, and a blocker on Player 2's field.
    let v = await view();
    for (const name of ["Ember Crag", "Ember Scout"]) {
      const c = find(v, 0, name, "deck") ?? find(v, 0, name, "hand");
      await send(0, { type: "moveCard", instance: c.instance, zone: "hand", owner: 0 });
    }
    const ghoul = find(v, 1, "Hexbound Ghoul", "deck") ?? find(v, 1, "Hexbound Ghoul", "hand");
    await send(1, { type: "moveCard", instance: ghoul.instance, zone: "field", owner: 1 });
    v = await view();
    const crag = find(v, 0, "Ember Crag", "hand");
    const scout = find(v, 0, "Ember Scout", "hand");
    await refresh();

    // Ember Scout costs 1 Fire, so it cannot be played yet.
    const before = await send(0, { type: "playCard", instance: scout.instance });
    assert.match(before.ok.error ?? "", /Fire pool/);

    // Play the land from the screen, then use its innate ability.
    await press(await $(`button[aria-label="Ember Crag (#${crag.instance})"]`));
    await press(await (await $('aside[aria-label="Card details"]')).$("button=Play"));
    await browser.waitUntil(async () => !!find(await view(), 0, "Ember Crag", "lands"), { timeoutMsg: "the land is in play" });
    await press(await $(`button[aria-label="Ember Crag (#${crag.instance})"]`));
    await snap("4-land-details");
    await press(await (await $('aside[aria-label="Card details"]')).$("button=Tap for an element"));
    await browser.waitUntil(async () => (await (await $('strong[aria-label="Fire pool of Player 1"]')).getText()) === "1", { timeoutMsg: "1 Fire in the pool" });
    await press(await $(`button[aria-label="Ember Scout (#${scout.instance})"]`));
    await press(await (await $('aside[aria-label="Card details"]')).$("button=Play"));
    await browser.waitUntil(async () => !!find(await view(), 0, "Ember Scout", "field"), { timeoutMsg: "the Scout is in play" });
    assert.equal(await (await $('strong[aria-label="Fire pool of Player 1"]')).getText(), "0");
    await browser.execute(() => document.querySelector('section[aria-label="Player 1"]').scrollIntoView({ block: "start" }));
    await snap("5-land-paid-for-a-card");

    // Attack the player: Player 2 is asked whether to block with the Ghoul.
    await press(await $(`button[aria-label="Ember Scout (#${scout.instance})"]`));
    await press(await (await $('aside[aria-label="Card details"]')).$("button=Attack the player"));
    const choice = await $('[role="region"][aria-label="Choice"]');
    await choice.waitForDisplayed();
    assert.match(await choice.getText(), /Player 2: Block with one of your untapped Units/);
    await browser.execute(() => document.querySelector('[role="region"][aria-label="Choice"]').scrollIntoView({ block: "start" }));
    await snap("6-block-choice");
    await press(await choice.$("input"));
    await press(await choice.$("button=Confirm"));
    await choice.waitForExist({ reverse: true });
    v = await view();
    assert.equal(v.players[1].resources.find((r) => r.name === "Health").value, 20, "blocked: no damage to Player 2");
    // The 1/1 Scout and the Ghoul trade damage: the Ghoul strikes back and the Scout falls.
    assert.ok(find(v, 0, "Ember Scout", "discard"), "the Ghoul struck back");
    await snap("7-after-the-block");
  });
});
