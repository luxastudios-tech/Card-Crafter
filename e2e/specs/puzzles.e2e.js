// Puzzles: make a scenario a puzzle, let Homebrew find the solution, play it
// on the game table, watch the solution, and see it break when the board
// changes.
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
const me = { type: "player", player: 0 };
const button = async (text) => {
  const b = await $(`button=${text}`);
  await b.waitForEnabled({ timeout: 60000 });
  await press(b);
};

describe("Homebrew puzzles", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("checks that a puzzle can be solved", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await button("New project");
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Puzzle Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Puzzle Game");
    const cards = (await invoke("list_cards", { query: {} })).ok;
    const setup = (await invoke("get_setup", {})).ok;
    const card = (name, player, zone, copies) => ({ cardId: cards.find((c) => c.name === name).id, player, zone, copies });
    const health = setup.resources.find((r) => r.name === "Health").id;
    const saved = await invoke("save_setup_item", {
      kind: "scenario",
      item: {
        id: null,
        name: "Two bolts",
        data: {
          description: "Your rival is nearly out of Health.",
          turn: 5,
          activePlayer: 0,
          phase: "main",
          players: [{}, { resources: { [health]: 4 } }],
          cards: [card("Ember Crag", 0, "lands", 2), card("Searing Bolt", 0, "hand", 2), card("Moss Golem", 1, "field", 1), card("Ember Crag", 0, "deck", 5), card("Mossy Hollow", 1, "deck", 5)],
        },
      },
    });
    assert.ok(saved.ok, JSON.stringify(saved.err));
    await nav("Scenarios");
    await heading("Scenarios");
    await button("Edit");
    await heading("Two bolts");
    await press(await $("label*=Players solve this board").$("input"));
    await (await $('textarea[aria-label="Hint"]')).setValue("Tap your lands first.");
    await button("Check it can be solved");
    const moves = await $('ol[aria-label="Solution"]');
    await moves.waitForDisplayed({ timeout: 60000 });
    assert.equal((await moves.getText()).match(/plays Searing Bolt/g).length, 2);
    await (await $("span=Can be solved")).waitForDisplayed();
    await snap("puzzle-editor");
  });

  it("is played on the game table until the turn ends", async () => {
    await button("Play it");
    const bar = await $('section[aria-label="Puzzle"]');
    await bar.waitForDisplayed();
    await press(await bar.$("button=Show a hint"));
    await (await bar.$("p*=Tap your lands first.")).waitForDisplayed();
    await snap("puzzle-playing");
    assert.equal(await $("button=Concede").isExisting(), false);
    await button("End turn");
    await (await bar.$("span*=the turn is over")).waitForDisplayed();
    await snap("puzzle-failed");
    const before = (await invoke("table_match_view", { viewer: me })).ok;
    await browser.pause(2500);
    const after = (await invoke("table_match_view", { viewer: me })).ok;
    assert.equal(after.commands, before.commands, "the computer does not play on");
    await press(await bar.$("button=Try again"));
    await (await bar.$("span*=Win before this turn ends")).waitForDisplayed();
  });

  it("solves it and keeps the moves as the solution", async () => {
    const send = async (command) => {
      const r = await invoke("table_match_command", { player: 0, command, viewer: me, version: null });
      assert.ok(r.ok && !r.ok.error, JSON.stringify(r.err ?? r.ok.error));
      return r.ok;
    };
    for (let i = 0; i < 2; i++) {
      let v = (await invoke("table_match_view", { viewer: me })).ok;
      await send({ type: "activate", instance: v.view.actions.activate[0].instance, ability: v.view.actions.activate[0].ability });
      v = (await invoke("table_match_view", { viewer: me })).ok;
      const all = v.view.zones.flatMap((z) => z.cards ?? []);
      const bolt = v.view.actions.play.find((p) => all.find((c) => c.instance === p.instance).name === "Searing Bolt");
      v = await send({ type: "playCard", instance: bolt.instance });
      for (let n = 0; n < 6 && v.view.status.type === "playing" && (v.view.choice || v.view.priority); n++) {
        if (v.aiToAct) v = (await invoke("table_ai_step", { viewer: me })).ok;
        else if (v.view.choice) v = await send({ type: "choose", options: [v.view.choice.options.findIndex((o) => o.type === "player" && o.player === 1)] });
        else v = await send({ type: "pass" });
      }
    }
    const v = (await invoke("table_match_view", { viewer: me })).ok;
    assert.equal(v.puzzle.state, "solved", JSON.stringify(v.puzzle));
    // The moves went past the screen; opening it again shows them.
    await nav("Scenarios");
    await heading("Scenarios");
    await nav("Game Studio");
    await (await $("span=Solved!")).waitForDisplayed();
    await button("Use this as the solution");
    await (await $("div*=counts as solvable")).waitForDisplayed();
    await snap("puzzle-solved");
    await button("Back to the scenario");
    await heading("Two bolts");
    await button("Watch the solution");
    await heading("Test bench");
    await snap("puzzle-solution");
  });

  it("says when a change breaks the solution", async () => {
    await nav("Scenarios");
    await heading("Scenarios");
    await (await $("span=Can be solved")).waitForDisplayed();
    await button("Edit");
    await heading("Two bolts");
    await (await $('input[aria-label="Player 2 Health"]')).setValue("9");
    await button("Check it can be solved");
    await (await $("div*=found no way to win this turn")).waitForDisplayed({ timeout: 60000 });
    await (await $("span=Solution no longer works")).waitForDisplayed();
    await snap("puzzle-broken");
  });
});
