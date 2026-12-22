// Richer designer checks: frame styles, gradients, shadows, badge shapes and
// an uploaded icon used as a shape.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const dataRoot = process.env.CARDFORGE_DATA_ROOT;

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}

// Retries when the link is re-created while the app finishes starting
// (a stale element right after launch on slow CI machines).
const nav = (label) =>
  browser.waitUntil(
    async () => {
      try {
        await (await $(`nav[aria-label="Main"]`).$(`a=${label}`)).click();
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

describe("CardForge designer styles", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("creates a template from the Ornate frame style and makes it Unit's default", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    // The Projects screen can re-render while it settles; find the elements again if so.
    await browser.waitUntil(
      async () => {
        try {
          await (await $("button=New project")).click();
          const input = await $('[role="dialog"] input');
          await input.waitForDisplayed();
          await input.setValue("Style Game");
          return true;
        } catch (e) {
          if (/stale/i.test(String(e))) return false;
          throw e;
        }
      },
      { timeoutMsg: "open New project" },
    );
    await (await $('[role="dialog"]')).$("button=Create project").click();
    await heading("Style Game");
    await nav("Templates");
    await heading("Templates");
    await (await $("button*=New template")).click();
    const d = await $('[role="dialog"]');
    await d.$('input[aria-label="Name"]').setValue("Ornate unit");
    await browser.waitUntil(async () => (await d.$$('[role="radiogroup"] svg[role="img"]')).length === 8, { timeoutMsg: "8 frame previews (7 styles and Token)" });
    await d.$('button[aria-label="Ornate"]').click();
    await d.$("label*=Make it the default").$("input").click();
    await snap("styles-new-template");
    await d.$("button=Create and open").click();
    await heading("Ornate unit");
    await (await $('svg[aria-label="Template canvas"]')).waitForDisplayed();
    const r = await invoke("get_setup", {});
    const t = r.ok.templates.find((x) => x.name === "Ornate unit");
    assert.ok(t.data.components.some((c) => c.shape === "shield" && c.gradient && c.shadow), "a shield stat badge with gradient and shadow");
    assert.equal(r.ok.cardTypes.find((x) => x.name === "Unit").data.templateId, t.id);
    await snap("styles-designer-ornate");
  });

  it("adds an uploaded icon as an element-colored shape", async () => {
    const icon = path.join(dataRoot, "flame.svg");
    fs.writeFileSync(
      icon,
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path d="M50 5 C70 35 90 45 80 75 C72 95 28 95 20 75 C12 50 35 40 50 5 Z" fill="#000"/></svg>',
    );
    const imp = await invoke("import_assets", { paths: [icon], kind: "icons", onConflict: "rename", allowDuplicate: false });
    assert.ok(imp.ok?.[0]?.outcome, JSON.stringify(imp));
    // Reopen so the designer sees the new asset.
    await nav("Templates");
    await (await $('button[aria-label="Open Ornate unit"]')).click();
    await heading("Ornate unit");
    await (await $("button=Icon shape")).click();
    await (await $('select[aria-label="Shape icon"]')).selectByVisibleText("flame.svg");
    await (await $("button=Save draft")).click();
    await browser.waitUntil(
      async () => {
        const t = (await invoke("get_setup", {})).ok.templates.find((x) => x.name === "Ornate unit");
        return t.data.components.some((c) => c.shape === "custom" && c.shapeAssetId);
      },
      { timeoutMsg: "custom shape saved" },
    );
    await snap("styles-designer-icon");
  });

  it("blends up to 5 colors and follows every element of the card", async () => {
    await (await $('ol[aria-label="Layers"]')).$("button=Frame").click();
    const props = await $('aside[aria-label="Properties"]');
    assert.equal(await props.$('select[aria-label="Fill source"]').getValue(), "elements");
    await props.$("button*=Add another color").click();
    await props.$("label*=Split into bands").$("input").click();
    // Preview a two-element card: the frame shows both element colors.
    await (await $('select[aria-label="Preview card"]')).selectByVisibleText("Tide Warden");
    await browser.waitUntil(async () => (await $$('svg[aria-label="Template canvas"] [data-component="frame"] linearGradient stop')).length === 8, {
      timeoutMsg: "water, earth, ink and the new color as 4 bands",
    });
    await snap("styles-multi-color");
    await (await $("button=Undo")).click();
    await (await $("button=Undo")).click();
  });

  it("selects several layers, groups them, and copies them with the keyboard", async () => {
    const layers = await $('ol[aria-label="Layers"]');
    const before = (await layers.$$("li")).length;
    await layers.$("button=Attack").click();
    await browser.performActions([{ type: "key", id: "kb", actions: [{ type: "keyDown", value: "\uE008" }] }]);
    await layers.$("button=Health").click();
    await browser.performActions([{ type: "key", id: "kb", actions: [{ type: "keyUp", value: "\uE008" }] }]);
    await browser.releaseActions();
    const props = await $('aside[aria-label="Properties"]');
    await props.$("strong=2 layers selected").waitForDisplayed();
    await props.$("button=Group (Ctrl+G)").click();
    await props.$("p*=These layers form group").waitForDisplayed();
    await snap("styles-multi-select");
    await (await $('svg[aria-label="Template canvas"]')).click({ x: -200, y: -300 }); // focus the canvas area
    await props.$("strong=2 layers selected").waitForDisplayed({ reverse: true });
    await layers.$("button=▣ Attack").click();
    await browser.keys(["Control", "c"]);
    await browser.keys(["Control", "v"]);
    await browser.waitUntil(async () => (await layers.$$("li")).length === before + 1, { timeoutMsg: "one layer pasted" });
  });

  it("draws Unit cards with the new frame", async () => {
    await nav("Cards");
    await heading("Cards");
    await (await $("button=Grid")).click();
    await browser.waitUntil(async () => (await $$('ul[aria-label="Cards"] svg[role="img"]')).length === 100, { timeoutMsg: "the first 100 cards drawn" });
    const filters = await $$('ul[aria-label="Cards"] svg filter');
    assert.ok(filters.length > 0, "shadows are drawn");
    await snap("styles-cards-grid");
    await (await $("button=List")).click();
  });
});
