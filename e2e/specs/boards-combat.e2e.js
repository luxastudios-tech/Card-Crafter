// Lanes, a grid and the combat system: set up in the rules, then used on the
// game table with real dragging.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const dev = { type: "developer" };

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
async function call(cmd, args) {
  const r = await browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
}
async function press(el) {
  await el.waitForExist();
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
}
const view = async () => (await call("table_match_view", { viewer: dev })).view;
const command = async (player, cmd) => {
  const r = await call("table_match_command", { player, command: cmd, viewer: dev });
  assert.ok(!r.error, r.error);
  return r.view;
};
const cardsOf = (v, zone, owner) => v.zones.find((z) => z.zone === zone && z.owner === owner).cards ?? [];

/** A real press, move and release: the table drags with pointer events. */
async function drag(src, dst) {
  await src.scrollIntoView({ block: "center" });
  await browser
    .action("pointer", { parameters: { pointerType: "mouse" } })
    .move({ origin: src })
    .down({ button: 0 })
    .move({ origin: src, x: 12, y: -12 })
    .pause(120)
    .move({ origin: dst })
    .pause(150)
    .up({ button: 0 })
    .perform();
}
/** Pick in a list, clear of the save bar that stays at the bottom. */
async function choose(label, value) {
  const list = await $(`select[aria-label="${label}"]`);
  await list.waitForExist();
  await list.scrollIntoView({ block: "center" });
  await list.selectByAttribute("value", value);
}
async function openRules() {
  await nav("Game setup");
  await heading("Game setup");
  await press(await $('button[role="tab"]=Rules'));
}
async function openSection(id) {
  const head = await $(`[data-section="${id}"] > button`);
  await head.waitForExist();
  if ((await head.getAttribute("aria-expanded")) !== "true") await press(head);
}
async function saveRules() {
  await press(await $("button=Save rules"));
  await browser.waitUntil(async () => !(await (await $("button=Save rules")).isEnabled()), { timeoutMsg: "rules saved" });
}
async function startMatch() {
  await press(await $("button*=Developer testing"));
  await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
  await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
  await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
  await press(await $("button=Start match"));
  await (await $(".game-table")).waitForDisplayed();
}
/** Put Units from a player's deck into play with the developer tools. */
async function bring(player, count) {
  const v = await view();
  const { cardTypes } = await call("get_setup");
  const unit = cardTypes.find((t) => t.name === "Unit").id;
  const units = cardsOf(v, "deck", player)
    .filter((c) => c.cardTypeId === unit)
    .slice(0, count);
  for (const c of units) await command(player, { type: "moveCard", instance: c.instance, zone: "field", owner: player });
  return units.map((c) => c.instance);
}
/** The table draws the last answer it got: ask again after commands sent past it. */
async function refresh() {
  await press(await $("button=Player 2"));
  await press(await $("button=Player 1"));
  await browser.pause(500);
}

describe("Homebrew boards and combat", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("sets up lanes and the combat system in the rules", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Lane Battle");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Lane Battle");
    await openRules();
    await openSection("board");
    await choose("Board", "lanes");
    await (await $("label*=Name of lane 1").$("input")).setValue("Forest");
    await (await $('select[aria-label="Board"]')).scrollIntoView();
    await snap("boards-rules-lanes");
    await openSection("combat");
    await choose("How cards fight", "system");
    await (await $('select[aria-label="How cards fight"]')).scrollIntoView();
    await snap("boards-rules-combat");
    await saveRules();
    const { rules } = await call("get_setup");
    assert.deepEqual(rules.board, { layout: "lanes", zone: "field", columns: 3, rows: 1, names: ["Forest", "", ""] });
    assert.equal(rules.combat.system.attack, "attack");
    assert.equal(rules.combat.system.health, "health");
  });

  it("stands cards in lanes, and attacks and blocks by dragging", async () => {
    await nav("Game Studio");
    await heading("Play");
    await startMatch();
    const mine = await bring(0, 2);
    const theirs = await bring(1, 2);
    for (const p of [0, 1]) await command(p, { type: "endTurn" });
    const { rules } = await call("get_setup");
    const phase = rules.combat.system.phase || "main";
    for (let i = 0; i < 6 && (await view()).phase.id !== phase; i++) await command(0, { type: "nextPhase" });
    await refresh();
    await snap("boards-table-lanes");
    const inLane = await $('[aria-label="Forest of Player 1"]');
    assert.ok(await inLane.$(`[data-instance="${mine[0]}"]`).isExisting(), "the first card stands in the first lane");

    await drag(await $(`.game-table [data-instance="${mine[0]}"]`), await $('[data-player="1"]'));
    await browser.waitUntil(async () => (await view()).fight?.attacks.length === 1, { timeoutMsg: "an attacker was dragged onto the player" });
    await browser.pause(400);
    await snap("boards-table-attack");
    await press(await $('[role="region"][aria-label="Attack"]').$("button=Attack"));
    await browser.waitUntil(async () => (await view()).fight?.step === "blockers", { timeoutMsg: "blockers are asked for" });
    await browser.pause(400);
    await drag(await $(`.game-table [data-instance="${theirs[0]}"]`), await $(`.game-table [data-instance="${mine[0]}"]`));
    await browser.waitUntil(async () => (await view()).fight?.attacks[0].blockers.length === 1, { timeoutMsg: "a blocker was dragged onto the attacker" });
    await browser.pause(400);
    await snap("boards-table-block");
    await press(await $("button=Done blocking"));
    await browser.waitUntil(async () => !(await view()).fight, { timeoutMsg: "the damage was dealt" });
    assert.match((await view()).log.map((l) => l.text).join("\n"), /blocks/);
  });

  it("keeps where cards stand in a scenario", async () => {
    const mine = cardsOf(await view(), "field", 0);
    const { id, data } = await call("save_match_as_scenario", { place: "table", name: "Lane board", step: null });
    const saved = data.cards.filter((c) => c.zone === "field" && (c.player ?? 0) === 0);
    assert.deepEqual(saved.map((c) => c.place), mine.map((c) => c.place));
    await browser.execute((to) => (window.location.hash = to), `#/scenarios/${id}`);
    await heading("Lane board");
    await press(await $('button.scenario-card'));
    await (await $('select[aria-label="Stands on"]')).waitForExist();
    await (await $("aside.scenario-side")).scrollIntoView();
    await snap("boards-scenario");
    await nav("Game Studio");
    await (await $(".game-table")).waitForDisplayed();
  });

  it("plays on one grid for both players", async () => {
    await press(await $("button=New match"));
    await openRules();
    await openSection("board");
    await choose("Board", "grid");
    await saveRules();
    await nav("Game Studio");
    await heading("Play");
    await startMatch();
    await bring(0, 1);
    await bring(1, 1);
    await refresh();
    assert.equal((await $$(".board-whole")).length, 1, "one board for both players");
    await snap("boards-table-grid");
  });
});
