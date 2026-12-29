// The Live updates screen: the instructions, the folder to upload, and the
// test of the address against a web server on this computer.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { serveFolder } from "../files.js";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.waitForExist();
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
};
const nav = async (label) => press(await $(`nav[aria-label="Main"]`).$(`a=${label}`));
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
const says = (what) => browser.waitUntil(async () => what.test(await $("main").getText()), { timeout: 60000, timeoutMsg: `the page says ${what}` });
const publish = async (version) => {
  const request = { ...(await invoke("publish_defaults", {})).ok.defaults.request, version, decks: [(await invoke("list_decks", {})).ok[0].id] };
  const r = await invoke("publish_game", { request, destFile: null });
  assert.ok(r.ok, JSON.stringify(r.err));
};

describe("Live updates", () => {
  let site;
  let empty;
  let root;
  before(async () => {
    await browser.setWindowSize(1400, 1000);
    await $("h1=Welcome to Homebrew").waitForDisplayed();
    await nav("Projects");
    await press(await $("button=New project"));
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Online Realms");
    await press(await $('[role="dialog"]').$("button=Create project"));
    await $("h1=Online Realms").waitForDisplayed();
    root = (await invoke("current_project", {})).ok.summary.path;
    empty = path.join(root, "exports", "empty-site");
    fs.mkdirSync(empty, { recursive: true });
    site = await serveFolder(empty);
    await invoke("create_publisher_key", { name: "Test Studio" });
    await invoke("save_player_terms", { text: "Be kind to each other." });
  });
  after(() => site?.stop());

  it("explains the setup and turns live updates on", async () => {
    await nav("Live updates");
    await says(/Drag and drop your files/);
    await snap("live-updates-setup");
    await setValue(await $('input[placeholder="https://my-game.pages.dev"]'), site.address);
    await press(await $("label*=Live updates are off").$("input"));
    await says(/Live updates are on/);
    await says(/publish your game once/);
  });

  it("lets the creator design the loading screen", async () => {
    await press(await $("a=Design the loading screen"));
    await $(".loading-text").waitForDisplayed();
    assert.equal(await $(".loading-text").getText(), "Connecting to server…");
    await snap("loading-screen-theme");
    await setValue(await $('[aria-label="Loading text"]'), "Opening the gates");
    await press(await $('[aria-label="Loading background"] button[aria-label="Lava fields"]'));
    await browser.waitUntil(async () => (await $(".loading-text").getText()) === "Opening the gates");
    await snap("loading-screen-own");
    await press(await $("button=Save front end"));
    await browser.waitUntil(async () => (await invoke("get_setup", {})).ok.rules.frontEnd.loading?.scene === "ember", { timeoutMsg: "the loading screen is saved" });
  });

  it("makes the folder and tests the address as players use it", async () => {
    await publish("1.0.0");
    await nav("Publish");
    await nav("Live updates");
    await says(/Version 1\.0\.0 is ready to send/);
    await press(await $("button=Make the update files"));
    await says(/The update files for version 1\.0\.0 are ready/);
    const upload = path.join(root, "exports", "live-updates", "upload-this-folder");
    assert.ok(fs.existsSync(path.join(upload, "homebrew-live.json")));
    assert.ok(fs.existsSync(path.join(root, "exports", "live-updates", "HOW TO UPLOAD.txt")));

    // Not uploaded yet.
    await press(await $("button=Test my address"));
    await says(/The site answers, but .*homebrew-live\.json is not there/);
    const online = path.join(root, "exports", "online");
    fs.cpSync(upload, online, { recursive: true });
    site.folder = online;
    await press(await $("button=Test my address"));
    await says(/It works\. Version 1\.0\.0/);
    await snap("live-updates-works");

    // A newer version is made, and the old one is still online.
    await publish("1.1.0");
    await nav("Publish");
    await nav("Live updates");
    await says(/Something changed since you last made the update files/);
    await press(await $("button=Make the update files"));
    await says(/version 1\.1\.0 are ready/);
    await press(await $("button=Test my address"));
    await says(/still has older files/);
    // Only the signed file was uploaded.
    fs.cpSync(path.join(upload, "homebrew-live.json"), path.join(online, "homebrew-live.json"));
    await press(await $("button=Test my address"));
    await says(/the game is not complete/);
  });

  it("puts the files into the folder of the site, and switches off", async () => {
    const online = site.folder;
    const r = await invoke("set_live_site", { folder: path.join(root, "exports") });
    assert.match(JSON.stringify(r.err), /not one inside this project/);
    const repo = path.join(root, "..", "my-site");
    fs.mkdirSync(repo, { recursive: true });
    assert.ok((await invoke("set_live_site", { folder: repo })).ok.siteFolder);
    // What was ready went there at once.
    site.folder = repo;
    await nav("Publish");
    await nav("Live updates");
    await says(/The update files go into your site's folder/);
    await press(await $("button=Test my address"));
    await says(/It works\. Version 1\.1\.0/);
    await press(await $("button=Add news"));
    await snap("live-updates-site-folder");
    await press(await $("button=Undo changes"));
    await press(await $("label*=Live updates are on").$("input"));
    await says(/off for new versions\. To switch them off for players/);
    await snap("live-updates-off");
    const before = fs.readFileSync(path.join(repo, "homebrew-live.json"), "utf8");
    await press(await $("button=Make the update files"));
    await says(/the update files say so/);
    const after = JSON.parse(JSON.parse(fs.readFileSync(path.join(repo, "homebrew-live.json"), "utf8")).content);
    assert.ok(JSON.parse(JSON.parse(before).content).checks.atStart);
    assert.equal(after.checks, undefined, "players' games no longer wait for the address");
    site.folder = online;
  });
});
