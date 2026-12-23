// Tutorials: record a match on the test bench as steps, write a message,
// check every step, and be led through it on the game table.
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

const message = () => $('[role="dialog"][aria-label="Tutorial message"]');
const says = async (text) => (await message().$(`p*=${text}`)).waitForDisplayed({ timeout: 30000 });

describe("Homebrew tutorials", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("turns a match played on the test bench into steps", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await button("New project");
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Tutorial Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Tutorial Game");
    const cards = (await invoke("list_cards", { query: {} })).ok;
    const card = (name, player, zone, copies) => ({ cardId: cards.find((c) => c.name === name).id, player, zone, copies });
    const saved = await invoke("save_setup_item", {
      kind: "scenario",
      item: {
        id: null,
        name: "First steps",
        data: {
          turn: 1,
          activePlayer: 0,
          phase: "main",
          cards: [card("Windswept Peak", 0, "lands", 1), card("Windswept Peak", 0, "hand", 1), card("Updraft", 0, "hand", 1), card("Storm Petrel", 0, "field", 1), card("Moss Golem", 0, "field", 1), card("Mossy Hollow", 1, "hand", 2), card("Windswept Peak", 0, "deck", 8), card("Mossy Hollow", 1, "deck", 8)],
        },
      },
    });
    assert.ok(saved.ok, JSON.stringify(saved.err));
    await nav("Scenarios");
    await heading("Scenarios");
    await button("Edit");
    await heading("First steps");
    await press(await $("label*=Teach new players").$("input"));
    await button("Record the steps");
    await heading("Test bench");
    await (await $('section[aria-label="Recording a tutorial"]')).waitForDisplayed();
    // Play a land, tap one, take the golem back, end the turn.
    const dev = { type: "developer" };
    const view = async () => (await invoke("test_match_view", { viewer: dev })).ok;
    const send = async (player, command) => {
      const r = await invoke("test_match_command", { player, command, viewer: dev });
      assert.ok(r.ok && !r.ok.error, JSON.stringify(r));
      return r.ok;
    };
    let v = await view();
    const mine = (zone, name) => v.view.zones.find((z) => z.zone === zone && z.owner === 0).cards.find((c) => c.name === name);
    await send(0, { type: "playCard", instance: mine("hand", "Windswept Peak").instance });
    v = await view();
    const tap = v.hints.activate[0];
    await send(0, { type: "activate", instance: tap.instance, ability: tap.ability });
    v = await send(0, { type: "playCard", instance: mine("hand", "Updraft").instance });
    for (let n = 0; n < 6 && (v.view.choice || v.view.priority); n++) {
      if (v.view.choice) v = await send(v.view.choice.player, { type: "choose", options: [v.view.choice.options.findIndex((o) => o.type === "card" && o.name === "Moss Golem")] });
      else v = await send(v.view.priority.player, { type: "pass" });
    }
    await send(0, { type: "endTurn" });
    await send(1, { type: "endTurn" });
    await nav("Scenarios");
    await heading("Scenarios");
    await nav("Test bench");
    await heading("Test bench");
    await snap("tutorial-recording");
    await button("Use these moves as the steps");
    await heading("First steps");
    const steps = await $('ol[aria-label="Steps"]');
    await steps.waitForDisplayed();
    const first = await $('textarea[aria-label="Step 1 message"]');
    assert.equal(await first.getValue(), "Play Windswept Peak.");
    await first.setValue("Lands pay for your cards. Play this one.");
    await press(await $('button[aria-label="Add a message before step 1"]'));
    await (await $('textarea[aria-label="Step 1 message"]')).setValue("Welcome! Let's take a card back.");
    await button("Check every step");
    await (await $("div*=Every step can be followed")).waitForDisplayed({ timeout: 60000 });
    await snap("tutorial-editor");
  });

  it("leads the player on the game table", async () => {
    await button("Play it");
    await (await $('section[aria-label="Tutorial"]')).waitForDisplayed();
    await says("Welcome! Let's take a card back.");
    await snap("tutorial-message");
    await press(await message().$("button=Next"));
    await says("Play this one");
    await (await $(".tutorial-ring")).waitForExist();
    await snap("tutorial-move");
    // Drag the land it points at onto the zone it points to.
    const v = (await invoke("table_match_view", { viewer: me })).ok;
    const wrong = await invoke("table_match_command", { player: 0, command: { type: "endTurn" }, viewer: me, version: null });
    assert.match(wrong.ok.error, /something else/);
    const card = await $(`.game-table [data-instance="${v.tutorial.point.instance}"]`);
    const zone = await $(`.game-table [data-zone="${v.tutorial.to.zone}"][data-owner="0"]`);
    await card.dragAndDrop(zone, { duration: 300 });
    await browser.waitUntil(async () => (await invoke("table_match_view", { viewer: me })).ok.tutorial.step === 2, { timeoutMsg: "the land was played" });
    await snap("tutorial-ability");
    const send = async (command) => {
      const r = await invoke("table_match_command", { player: 0, command, viewer: me, version: null });
      assert.ok(r.ok && !r.ok.error, JSON.stringify(r));
      return r.ok;
    };
    let t = (await invoke("table_match_view", { viewer: me })).ok;
    t = await send({ type: "activate", instance: t.view.actions.activate[0].instance, ability: t.view.actions.activate[0].ability });
    assert.deepEqual(t.view.actions.play.length, 1);
    t = await send({ type: "playCard", instance: t.view.actions.play[0].instance });
    // The moves went past the screen; opening it again goes on from there.
    await nav("Scenarios");
    await nav("Game Studio");
    await says("Choose Moss Golem");
    await snap("tutorial-choice");
    const choice = await $('[role="region"][aria-label="Choice"]');
    await press(await choice.$("label*=Storm Petrel").$("input"));
    await press(await choice.$("button=Confirm"));
    await (await $("div*=asks for something else")).waitForDisplayed();
    await press(await choice.$("label*=Moss Golem").$("input"));
    await press(await choice.$("button=Confirm"));
    await says("End your turn");
    await snap("tutorial-end-turn");
    await press(await $("button=End turn"));
    await (await $("span*=Tutorial finished!")).waitForDisplayed({ timeout: 30000 });
    await snap("tutorial-finished");
    await button("Back to the scenario");
    await heading("First steps");
  });

  it("says which step no longer works", async () => {
    await (await $('select[aria-label="Step 2 waits for: card"]')).selectByVisibleText("Ember Crag");
    await button("Check every step");
    await (await $("div*=Step 2 does not work")).waitForDisplayed({ timeout: 60000 });
    await snap("tutorial-broken");
  });
});
