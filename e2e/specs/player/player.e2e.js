// Homebrew Player as a standalone export: it opens straight into its own
// game, plays a hotseat match, keeps a player's deck, and takes an update only
// from the same publisher.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500); // let WebKit paint before the screenshot
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
};
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const setValue = (el, value) =>
  browser.execute(
    (el, value) => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    el,
    value,
  );
const games = () => process.env.E2E_PLAYER_GAMES;
const side = (n) => $(`section[aria-label="Hand of Player ${n}"]`);

describe("Homebrew Player", () => {
  before(async () => {
    await browser.setWindowSize(1400, 1000);
  });

  it("opens straight into its bundled game", async () => {
    const h = await $("h1=Five Realms");
    await h.waitForDisplayed({ timeout: 30000 });
    // A standalone export has no library to go back to, and no project tools.
    assert.equal(await $("button=← Library").isExisting(), false);
    assert.equal(await $("a=Deck Builder").isExisting(), false);
    assert.equal(await $('[aria-label="How to play"]').isExisting(), false);
    const lib = (await invoke("library_games", {})).ok;
    assert.equal(lib.length, 1);
    assert.equal(lib[0].id, "demo.five-realms");
    assert.equal(lib[0].version, "1.0.0");
    await snap("player-start");
  });

  it("plays a hotseat match with the premade decks", async () => {
    const decks = (await invoke("list_decks", {})).ok;
    assert.equal(decks.length, 2);
    assert.ok(decks.every((d) => d.premade));
    const p1 = await $('select[aria-label="Player 1 deck"]');
    await p1.waitForDisplayed();
    const label = (d) => `${d.name} (${d.cards.reduce((n, c) => n + c.count, 0)} cards)`;
    await p1.selectByVisibleText(label(decks[0]));
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText(label(decks[1]));
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await side(1)).waitForDisplayed();
    assert.ok((await $$('section[aria-label="Hand of Player 1"] button.table-card')).length >= 7);
    assert.ok(await (await side(2)).$('ul[aria-label="7 face-down cards"]').isExisting());
    // The Player never shows both hands: asking for the developer's view gets Player 1's.
    const dev = await invoke("table_match_view", { viewer: { type: "developer" } });
    const p1view = await invoke("table_match_view", { viewer: { type: "player", player: 0 } });
    assert.deepEqual(dev.ok?.view?.players, p1view.ok?.view?.players);
    await snap("player-match");
    await press(await $("button=End turn"));
    const handover = await $('[role="dialog"][aria-label="Pass the device"]');
    await handover.waitForDisplayed();
    await snap("player-handover");
    await press(await handover.$("button=I'm Player 2, show my cards"));
    await (await side(2)).waitForDisplayed();
    await press(await $("button=New match"));
    await (await $("button=Start match")).waitForDisplayed();
  });

  it("builds a deck of the player's own from a premade one", async () => {
    await press(await $("button=Decks"));
    const list = await $('[aria-label="Decks"]');
    await list.waitForDisplayed();
    await press(await list.$("button=Copy"));
    const editor = await $('[aria-label="Deck editor"]');
    await editor.waitForDisplayed();
    await setValue(await editor.$("label=Deck name").$("input"), "My deck");
    await snap("player-deck-editor");
    await press(await editor.$("button=Save deck"));
    await (await list.$("button=My deck")).waitForDisplayed();
    const mine = (await invoke("list_decks", {})).ok.find((d) => d.name === "My deck");
    assert.ok(mine && !mine.premade);
    await snap("player-decks");
  });

  it("takes an update only from the same publisher, keeping the player's decks", async () => {
    const next = path.join(games(), "next", "five-realms-1.1.0.cfgame");
    const other = path.join(games(), "other", "five-realms-1.2.0.cfgame");
    const same = path.join(games(), "five-realms-1.0.0.cfgame");
    assert.equal((await invoke("check_game_file", { path: same })).ok.action.action, "alreadyInstalled");
    const upd = (await invoke("check_game_file", { path: next })).ok;
    assert.equal(upd.action.action, "update");
    assert.equal(upd.action.from, "1.0.0");
    const bad = (await invoke("check_game_file", { path: other })).ok;
    assert.equal(bad.action.action, "refused");
    assert.match(bad.action.reason, /publisher|key/i);
    assert.ok((await invoke("install_game_file", { path: other })).err, "a file from another publisher is not installed");

    const installed = await invoke("install_game_file", { path: next });
    assert.equal(installed.ok?.version, "1.1.0", JSON.stringify(installed.err));
    await invoke("open_game", { id: "demo.five-realms" });
    const decks = (await invoke("list_decks", {})).ok;
    assert.ok(decks.some((d) => d.name === "My deck" && !d.premade), "the player's deck survives the update");
  });

  it("offers its tutorial once, and leads through it step by step", async () => {
    // The standalone copy itself was updated too, as a new download would be.
    const bundle = process.env.CARDFORGE_PLAYER_BUNDLE_DIR;
    fs.rmSync(path.join(bundle, "five-realms-1.0.0.cfgame"));
    fs.copyFileSync(path.join(games(), "next", "five-realms-1.1.0.cfgame"), path.join(bundle, "five-realms-1.1.0.cfgame"));
    await browser.refresh();
    const offer = await $('[role="dialog"][aria-label="New to Five Realms?"]');
    await offer.waitForDisplayed({ timeout: 30000 });
    await snap("player-tutorial-offer");
    await press(await offer.$("button=Start the tutorial"));
    const bar = await $('section[aria-label="Tutorial"]');
    await bar.waitForDisplayed();
    const says = (text) => $('[role="dialog"][aria-label="Tutorial message"]').$(`p*=${text}`).waitForDisplayed({ timeout: 30000 });
    await says("These are the cards in your hand");
    await snap("player-tutorial");
    assert.equal(await (await $("button=End turn")).isEnabled(), false);
    await press(await $('[aria-label="Tutorial message"]').$("button=Next"));
    await says("Play Ember Crag");
    await (await $(".tutorial-ring.goal")).waitForExist();
    await browser.pause(700);
    await snap("player-tutorial-play");
    const me = { type: "player", player: 0 };
    const v = (await invoke("table_match_view", { viewer: me })).ok;
    assert.equal(v.view.actions.play.length, 1);
    const r = await invoke("table_match_command", { player: 0, command: { type: "playCard", instance: v.tutorial.point.instance }, viewer: me, version: null });
    assert.ok(r.ok && !r.ok.error, JSON.stringify(r));
    // The move went past the screen; opening it again goes on at the same step.
    await browser.refresh();
    await says("End your turn");
    assert.equal(await $('[role="dialog"][aria-label="New to Five Realms?"]').isExisting(), false, "asked only once");
    await press(await $("button=End turn"));
    await says("Your rival played a land too");
    await press(await $('[aria-label="Tutorial message"]').$("button=Next"));
    await says("You know the basics");
    await snap("player-tutorial-done");
    await press(await $('[aria-label="Tutorial message"]').$("button=Close"));
    await press(await bar.$("button=Leave the tutorial"));
    const list = await $('ol[aria-label="Tutorials"]');
    await (await list.$("button=Play again")).waitForDisplayed();
    await snap("player-tutorials");
  });

  it("has a Report button in a tester version, which writes the match to a file", async () => {
    await press(await $("button=Play"));
    const report = await $("button=Report");
    await report.waitForDisplayed();
    const premade = (await invoke("list_decks", {})).ok.filter((d) => d.premade);
    const label = (d) => `${d.name} (${d.cards.reduce((n, c) => n + c.count, 0)} cards)`;
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText(label(premade[0]));
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText(label(premade[1]));
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await side(1)).waitForDisplayed();
    await press(report);
    const dialog = await $('[role="dialog"][aria-label="Report to the creator"]');
    await dialog.waitForDisplayed();
    await (await dialog.$("textarea")).setValue("The golem did nothing.");
    await (await dialog.$("label*=Add a replay of this match")).waitForDisplayed();
    await snap("player-report");
    // The file picker is the system's own; the command behind Save writes the file.
    const dest = path.join(games(), "first.cfreport");
    const out = await invoke("write_tester_report", { tester: "Kim", note: "The golem did nothing.", withMatch: true, dest });
    assert.equal(out.ok, dest, JSON.stringify(out.err));
    const file = JSON.parse(fs.readFileSync(dest, "utf8"));
    assert.equal(file.gameVersion, "1.1.0");
    assert.equal(file.match.record.setup.decks.length, 2);
    const card = file.match.record.setup.decks[0][0];
    assert.equal(file.match.items[card][0], "card", "cards are named by their published key");
    await press(await dialog.$("button=Cancel"));
  });

  it("opens a game's puzzles in order and remembers what is solved", async () => {
    await press(await $("button=New match"));
    await press(await $("button=Puzzles"));
    const list = await $('ol[aria-label="Puzzles"]');
    await list.waitForDisplayed();
    const play = () => list.$$("button");
    assert.equal((await play()).length, 2);
    assert.equal(await (await play())[1].isEnabled(), false);
    await snap("player-puzzles");
    await press((await play())[0]);
    const bar = await $('section[aria-label="Puzzle"]');
    await bar.waitForDisplayed();
    const me = { type: "player", player: 0 };
    const send = async (command) => {
      const r = await invoke("table_match_command", { player: 0, command, viewer: me, version: null });
      assert.ok(r.ok && !r.ok.error, JSON.stringify(r.err ?? r.ok.error));
      return r.ok;
    };
    let v = (await invoke("table_match_view", { viewer: me })).ok;
    v = await send({ type: "activate", instance: v.view.actions.activate[0].instance, ability: v.view.actions.activate[0].ability });
    v = await send({ type: "playCard", instance: v.view.actions.play[0].instance });
    for (let n = 0; n < 6 && v.view.status.type === "playing"; n++) {
      if (v.aiToAct) v = (await invoke("table_ai_step", { viewer: me })).ok;
      else if (v.view.choice) v = await send({ type: "choose", options: [v.view.choice.options.findIndex((o) => o.type === "player" && o.player === 1)] });
      else v = await send({ type: "pass" });
    }
    assert.equal(v.puzzle.state, "solved", JSON.stringify(v.puzzle));
    // The moves went past the screen; opening it again shows them.
    await browser.refresh();
    const next = await $("button=Next puzzle");
    await next.waitForDisplayed();
    await snap("player-puzzle-solved");
    await press(next);
    await (await $("strong=Twice as hot")).waitForDisplayed();
    await press(await $("button=All puzzles"));
    await list.waitForDisplayed();
    await (await $("p*=1 of 2 solved")).waitForDisplayed();
  });

  it("keeps finished matches to watch again and to share", async () => {
    await press(await $("button=Replays"));
    const list = await $('ul[aria-label="Replays"]');
    await list.waitForExist();
    const before = (await list.$$("li")).length;
    // A short match against the computer, given up on turn 3.
    const decks = (await invoke("list_decks", {})).ok;
    const deck = (d) => d.cards.flatMap((c) => Array(c.count).fill(c.cardId));
    const me = { type: "player", player: 0 };
    let r = await invoke("start_table_match", { setup: { decks: [deck(decks[0]), deck(decks[1])], seed: 5, developer: false, seats: [{ name: "Kim" }, { ai: "easy", name: "Rival" }] }, viewer: me });
    assert.ok(r.ok, JSON.stringify(r.err));
    let v = r.ok;
    for (let n = 0; n < 200 && v.view.status.type === "playing"; n++) {
      r = v.aiToAct ? await invoke("table_ai_step", { viewer: me }) : await invoke("table_match_command", { player: 0, command: { type: v.view.turn >= 3 ? "concede" : "endTurn" }, viewer: me, version: null });
      assert.ok(r.ok, JSON.stringify(r.err));
      v = r.ok;
      if (v.error) v = (await invoke("table_match_command", { player: 0, command: { type: "concede" }, viewer: me, version: null })).ok;
    }
    assert.equal(v.view.status.type, "finished");
    await press(await $("button=Decks"));
    await press(await $("button=Replays"));
    const row = await $('li[aria-label="Kim vs Rival"]');
    await row.waitForDisplayed();
    assert.equal((await $$('ul[aria-label="Replays"] li')).length, before + 1);
    await press(await row.$("button=☆ Keep"));
    await (await row.$("button=★ Kept")).waitForDisplayed();
    await snap("player-replays");
    await press(await row.$("button=Watch"));
    const theater = await $('[role="dialog"][aria-label="Replay theater"]');
    await (await theater.$('button[aria-label="4 times speed"]')).waitForDisplayed();
    await press(await theater.$('button[aria-label="4 times speed"]'));
    await browser.pause(1500);
    await snap("player-theater");
    await (await theater.$("strong=Rival won")).waitForDisplayed({ timeout: 60000 });
    await press(await theater.$("button=Close"));

    // The shared file opens again here, and says so when it is no replay.
    const { file } = (await invoke("player_replays", {})).ok.find((x) => x.favorite);
    const dest = path.join(path.dirname(games()), "shared.cfreplay");
    assert.ok((await invoke("share_replay", { file, dest })).ok);
    const info = await invoke("open_theater", { source: { type: "shared", path: dest } });
    assert.deepEqual(info.ok?.winners, [1], JSON.stringify(info.err));
    fs.writeFileSync(dest, "{}");
    assert.match((await invoke("open_theater", { source: { type: "shared", path: dest } })).err.message, /not a replay/);
  });
});
