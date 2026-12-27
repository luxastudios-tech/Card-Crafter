// The Rewards screen: a currency, looks, an achievement and quests set up by a
// creator, a premade deck dressed in them, and the deck shown at the table.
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

/** Choose an option by its text in the select with this label, inside an element. */
const choose = async (box, label, text) => {
  await box.waitForExist();
  const err = await browser.execute(
    (box, label, text) => {
      const l = [...box.querySelectorAll("label")].find((x) => x.childNodes[0]?.textContent.trim() === label && x.querySelector("select"));
      const select = l?.querySelector("select");
      const o = select && [...select.options].find((x) => x.textContent.trim() === text);
      if (!o || o.disabled) return `no option ${text} in ${label}`;
      select.value = o.value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
      return null;
    },
    box,
    label,
    text,
  );
  assert.equal(err, null);
};

describe("Homebrew rewards", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("sets up a currency, looks, an achievement and quests", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Reward Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Reward Game");
    await nav("Rewards");
    await heading("Rewards");
    await snap("1-empty");
    await press(await $("button=Currencies"));
    await press(await $("button=Add a currency"));
    await press(await $("button=Looks"));
    const add = async (kind) => {
      await choose(await $("main"), "Add a look", kind);
      const g = await $('fieldset[aria-label^="Editing "]');
      await g.waitForExist();
      return g;
    };
    const sleeve = await add("Sleeves");
    await setValue(await sleeve.$('input[type="color"]'), "#e8590c");
    await snap("2-look");
    const box = await add("Deck box");
    await setValue(await box.$('input[type="color"]'), "#7f5539");
    const mat = await add("Playmat");
    await setValue(await mat.$('input[type="color"]'), "#1c7ed6");
    const outline = await add("Outline");
    for (const shape of ["Beads", "Rope", "Laurel", "Flames"]) await press(await outline.$(`button=${shape}`));
    await outline.scrollIntoView({ block: "center" });
    await snap("2-outline");
    const decks = (await invoke("list_decks", {})).ok;
    const dress = await $(`[role="group"][aria-label="Look of ${decks[0].name}"]`);
    await choose(dress, "Sleeves", "Sleeves 1");
    await choose(dress, "Deck box", "Deck box 1");
    await choose(dress, "Playmat", "Playmat 1");
    await dress.scrollIntoView({ block: "center" });
    await snap("3-deck");
    await press(await $("button=Achievements"));
    await press(await $("button=Add an achievement"));
    await snap("4-achievement");
    await press(await $("button=Quests"));
    await snap("5-quests");
    await press(await $("button=Tournaments"));
    await press(await $("button=Add a tournament"));
    await press(await $("button=Add a prize"));
    await snap("5-tournament");
    await press(await $("button=Save changes"));
    await browser.waitUntil(async () => !!(await invoke("get_setup", {})).ok.rules.progression, { timeoutMsg: "saved" });
    const p = (await invoke("get_setup", {})).ok.rules.progression;
    assert.equal(p.looks.length, 4);
    assert.equal(p.looks[3].outline.shape, "flames");
    assert.equal(p.achievements.length, 1);
    assert.equal(Object.keys(p.deckStyles[decks[0].id]).length, 3);
  });

  it("shows the deck's box, sleeves and playmat at the table", async () => {
    const decks = (await invoke("list_decks", {})).ok;
    await nav("Game Studio");
    await (await $('select[aria-label="Player 1 deck"]')).waitForDisplayed();
    await (await $('select[aria-label="Player 1 deck"]')).selectByAttribute("value", decks[0].id);
    await (await $('select[aria-label="Player 2 deck"]')).selectByAttribute("value", decks[1].id);
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $('section[aria-label="Hand of Player 1"]')).waitForDisplayed();
    const sleeved = await browser.execute(() => [...document.querySelectorAll(".sleeved")].map((e) => getComputedStyle(e).getPropertyValue("--sleeve").trim()));
    assert.ok(sleeved.length > 0 && sleeved.every((c) => c === "#e8590c"), JSON.stringify(sleeved));
    await snap("6-table");
  });
});
