// The pack test: open the project's card packs as a player of the published
// game would, with a pretend collection that never changes the project.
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
const summary = () => browser.execute(() => document.querySelector('[aria-label="Collection summary"]')?.textContent ?? "");

describe("Homebrew pack test", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("opens every pack into a pretend collection", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Pack Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Pack Game");

    // Two packs: Fire cards and Water cards, all locked until pulled.
    const cards = (await invoke("list_cards", { query: {} })).ok;
    const fire = cards.filter((c) => /Ember|Flame|Fire|Blaze|Inferno/.test(c.name)).map((c) => c.id);
    const water = cards.filter((c) => /Tide|Wave|Frost|Mist|Coral/.test(c.name) && !fire.includes(c.id)).map((c) => c.id);
    assert.ok(fire.length >= 3 && water.length >= 3, `${fire.length} fire, ${water.length} water`);
    const rules = (await invoke("get_setup", {})).ok.rules;
    const look = (color, color2, tagline) => ({ color, color2, textColor: "#ffffff", imageAssetId: null, imageFit: "window", tagline, foil: true, effects: true });
    rules.packs = {
      enabled: true,
      collection: "unlock",
      lockedCards: [...fire, ...water],
      packs: [
        { id: "00000000-0000-4000-8000-000000000001", name: "Emberfall", description: "Fire cards.", cardsPerPack: 5, cards: fire, look: look("#c92a2a", "#f08c00", "Booster") },
        { id: "00000000-0000-4000-8000-000000000002", name: "Tidecall", description: "Water cards.", cardsPerPack: 3, cards: water, look: look("#1864ab", "#15aabf", "Booster") },
      ],
    };
    const saved = await invoke("save_rules", { rules });
    assert.ok(saved.ok, JSON.stringify(saved.err));
    // The demo's Skeleton is made by abilities only: no collection counts it.
    const total = cards.filter((c) => !c.values?.$keptOut).length;

    await nav("Pack test");
    await heading("Pack test");
    await (await $('button[aria-label="Open Emberfall"]')).waitForDisplayed();
    await (await $('button[aria-label="Open Tidecall"]')).waitForDisplayed();
    assert.match(await summary(), new RegExp(`^${total - fire.length - water.length} of ${total} cards unlocked · 0 packs opened`));
    await snap("1-pack-test");

    // Open a Fire pack: its cards come from the engine and unlock.
    await press(await $('button[aria-label="Open Emberfall"]'));
    const dialog = await $('[role="dialog"][aria-label="Opening Emberfall"]');
    await dialog.waitForDisplayed();
    await press(await dialog.$("button*=Tear open"));
    await (await dialog.$('[aria-label="Pack contents"]')).waitForDisplayed({ timeout: 8000 });
    await press(await dialog.$("button=Reveal all"));
    await browser.pause(1200);
    await snap("2-pack-test-opened");
    await press(await dialog.$("button=Done"));
    await browser.waitUntil(async () => (await summary()).includes("1 pack opened"), { timeoutMsg: "one pack opened" });
    const unlockedAfterOne = Number((await summary()).split(" ")[0]);
    assert.ok(unlockedAfterOne > total - fire.length - water.length, await summary());

    // Then the Water pack, three at once.
    await (await $('select[aria-label="How many Tidecall packs"]')).selectByVisibleText("3");
    await press(await $('button[aria-label="Open Tidecall"]'));
    const d2 = await $('[role="dialog"][aria-label="Opening Tidecall"]');
    await press(await d2.$("button*=Tear open"));
    await (await d2.$('[aria-label="Pack contents"]')).waitForDisplayed({ timeout: 8000 });
    await press(await d2.$("button=Reveal all"));
    await press(await d2.$("button=Done"));
    await browser.waitUntil(async () => (await summary()).includes("4 packs opened"), { timeoutMsg: "four packs opened" });
    await browser.execute(() => document.querySelector('[aria-label="Collection summary"]').scrollIntoView({ block: "start" }));
    await snap("3-pack-test-collection");

    // Nothing was saved in the project: the rules are as they were.
    const after = (await invoke("get_setup", {})).ok.rules.packs;
    assert.deepEqual(after.lockedCards, [...fire, ...water]);

    // Leaving and coming back keeps the test collection; Start over forgets it.
    await nav("Card packs");
    await heading("Card packs");
    await (await $("a=Test as a player")).waitForDisplayed();
    await nav("Pack test");
    await browser.waitUntil(async () => (await summary()).includes("4 packs opened"), { timeoutMsg: "kept" });
    await press(await $("button=Start over"));
    await browser.waitUntil(async () => (await summary()).includes("0 packs opened"), { timeoutMsg: "started over" });
  });

  it("generates packs filled by filters, and the engine opens them", async () => {
    await nav("Card packs");
    await heading("Card packs");
    await press(await $("a=Generate packs…"));
    await heading("Generate card packs");
    await press(await $("button=Make packs"));
    await browser.waitUntil(async () => (await $$('ul[aria-label="Pack ideas"] > li').length) === 3, { timeoutMsg: "three ideas" });
    await snap("4-pack-generator");
    const name = await $('ul[aria-label="Pack ideas"] > li').getAttribute("aria-label");
    await press(await $('ul[aria-label="Pack ideas"] > li input[type="checkbox"]'));
    await press(await $("button=Keep ticked (1)"));
    await (await $("a=Open in Card packs")).waitForDisplayed();

    const packs = (await invoke("get_setup", {})).ok.rules.packs.packs;
    assert.deepEqual(packs.map((p) => p.name), ["Emberfall", "Tidecall", name]);
    assert.ok(packs[2].filter, JSON.stringify(packs[2]));
    const collection = { cards: {}, packsOpened: 0 };
    const opened = await invoke("test_open_packs", { collection, packId: packs[2].id, count: 1 });
    assert.equal(opened.ok?.cards.length, 5, JSON.stringify(opened.err));
  });
});
