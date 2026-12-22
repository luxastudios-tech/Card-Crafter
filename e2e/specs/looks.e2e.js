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
});
