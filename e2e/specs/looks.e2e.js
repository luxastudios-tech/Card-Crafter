// Card looks and printing end to end: artist credits, repeating symbols, the
// worst case preview, saved frames, low-ink slips and the Tabletop Simulator
// export, through the real app and its files.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const dataRoot = process.env.CARDFORGE_DATA_ROOT;
const out = path.join(dataRoot, "looks-out");

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}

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
async function invoke(cmd, args = {}) {
  const r = await browser.executeAsync(
    (cmd, args, done) => {
      window.__TAURI_INTERNALS__.invoke(cmd, args).then(
        (ok) => done({ ok }),
        (err) => done({ err }),
      );
    },
    cmd,
    args,
  );
  if (r.err) throw new Error(`${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
}

/** Native folder pickers cannot be driven: answer the app's request for one with `folder`. */
const answerFolder = (folder) =>
  browser.execute((folder) => {
    const real = window.fetch;
    window.fetch = (url, options) =>
      decodeURIComponent(String(url)).endsWith("plugin:dialog|open")
        ? Promise.resolve(new Response(JSON.stringify(folder), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }))
        : real(url, options);
  }, folder);

/** Width and height from a JPEG's frame header. */
function jpegSize(file) {
  const b = fs.readFileSync(file);
  assert.equal(b.readUInt16BE(0), 0xffd8, `${file} is a JPEG`);
  let i = 2;
  while (i < b.length) {
    const marker = b[i + 1];
    if (marker >= 0xc0 && marker <= 0xc3) return { height: b.readUInt16BE(i + 5), width: b.readUInt16BE(i + 7) };
    i += 2 + b.readUInt16BE(i + 2);
  }
  throw new Error(`${file} has no size`);
}

/** The path of a file:/// address written by the app. */
const localPath = (url) => (process.platform === "win32" ? url.replace("file:///", "") : url.replace("file://", ""));

describe("Homebrew card looks and printing", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    fs.mkdirSync(out, { recursive: true });
  });

  it("writes down who made a picture", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const dialog = await $('[role="dialog"]');
    await dialog.$("input").setValue("Looks Game");
    await dialog.$("button=Create project").click();
    await heading("Looks Game");
    const icon = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../crates/cardforge-app/icons/128x128.png");
    await invoke("import_assets", { paths: [icon], kind: "artwork", onConflict: "rename", allowDuplicate: false });
    await nav("Cards");
    await heading("Cards");
    await nav("Current project");
    await heading("Looks Game");
    await (await $("button=Artist credits")).click();
    const credits = await $('[role="dialog"][aria-label="Artist credits"]');
    await credits.waitForDisplayed();
    await (await credits.$('ul[aria-label="Files"] input[type="checkbox"]')).click();
    await (await credits.$('input[aria-label="Artist"]')).setValue("Ana Reyes");
    await (await credits.$('input[aria-label="License"]')).setValue("CC BY 4.0");
    await snap("looks-credits");
    await (await credits.$("button=Save credit")).click();
    await (await credits.$("div*=Credit saved for 1 file")).waitForDisplayed();
    await (await credits.$("button=Close")).click();
    const credited = (await invoke("list_assets")).filter((a) => a.credit);
    assert.deepEqual(credited.map((a) => a.credit), [{ artist: "Ana Reyes", license: "CC BY 4.0" }]);
  });

  it("adds repeating symbols and previews the worst case", async () => {
    await nav("Templates");
    await heading("Templates");
    await (await $('button[aria-label="Open Unit frame"]')).click();
    await heading("Unit frame");
    await (await $("button=Repeating symbols")).click();
    await browser.waitUntil(async () => (await $$('svg[aria-label="Template canvas"] [data-component="repeating_symbols"] path')).length === 3, { timeoutMsg: "three stars for the sample's 3" });
    await snap("looks-symbols");
    await (await $('select[aria-label="Preview card"]')).selectByVisibleText("Worst case");
    await browser.waitUntil(async () => /Every text fits|Text does not fit/.test(await (await $('section[aria-label="Canvas"]')).getText()), { timeoutMsg: "the worst case note" });
    await snap("looks-worst-case");
  });

  it("saves the template as a frame and starts another template from it", async () => {
    await (await $("button=Save as frame")).click();
    const save = await $('[role="dialog"][aria-label="Save as frame"]');
    await (await save.$('input[aria-label="Frame name"]')).setValue("Star frame");
    await (await save.$("button=Save frame")).click();
    await (await $("div*=to My frames")).waitForDisplayed();
    await (await $("button=Save draft")).click();
    await (await $("div*=Publish a new version to use")).waitForDisplayed();
    await nav("Templates");
    await heading("Templates");
    await (await $("button=New template")).click();
    const dialog = await $('[role="dialog"][aria-label="New template"]');
    await (await dialog.$('input[aria-label="Name"]')).setValue("From my frame");
    const mine = await dialog.$('button[aria-label="Star frame"]');
    await mine.waitForDisplayed();
    await mine.click();
    assert.equal(await (await dialog.$('button[aria-label="Classic"]')).getAttribute("aria-checked"), "false");
    await mine.scrollIntoView();
    await browser.pause(400);
    await snap("looks-new-template");
    await (await dialog.$("button=Create and open")).click();
    await heading("From my frame");
    const made = (await invoke("get_setup")).templates.find((t) => t.name === "From my frame");
    assert.ok(made.data.components.some((c) => c.kind === "symbols" && c.shape === "star"));
    await nav("Templates");
    await heading("Templates");
    await (await $("button=My frames")).click();
    const library = await $('[role="dialog"][aria-label="My frames"]');
    await (await library.$("strong=Star frame")).waitForDisplayed();
    await snap("looks-my-frames");
    await (await library.$("button=Close")).click();
  });

  it("prints low-ink slips, then only what changed", async () => {
    await answerFolder(out);
    await nav("Deck Builder");
    await heading("Deck Builder");
    await (await $('aside[aria-label="Decks"]')).$("button=Dawnstorm Crusade").click();
    const open = async () => {
      await (await $("button=Print sheets")).click();
      const d = await $('[role="dialog"][aria-label="Print sheets"]');
      await d.waitForDisplayed();
      await (await d.$("select")).selectByVisibleText("Low-ink playtest slips");
      await (await d.$('[aria-label="Changes"]')).waitForDisplayed();
      return d;
    };
    let d = await open();
    assert.match(await (await d.$('[aria-label="Changes"]')).getText(), /^[1-9]\d* new, 0 changed, 0 the same/);
    await snap("looks-slips");
    await (await d.$("button=Save sheets…")).click();
    await (await $("div*=print sheet")).waitForDisplayed({ timeout: 60000 });
    assert.ok(fs.readdirSync(out).some((f) => /slips - sheet 1/.test(f)), "slips written");
    d = await open();
    assert.match(await (await d.$('[aria-label="Changes"]')).getText(), /^0 new, 0 changed/);
    assert.equal(await (await d.$("button=Save sheets…")).isEnabled(), false, "nothing left to print");
    await (await d.$("button=Cancel")).click();
  });

  it("exports the deck for Tabletop Simulator", async () => {
    await (await $("button=Tabletop Simulator")).click();
    const d = await $('[role="dialog"][aria-label="Tabletop Simulator"]');
    await d.waitForDisplayed();
    await snap("looks-tabletop");
    await (await d.$("button=Save deck…")).click();
    await (await $("div*=Saved Objects and pick")).waitForDisplayed({ timeout: 90000 });
    const file = fs.readdirSync(out).find((f) => f.endsWith(".json"));
    const saved = JSON.parse(fs.readFileSync(path.join(out, file), "utf8"));
    const deck = saved.ObjectStates.find((o) => o.Name === "DeckCustom");
    assert.equal(deck.DeckIDs.length, deck.ContainedObjects.length);
    for (const sheet of Object.values(deck.CustomDeck)) {
      for (const url of [sheet.FaceURL, sheet.BackURL]) {
        const { width, height } = jpegSize(localPath(url));
        assert.ok(width <= 4096 && height <= 4096, `${width} × ${height}`);
      }
    }
  });

  it("writes print-shop files with a page of backs behind every page of fronts", async () => {
    await (await $("button=Print sheets")).click();
    await (await (await $('[role="dialog"][aria-label="Print sheets"]')).$("select")).selectByVisibleText("Print-shop files (bleed, cut marks, backs)");
    const d = await $('[role="dialog"][aria-label="Print-shop files"]');
    await d.waitForDisplayed();
    const pages = Number(/\((\d+) pages\)/.exec(await (await d.$('[aria-label="Print summary"]')).getText())[1]);
    await snap("looks-print-shop");
    await (await d.$("button=Save files…")).click();
    await (await $("div*=Print it at actual size")).waitForDisplayed({ timeout: 120000 });
    const pdf = fs.readFileSync(path.join(out, fs.readdirSync(out).find((f) => f.endsWith(".pdf"))), "latin1");
    assert.equal(pdf.match(/\/Type \/Page /g).length, pages);
  });

  it("names a color of the game's style and follows it in a template", async () => {
    await nav("Game setup");
    await heading("Game setup");
    await (await $("button=Style")).click();
    await (await $("button=Add a color")).click();
    const color = await $('ul[aria-label="Style colors"] input[aria-label="Color 1 color"]');
    await color.click();
    await browser.keys(["Control", "a"]);
    await browser.keys("#2e8b57");
    assert.equal(await color.getValue(), "#2e8b57");
    await snap("looks-style");
    await (await $("button=Save style")).click();
    await (await $("div*=Style saved")).waitForDisplayed();
    const id = (await invoke("get_setup")).rules.style.colors[0].id;
    await nav("Templates");
    await heading("Templates");
    await (await $('button[aria-label="Open From my frame"]')).click();
    await heading("From my frame");
    await (await $("button=Text")).click();
    const curve = await $('input[aria-label="Curve"]');
    await curve.scrollIntoView();
    await browser.execute((el) => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(el, "90");
      el.dispatchEvent(new Event("input", { bubbles: true }));
    }, curve);
    await (await $('svg[aria-label="Template canvas"] textPath')).waitForExist();
    const pick = await $('fieldset.paint-input select[aria-label="Color from the style"]');
    await pick.selectByAttribute("value", id);
    await (await $("label*=Grow with its text")).click();
    await (await $("button=Show it on the preview card")).click();
    await snap("looks-curve-style-grow");
    await (await $("button=Save draft")).click();
    await (await $("div*=Publish a new version to use")).waitForDisplayed();
    const t = (await invoke("get_setup")).templates.find((x) => x.name === "From my frame");
    const c = t.data.components.find((x) => x.font.curve === 90);
    assert.equal(c.font.color.color, `#2e8b57@${id}`);
    assert.ok(c.grow.max > c.grow.min);
  });

  it("imports a folder of artwork by name, touches a picture up and saves a gallery", async () => {
    const art = path.join(out, "art");
    fs.mkdirSync(art);
    const icon = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../crates/cardforge-app/icons/128x128.png");
    // Different bytes for each file: text after the picture's end is ignored.
    for (const [i, f] of ["ember_scout_v2.png", "Fireball.png", "holiday.png"].entries()) fs.writeFileSync(path.join(art, f), Buffer.concat([fs.readFileSync(icon), Buffer.from(`copy ${i}`)]));
    await nav("Cards");
    await heading("Cards");
    await answerFolder(art);
    await (await $("button=Import artwork…")).click();
    let d = await $('[role="dialog"][aria-label="Import artwork"]');
    await (await d.$("button=Choose folder…")).click();
    await (await d.$('//span[text()="holiday.png"]')).waitForDisplayed();
    await browser.waitUntil(async () => (await d.$$("li .credits-thumb img")).length >= 3, { timeoutMsg: "the pictures' previews" });
    await snap("looks-artwork");
    await (await d.$("button=Apply to 2 cards")).click();
    await (await $("div*=Set pictures on 2 cards")).waitForDisplayed();
    const cards = await invoke("query_cards", { query: { search: "Ember Scout" } });
    const ember = cards.cards.find((c) => c.name === "Ember Scout");
    const picture = (await invoke("list_assets")).find((a) => a.originalFilename === "ember_scout_v2.png");
    assert.ok(Object.values(ember.values).includes(picture.id));

    await nav("Current project");
    await heading("Looks Game");
    await (await $('button[aria-label="Touch up ember_scout_v2.png"]')).click();
    d = await $('[role="dialog"][aria-label="Touch up ember_scout_v2.png"]');
    const turn = await d.$("button=Turn right");
    await turn.waitForEnabled();
    await turn.click();
    await (await d.$("select")).selectByVisibleText("Square");
    await browser.waitUntil(async () => (await (await d.$("select")).getValue()) === "square", { timeoutMsg: "the square shape" });
    await snap("looks-touch-up");
    await (await d.$("button=Save")).click();
    await (await $("li*=1 card uses it now")).waitForDisplayed({ timeout: 30000 });
    const edited = (await invoke("list_assets")).find((a) => a.edited);
    assert.equal(edited.edited.from, picture.id);
    assert.equal(edited.edited.edits.turns, 1);

    await nav("Cards");
    await heading("Cards");
    await answerFolder(out);
    await (await $("button=Export…")).click();
    await (await $('[role="dialog"][aria-label="Export cards"]')).waitForDisplayed();
    // WebKit lays this window out again on the first focus change, which moves
    // the button from under the pointer halfway through a click.
    const gallery = await $("button=save a card gallery");
    await browser.execute((el) => el.focus(), gallery);
    await gallery.click();
    d = await $('[role="dialog"][aria-label="Card gallery"]');
    await d.waitForDisplayed();
    await browser.waitUntil(async () => /^\d+ cards/.test(await (await d.$('[aria-label="Gallery summary"]')).getText()), { timeoutMsg: "the cards" });
    await snap("looks-gallery");
    await (await d.$("button=Save gallery…")).click();
    await (await $("div*=Saved the card gallery")).waitForDisplayed({ timeout: 180000 });
    const home = path.join(out, "Looks Game gallery");
    const list = JSON.parse(/<script id="data" type="application\/json">(.*)<\/script>/.exec(fs.readFileSync(path.join(home, "index.html"), "utf8"))[1]);
    assert.ok(list.length > 5);
    for (const c of list) jpegSize(path.join(home, c.image));
  });
});
