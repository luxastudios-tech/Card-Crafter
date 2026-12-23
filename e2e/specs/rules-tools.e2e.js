// The Lua editor, match states, markets, bids, votes, and shared and
// ready-made abilities: made on their screens, then used in a match.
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
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
async function press(el) {
  await el.waitForExist();
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
}
const caret = (at) => browser.execute((at) => document.querySelector('textarea[aria-label="Lua code"]').setSelectionRange(at, at), at);
async function call(cmd, args) {
  const r = await invoke(cmd, args);
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
}
const view = async () => (await call("test_match_view", { viewer: dev })).view;
const command = async (player, cmd) => {
  const r = await call("test_match_command", { player, command: cmd, viewer: dev });
  assert.ok(!r.error, r.error);
  return r.view;
};

async function seeAs(player) {
  const all = await $("button=See everything");
  if (await all.isExisting()) await press(all);
  await press(await $(`button=Player ${player}`));
  await press(await $(`button=See as Player ${player}`));
  await browser.pause(300);
}

describe("Homebrew rules tools", () => {
  let imp;
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("writes, tests and saves a Lua effect", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Rules Tools");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Rules Tools");
    await nav("Effects");
    await heading("Effects");
    await press(await $("button=New Lua effect"));
    await (await $("strong=Growing damage")).waitForDisplayed();
    await snap("rules-lua-starters");
    await press(await $("strong=Growing damage"));
    await heading("Growing damage");
    const code = await $('textarea[aria-label="Lua code"]');
    // Really typed. (The driver drops a letter that comes twice in a row.)
    await code.click();
    await caret(0);
    await browser.keys("local x = 1");
    await browser.keys("Enter");
    assert.ok((await code.getValue()).startsWith("local x = 1\n"), await code.getValue());
    await browser.execute(() => document.execCommand("undo"));
    assert.ok(!(await code.getValue()).startsWith("local x = 1\n"), "undo works");
    await press(await $("button=Run it"));
    await (await $("div*=It ran without errors")).waitForDisplayed();
    await snap("rules-lua-editor");
    await (await $(".board-diff")).scrollIntoView({ block: "center" });
    await snap("rules-lua-result");
    assert.ok(await $(".board-diff li.changed").isExisting(), "a card changed");
    await press(await $("button=Save"));
    await (await $("div*=Cards can use it now")).waitForDisplayed();
    const lib = await call("effect_library");
    assert.equal(lib.find((e) => e.id === "me.growing-damage")?.source, "custom");

    // A mistake is shown with its line, and unsaved work is still there later.
    await code.click();
    await caret(1e6);
    await browser.keys("fix me");
    await (await $('ul[aria-label="Problems"]')).waitForDisplayed();
    await snap("rules-lua-problem");
    await nav("Cards");
    await heading("Cards");
    await nav("Effects");
    await heading("Growing damage");
    assert.ok((await (await $('textarea[aria-label="Lua code"]')).getValue()).endsWith("fix me"));
    await press(await $("button=Back to effects"));
    await press(await $("button=Leave without saving"));
    await heading("Effects");
  });

  it("adds a match state and a market in the rules", async () => {
    await nav("Game setup");
    await press(await $("button[role=\"tab\"]=Rules"));
    // The app remembers open sections, so they may all be open already.
    if (await (await $("button=Expand all")).isExisting()) await press(await $("button=Expand all"));
    await snap("rules-expanded");
    await press(await $("button=Weather"));
    await press(await $("button=Add a market"));
    await (await $("legend=Market")).scrollIntoView();
    const add = await $("select[aria-label='Add a card']").isExisting();
    if (!add) await (await $("label*=Add a card")).waitForExist();
    await snap("rules-market-empty");
    await press(await $("button*=Add all"));
    await snap("rules-market");
    await (await $("legend=Weather")).scrollIntoView();
    await snap("rules-state");
    await press(await $("button*=Save"));
    await browser.waitUntil(async () => (await call("get_setup")).rules.markets?.length === 1, { timeoutMsg: "the rules are saved" });
    const { rules } = await call("get_setup");
    assert.equal(rules.states.length, 1);
    assert.ok(rules.markets[0].cards.length > 3);
  });

  it("adds a ready-made ability and shares it", async () => {
    imp = (await call("list_cards", { query: {} })).find((c) => c.name === "Flame Imp");
    await nav("Cards");
    await heading("Cards");
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), imp.id);
    await press(await $('button[role="tab"]=Card configuration'));
    await press(await $("button=Ability library…"));
    await (await $("section*=Pick an ability")).waitForExist().catch(() => undefined);
    await press(await $('ul[aria-label="Ready-made abilities"], [aria-label="Ready-made abilities"]').$("button*=Draw cards"));
    await snap("rules-library");
    await press(await $('[role="dialog"]').$("button.primary"));
    await press(await $("button=Save"));
    await browser.waitUntil(async () => JSON.stringify(await call("get_card", { id: imp.id })).includes("cardforge.draw"), { timeoutMsg: "saved with the ability" });
    await snap("rules-card");
  });

  it("bids, votes, changes the weather and buys in a match", async () => {
    // Built through the same command the editor saves with.
    const card = await call("get_card", { id: imp.id });
    const { resources, cardTypes, rules } = await call("get_setup");
    const field = cardTypes.find((t) => t.id === card.cardTypeId).data.fields.find((f) => f.kind === "abilities").id;
    const step = (effect, params, target) => ({ do: "effect", effect, params, ...(target ? { target } : {}) });
    const abilities = [
      {
        id: "auction",
        name: "Auction",
        trigger: { event: "activated" },
        steps: [
          { do: "bid", key: "bid", resource: resources[0].id, who: "any", secret: true, tie: "random", then: [step("cardforge.draw", { count: 1 }, "bid")], else: [] },
          { do: "setState", state: rules.states[0].id, change: { kind: "next" } },
        ],
      },
      { id: "council", name: "Council", trigger: { event: "activated" }, steps: [{ do: "vote", key: "vote", who: "any", options: [{ label: "Peace", steps: [] }, { label: "War", steps: [step("cardforge.draw", { count: 1 })] }] }] },
    ];
    await call("save_card", { card: { id: card.id, cardTypeId: card.cardTypeId, name: card.name, values: { ...card.values, [field]: abilities } } });

    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    let v = await view();
    assert.ok(v.states.length === 1, "the weather is there");
    const weather = v.states[0].text;
    const row = () => v.zones.find((z) => z.zone === rules.markets[0].row).cards;
    assert.equal(row().length, 5);
    const cards = (p) => v.zones.filter((z) => z.owner === p).flatMap((z) => z.cards ?? []);
    const flame = cards(0).find((c) => c.name === "Flame Imp");
    while (v.phase.name !== "Main") v = await command(0, { type: "nextPhase" });
    for (const r of resources) for (const p of [0, 1]) v = await command(0, { type: "adjustResource", player: p, resource: r.id, amount: 60 });
    v = await command(0, { type: "moveCard", instance: flame.instance, zone: "field", owner: 0 });
    v = await command(0, { type: "activate", instance: flame.instance, ability: "auction" });
    assert.ok(v.choice, "the first bid is asked");
    await seeAs(1);
    await snap("rules-bid");
    v = await command(0, { type: "choose", options: [3] });
    await seeAs(2);
    await snap("rules-bid-two");
    const other = (await call("test_match_view", { viewer: { type: "player", player: 1 } })).view;
    assert.ok(!JSON.stringify(other.log).includes("bids 3"), "the first bid is still secret");
    v = await command(1, { type: "choose", options: [2] });
    assert.notEqual(v.states[0].text, weather);

    v = await command(0, { type: "activate", instance: flame.instance, ability: "council" });
    v = await command(0, { type: "choose", options: [1] });
    await seeAs(2);
    await snap("rules-vote");
    v = await command(1, { type: "choose", options: [1] });

    const sale = row()[0];
    await seeAs(1);
    await snap("rules-market-table");
    await press(await $(`button[aria-label^="${sale.name} (#${sale.instance})"]`));
    await press(await $("button*=Buy ("));
    await browser.waitUntil(async () => {
      v = await view();
      return !row().some((c) => c.instance === sale.instance);
    });
    assert.equal(row().length, 5, "the row refills");
    await snap("rules-bought");
  });

  it("shows the market and the weather on the game table", async () => {
    await nav("Game Studio");
    await heading("Play");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $(".game-table")).waitForDisplayed();
    await (await $(".match-states")).waitForExist();
    await browser.pause(1500);
    await snap("rules-table");
    await (await $(".game-table .price-badge")).waitForExist();
  });
});
