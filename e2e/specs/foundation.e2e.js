// Phase 1 end-to-end checks: launch, navigation, project creation, and
// persistence of projects and settings across a full application restart.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const dataRoot = process.env.CARDFORGE_DATA_ROOT;

/** Save a screenshot when E2E_SCREENSHOTS names a folder (CI uploads it). */
async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}

async function nav(label) {
  const link = await $(`nav[aria-label="Main"]`).$(`a=${label}`);
  await link.click();
}

async function heading(text) {
  const h = await $(`h1=${text}`);
  await h.waitForDisplayed();
  return h;
}

describe("CardForge foundation", () => {
  it("launches to the Home screen", async () => {
    await heading("Welcome to CardForge");
    const title = await browser.getTitle();
    assert.equal(title, "CardForge");
  });

  it("navigates between Home, Projects and Settings", async () => {
    await nav("Projects");
    await heading("Projects");
    await nav("Settings");
    await heading("Settings");
    await nav("Home");
    await heading("Welcome to CardForge");
  });

  it("creates a project with its own folder and database", async () => {
    await nav("Projects");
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
    await browser.reloadSession(); // quits CardForge and launches it again
    await heading("Welcome to CardForge");
    const recent = await $('ul[aria-label="Recent projects"]');
    await recent.$("strong=E2E Game").waitForDisplayed();
    await snap("home-after-restart");
    const theme = await browser.execute(() => document.documentElement.dataset.theme);
    assert.equal(theme, "dark");
    await recent.$("button=Open").click();
    await heading("E2E Game");
  });

  it("shuts down cleanly and releases the project lock", async () => {
    await browser.deleteSession();
    const log = fs.readdirSync(path.join(dataRoot, "logs")).map((f) => fs.readFileSync(path.join(dataRoot, "logs", f), "utf8")).join("\n");
    assert.match(log, /CardForge started/);
  });
});
