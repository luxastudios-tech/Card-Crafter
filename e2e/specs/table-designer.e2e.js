// The table designer: start from a preset, add a title, drag a zone, save,
// and play a match on the designed table.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";


// Rules sections start collapsed: open one by its id.
async function openRulesSection(id) {
  const head = await $(`[data-section="${id}"] > button`);
  await head.waitForExist();
  if ((await head.getAttribute("aria-expanded")) !== "true") await head.click();
}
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

describe("CardForge table designer", () => {
  before(async () => {
    await browser.setWindowSize(1600, 1000);
  });

  it("designs a table from a preset", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Designed Table");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Designed Table");
    await nav("Game setup");
    await heading("Game setup");
    await press(await $('button[role="tab"]=Rules'));
    await openRulesSection("table");
    await press(await $("a=Open the table designer"));
    await heading("Table designer");

    await setValue(await $('select[aria-label="Start from a preset"]'), "classic", "HTMLSelectElement");
    const hand = await $('[aria-label="Select Hand (yours)"]');
    await hand.waitForExist();

    // Table colors from the properties panel (nothing selected).
    const props = await $('[role="group"][aria-label="Table properties"]');
    const colorText = async (label) => (await props.$(`label*=${label}`)).$("input.mono");
    await setValue(await colorText("Background color"), "#4a3426");
    await setValue(await colorText("Highlight color"), "#ffd166");

    await press(await $("button=Add text"));
    const layer = await $('[role="group"][aria-label="Layer properties"]');
    await setValue(await layer.$('textarea[aria-label="Layer text"]'), "Coffee Shop Duel", "HTMLTextAreaElement");
    await setValue(await layer.$('input[aria-label="Height %"]'), "5.5");
    await setValue(await layer.$('input[aria-label="Top %"]'), "44.5");
    await setValue(await layer.$('input[aria-label="Left %"]'), "2");
    await setValue(await layer.$('input[aria-label="Width %"]'), "26");

    // Drag the hand 10% to the left with real pointer events.
    const leftBefore = parseFloat(await hand.getCSSProperty("left").then((p) => p.value));
    await browser.execute((el) => {
      const stage = el.closest(".table-stage").getBoundingClientRect();
      const r = el.getBoundingClientRect();
      const x = r.left + 20;
      const y = r.top + 20;
      const opts = (cx) => ({ bubbles: true, clientX: cx, clientY: y, pointerId: 1, isPrimary: true });
      el.dispatchEvent(new PointerEvent("pointerdown", opts(x)));
      el.dispatchEvent(new PointerEvent("pointermove", opts(x - stage.width * 0.1)));
      el.dispatchEvent(new PointerEvent("pointerup", opts(x - stage.width * 0.1)));
    }, hand);
    await browser.waitUntil(async () => parseFloat((await (await $('[aria-label="Select Hand (yours)"]')).getCSSProperty("left")).value) < leftBefore - 5, { timeoutMsg: "hand moved left" });
    await snap("designer-canvas");

    await press(await $("button=Save table"));
    await browser.waitUntil(async () => (await invoke("get_setup", {})).ok?.rules?.table?.mode === "free", { timeoutMsg: "designed table saved" });
    const t = (await invoke("get_setup", {})).ok.rules.table;
    assert.ok(t.layers.some((l) => l.kind === "text" && l.text === "Coffee Shop Duel"));
    assert.ok(t.zones.hand.box.x < 18, `hand moved (${t.zones.hand.box.x})`);
    assert.equal(t.theme.backgroundColor, "#4a3426");
  });

  it("plays on the designed table", async () => {
    await nav("Game Studio");
    await heading("Play");
    await press(await $("button=Developer testing"));
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    const stage = await $(".table-stage");
    await stage.waitForDisplayed();
    // Zones sit inside the designed table, the opponent's mirrored at the top.
    const pos = await browser.execute(() => {
      const top = (label) => document.querySelector(`section[aria-label="${label}"]`).getBoundingClientRect().top;
      return { mine: top("Field of Player 1"), theirs: top("Field of Player 2") };
    });
    assert.ok(pos.theirs < pos.mine, "the opponent's field is above yours");
    assert.ok(await $(".table-layer-text*=Coffee Shop Duel").isExisting());
    assert.ok((await $$('section[aria-label="Hand of Player 1"] button.table-card')).length >= 5);
    await snap("designer-play");
  });
});
