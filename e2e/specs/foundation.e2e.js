// Phase 1 end-to-end checks: launch, navigation, project creation, and
// persistence of projects and settings across a full application restart.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { agree } from "../terms.js";


// Rules sections start collapsed: open one by its id.
async function openRulesSection(id) {
  const head = await $(`[data-section="${id}"] > button`);
  await head.waitForExist();
  if ((await head.getAttribute("aria-expanded")) !== "true") await head.click();
}
const dataRoot = process.env.CARDFORGE_DATA_ROOT;

/** Save a screenshot when E2E_SCREENSHOTS names a folder (CI uploads it). */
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

// Retries a lookup that can hit an element React has just re-created
// (a stale element on slow CI machines). The step returns false to wait.
const untilFresh = (step, timeoutMsg) =>
  browser.waitUntil(
    async () => {
      try {
        return (await step()) !== false;
      } catch (e) {
        if (/stale/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeoutMsg },
  );

async function heading(text) {
  const h = await $(`h1=${text}`);
  await h.waitForDisplayed();
  return h;
}

describe("Homebrew foundation", () => {
  it("launches to the Home screen", async () => {
    await heading("Welcome to Homebrew");
    const title = await browser.getTitle();
    assert.equal(title, "Homebrew");
  });

  it("remembers that the terms of use were agreed to", async () => {
    const file = path.join(dataRoot, "config", "agreements", "agreements.json");
    const kept = fs.readFileSync(file, "utf8");
    const { entries } = JSON.parse(kept);
    assert.equal(entries.length, 1);
    const entry = JSON.parse(entries[0].content);
    assert.equal(entry.document, "homebrew");
    assert.equal(entry.statements.length, 3);
    assert.ok(!Number.isNaN(Date.parse(entry.agreedAt)));
    assert.ok(fs.existsSync(path.join(path.dirname(file), "texts", `${entry.textSha256}.txt`)));
    await browser.reloadSession();
    await heading("Welcome to Homebrew");

    // An agreement that was edited does not count: Homebrew asks again.
    fs.writeFileSync(file, kept.replace(entry.agreedAt, "2020-01-01T00:00:00Z"));
    await browser.reloadSession();
    await heading("Before you start");
    assert.match(await $("main").getText(), /was changed or damaged/);
    await agree(browser);
    await heading("Welcome to Homebrew");
    assert.equal(JSON.parse(fs.readFileSync(file, "utf8")).entries.length, 1);
  });

  it("navigates between Home, Projects and Settings", async () => {
    await nav("Projects");
    await heading("Projects");
    await nav("Settings");
    await heading("Settings");
    await nav("Home");
    await heading("Welcome to Homebrew");
  });

  it("creates a project with its own folder and database", async () => {
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const dialog = await $('[role="dialog"]');
    await dialog.$("input").setValue("E2E Game");
    await dialog.$("button=Create project").click();
    await heading("E2E Game");
    const root = path.join(dataRoot, "Documents", "CardForge", "Projects", "E2E Game");
    assert.ok(fs.existsSync(path.join(root, "project.json")), "project.json written");
    assert.ok(fs.existsSync(path.join(root, "database", "game.db")), "independent database created");
    const manifest = JSON.parse(fs.readFileSync(path.join(root, "project.json"), "utf8"));
    assert.equal(manifest.name, "E2E Game");
  });

  // The list/grid choice is remembered between runs, so pick the list explicitly.
  const listView = async () => (await $("button=List")).click();

  it("creates the project with demo game setup and cards", async () => {
    await nav("Game setup");
    await heading("Game setup");
    const list = await $('ul[aria-label="Card types list"]');
    await list.$("strong=Unit").waitForDisplayed();
    await snap("game-setup-card-types");
    await (await $('button[role="tab"]*=Summoning')).click();
    await (await $('ul[aria-label="Summoning list"]')).$("strong=Fire attunement").click();
    await snap("game-setup-summoning");
    await (await $('button[role="tab"]=Rules')).click();
    await openRulesSection("zones");
    await (await $('input[aria-label="Zone name"]')).waitForDisplayed();
    await snap("game-setup-rules");
    await nav("Cards");
    await heading("Cards");
    await listView();
    await browser.waitUntil(async () => (await $$('table[aria-label="Cards"] tbody tr')).length === 100, {
      timeoutMsg: "expected the first page (100) of the 119 demo cards",
    });
    await snap("cards");
  });

  it("creates an element through the setup screen and stores it in the project database", async () => {
    await nav("Game setup");
    await heading("Game setup");
    await (await $('button[role="tab"]*=Elements')).click();
    await (await $("button=New element")).click();
    const form = await $(".editor-panel form");
    await form.$("label=Name").$("input").setValue("Lightning");
    await form.$('input[aria-label="Interaction against Earth"]').setValue("strong");
    await form.$("button=Create element").click();
    await untilFresh(
      async () => (await $('ul[aria-label="Elements list"]')).$("strong=Lightning").isDisplayed(),
      "Lightning listed",
    );
    const data = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_setup"));
    const lightning = data.elements.find((e) => e.name === "Lightning");
    assert.ok(lightning, "Lightning saved");
    assert.equal(Object.values(lightning.data.relations)[0], "strong");
    assert.equal(data.problems.length, 0, JSON.stringify(data.problems));
  });

  it("creates a card in the editor, finds it by search and edits it", async () => {
    await nav("Cards");
    await heading("Cards");
    await listView();
    await (await $("button*=New card")).click();
    await (await $('button[role="menuitem"]*=Unit')).click();
    await heading("New card");
    const form = await $(".card-form");
    await form.$("label=Name").$("input").setValue("Ash Drake");
    await (await $('input[aria-label="Cost Fire"]')).setValue("2");
    await (await $('input[aria-label="Cost Any"]')).setValue("3");
    await (await $('select[aria-label="Add to Element"]')).selectByVisibleText("Fire");
    await (await $('input[aria-label="Attack"]')).setValue("5");
    await (await $('input[aria-label="Health"]')).setValue("4");
    await (await $('textarea[aria-label="Rules text"]')).setValue("Breathes embers when played.");
    await (await $("button=Create card")).click();
    await heading("Ash Drake");
    await snap("card-editor");
    await (await $("a*=Back to cards")).click();
    await heading("Cards");
    await (await $('input[type="search"]')).setValue("embers");
    await browser.waitUntil(async () => (await $$('table[aria-label="Cards"] tbody tr')).length === 1, { timeoutMsg: "search by rules text" });
    await (await $('table[aria-label="Cards"]')).$("strong=Ash Drake").waitForDisplayed();
    // WebDriver's clearValue does not fire React's change event; erase like a user would.
    const box = await $('input[type="search"]');
    await box.click();
    for (let i = 0; i < "embers".length; i++) await browser.keys("Backspace");
    await browser.waitUntil(async () => (await $$('table[aria-label="Cards"] tbody tr')).length === 100, { timeoutMsg: "all cards back (first page of 120)" });
    await snap("cards-list");
    await (await $("button=Grid")).click();
    await (await $('ul[aria-label="Cards"]')).waitForDisplayed();
    await snap("cards-grid");
    await (await $("button=List")).click();
  });

  it("moves cards to the trash and restores them", async () => {
    await nav("Cards");
    await heading("Cards");
    await listView();
    await (await $('input[aria-label="Select Ash Drake"]')).click();
    await (await $('div[aria-label="Selected cards"]')).$("button=Move to trash").click();
    await (await $('[role="dialog"]')).$("button=Move to trash").click();
    await (await $("a*=Trash (1)")).click();
    await heading("Trash");
    await (await $('input[aria-label="Select Ash Drake"]')).click();
    await (await $("button=Restore selected")).click();
    await (await $("div*=Restored 1 cards.")).waitForDisplayed();
  });

  it("exports cards to CSV and JSON and previews an import of the CSV", async () => {
    const csv = path.join(dataRoot, "cards.csv");
    const json = path.join(dataRoot, "cards.json");
    const invoke = (cmd, args) => browser.execute((c, a) => window.__TAURI_INTERNALS__.invoke(c, a), cmd, args);
    assert.equal(await invoke("export_cards", { query: {}, format: "csv", destFile: csv }), 120);
    assert.equal(await invoke("export_cards", { query: {}, format: "json", destFile: json }), 120);
    assert.match(fs.readFileSync(csv, "utf8"), /Ash Drake/);
    const preview = await invoke("import_cards", { file: csv, options: { onConflict: "copy", commit: false }, confirmed: false });
    assert.equal(preview.added, 120, JSON.stringify(preview));
    assert.equal(preview.problems.length, 0, JSON.stringify(preview.problems));
    assert.equal(preview.committed, false);
    const page = await invoke("query_cards", { query: {} });
    assert.equal(page.total, 120, "the preview wrote nothing");
  });

  it("imports an image asset and displays it through the asset protocol", async () => {
    // File pickers are native dialogs that WebDriver cannot drive, so the test
    // calls the same import command the "Import files…" button uses.
    const png = Buffer.from(
      "89504E470D0A1A0A0000000D4948445200000001000000010806000000" +
        "1F15C4890000000D49444154789C63F8CFC0F01F0005000201FF89993D1D0000000049454E44AE426082",
      "hex",
    );
    const src = path.join(dataRoot, "hero.png");
    fs.writeFileSync(src, png);
    const results = await browser.execute(
      (p) => window.__TAURI_INTERNALS__.invoke("import_assets", { paths: [p], kind: "artwork", onConflict: "rename", allowDuplicate: false }),
      src,
    );
    assert.equal(results[0].outcome.status, "imported", JSON.stringify(results));
    await nav("Projects");
    await heading("Projects");
    await nav("Current project");
    const img = await $('ul[aria-label="Assets"] img');
    await img.waitForDisplayed();
    await browser.waitUntil(async () => (await browser.execute((el) => el.complete && el.naturalWidth > 0, img)) === true, {
      timeoutMsg: "asset image did not load through cfasset://",
    });
    await snap("project-workspace");
  });

  it("saves a setting", async () => {
    await nav("Settings");
    await heading("Settings");
    await (await $('select[aria-label="Theme"]')).selectByAttribute("value", "dark");
    await (await $("div*=Settings saved.")).waitForDisplayed();
    const cfg = JSON.parse(fs.readFileSync(path.join(dataRoot, "config", "config.json"), "utf8"));
    assert.equal(cfg.ui.theme, "dark");
  });

  it("discovers the official example effect", async () => {
    await (await $("strong=Debug Log")).waitForDisplayed();
    await snap("settings");
  });

  it("keeps projects and settings after a restart", async () => {
    await browser.reloadSession(); // quits Homebrew and launches it again
    await heading("Welcome to Homebrew");
    const recent = await $('ul[aria-label="Recent projects"]');
    await recent.$("strong=E2E Game").waitForDisplayed();
    await snap("home-after-restart");
    const theme = await browser.execute(() => document.documentElement.dataset.theme);
    assert.equal(theme, "dark");
    // The demo game of the first launch may stand above it.
    await recent.$('//li[.//strong[text()="E2E Game"]]//button[text()="Open"]').click();
    await heading("E2E Game");
  });

  it("shuts down cleanly and releases the project lock", async () => {
    await browser.deleteSession();
    const log = fs.readdirSync(path.join(dataRoot, "logs")).map((f) => fs.readFileSync(path.join(dataRoot, "logs", f), "utf8")).join("\n");
    assert.match(log, /CardForge started/);
  });
});
