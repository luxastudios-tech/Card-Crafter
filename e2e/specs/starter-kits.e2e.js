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

/** Pick the option whose text is `text`, or starts as the pattern says. */
async function choose(label, text) {
  const list = await $(`select[aria-label="${label}"]`);
  await list.waitForExist();
  await list.scrollIntoView({ block: "center" });
  const options = await list.$$("option").map((o) => o.getText());
  const at = options.findIndex((o) => (text instanceof RegExp ? text.test(o) : o === text));
  assert.ok(at >= 0, `${label}: ${text} is not in ${options.join(" | ")}`);
  await list.selectByIndex(at);
}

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

  it("lets three players fight the boss together", async () => {
    await press(await $("button=New match"));
    await choose("Player 2 is played by", "The Stone Giant");
    await choose("Players against the boss", "3 players together");
    await choose("Player 1 deck", /^Heroes of the Valley/);
    await choose("Player 3 deck", /^Heroes of the Valley/);
    await choose("Player 4 deck", /^Heroes of the Valley/);
    await (await $('select[aria-label="Players against the boss"]')).scrollIntoView({ block: "center" });
    await browser.waitUntil(async () => (await $("main").getText()).includes("The team (Player 1, Player 3, Player 4) against The Stone Giant (Player 2)"), { timeoutMsg: "the teams are named" });
    await snap("boss-start-three");
    await press(await $("button=Start match"));
    await (await $("button*=Keep")).waitForDisplayed();
    const { view } = await ok("test_match_view", { viewer: { type: "developer" } });
    assert.deepEqual([view.players.length, view.teams.map((t) => t.players)], [4, [[0, 2, 3], [1]]]);
    // The rules of the project still say two players.
    assert.equal((await ok("get_setup", {})).rules.players, 2);
    await snap("boss-bench-three");
  });

  it("keeps the lighthouse with a friend at one device", async () => {
    await begin("Cooperative", "My Lighthouse");
    await nav("Game Studio");
    await heading("Play");
    await choose("Player 2 is played by", "The Drowned King");
    await choose("Player 1 deck", /^The Lantern/);
    await choose("Player 3 deck", /^The Harpoon/);
    await choose("Goes first", "Player 1");
    await snap("coop-start");
    await press(await $("button=Start match"));
    const seen = () => ok("table_match_view", { viewer: { type: "player", player: 0 } });
    const bar = await $('[role="toolbar"][aria-label="Turn"]');
    // Each of the two takes the device and keeps their hand; the boss
    // decides by itself.
    let last = "";
    await browser
      .waitUntil(
        async () => {
          for (const words of ["button*=show my cards", "button*=Keep"]) {
            const b = await $(words);
            if ((await b.isExisting()) && (await b.isEnabled())) await press(b);
          }
          last = (await bar.isExisting()) ? await bar.getText() : "";
          // The bar already names Player 1 while the device still waits to be
          // handed back; until then the table is covered and its buttons are off.
          return /The team's turn, Player 1 acts/.test(last) && !(await $("button*=show my cards").isExisting());
        },
        { interval: 400, timeout: 45000 },
      )
      .catch(async () => {
        await snap("coop-stuck");
        assert.fail(`the team's turn did not come: ${last}`);
      });
    const { view } = await seen();
    const mana = (p) => view.players[p].resources.find((r) => r.name === "Mana").value;
    assert.deepEqual([mana(0), mana(2)], [1, 1], "both keepers have Mana");
    assert.match(await (await $('section[aria-label^="Boss: "]')).getText(), /The Drowned King/);
    await snap("coop-table");
    await press(await $("button=Let Player 3 act"));
    await browser.waitUntil(async () => (await seen()).toAct === 2, { timeoutMsg: "the other keeper acts" });
  });
});
