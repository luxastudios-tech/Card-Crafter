// The demo game: ten decks led by Legendary cards, including two 60-card decks of
// two and three elements, and a match where each leader starts in its Leader zone.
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
// Retries a lookup that can hit an element React has just re-created
// (a stale element on slow CI machines). The step returns false to wait.
const untilFresh = (step, timeoutMsg) =>
  browser.waitUntil(
    async () => {
      try {
        return (await step()) !== false;
      } catch (e) {
        if (/stale/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeoutMsg },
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

describe("CardForge demo game", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("comes with ten valid decks, each led by a Legendary", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Demo Game");
    await untilFresh(async () => {
      await (await $('[role="dialog"]')).$("button=Create project").click();
    }, "create the project");
    await heading("Demo Game");
    const decks = (await invoke("list_decks", {})).ok;
    assert.equal(decks.length, 10);
    for (const d of decks) {
      const r = (await invoke("check_deck", { id: d.id })).ok;
      assert.ok(r.valid, `${d.name}: ${JSON.stringify(r.problems)}`);
      assert.ok(r.leader.cardId, d.name);
    }
    await nav("Deck Builder");
    await heading("Deck Builder");
    await (await $('aside[aria-label="Decks"]')).$("button=Dawnstorm Crusade").click();
    const deck = await $('section[aria-label="Deck"]');
    await deck.$("span=Valid").waitForDisplayed();
    await deck.$("strong=75 cards").waitForDisplayed();
    await (await $('[aria-label="Leader"]')).$("button=Solara, Dawnstorm Herald").waitForDisplayed();
    await snap("1-dawnstorm-crusade");
    await (await $('aside[aria-label="Decks"]')).$("button=Veilborn Covenant").click();
    await (await $('[aria-label="Leader"]')).$("button=Malzeth, the Veiled Lich").waitForDisplayed();
    await snap("2-veilborn-covenant");
  });

  it("shows the multi-element cards", async () => {
    await nav("Cards");
    await heading("Cards");
    await (await $('input[type="search"]')).setValue("Dawn");
    await browser.pause(400);
    await snap("3-cards-solara");
  });

  it("starts a commander match with each leader in its Leader zone, playable from there", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Dawnstorm Crusade (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Veilborn Covenant (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("3");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await (await $("button=Start match")).click();
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    const v = (await invoke("test_match_view", { viewer: { type: "player", player: 0 } })).ok.view;
    const leaderZone = v.zones.find((z) => z.zone === "command" && z.owner === 0);
    assert.equal(leaderZone.name, "Leader zone");
    assert.equal(leaderZone.cards[0].name, "Solara, Dawnstorm Herald");
    // With Fire, Air and Light in the pool in the Main phase, the leader can be played from its zone.
    const send = (command) => invoke("test_match_command", { player: 0, command, viewer: { type: "player", player: 0 } });
    let view = (await send({ type: "nextPhase" })).ok.view;
    while (view.phase.id !== "main") view = (await send({ type: "nextPhase" })).ok.view;
    for (const e of ["001", "004", "006"]) view = (await send({ type: "adjustPool", player: 0, element: `cf0de003-0000-4000-8000-000000000${e}`, amount: 2 })).ok.view;
    const id = leaderZone.cards[0].instance;
    assert.ok(view.actions.play.some((p) => p.instance === id), JSON.stringify(view.actions.play));
    const played = (await send({ type: "playCard", instance: id })).ok;
    assert.equal(played.error, undefined, played.error);
    assert.ok(played.view.zones.find((z) => z.zone === "field" && z.owner === 0).cards.some((c) => c.instance === id && c.leader));
    await (await $("button=Restart")).isExisting();
    await nav("Deck Builder");
    await nav("Test bench");
    await heading("Test bench");
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    await snap("4-commander-match");
  });
});
