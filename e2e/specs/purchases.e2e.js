// Selling for real money, all the way: the addon, a store on a stand-in for
// Cloudflare, codes, and a published game that carries the addon.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { startCloud, STORE } from "../addon.js";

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
  browser.executeAsync((cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })), cmd, args);
const says = (what) => browser.waitUntil(async () => what.test(await $("body").getText()), { timeout: 60000, timeoutMsg: `the page says ${what}` });

describe("Purchases", () => {
  let host;
  let code;
  before(async () => {
    host = await startCloud();
    await browser.setWindowSize(1400, 1000);
    await $("h1=Welcome to Homebrew").waitForDisplayed();
    await nav("Projects");
    await press(await $("button=New project"));
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Paid Realms");
    await press(await $('[role="dialog"]').$("button=Create project"));
    await $("h1=Paid Realms").waitForDisplayed();
  });
  after(() => host?.stop());

  it("asks for the addon, and then who the seller is", async () => {
    await nav("Sales");
    await says(/Get the purchases addon/);
    const r = await invoke("install_plugin", { path: process.env.E2E_ADDON });
    assert.ok(r.ok, JSON.stringify(r.err));
    await nav("Publish");
    await nav("Sales");
    await says(/Before you sell/);
    await snap("sales-terms");
    await browser.execute(() => {
      const text = document.querySelector(".terms-text");
      text.scrollTop = text.scrollHeight;
      text.dispatchEvent(new Event("scroll"));
    });
    for (const box of await $$(".terms-check input")) {
      await box.waitForEnabled();
      await box.click();
    }
    await press(await $("button=I agree"));
    await says(/Set up your store/);
    await snap("sales-setup");
  });

  it("puts the store on the creator's account", async () => {
    await (await $('input[type="password"]')).setValue("cf-token");
    await press(await $("button=Set up my store"));
    await says(/Your store is online/);
    await press(await $("button=Test the store"));
    await says(/signs with the key your game trusts/);
    assert.equal(host.cloud.databases.length, 1);
  });

  it("makes codes for a thing in the shop, sold for real money", async () => {
    const { rules } = (await invoke("get_setup", {})).ok;
    rules.progression = { ...rules.progression, currencies: [{ id: "gems", currency: { name: "Gems", starting: 5 } }] };
    const shop = { id: "royal", name: "Royal store", items: [{ id: "gems", name: "Bag of Gems", sells: { type: "currency", currency: "gems", amount: 500 }, price: {} }] };
    rules.campaigns = { ...rules.campaigns, shops: [...(rules.campaigns?.shops ?? []), shop] };
    const saved = await invoke("save_rules", { rules });
    assert.ok(saved.ok, JSON.stringify(saved.err));
    await nav("Shop");
    await press(await $("label*=Sell for real money").$("input"));
    await snap("shop-real-money");
    await press(await $("button*=Save"));
    await browser.waitUntil(async () => (await invoke("sales_view", {})).ok.products.length === 1, { timeoutMsg: "the shop is saved" });
    await nav("Sales");
    await press(await $('button[aria-label="Make codes for Bag of Gems"]'));
    await press(await $('[role="dialog"]').$("button=Make codes"));
    const codes = await $('textarea[aria-label="The new codes"]');
    await codes.waitForDisplayed();
    code = (await codes.getValue()).split("\n")[0];
    assert.match(code, /^HB\.[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$/);
    await snap("sales-codes");
    await press(await $("button=Close, I have them"));
  });

  it("publishes a game that carries the addon", async () => {
    await invoke("create_publisher_key", { name: "Test Studio" });
    await invoke("save_player_terms", { text: "Be kind to each other." });
    const request = { ...(await invoke("publish_defaults", {})).ok.defaults.request, version: "1.0.0", decks: [(await invoke("list_decks", {})).ok[0].id] };
    const r = await invoke("publish_game", { request, destFile: null });
    assert.ok(r.ok, JSON.stringify(r.err));
    assert.ok(fs.readFileSync(r.ok.path).includes("plugins/purchases.cfplugin"));
  });

  it("finds a used code and cancels its sale", async () => {
    const game = (await invoke("publish_defaults", {})).ok.defaults.gameId;
    const use = async () => (await fetch(`${STORE}v1/redeem`, { method: "POST", body: JSON.stringify({ game, code, device: "pc" }) })).json();
    assert.ok((await use()).receipt);
    await (await $("label*=its last four letters").$("input")).setValue(code);
    await press(await $("button=Find"));
    const row = await $(`//tr[contains(., "…${code.slice(-4)}")]`);
    await row.waitForDisplayed();
    assert.match(await row.getText(), /1 of 1/);
    await press(await row.$("button=Cancel"));
    await press(await $("button=Cancel the sale"));
    await says(/The code no longer works/);
    await snap("sales-list");
    assert.equal((await use()).error, "cancelled");
  });
});
