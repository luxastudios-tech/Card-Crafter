// The Events and Themes screens in the real app: a ready-made event is built
// and saved, gets its days everywhere, daily gifts and a shop with deals and
// a banner follow, one click dresses the game, and the game opens as a player.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(600);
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
const setValue = (el, value) =>
  browser.execute(
    (el, value) => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    el,
    value,
  );
const rules = async () => (await invoke("get_setup")).ok.rules;
const save = async (said) => {
  await press(await $("button=Save changes"));
  await $(`.notice-success*=${said}`).waitForExist();
};

describe("Homebrew events and themes", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("builds an event with a currency, quests and a track", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Events Test");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Events Test");
    await nav("Events");
    await heading("Events");
    await press(await $("button=Add a ready-made event"));
    const editor = await $('div[aria-label="Event New event"]');
    await editor.waitForExist();
    await setValue(await editor.$("input"), "Harvest");
    await snap("80-event-builder");
    await save("Events saved");
    const r = await rules();
    const e = r.live.events[0];
    assert.equal(e.name, "Harvest");
    assert.equal(e.quests.length, 3);
    const coin = r.progression.currencies.find((c) => c.id === e.currencies[0]);
    assert.deepEqual(coin.dates, e.dates);
    assert.equal(coin.expires, true);
    assert.deepEqual(r.live.tracks[0].dates, e.dates);
  });

  it("gives a gift every day", async () => {
    await press(await $("button=Daily gifts"));
    await press(await $("label*=Players get a gift each day").$("input"));
    await browser.waitUntil(async () => (await $('ol[aria-label="Gifts"]').$$("li")).length === 7);
    await save("Events saved");
    assert.equal((await rules()).live.login.days.length, 7);
    await press(await $("button=As a player"));
    await $('section[aria-label="Harvest"]').waitForExist();
    await $('ol[aria-label="Prizes of Event track"]').waitForExist();
    await snap("81-events-as-player");
  });

  it("puts a banner and daily deals in the shop", async () => {
    // A shop with a few cards to sell for the event's tokens.
    const r = await rules();
    const cards = (await invoke("list_cards", { query: {} })).ok.slice(0, 5);
    const coin = r.live.events[0].currencies[0];
    r.campaigns = { ...r.campaigns, shops: [{ id: "stall", name: "Harvest stall", columns: 4, items: cards.map((c, i) => ({ id: `i${i}`, sells: { type: "card", cardId: c.id, count: 1 }, price: { currency: coin, amount: 10 + i } })) }] };
    assert.equal((await invoke("save_rules", { rules: r })).err, undefined);
    await nav("Shop");
    await heading("Shop");
    await press(await $("summary*=Banners at the top"));
    await press(await $("button=Add a banner"));
    await press(await $("summary*=Daily deals"));
    await press(await $("label*=Offer a few things cheaper every day").$("input"));
    await $(`section[aria-label="Today's deals"]`).waitForExist();
    await $('section[aria-label="Featured"]').waitForExist();
    await snap("82-shop-builder");
    await save("Shop saved");
    const shop = (await rules()).campaigns.shops[0];
    assert.equal(shop.featured.length, 1);
    assert.deepEqual([shop.daily.slots, shop.daily.picks.length], [3, 5]);
  });

  it("dresses the whole game with one click", async () => {
    await nav("Themes");
    await heading("Themes");
    await press(await $("button*=Ember"));
    await snap("83-themes");
    await press(await $("button=Use Ember everywhere"));
    await $(".notice-success*=Your game now wears Ember").waitForExist();
    const r = await rules();
    assert.equal(r.frontEnd.theme.accentColor, "#ff8a3d");
    assert.equal(r.table.theme.accentColor, "#ff8a3d");
    // Undo brings the old look back, and the screen notices.
    // Undo redraws the screen, so look for the button inside the page: a
    // handle taken during the redraw is stale.
    const button = (text) =>
      browser.waitUntil(() => browser.execute((t) => [...document.querySelectorAll("button")].some((b) => b.textContent.trim() === t), text), { timeoutMsg: `a button says ${text}` });
    await button("As it is: Ember");
    await press(await $('button[aria-label^="Undo"]'));
    await button("As it is");
    assert.equal((await rules()).table.theme?.accentColor, undefined);
  });

  it("opens the game as a player and leaves nothing behind", async function () {
    const info = await invoke("standalone_info");
    // Homebrew Player is built apart; the tests for it cover the other side.
    if (!info.ok.available) return this.skip();
    const all = path.join(os.tmpdir(), "homebrew-preview");
    const before = new Set(fs.existsSync(all) ? fs.readdirSync(all) : []);
    await press(await $("button=Try as a player"));
    await press(await $("button=Open the game"));
    await $(".notice-success*=opens in its own window").waitForExist({ timeout: 60000 });
    const mine = fs.readdirSync(all).filter((d) => !before.has(d));
    assert.equal(mine.length, 1);
    // The Player installed the game in the preview's own folder.
    await browser.waitUntil(() => fs.existsSync(path.join(all, mine[0], "data", "games")), { timeout: 60000 });
    // A second preview takes the place of the first, whose folder goes.
    await press(await $("button=Open the game"));
    await browser.waitUntil(() => !fs.existsSync(path.join(all, mine[0])), { timeout: 60000 });
    assert.ok(!JSON.stringify((await invoke("publish_defaults")).ok).includes("Preview"));
  });
});
