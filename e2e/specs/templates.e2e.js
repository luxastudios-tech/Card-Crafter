// Template Designer end-to-end checks: cards drawn with their template,
// the designer, publishing with a controlled update, the card editor's
// template picker, and card image export.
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

/** Call a Tauri command from the page. */
async function invoke(cmd, args) {
  return browser.executeAsync(
    (cmd, args, done) => {
      window.__TAURI_INTERNALS__.invoke(cmd, args).then(
        (r) => done({ ok: r }),
        (e) => done({ err: e }),
      );
    },
    cmd,
    args,
  );
}

describe("CardForge templates", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("creates a project whose demo cards are drawn with their templates", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const dialog = await $('[role="dialog"]');
    await dialog.$("input").setValue("Template Game");
    await dialog.$("button=Create project").click();
    await heading("Template Game");
    await nav("Cards");
    await heading("Cards");
    await (await $("button=Grid")).click();
    await browser.waitUntil(async () => (await $$('ul[aria-label="Cards"] svg[role="img"]')).length === 100, { timeoutMsg: "the first 100 cards drawn as SVG" });
    await snap("tpl-cards-grid");
  });

  it("shows the template list and opens the designer", async () => {
    await nav("Templates");
    await heading("Templates");
    await (await $("strong=Unit frame")).waitForDisplayed();
    await snap("tpl-list");
    await (await $('button[aria-label="Open Unit frame"]')).click();
    await heading("Unit frame");
    await (await $('svg[aria-label="Template canvas"]')).waitForDisplayed();
    await snap("tpl-designer");
  });

  it("edits a component, publishes, and updates existing cards after a preview", async () => {
    // Select the rules text layer and change its size.
    await (await $('ol[aria-label="Layers"]')).$("button=Rules text").click();
    const size = await $("label=Size").$("input");
    await size.waitForDisplayed();
    await size.clearValue();
    await size.setValue("40");
    await (await $("button=Element icons")).click(); // add a component from the toolbar
    await snap("tpl-designer-edited");
    await (await $("button=Publish…")).click();
    await (await $('input[aria-label="Version note"]')).setValue("Bigger rules text");
    await (await $('[role="dialog"]')).$("button=Publish").click();
    const update = await $('[aria-label="Update cards to version 2?"]');
    await update.waitForDisplayed();
    await browser.waitUntil(async () => (await $$('ul[aria-label="Cards to update"] li')).length === 71, { timeoutMsg: "71 Unit cards listed" });
    await snap("tpl-update-preview");
    await update.$("button=Update all 71").click();
    await (await $("div*=71 cards updated to version 2")).waitForDisplayed();
    const r = await invoke("get_setup", {});
    const unit = r.ok.templates.find((t) => t.name === "Unit frame");
    const info = r.ok.templateInfo.find((i) => i.id === unit.id);
    assert.equal(info.latestVersion, 2);
    assert.equal(info.outdatedCount, 0);
  });

  it("lets a card pick another template and saves it", async () => {
    await nav("Cards");
    await heading("Cards");
    // The list shows 100 cards a page; search so Tide Warden is on it.
    await (await $('input[type="search"]')).setValue("Tide Warden");
    await (await $("button*=Tide Warden")).waitForDisplayed();
    await (await $("button*=Tide Warden")).click();
    await heading("Tide Warden");
    await (await $('aside[aria-label="Card preview"] svg[role="img"]')).waitForDisplayed();
    await snap("tpl-card-editor");
    // The template picker is on the Designer tab.
    await (await $('button[role="tab"]=Designer')).click();
    await (await $('select[aria-label="Template"]')).selectByVisibleText("Spell frame");
    await (await $("button=Save")).click();
    await (await $("div=Saved.")).waitForDisplayed();
    const r = await invoke("query_cards", { query: { search: "Tide" } });
    const spell = (await invoke("get_setup", {})).ok.templates.find((t) => t.name === "Spell frame");
    assert.equal(r.ok.cards.find((c) => c.name === "Tide Warden").templateId, spell.id);
  });

  it("rasterizes a card drawing and writes it as a PNG", async () => {
    const dest = path.join(dataRoot, "card.png");
    const res = await browser.executeAsync((dest, done) => {
      const svg = document.querySelector('aside[aria-label="Card preview"] svg[role="img"]');
      const vb = svg.viewBox.baseVal;
      const clone = svg.cloneNode(true);
      clone.setAttribute("width", String(vb.width));
      clone.setAttribute("height", String(vb.height));
      const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(clone)], { type: "image/svg+xml" }));
      const img = new Image();
      img.onload = () => {
        const c = document.createElement("canvas");
        c.width = vb.width;
        c.height = vb.height;
        c.getContext("2d").drawImage(img, 0, 0);
        window.__TAURI_INTERNALS__.invoke("write_png", { destFile: dest, data: c.toDataURL("image/png"), overwrite: false }).then(
          (p) => done({ ok: p }),
          (e) => done({ err: e }),
        );
      };
      img.onerror = () => done({ err: "image failed to load" });
      img.src = url;
    }, dest);
    assert.ok(res.ok, JSON.stringify(res.err));
    const bytes = fs.readFileSync(dest);
    assert.equal(bytes.subarray(1, 4).toString(), "PNG");
    assert.ok(bytes.length > 5000, `a real drawing, got ${bytes.length} bytes`);
  });
});
