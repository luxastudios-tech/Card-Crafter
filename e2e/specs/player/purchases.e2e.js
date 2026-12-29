// A player buys something with a code, and loses it when the sale is undone.
// The game brings the addon itself; the store runs on this computer.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { askStore, startCloud } from "../../addon.js";
import { playerRoot } from "../../wdio.player.conf.js";

const store = JSON.parse(fs.readFileSync(path.join(playerRoot, "purchases", "store.json"), "utf8"));
const game = "demo.five-realms";
async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const invoke = (cmd, args) =>
  browser.executeAsync((cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })), cmd, args);
const press = async (el) => {
  await el.waitForExist();
  await browser.execute((e) => e.click(), el);
};
const gems = async () => (await invoke("player_progress", {})).ok.money.find((m) => m.id === "gems").amount;

describe("Buying with a code", () => {
  let host;
  let code;
  before(async () => {
    host = await startCloud(store);
    await askStore(store.admin, "check", { question: "q" });
    [code] = (await askStore(store.admin, "codes", { game, item: "royal/gems", count: 1, computers: 1 })).codes;
    await browser.setWindowSize(1400, 1000);
    await browser.waitUntil(async () => !!(await invoke("current_game", {})).ok, { timeout: 60000, timeoutMsg: "the game opens" });
  });
  after(() => host?.stop());

  it("shows the price, and takes the code", async () => {
    const before = await gems();
    await press(await $(`//*[self::a or self::button][starts-with(normalize-space(.), "Shop")]`));
    await press(await $('button[aria-label*="Bag of Gems"]'));
    const box = await $('[role="dialog"]');
    await box.waitForDisplayed();
    await browser.waitUntil(async () => /Sold by CardForge Demo, not by LUXA Studios/.test(await box.getText()));
    assert.match(await box.getText(), /4\.99/);
    await snap("player-paid-buy");
    const input = await box.$("input");
    await input.setValue("HB.0000-0000-0000-0000");
    await press(await box.$("button=Use code"));
    await browser.waitUntil(async () => /does not know this code/.test(await box.getText()), { timeout: 60000 });
    await input.setValue(code.toLowerCase());
    await press(await box.$("button=Use code"));
    await browser.waitUntil(async () => /Thank you for your purchase/.test(await box.getText()), { timeout: 60000 });
    await snap("player-paid-got");
    assert.equal(await gems(), before + 500);
    // The addon came with the game.
    assert.ok(fs.existsSync(path.join(playerRoot, "purchases", "data", "plugins", "cardforge.purchases")));
  });

  it("takes the goods back when the seller cancels the sale", async () => {
    const before = await gems();
    const [sale] = (await askStore(store.admin, "list", { game, find: code })).sales;
    assert.equal(sale.used, 1);
    await askStore(store.admin, "cancel", { order: sale.id });
    const r = await invoke("ask_about_purchases", {});
    assert.deepEqual(r.ok?.map((p) => [p.item, p.cancelled]), [["royal/gems", true]], JSON.stringify(r.err));
    assert.equal(await gems(), before - 500);
    assert.deepEqual((await invoke("ask_about_purchases", {})).ok, []);
  });
});
