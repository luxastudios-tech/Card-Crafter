// Guaranteed pulls and crafting: set up on the Card packs screen, then used
// in the pack test with the engine behind it.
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
const setValue = (el, value) =>
  browser.execute(
    (el, value) => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    el,
    value,
  );
/** The checkbox with this label, inside an element. */
const check = async (box, text) => {
  for (const l of await box.$$("label")) if ((await l.getText()).trim() === text) return l.$("input");
  throw new Error(`no checkbox ${text}`);
};

describe("Homebrew guaranteed pulls and crafting", () => {
  let rare;
  let pool;

  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("promises a rarity and turns crafting on", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Craft Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Craft Game");

    const cards = (await invoke("list_cards", { query: {} })).ok;
    const setup = (await invoke("get_setup", {})).ok;
    const rarityOf = (c) => {
      const f = setup.cardTypes.find((t) => t.id === c.cardTypeId)?.data.fields.find((x) => x.kind === "rarity");
      const v = f && c.values[f.id];
      return Array.isArray(v) ? v[0] : v;
    };
    rare = setup.rarities.at(-1);
    const rares = cards.filter((c) => rarityOf(c) === rare.id).slice(0, 2);
    const common = cards.filter((c) => rarityOf(c) && rarityOf(c) !== rare.id).slice(0, 2);
    assert.ok(rares.length > 0 && common.length === 2, `${rares.length} rare, ${common.length} common`);
    pool = [...rares, ...common].map((c) => c.id);
    const rules = setup.rules;
    rules.packs = {
      enabled: true,
      lockedCards: pool,
      packs: [
        {
          id: "00000000-0000-4000-8000-000000000001",
          name: "Emberfall",
          cardsPerPack: 5,
          cards: pool,
          rarityWeights: { [rare.id]: 0 },
          look: { color: "#c92a2a", color2: "#f08c00", textColor: "#ffffff", imageAssetId: null, imageFit: "window", tagline: "Booster", foil: true, effects: true },
        },
      ],
    };
    const saved = await invoke("save_rules", { rules });
    assert.ok(saved.ok, JSON.stringify(saved.err));

    await nav("Card packs");
    await heading("Card packs");
    const box = await $('[role="group"][aria-label="Guaranteed pulls"]');
    await box.waitForExist();
    await press(await box.$("button=Add a guarantee"));
    const g = await box.$('fieldset[aria-label="Guarantee 1"]');
    await g.waitForExist();
    assert.ok(await (await check(g, rare.name)).isSelected(), "starts from the rarest");
    await setValue((await g.$$('input[type="number"]'))[1], "2");
    await browser.waitUntil(async () => (await g.getText()).includes(`At least 1 ${rare.name} card in one of every 2 packs`), { timeoutMsg: "explained" });
    await snap("1-guarantee");
    const craft = await $('[role="group"][aria-label="Crafting"]');
    await press(await check(craft, "Players can craft cards"));
    await (await craft.$("table")).waitForExist();
    await craft.scrollIntoView({ block: "center" });
    await snap("2-crafting-settings");
    await press(await $("button=Save changes"));
    await browser.waitUntil(async () => (await invoke("get_setup", {})).ok.rules.packs.crafting?.enabled === true, { timeoutMsg: "saved" });
    const p = (await invoke("get_setup", {})).ok.rules.packs;
    assert.deepEqual(p.packs[0].guarantees, [{ id: "g1", rarityIds: [rare.id], count: 1, every: 2 }]);
  });

  it("keeps the promise in the pack test, and crafts a missing card", async () => {
    await nav("Pack test");
    await heading("Pack test");
    const promise = () => browser.execute(() => document.querySelector(".pack-promises")?.textContent ?? "");
    await browser.waitUntil(async () => (await promise()).includes("within the next 2 packs"), { timeoutMsg: "promise shown" });
    const open = async () => {
      await press(await $('button[aria-label="Open Emberfall"]'));
      const d = await $('[role="dialog"][aria-label="Opening Emberfall"]');
      await d.waitForDisplayed();
      await press(await d.$("button*=Tear open"));
      await (await d.$('[aria-label="Pack contents"]')).waitForDisplayed({ timeout: 8000 });
      await press(await d.$("button=Reveal all"));
      await press(await d.$("button=Done"));
    };
    await open();
    await browser.waitUntil(async () => (await promise()).includes("in the next pack"), { timeoutMsg: "one pack closer" });
    await snap("3-promise");
    await open();
    await browser.waitUntil(async () => (await promise()).includes("within the next 2 packs"), { timeoutMsg: "kept, and starts again" });

    // Ten pulls of at most four cards leave spare copies to break down.
    const craft = await $('[role="group"][aria-label="Crafting"]');
    await press(await craft.$("button*=Break down all spares for"));
    const ask = await $('[role="dialog"][aria-label="Break down all spares"]');
    await ask.waitForDisplayed();
    await snap("4-break-down");
    await press(await ask.$("button=Break down"));
    await browser.waitUntil(async () => /You got \d+ Dust/.test(await craft.getText()), { timeoutMsg: "dust gained" });

    // With plenty of dust and one card pulled, make one that is still locked.
    // Other specs' test collections can still be in the browser's storage.
    const key = `pack-test:${(await invoke("current_project", {})).ok.summary.id}`;
    await browser.execute(
      (k, keep) => {
        const c = JSON.parse(localStorage.getItem(k));
        c.dust = 100000;
        c.cards = { [keep]: 1 };
        localStorage.setItem(k, JSON.stringify(c));
      },
      key,
      pool.at(-1),
    );
    await nav("Card packs");
    await heading("Card packs");
    await nav("Pack test");
    await heading("Pack test");
    await press(await $("button=Can make"));
    await press(await $('ul[aria-label="Collection"] button'));
    const panel = await $('[role="group"][aria-label^="Craft "]');
    await panel.waitForDisplayed();
    await snap("5-make");
    await press(await panel.$("button*=Make for"));
    await browser.waitUntil(async () => (await panel.getText()).includes("You made"), { timeoutMsg: "made" });
    const after = await browser.execute((k) => JSON.parse(localStorage.getItem(k)), key);
    assert.equal(
      Object.values(after.cards).reduce((a, b) => a + b, 0),
      2,
    );
    assert.ok(after.dust < 100000);
  });
});
