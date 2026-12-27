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
    const shows = (says) => browser.waitUntil(async () => (await shell().getProperty("textContent")).includes(says), { timeoutMsg: `shows ${says}` });
    await (await shell().$("h2=Dawnstorm Rising")).waitForExist();
    await shows("Midwinter Fair");
    await shows("Path of cards");
    await snap("07-player-home");
    await press(await shell().$(".hub-page").$("button=Play"));
    await (await shell().$("button=Learn to play")).waitForExist();
    await snap("08-player-play");
    for (const [name, says] of [["Profile", "Pick your player icon"], ["Decks", "Fire demo deck"], ["Packs", "Dawnstorm Rising"], ["Shop", "Starter bundle"], ["Events", "Event shop"]]) {
      await tab(name);
      await snap(`08-player-${name.toLowerCase()}`);
      await shows(says);
    }
    await tab("Profile");
    await press(await shell().$("button=Outline"));
    await shows("Pick an outline");
    await press(await shell().$("button*=Bronze ring"));
    await (await shell().$(".hub-me .outline-art")).waitForExist();
    await snap("08-player-outline");
  });

  it("shows the daily gifts page its creator designed", async () => {
    await nav("Front End");
    await press(await $('button[role="tab"]=Daily gifts'));
    await press(await $('ul[aria-label="Designs to start from"]').$("button*=Realms"));
    await (await $('[aria-label="Select Gift calendar"]')).waitForExist();
    await press(await $("button=Take button"));
    const label = await $('input[aria-label="Button label"]');
    await label.setValue("Claim it");
    await snap("08a-gifts-designer");
    await press(await $("button=Save front end"));
    await text("Front end saved.");
    const page = (await ok("get_setup")).rules.frontEnd.gifts;
    assert.equal(page.blocks.find((b) => b.id === "take").label, "Claim it");

    await press(await $('button[role="tab"]=Preview as player'));
    await press(await shell().$('nav[aria-label="Main"]').$("button=Events"));
    await press(await shell().$('[aria-label="Ongoing events"]').$("button*=gift"));
    const panel = await shell().$(".event-panel.own");
    await (await panel.$("button=Claim it")).waitForExist();
    // The page is seen whole, and so is every day on it.
    const whole = await browser.execute(() => {
      const box = document.querySelector(".front-shell .event-panel.own").getBoundingClientRect();
      return [...document.querySelectorAll(".front-shell .gift-cal > li, .front-shell .part-take button")].filter((e) => {
        const b = e.getBoundingClientRect();
        return b.height > 10 && b.top >= box.top && b.bottom <= box.bottom && b.left >= box.left && b.right <= box.right;
      }).length;
    });
    assert.equal(whole, 8);
    await snap("08a-gifts-player");
  });

  it("plays a match on one screen, with the log folded away", async () => {
    const [d] = (await ok("list_decks")).filter((x) => x.name === "Fire demo deck");
    await nav("Game Studio");
    await heading("Play");
    for (const n of [1, 2]) await (await $(`select[aria-label="Player ${n} deck"]`)).selectByAttribute("value", d.id);
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $(".game-table.realms")).waitForDisplayed();
    // Nothing of the table is below or beside the window.
    const fits = () =>
      browser.execute(() => {
        const r = document.querySelector(".table-layout.realms").getBoundingClientRect();
        const inside = [...document.querySelectorAll('.rt-go, .rt-pile, .rt-plate, section[aria-label^="Field of"]')].every((e) => {
          const b = e.getBoundingClientRect();
          return b.top >= r.top - 1 && b.bottom <= r.bottom + 1 && b.left >= r.left - 1 && b.right <= r.right + 1;
        });
        return inside && r.bottom <= window.innerHeight + 1 && r.right <= window.innerWidth + 1;
      });
    await browser.waitUntil(fits, { timeoutMsg: "the table fits the window" });
    await snap("08b-table");
    assert.equal(await $('[aria-label="Match log"]').isExisting(), false);
    await press(await $("button=Log"));
    await (await $('[aria-label="Match log"]')).waitForDisplayed();
    await browser.waitUntil(fits, { timeoutMsg: "it still fits with the log" });
    await snap("08c-table-log");
    await press(await $("button=Hide log"));
    await browser.waitUntil(async () => !(await $('[aria-label="Match log"]').isExisting()), { timeoutMsg: "the log is away" });
    await press(await $('button[aria-label="Next phase"]'));
    await browser.waitUntil(async () => (await (await $('li[aria-current="step"]')).getText()) === "Draw", { timeoutMsg: "the next phase" });
  });

  it("rearranges that table in the table designer", async () => {
    await browser.execute(() => (window.location.hash = "#/table-designer"));
    await heading("Table designer");
    await (await $('[aria-label="Select Turn and buttons"]')).waitForExist();
    await snap("08d-designer-usual");
    const drag = (label, dx, dy) =>
      browser.execute(
        (label, dx, dy) => {
          const send = (el, type, x, y) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, pointerId: 1, isPrimary: true }));
          const el = document.querySelector(`[aria-label="Select ${label}"]`);
          const stage = el.closest(".rt-stage").getBoundingClientRect();
          const from = el.getBoundingClientRect();
          const [x, y] = [from.left + 8, from.top + 8];
          send(el, "pointerdown", x, y);
          send(el, "pointermove", x + (stage.width * dx) / 100, y + (stage.height * dy) / 100);
          send(el, "pointerup", x + (stage.width * dx) / 100, y + (stage.height * dy) / 100);
        },
        label,
        dx,
        dy,
      );
    const left = async (label) => parseFloat(await browser.execute((l) => document.querySelector(`[aria-label="Select ${l}"]`).style.left, label));
    const before = await left("Turn and buttons");
    await drag("Turn and buttons", -12, 0);
    await browser.waitUntil(async () => (await left("Turn and buttons")) < before - 10, { timeoutMsg: "the buttons moved" });
    await drag("Field (yours)", -10, 0);
    await press(await $("button=Add text"));
    await snap("08e-designer-moved");
    await press(await $("button=Save table"));
    await browser.waitUntil(async () => !!(await ok("get_setup")).rules.table.realms, { timeoutMsg: "the table is saved" });
    const { table } = (await ok("get_setup")).rules;
    assert.equal(table.mode, "realms");
    assert.deepEqual([Object.keys(table.realms.zones), Object.keys(table.realms.parts), table.realms.layers.length], [["field"], ["actions"], 1]);

    // The match that was going on is drawn that way, and can be played on.
    await nav("Game Studio");
    const show = await $("button*=show my cards");
    await browser.waitUntil(async () => (await show.isExisting()) || (await $(".rt-go").isExisting()), { timeoutMsg: "the match is there" });
    if (await show.isExisting()) await press(show);
    await (await $(".rt-stage .rt-go")).waitForDisplayed();
    const at = await browser.execute(() => {
      // Places are percent of the table without the log.
      const r = document.querySelector(".rt-go").closest(".rt-stage").getBoundingClientRect();
      const b = document.querySelector(".rt-go").closest(".rt-place").getBoundingClientRect();
      return ((b.left - r.left) / r.width) * 100;
    });
    assert.ok(Math.abs(at - table.realms.parts.actions.x) < 0.5, `the buttons are where they were put (${at})`);
    await snap("08f-table-moved");
    await press(await $('button[aria-label="Next phase"]'));
    await browser.waitUntil(async () => (await (await $('li[aria-current="step"]')).getText()) !== "Draw", { timeoutMsg: "the phase after" });
  });

  it("saves a pop-up with the cards and the pack picked", async () => {
    await nav("Pop-ups");
    await heading("Pop-ups");
    await press(await $('button[aria-label^="Place 3:"]'));
    await press(await $('[aria-label="Choices"]').$('button[aria-label="Aurelius, Dawn Paladin"]'));
    await press(await $('button[aria-label^="Pack:"]'));
    await press(await $('[aria-label="Choices"]').$('button[aria-label="Premium pack"]'));
    await snap("08-popups");
    await press(await $("button=Save changes"));
    await text("Pop-ups saved.");
    const { rules } = await ok("get_setup");
    const [first] = rules.frontEnd.popups.list;
    const cards = await ok("list_cards", { query: {} });
    assert.equal(cards.find((c) => c.id === first.cards[2]).name, "Aurelius, Dawn Paladin");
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
    await heading("Projects");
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
