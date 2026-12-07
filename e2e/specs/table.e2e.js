// Game Studio > Play: a table look set in Game setup, a hotseat match with
// the hand-over screen, and playing a card by dragging it from the hand.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500); // let WebKit paint before the screenshot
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
// Set a field the way React listens for it.
const setValue = (el, value, proto = "HTMLInputElement") =>
  browser.execute(
    (el, value, proto) => {
      Object.getOwnPropertyDescriptor(window[proto].prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event(proto === "HTMLSelectElement" ? "change" : "input", { bubbles: true }));
    },
    el,
    value,
    proto,
  );
const side = (n) => $(`section[aria-label="Player ${n}'s side"]`);
// A cost is a number or an amount per element.
const price = (c) => {
  const v = c.values.cost ?? 0;
  return typeof v === "number" ? v : Object.values(v).reduce((n, x) => n + (Number(x) || 0), 0);
};
const inHand = (view, p, instance) => view.zones.find((z) => z.zone === "hand" && z.owner === p).cards.some((c) => c.instance === instance);

describe("CardForge game table", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("sets the table's look in Game setup", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Table Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Table Game");
    await nav("Game setup");
    await heading("Game setup");
    await press(await $('button[role="tab"]=Rules'));
    const legend = await $("legend=Table");
    await legend.scrollIntoView();
    const fieldset = await legend.$("..");
    const colorText = async (label) => (await fieldset.$(`label*=${label}`)).$("input.mono");
    await setValue(await colorText("Background color"), "#5a3a22");
    await setValue(await colorText("Playmat color"), "#2f6b45");
    await setValue(await colorText("Highlight color"), "#ffd166");
    await setValue(await $('input[aria-label="Table font"]'), "Georgia");
    await setValue(await $('select[aria-label="How Field is shown"]'), "fan", "HTMLSelectElement");
    await snap("table-rules");
    await press(await $("button=Save rules"));
    await browser.waitUntil(async () => (await invoke("get_setup", {})).ok?.rules?.table?.theme?.backgroundColor === "#5a3a22", { timeoutMsg: "table look saved" });
    const t = (await invoke("get_setup", {})).ok.rules.table;
    assert.deepEqual(t.zones, { field: { display: "fan" } });
    assert.equal(t.theme.fontFamily, "Georgia");
  });

  it("plays a hotseat match and hands the device over", async () => {
    await nav("Game Studio");
    await heading("Play");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (15 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (15 cards)");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await side(1)).waitForDisplayed();
    // Player 1 sees their own hand, not Player 2's.
    assert.ok((await $$('section[aria-label="Hand of Player 1"] button.table-card')).length >= 5);
    assert.ok(await (await side(2)).$('ul[aria-label="5 face-down cards"]').isExisting());
    const bg = await browser.execute(() => getComputedStyle(document.querySelector(".game-table")).backgroundColor);
    assert.equal(bg, "rgb(90, 58, 34)");
    await press(await $("button=Next phase"));
    await press(await $("button=Next phase"));
    await browser.waitUntil(async () => (await (await $('li[aria-current="step"]')).getText()) === "Main", { timeoutMsg: "Main phase" });

    // Drag the cheapest card that can go on the Field.
    const v = await invoke("table_match_view", { viewer: { type: "player", player: 0 } });
    const hand = v.ok.view.zones.find((z) => z.zone === "hand" && z.owner === 0).cards;
    const types = (await invoke("get_setup", {})).ok.cardTypes.filter((t) => t.data.restrictions.playZones.includes("field")).map((t) => t.id);
    const card = hand.filter((c) => types.includes(c.cardTypeId)).sort((a, b) => price(a) - price(b))[0];
    assert.ok(card, "a card that can go on the Field");
    await browser.execute((inst) => {
      const src = document.querySelector(`button[aria-label$="(#${inst})"]`);
      const dt = new DataTransfer();
      src.dispatchEvent(new DragEvent("dragstart", { bubbles: true, dataTransfer: dt }));
      return new Promise((r) =>
        setTimeout(() => {
          const dst = document.querySelector('section[aria-label="Field of Player 1"]');
          dst.dispatchEvent(new DragEvent("dragover", { bubbles: true, cancelable: true, dataTransfer: dt }));
          dst.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: dt }));
          r();
        }, 200),
      );
    }, card.instance);
    await browser.waitUntil(
      async () => {
        const after = await invoke("table_match_view", { viewer: { type: "player", player: 0 } });
        return !inHand(after.ok.view, 0, card.instance) || !!after.ok.error;
      },
      { timeoutMsg: "the drop reached the engine", timeout: 5000 },
    );
    const after = await invoke("table_match_view", { viewer: { type: "player", player: 0 } });
    // The hand is shuffled differently each match: the card may still be choosing targets, but it has left the hand.
    assert.ok(!inHand(after.ok.view, 0, card.instance), `played by dragging (${after.ok.error})`);
    if (after.ok.view.choice) {
      const choice = await $('[role="region"][aria-label="Choice"]');
      await choice.waitForDisplayed();
      const confirm = await choice.$("button=Confirm");
      if (await confirm.isExisting()) {
        await press(await choice.$("input"));
        await press(confirm);
      } else await press(await choice.$("button"));
      await choice.waitForExist({ reverse: true });
    }
    await browser.pause(300);
    await snap("table-hotseat-p1");

    await press(await $("button=End turn"));
    const dialog = await $('[role="dialog"][aria-label="Pass the device"]');
    await dialog.waitForDisplayed();
    assert.match(await dialog.getText(), /Pass the device to Player 2/);
    assert.equal(await $('section[aria-label="Hand of Player 1"]').isExisting(), false, "no hand is shown during the hand-over");
    await snap("table-handover");
    await press(await dialog.$("button=I'm Player 2, show my cards"));
    await (await side(2)).waitForDisplayed();
    // Player 2 is now at the bottom and sees their hand; Player 1's is hidden.
    const order = await browser.execute(() => [...document.querySelectorAll(".table-side")].map((s) => s.getAttribute("aria-label")));
    assert.deepEqual(order, ["Player 1's side", "Player 2's side"]);
    assert.ok((await $$('section[aria-label="Hand of Player 2"] button.table-card')).length >= 5);
    assert.equal((await $$('section[aria-label="Hand of Player 1"] button.table-card')).length, 0);
    await snap("table-hotseat-p2");
  });

  it("refuses to show both hands outside developer testing", async () => {
    const r = await invoke("table_match_view", { viewer: { type: "developer" } });
    assert.ok(r.err, "developer view refused");
  });
});
