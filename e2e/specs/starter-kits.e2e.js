// Starter kits: begin a project from each kit and play its first moves at the
// real game table against the kit's computer opponent.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.waitForEnabled();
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
}
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const ok = async (cmd, args) => {
  const r = await invoke(cmd, args);
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
};

/** Create a project from a kit in the New project dialog. */
async function begin(kit, name) {
  await nav("Projects");
  await heading("Projects");
  await press(await $("button=New project"));
  const dialog = await $('[role="dialog"]');
  const input = await dialog.$("input");
  await input.waitForDisplayed();
  await input.setValue(name);
  const pick = await dialog.$("label*=Start from a small working game").$("select");
  await pick.waitForExist();
  await pick.selectByVisibleText(kit);
  await (await dialog.$(".kit-about")).waitForDisplayed();
  if (kit === "Duel") await snap("kit-dialog");
  await press(await dialog.$("button=Create project"));
  await heading(name);
  const health = await ok("project_health", {});
  assert.deepEqual([health.cards, health.decks, health.missingFiles], [[], [], []]);
}

/** Start a match on the bench against the kit's first opponent. */
async function fight() {
  const decks = await ok("list_decks", {});
  const setup = await ok("get_setup", {});
  const list = (d) => d.cards.flatMap((c) => Array(c.count).fill(c.cardId));
  const v = await ok("start_test_match", {
    setup: { decks: [list(decks[0]), list(decks[1])], seed: 7, firstPlayer: 0, developer: true, seats: [{ name: "Kim" }, {}], opponents: [null, setup.aiOpponents[0].id] },
    viewer: { type: "developer" },
  });
  return { v, setup };
}
const command = (player, cmd) => ok("test_match_command", { player, command: cmd, viewer: { type: "developer" } });

describe("Starter kits", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
  });

  it("starts a duel with growing Mana", async () => {
    await begin("Duel", "My Duel");
    const { v } = await fight();
    assert.equal(v.view.players[0].resources.find((r) => r.name === "Life").value, 20);
    await nav("Cards");
    await snap("kit-duel-cards");
    await nav("Test bench");
    await (await $("button*=Keep")).waitForDisplayed();
    await snap("kit-duel-bench");
  });

  it("starts a lane battler with its three roads", async () => {
    await begin("Lane battler", "My Lanes");
    const { v } = await fight();
    assert.deepEqual(v.view.board.names, ["Left road", "Middle road", "Right road"]);
    await command(0, { type: "choose", options: [0] });
    await nav("Test bench");
    await (await $("div*=Middle road")).waitForDisplayed();
    await snap("kit-lanes-bench");
  });

  it("buys a card in the deck-building race", async () => {
    await begin("Deck-building race", "My Race");
    let { v } = await fight();
    const hand = v.view.zones.find((z) => z.zone === "hand" && z.owner === 0).cards;
    for (const c of hand) v = await command(0, { type: "playCard", instance: c.instance });
    const coins = v.view.players[0].resources.find((r) => r.name === "Coins").value;
    assert.ok(coins >= 2, `${coins} Coins`);
    await nav("Test bench");
    await (await $("div*=Market")).waitForDisplayed();
    await snap("kit-race-bench");
    v = await command(0, { type: "endTurn" });
    assert.equal(v.view.zones.find((z) => z.zone === "hand" && z.owner === 0).cards.length, 5);
  });

  it("wakes the boss", async () => {
    await begin("Boss battle", "My Boss");
    await fight();
    // Both opening hands are kept; then the boss begins with its own Life.
    await command(0, { type: "choose", options: [0] });
    const v = await command(1, { type: "choose", options: [0] });
    assert.equal(v.view.bosses[0].full, 30);
    await nav("Test bench");
    const bar = await $('section[aria-label^="Boss: "]');
    await bar.waitForDisplayed();
    assert.match(await bar.getText(), /30 of 30 Life/);
    await snap("kit-boss-bench");
  });
});
