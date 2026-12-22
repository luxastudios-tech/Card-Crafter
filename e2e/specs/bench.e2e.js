// The Deck Builder and the effect test bench: demo decks, a hotseat match, acting for a player,
// and an example custom effect installed from the examples folder.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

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
const FLAME_IMP = "cf0de007-0000-4000-8000-000000000009";

describe("CardForge test bench", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("starts a match from two demo decks", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    // The dialog can re-render as it opens; look its parts up fresh each time.
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Bench Game");
    await (await $('[role="dialog"]')).$("button=Create project").click();
    await heading("Bench Game");
    // New projects with the demo content get the demo decks, which follow the demo rules.
    await nav("Deck Builder");
    await heading("Deck Builder");
    const list = await $('aside[aria-label="Decks"]');
    await list.$("button=Fire demo deck").click();
    await (await $('section[aria-label="Deck"]')).$("span=Valid").waitForDisplayed();
    await snap("deck-builder");
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await snap("bench-setup");
    await (await $("button=Start match")).click();
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    await (await $('section[aria-label="Hand of Player 2"]')).waitForDisplayed();
    const r = await invoke("test_match_view", { viewer: { type: "developer" } });
    assert.equal(r.ok.seed, 7);
    assert.deepEqual(r.ok.decks.map((d) => d.length), [75, 75]);
    await snap("bench-match");
  });

  it("plays a card for Player 1 and its ability hits Player 2", async () => {
    // Go to the Main phase and give Player 1 the Fire a land would add.
    for (let i = 0; i < 2; i++) await (await $("button=Next phase")).click();
    await browser.waitUntil(async () => (await $("h1=Test bench").$("..").getText()).includes("Main"), { timeoutMsg: "Main phase" });
    await (await $('button[aria-label="Raise Fire pool of Player 1"]')).click();
    await browser.waitUntil(async () => (await (await $('strong[aria-label="Fire pool of Player 1"]')).getText()) === "1", { timeoutMsg: "Fire added" });
    // Fetch a Flame Imp into the hand with a developer command, then play it from the screen.
    const v = await invoke("test_match_view", { viewer: { type: "developer" } });
    const imp = v.ok.view.zones.filter((z) => z.owner === 0).flatMap((z) => z.cards ?? []).find((c) => c.cardId === FLAME_IMP);
    assert.ok(imp, "a Flame Imp is in Player 1's cards");
    await invoke("test_match_command", { player: 0, command: { type: "moveCard", instance: imp.instance, zone: "hand", owner: 0 }, viewer: { type: "developer" } });
    await (await $("button=Restart")).waitForEnabled();
    // The screen picks up the change on its next command; switching the view refreshes it.
    await (await $("button=See as Player 1")).click();
    await (await $("button=See everything")).click();
    // Wait for the refreshed view to show it in the hand before selecting it.
    const inHand = await (await $('section[aria-label="Hand of Player 1"]')).$(`button[aria-label="Flame Imp (#${imp.instance})"]`);
    await inHand.waitForDisplayed({ timeoutMsg: "Flame Imp in Player 1's hand" });
    await inHand.click();
    await (await $('aside[aria-label="Card details"]')).$("button=Play").click();
    await browser.waitUntil(async () => (await (await $('strong[aria-label="Health of Player 2"]')).getText()) === "19", { timeoutMsg: "Flame Imp dealt 1 damage" });
    await (await $('ol.bench-log')).$("li*=Flame Imp").waitForDisplayed();
    await snap("bench-played");
  });

  it("switches sides and ends the turn", async () => {
    await (await $("button=Switch side")).click();
    await (await $("button=See as Player 2")).click();
    await (await $('section[aria-label="Hand of Player 1"]')).$('[aria-label$="face-down cards"]').waitForDisplayed();
    await (await $("button=End turn")).click();
    await browser.waitUntil(async () => (await $("h1=Test bench").$("..").getText()).includes("Turn 2"), { timeoutMsg: "turn 2" });
    await (await $("button=See everything")).click();
  });

  it("installs the example custom effect and lists it after Reload", async () => {
    const config = await invoke("get_config", {});
    const dest = path.join(config.ok.customEffectsDirectory, "chain-lightning");
    fs.mkdirSync(dest, { recursive: true });
    const src = path.resolve(here, "..", "..", "examples", "effects", "chain-lightning");
    for (const f of fs.readdirSync(src)) fs.copyFileSync(path.join(src, f), path.join(dest, f));
    await nav("Effects");
    await heading("Effects");
    await (await $("button=Reload")).click();
    await (await $("strong=Chain Lightning")).waitForDisplayed();
    await snap("effects-example");
  });
});
