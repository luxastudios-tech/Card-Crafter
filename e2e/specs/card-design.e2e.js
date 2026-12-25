// Template families, living artwork and the design checker in the real app:
// a variation takes a change of its base over, a picture in layers moves with
// the pointer, and the checker leads from a finding to the layer.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const out = path.join(process.env.CARDFORGE_DATA_ROOT, "card-design");

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
// Retries a step that can hit an element React has just re-created.
const untilFresh = (step, timeoutMsg) =>
  browser.waitUntil(
    async () => {
      try {
        return (await step()) !== false;
      } catch (e) {
        if (/stale|not found|not interactable/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeoutMsg },
  );
const nav = (label) => untilFresh(async () => (await $(`nav[aria-label="Main"]`).$(`a=${label}`)).click(), `navigate to ${label}`);
async function heading(text) {
  const h = await $(`h1=${text}`);
  await h.waitForDisplayed();
  return h;
}
const invoke = async (cmd, args = {}) => {
  const r = await browser.executeAsync((cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((ok) => done({ ok }), (err) => done({ err })), cmd, args);
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
};
const go = (hash) => browser.execute((h) => (window.location.hash = h), hash);

const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400" viewBox="0 0 600 400">${body}</svg>`;
const PICTURES = {
  sky: svg('<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1b1440"/><stop offset="1" stop-color="#d9581e"/></linearGradient></defs><rect width="600" height="400" fill="url(#g)"/><circle cx="430" cy="130" r="60" fill="#ffd98a"/>'),
  hills: svg('<path d="M0 400V270L120 170 230 260 340 150 470 270 600 190V400Z" fill="#3a1d3f"/>'),
  hero: svg('<path d="M250 400L270 230Q300 190 330 230L350 400Z" fill="#0d0a18"/><circle cx="300" cy="185" r="32" fill="#0d0a18"/><path d="M345 240L430 110" stroke="#ffe9b0" stroke-width="9"/>'),
  sparks: svg([[80, 320], [150, 230], [210, 90], [390, 300], [480, 220], [540, 340], [330, 60]].map(([x, y], i) => `<circle cx="${x}" cy="${y}" r="${7 + (i % 3) * 4}" fill="#ffb347"/>`).join("")),
};

describe("template families, living artwork and the design checker", () => {
  let unit;
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    fs.mkdirSync(out, { recursive: true });
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Design Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Design Game");
    unit = (await invoke("get_setup")).templates.find((t) => t.name === "Unit frame");
  });

  it("makes a variation that keeps only what is its own", async () => {
    await nav("Templates");
    await heading("Templates");
    const tile = await $('//li[.//button[@aria-label="Open Unit frame"]]');
    await (await tile.$("button=New variation")).click();
    const dialog = await $('[role="dialog"][aria-label="New variation of Unit frame"]');
    await dialog.waitForDisplayed();
    await (await dialog.$('input[aria-label="Name"]')).setValue("Boss frame");
    await snap("family-new-variation");
    await (await dialog.$("button=Create and open")).click();
    await heading("Boss frame");
    const bar = await $('section[aria-label="Template family"]');
    await bar.$("span*=It looks the same so far").waitForDisplayed();
    // Its own name line: moved to the right.
    const boss = (await invoke("get_setup")).templates.find((t) => t.name === "Boss frame");
    const data = structuredClone(boss.data);
    data.components.find((c) => c.id === "name").font.align = "end";
    await invoke("save_setup_item", { kind: "template", item: { id: boss.id, name: boss.name, data }, isDemo: false });
    await invoke("publish_template", { id: boss.id, note: "" });
    await nav("Templates");
    await heading("Templates");
    await (await $('button[aria-label="Open Boss frame"]')).click();
    await heading("Boss frame");
    await (await $('section[aria-label="Template family"]').$("button=Name")).waitForDisplayed();
    await snap("family-variation");
  });

  it("offers a change of the base to its variations", async () => {
    // The base gets another background and another place for the name.
    const base = (await invoke("get_setup")).templates.find((t) => t.id === unit.id);
    const data = structuredClone(base.data);
    data.background = { type: "fixed", color: "#7a1f2b" };
    data.components.find((c) => c.id === "name").font.align = "center";
    await invoke("save_setup_item", { kind: "template", item: { id: base.id, name: base.name, data }, isDemo: false });
    await nav("Templates");
    await heading("Templates");
    await (await $('button[aria-label="Open Unit frame"]')).click();
    await heading("Unit frame");
    await (await $("button=Publish…")).click();
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Publish").click(), "publish the base");
    // First its own cards, then the variations.
    const cards = await $('[role="dialog"][aria-label="Update cards to version 2?"]');
    await cards.waitForDisplayed();
    await (await cards.$("button=Not now")).click();
    const family = await $('[role="dialog"][aria-label="Take the changes of Unit frame over?"]');
    await family.waitForDisplayed();
    await (await family.$("li*=This variation keeps its own")).waitForDisplayed();
    await snap("family-update");
    await (await family.$("button=Update it")).click();
    await (await $('[role="dialog"][aria-label="Variations updated"]')).waitForDisplayed();
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Done").click(), "close the dialog");
    const boss = (await invoke("get_setup")).templates.find((t) => t.name === "Boss frame");
    assert.equal(boss.data.background.color, "#7a1f2b");
    assert.equal(boss.data.components.find((c) => c.id === "name").font.align, "end");
    // One step back takes the update of the variation away again.
    await nav("Templates");
    await heading("Templates");
    await (await $('//li[.//button[@aria-label="Open Boss frame"]]//small[contains(., "Variation of Unit frame")]')).waitForDisplayed();
    await snap("family-list");
  });

  it("puts layers on a picture that move with the pointer", async () => {
    const paths = Object.entries(PICTURES).map(([name, text]) => {
      const file = path.join(out, `${name}.svg`);
      fs.writeFileSync(file, text);
      return file;
    });
    await invoke("import_assets", { paths, kind: "artwork", onConflict: "rename", allowDuplicate: false });
    const scout = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
    await go(`#/cards/${scout.id}`);
    await heading("Ember Scout");
    await (await $('[role="tab"]*=Card configuration')).click();
    const form = await $('[role="tabpanel"]');
    await (await form.$('select[aria-label="Artwork"]')).selectByVisibleText("sky.svg");
    await untilFresh(async () => (await $("button=Add living artwork…")).click(), "open the layers");
    for (const [i, name] of ["hills", "hero", "sparks"].entries()) {
      await untilFresh(async () => (await $('select[aria-label="Add a layer to Artwork"]')).selectByVisibleText(`${name}.svg`), `add ${name}`);
      await (await $(`select[aria-label="Artwork, layer ${i + 1}"]`)).waitForExist();
    }
    await (await $('fieldset[aria-label="Living artwork"]')).scrollIntoView({ block: "center" });
    await snap("living-editor");
    // Point at the preview: the layers move by their own amounts.
    const card = await $('[aria-label="Card preview"] .living-card');
    await card.scrollIntoView();
    const place = () => browser.execute(() => [...document.querySelectorAll('[aria-label="Card preview"] .living-layer')].map((g) => new DOMMatrix(getComputedStyle(g).transform).e));
    assert.deepEqual(await place(), [0, 0, 0, 0]);
    const at = async (x) => {
      await card.moveTo({ xOffset: x });
      await browser.pause(400);
      return place();
    };
    const right = await at(110);
    await snap("living-right");
    const left = await at(-110);
    await snap("living-left");
    assert.ok(right[3] > right[1] && right[1] > 0 && right[0] < 0, `to the right: ${right}`);
    assert.ok(left[3] < left[1] && left[1] < 0 && left[0] > 0, `to the left: ${left}`);
    await (await $("button=Save")).click();
    await browser.waitUntil(async () => (await invoke("get_card", { id: scout.id })).values.$living?.art?.layers.length === 3, { timeoutMsg: "the layers are saved" });
  });

  it("checks the designs and leads to the layer", async () => {
    const setup = await invoke("get_setup");
    const spell = setup.templates.find((t) => t.name === "Spell frame");
    const data = structuredClone(spell.data);
    const name = data.components.find((c) => c.id === "name");
    Object.assign(name.font, { size: 15, minSize: 10, color: { type: "fixed", color: "#808080" }, outline: null });
    await invoke("save_setup_item", { kind: "template", item: { id: spell.id, name: spell.name, data }, isDemo: false });
    const v = await invoke("publish_template", { id: spell.id, note: "" });
    await invoke("apply_template_version", { id: spell.id, version: v, cardIds: null });
    await nav("Design checker");
    await heading("Design checker");
    const panel = await $('section[aria-label="Spell frame"]');
    await panel.waitForDisplayed({ timeout: 60000 });
    await (await panel.$("strong=Name: very small text")).waitForDisplayed();
    await snap("design-check");
    await (await panel.$('a[aria-label="Show Name in the template"]')).click();
    await heading("Spell frame");
    await (await $('ol[aria-label="Layers"] button[aria-pressed="true"]')).waitForDisplayed();
    assert.equal(await browser.execute(() => document.querySelector('ol[aria-label="Layers"] button[aria-pressed="true"]').textContent), "Name");
    await snap("design-check-layer");
  });
});
