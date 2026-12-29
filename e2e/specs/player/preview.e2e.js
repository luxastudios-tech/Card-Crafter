// Homebrew Player opened by "Try as a player": on a day of the winter event
// it shows the event, its shop, a deal, a gift and the track of prizes, and
// the day and the player can be changed.
import assert from "node:assert/strict";
import fs from "node:fs";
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
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const tab = async (name) => press(await $(`div[aria-label="Game sections"]`).$(`button=${name}`));
const amount = async (id) => (await invoke("player_progress")).ok.money.find((m) => m.id === id).amount;

describe("Trying a game as a player", () => {
  before(async () => {
    await browser.setWindowSize(1400, 1000);
  });

  it("opens on the chosen day with today's gift", async () => {
    const gifts = await $('ol[aria-label="Daily gifts"]');
    await gifts.waitForExist({ timeout: 60000 });
    assert.equal((await gifts.$$("li")).length, 7);
    await snap("90-gift");
    await press(await $("button=Take today's gift"));
    await $('li[aria-label="Day 1: taken"]').waitForExist();
    assert.equal(await amount("gems"), 10);
    await press(await $(".modal").$("button=Close"));
    assert.equal(await $('aside[aria-label="Preview"] input[type="date"]').getValue(), "2030-12-20");
  });

  it("shows the event and its track", async () => {
    await tab("Events");
    const event = await $('section[aria-label="Winter Fair"]');
    await event.waitForExist();
    assert.match(await event.getText(), /You have ❄ 30 Snowflakes/);
    assert.match(await event.$(".live-countdown").getText(), /Ends in 16 days/);
    assert.equal((await $('ol[aria-label="Prizes of Sled ride"]').$$("li")).length, 4);
    await snap("91-event");
  });

  it("sells deals and a bundle to a rich player", async () => {
    await press(await $("button=Get rich"));
    // Every screen starts anew; the gift was taken today, so nothing is asked.
    await browser.waitUntil(async () => (await amount("gems")) === 100000);
    await tab("Shop");
    const deals = await $(`section[aria-label="Today's deals"]`);
    await deals.waitForExist();
    assert.equal((await deals.$$("li")).length, 3);
    await snap("92-shop");
    await press(await deals.$("li .front-button"));
    await deals.$("li.sold-out").waitForExist();
    await browser.waitUntil(async () => (await $('section[aria-label="Featured"]').$(".live-banner").getText()).length > 0);
    await press(await $('button[aria-label^="Buy Starter bundle"]'));
    await $(".notice-success").waitForExist();
    assert.match(await $(".notice-success").getText(), /You got Ember sleeves.*50 ◆, the deck/);
    const view = (await invoke("single_shop", { shop: "market", item: "bundle", deal: false })).err;
    assert.match(view.message, /all there is/);
  });

  it("takes a bonus code and opens the Unlock Pack it gives", async () => {
    const gems = await amount("gems");
    await tab("Events");
    const box = await $('div[aria-label="Codes and Unlock Packs"]');
    await box.waitForExist();
    const use = async (code) => {
      await browser.execute(
        (el, value) => {
          Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, value);
          el.dispatchEvent(new Event("input", { bubbles: true }));
        },
        await box.$("input"),
        code,
      );
      await press(await box.$("button=Use code"));
    };
    await use("snow day 2026");
    await browser.waitUntil(async () => /Thank you for playing/.test(await box.getText()));
    assert.equal(await amount("gems"), gems + 25);
    await snap("92-code");
    await use("SNOW-DAY-2026");
    await browser.waitUntil(async () => /used this code already/.test(await box.getText()));
    await press(await box.$('button[aria-label="Open Frost chest"]'));
    const opening = await $('div[aria-label="Opening Frost chest"]');
    await press(await opening.$("button=Tear open"));
    await press(await opening.$("button=Reveal all"));
    await browser.pause(700);
    await snap("92-unlock-pack");
    assert.equal(await amount("gems"), gems + 75);
    await press(await opening.$("button=Done"));
    await browser.waitUntil(async () => /You have no Unlock Packs/.test(await box.getText()));
  });

  it("is over on a later day, and what is left became Gems", async () => {
    const gems = await amount("gems");
    const day = await $('aside[aria-label="Preview"] input[type="date"]');
    await browser.execute((el) => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, "2031-01-06");
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }, day);
    await browser.waitUntil(async () => (await amount("flakes")) === 0);
    assert.equal(await amount("gems"), gems + 20000);
    await $('ol[aria-label="Daily gifts"]').waitForExist();
    await snap("93-later");
    await press(await $(".modal").$("button=Later"));
    await tab("Events");
    await browser.waitUntil(async () => /No event is on right now/.test(await $("main").getText()));
  });

  it("starts again as a new player", async () => {
    await press(await $("button=Start as a new player"));
    await browser.waitUntil(async () => (await amount("gems")) === 5);
  });
});
