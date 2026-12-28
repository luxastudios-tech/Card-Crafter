// Live updates in Homebrew Player, against a web server on this computer:
// the question, "Connecting to server", news, a switched shop item, a
// changed file that is refused, an update that is installed, and playing on
// when nothing answers.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { serveFolder } from "../../files.js";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(400);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.waitForExist({ timeout: 30000 });
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
};
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const text = () => $("main").getText();
const says = (what, timeout = 30000) => browser.waitUntil(async () => what.test(await text()), { timeout, timeoutMsg: `the page says ${what}` });
const id = "demo.five-realms";
const root = path.join(process.env.E2E_PLAYER_ROOT, "updates");

describe("Live updates in Homebrew Player", () => {
  let site;
  before(async () => {
    await browser.setWindowSize(1400, 1000);
    // The newer version is online, but one of its files was changed.
    const broken = path.join(root, "broken");
    fs.cpSync(path.join(root, "next", "upload"), broken, { recursive: true });
    const part = path.join(broken, fs.readdirSync(broken).find((f) => f.endsWith(".bin")));
    const bytes = fs.readFileSync(part);
    bytes[Math.floor(bytes.length / 2)] ^= 1;
    fs.writeFileSync(part, bytes);
    site = await serveFolder(broken, 47391);
    site.slow = 1500;
  });
  after(() => site?.stop());

  it("asks before it looks online", async () => {
    await says(/Get updates for Five Realms\?/, 60000);
    assert.match(await text(), /127\.0\.0\.1/);
    assert.deepEqual(site.asked, []);
    await snap("95-updates-question");
  });

  it("connects, and offers the new version", async () => {
    await press(await $("button=Yes, look for updates"));
    await says(/Connecting to server/);
    await snap("96-updates-connecting");
    await says(/Version 1\.1\.0 is out\. You have 1\.0\.0/);
    assert.deepEqual(site.asked, ["homebrew-live.json"]);
    await snap("97-updates-offer");
  });

  it("refuses a file that was changed on the way", async () => {
    site.slow = 0;
    await press(await $("button*=Update now"));
    await says(/did not arrive as its publisher made it/);
    assert.equal((await invoke("library_games")).ok[0].version, "1.0.0");
  });

  it("shows news and what the creator switched off", async () => {
    await press(await $("button=Play this version"));
    await says(/Greetings from the Five Realms/);
    await snap("98-updates-news");
    await press(await $('section[aria-label="News"]').$("button=Close"));
    const shops = (await invoke("get_setup")).ok.rules.campaigns.shops;
    const items = shops.find((s) => s.id === "market").items;
    assert.equal(items.find((i) => i.id === "card0").dates.until, "2000-01-01");
    assert.equal(items.find((i) => i.id === "card1").dates, undefined);
    const bought = await invoke("single_shop", { shop: "market", item: "card0" });
    assert.ok(bought.err, "what is switched off is not sold");
  });

  it("installs the whole update and opens it", async () => {
    site.folder = path.join(root, "next", "upload");
    await press(await $('div[aria-label="Game sections"]').$("button=Updates"));
    await press(await $("button*=Update now"));
    await browser.waitUntil(async () => (await invoke("current_game")).ok?.game.version === "1.1.0", { timeout: 60000, timeoutMsg: "updated" });
    await says(/1\.1\.0 · by CardForge Demo/);
    assert.doesNotMatch(await text(), /Greetings from the Five Realms/);
    const live = (await invoke("live_status", { id })).ok;
    assert.equal(live.update, null);
  });

  it("looks again when a shop opens and before an online match", async () => {
    // Nothing is fetched twice within 20 seconds.
    await browser.pause(21000);
    const n = site.asked.length;
    await invoke("live_shop_opens");
    assert.equal(site.asked.length, n + 1);
    await browser.pause(21000);
    const deck = (await invoke("list_decks")).ok[0].id;
    const r = await invoke("online_host", { deckId: deck, secondaryId: null, lobby: { name: "Ann", onLan: false, timeLimit: null, wait: 60 } });
    assert.equal(site.asked.length, n + 2);
    assert.ok(!r.err || !/version|damaged/.test(JSON.stringify(r.err)), JSON.stringify(r.err));
    await invoke("online_leave");
  });

  it("opens the game when nothing answers", async () => {
    await site.stop();
    await browser.pause(21000);
    await browser.refresh();
    await says(/server did not answer\. You can play as usual/);
    assert.match(await text(), /Five Realms/);
    await snap("99-updates-offline");
  });
});
