// The ready-made game: the demo game of a first launch, its parts in the
// studio and as a player, what is left without its decks, and the offer to a
// game from before.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(900);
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
const heading = async (text) => (await $(`h1=${text}`)).waitForDisplayed();
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const ok = async (cmd, args = {}) => {
  const r = await invoke(cmd, args);
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
};
const shell = () => $(".front-shell");
const text = (t) => browser.waitUntil(async () => (await (await $("main")).getText()).includes(t), { timeoutMsg: `says "${t}"` });

describe("Homebrew's ready-made game", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("has a demo game waiting on the first launch", async () => {
    await heading("Welcome to Homebrew");
    const recent = await $('ul[aria-label="Recent projects"]');
    await (await recent.$("strong=Shattered Realms")).waitForDisplayed({ timeout: 40000 });
    await snap("01-first-launch");
    await press(await recent.$("button=Open"));
    await heading("Shattered Realms");
    const s = await ok("ready_status");
    assert.deepEqual([s.missing, s.spots, s.offer], [[], [], false]);
  });

  it("shows every part in the studio", async () => {
    for (const [page, file] of [["Front End", "02-front-end"], ["Card packs", "03-packs"], ["Shop", "04-shop"], ["Rewards", "05-rewards"], ["Campaigns", "06-campaigns"], ["Events", "06b-events"]]) {
      await nav(page);
      await heading(page);
      await snap(file);
      assert.equal(await (await $("main")).$(".notice-error").isExisting(), false, page);
    }
  });

  it("plays as a player", async () => {
    await nav("Front End");
    await press(await $('button[role="tab"]=Preview as player'));
    const tab = async (name) => press(await shell().$('nav[aria-label="Main"]').$(`button=${name}`));
    const shows = (says) => browser.waitUntil(async () => (await shell().getText()).toLowerCase().includes(says.toLowerCase()), { timeoutMsg: `shows ${says}` });
    await (await shell().$("h2=Dawnstorm Rising")).waitForExist();
    await shows("Midwinter Fair");
    await shows("Path of cards");
    await snap("07-player-home");
    await press(await shell().$(".hub-page").$("button=Play"));
    await (await shell().$("button=Learn to play")).waitForExist();
    await snap("08-player-play");
    for (const [name, says] of [["Profile", "Pick your player icon"], ["Decks", "Fire demo deck"], ["Packs", "Dawnstorm Rising"], ["Shop", "Starter bundle"], ["Events", "Event shop"]]) {
      await tab(name);
      await shows(says);
      await snap(`08-player-${name.toLowerCase()}`);
    }
  });

  it("saves a pop-up with the cards and the pack picked", async () => {
    await nav("Pop-ups");
    await heading("Pop-ups");
    await press(await $('button[aria-label^="Place 3:"]'));
    await press(await $('[aria-label="Choices"]').$('button[aria-label="Nerissa, Tide Queen"]'));
    await press(await $('button[aria-label^="Pack:"]'));
    await press(await $('[aria-label="Choices"]').$('button[aria-label="Premium pack"]'));
    await snap("08-popups");
    await press(await $("button=Save changes"));
    await text("Pop-ups saved.");
    const { rules } = await ok("get_setup");
    const [first] = rules.frontEnd.popups.list;
    const cards = await ok("list_cards", { query: {} });
    assert.equal(cards.find((c) => c.id === first.cards[2]).name, "Nerissa, Tide Queen");
    assert.equal(rules.packs.packs.find((k) => k.id === first.pack).name, "Premium pack");
  });

  it("keeps its places when the decks are deleted, and fills them again", async () => {
    for (const d of await ok("list_decks")) await ok("delete_deck", { id: d.id, confirmed: true });
    for (const page of ["Front End", "Card packs", "Shop", "Rewards", "Campaigns", "Events", "Deck Builder", "Publish"]) {
      await nav(page);
      await heading(page === "Publish" ? "Publish game" : page);
      assert.equal(await $("main").$(".notice-error").isExisting(), false, page);
    }
    await nav("Shop");
    await snap("09-shop-without-decks");
    await nav("Current project");
    await text("Make a deck first.");
    await snap("10-places");
    await ok("add_demo_decks");
    const [keep, ...rest] = await ok("list_decks");
    for (const d of rest) await ok("delete_deck", { id: d.id, confirmed: true });
    await nav("Projects");
    await nav("Current project");
    await press(await $("button=Fill with my decks and cards"));
    await text("Every place has a deck or card again.");
    const { rules } = await ok("get_setup");
    const battles = rules.campaigns.list[0].stops.filter((s) => s.does.type === "battle");
    assert.ok(battles.length > 4 && battles.every((s) => s.does.deck === keep.id));
  });

  it("offers a game from before what it lacks, once", async () => {
    await ok("create_project", { name: "Older game", description: "", includeDemo: true });
    // As if it came from before the offer.
    await ok("save_studio_document", { key: "ready_game", data: { version: 0 } });
    await browser.refresh();
    await nav("Current project");
    await heading("Older game");
    await (await $("button=Add all of them")).waitForDisplayed();
    await snap("11-offer");
    await press(await $("button=Add all of them"));
    await text("Added: ");
    await snap("12-added");
    const s = await ok("ready_status");
    assert.deepEqual([s.missing, s.spots, s.offer], [[], [], false]);
  });

  it("is what New project makes, unless told otherwise", async () => {
    await browser.execute(() => localStorage.removeItem("cardforge.readyMade"));
    await nav("Projects");
    await press(await $("button=New project"));
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Whole game");
    await snap("13-new-project");
    await press(await $('[role="dialog"]').$("button=Create project"));
    await heading("Whole game");
    assert.deepEqual((await ok("ready_status")).missing, []);
  });
});
