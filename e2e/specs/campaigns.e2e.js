// The Campaigns screen: a map drawn by hand, stops added and connected, a
// stop's own screen, a shop, and playing it all from the studio.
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

const setText = (el, value) =>
  browser.execute(
    (el, value) => {
      const proto = el.tagName === "TEXTAREA" ? window.HTMLTextAreaElement : window.HTMLInputElement;
      Object.getOwnPropertyDescriptor(proto.prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    el,
    value,
  );
const drag = async (el, dx, dy) => {
  await el.waitForExist();
  await el.scrollIntoView({ block: "center" });
  await browser.execute(
    (el, dx, dy) => {
      const r = el.getBoundingClientRect();
      const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
      const fire = (type, x, y) => el.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1, clientX: x, clientY: y, button: 0 }));
      fire("pointerdown", x, y);
      fire("pointermove", x + dx / 2, y + dy / 2);
      return new Promise((done) =>
        setTimeout(() => {
          fire("pointermove", x + dx, y + dy);
          setTimeout(() => {
            fire("pointerup", x + dx, y + dy);
            done();
          }, 50);
        }, 50),
      );
    },
    el,
    dx,
    dy,
  );
};
const said = (text) => browser.waitUntil(async () => (await (await $("main")).getText()).includes(text), { timeoutMsg: `says "${text}"` });
const handle = (name) => $(`.camp-handle[aria-label^="${name}: "]`);
const campaign = async () => (await invoke("get_setup", {})).ok.rules.campaigns;

describe("Homebrew campaigns", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("draws a map with stops, a shop and a designed screen", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Campaign Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Campaign Game");
    await nav("Rewards");
    await press(await $("button=Currencies"));
    await press(await $("button=Add a currency"));
    await press(await $("button=Save changes"));
    await said("Rewards saved");

    await nav("Campaigns");
    await heading("Campaigns");
    await press(await $("button=Make the first campaign"));
    await (await handle("Welcome")).waitForDisplayed();
    await press(await $("button=Add choice"));
    await press(await $("button=Add battle"));
    const editing = (name) => $(`[role="group"][aria-label="Editing ${name}"]`);
    const decks = (await invoke("list_decks", {})).ok;
    await choose(await editing("Battle"), "Plays this deck", decks[0].name);
    await choose(await editing("Battle"), "The player uses", decks[1].name);
    await press(await $("button=Pay something for every win"));
    await drag(await handle("Battle"), 40, -90);
    await press(await $("button=Add shop"));
    await press(await $("button=New shop"));
    await choose(await $("main"), "Sell something", "A title");
    await press(await $("button=Campaign 1"));
    await drag(await handle("Shop"), -120, 60);
    await snap("1-map");

    // A path is drawn by dragging the arrow from one stop to another.
    await browser.execute((e) => ["pointerdown", "pointerup"].forEach((t) => e.dispatchEvent(new PointerEvent(t, { bubbles: true }))), await handle("Choice"));
    await browser.pause(300);
    const [a, b] = await browser.execute(() => {
      const mid = (e) => { const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; };
      return [mid(document.querySelector(".camp-link")), mid(document.querySelector('.camp-handle[aria-label^="Shop: "]'))];
    });
    await drag(await $(".camp-link"), b.x - a.x, b.y - a.y);
    await press(await $("button=Save changes"));
    await said("Campaigns saved");
    const c = await campaign();
    const by = Object.fromEntries(c.list[0].stops.map((s) => [s.name, s]));
    assert.deepEqual(by.Shop.after.map((x) => x.stop).sort(), [by.Battle.id, by.Choice.id].sort());
    assert.equal(c.shops[0].campaign, c.list[0].id);

    await browser.execute((e) => e.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })), await handle("Welcome"));
    await choose(await $("main"), "Start from", "Forest (trees and leaves)");
    await (await $(".camp-bubble")).waitForDisplayed();
    await snap("2-screen");
    await press(await $("button=Map picture"));
    await snap("3-ground");
    await press(await $("button=Settings and deck"));
    await press(await $("label*=This campaign has a deck of its own").$("input"));
    await choose(await $("main"), "They start with the cards of", decks[1].name);
    await snap("4-settings");
    await press(await $("button=Shops"));
    await press(await $("button=Shop"));
    await snap("5-shop");
  });

  it("plays it from the map and from any stop", async () => {
    await press(await $("button=Campaign 1"));
    await press(await $("button=Play the campaign"));
    const stop = (name) => $(`button.camp-stop[aria-label^="${name}: "]`);
    await (await stop("Welcome")).waitForDisplayed();
    await snap("6-test-map");
    await press(await stop("Welcome"));
    await snap("7-test-talk");
    await press(await $("button=Go on"));
    await press(await stop("Choice"));
    await snap("8-test-choice");
    await press(await $("strong=Left").parentElement());
    await browser.waitUntil(async () => /, done$/.test(await (await stop("Choice")).getAttribute("aria-label")), { timeoutMsg: "the choice is made" });
    await press(await stop("Battle"));
    await snap("9-test-battle");
    await press(await $("button=Fight"));
    await press(await $("button=Concede"));
    await said("The battle is not won");
    await press(await $("button=← Campaign 1"));
    await press(await $("button=Campaign deck"));
    await snap("10-test-deck");
  });
});
