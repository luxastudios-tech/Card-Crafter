// Two copies of Homebrew Player, each with a player and data of its own, play
// over a real connection. Ann hosts the game her copy carries; Ben has no
// games, gets this one from Ann with the invite code, and joins.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { remote } from "webdriverio";
import { startDriver } from "../../driver.js";
import { agree } from "../../terms.js";

const APP = process.env.CARDFORGE_PLAYER_APP ?? path.resolve(import.meta.dirname, "..", "..", "..", "target", "debug", process.platform === "win32" ? "cardforge-player.exe" : "cardforge-player");
const PORT = 4454;
let driver;
let ben;
/** The cards Ann and Ben have as their pictures. */
const pictures = [];

async function snap(who, name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500); // let WebKit paint before the screenshot
  fs.mkdirSync(dir, { recursive: true });
  await who.saveScreenshot(path.join(dir, `${name}.png`));
}
const settle = (who) => who.executeAsync((done) => setTimeout(done, 0));
// The page may draw a button anew between finding and pressing it.
const fresh = async (f) => {
  for (let tries = 0; ; tries++) {
    try {
      return await f();
    } catch (e) {
      if (tries === 4 || !/stale/i.test(String(e))) throw e;
    }
  }
};
const there = (who, selector, options) => fresh(async () => (await who.$(selector)).waitForExist(options));
const press = (who, selector) =>
  fresh(async () => {
    const el = await who.$(selector);
    await el.waitForEnabled({ timeout: 30000 });
    await settle(who);
    await who.execute((e) => e.click(), el);
  });
const type = async (who, selector, value) => {
  const el = await who.$(selector);
  await el.waitForExist({ timeout: 60000 });
  await settle(who);
  await who.execute(
    (el, value) => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    el,
    value,
  );
};
const invoke = (who, cmd, args = {}) =>
  who.executeAsync((cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })), cmd, args);
/** Give the player at `who` a card of the open game as their picture; answers its id. */
const wear = async (who, name, nth) => {
  const card = (await invoke(who, "list_cards", { query: {} })).ok[nth].id;
  assert.equal((await invoke(who, "save_profile", { profile: { name, avatarCardId: card } })).ok?.avatarCardId, card);
  return card;
};
const table = async (who) => (await invoke(who, "online_state")).ok.table;

describe("Homebrew Player online", () => {
  before(async () => {
    await browser.setWindowSize(1400, 1000);
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "cardforge-player-ben-"));
    fs.mkdirSync(path.join(root, "nothing"));
    const env = { ...process.env, CARDFORGE_PLAYER_DATA_ROOT: root, CARDFORGE_PLAYER_BUNDLE_DIR: path.join(root, "nothing"), XDG_DATA_HOME: path.join(root, "xdg") };
    driver = startDriver(["--port", String(PORT), "--native-port", String(PORT + 1)], { stdio: "inherit", env });
    await browser.pause(1500);
    ben = await remote({ hostname: "127.0.0.1", port: PORT, logLevel: "warn", capabilities: { "tauri:options": { application: APP } } });
    await ben.setWindowSize(1400, 1000);
    await there(ben, "h1", { timeout: 60000 });
    assert.equal(await agree(ben), "Before you play");
    // Tests contact no server on the internet.
    for (const who of [browser, ben]) assert.deepEqual((await invoke(who, "online_set_relay", { relay: { kind: "off" } })).ok, { kind: "off" });
  });
  after(async () => {
    await ben?.deleteSession().catch(() => undefined);
    await driver?.stop();
  });

  it("opens a lobby with an invite code", async () => {
    await (await $("h1=Five Realms")).waitForDisplayed({ timeout: 30000 });
    pictures[0] = await wear(browser, "Ann", 0);
    await press(browser, "button=Play online");
    await type(browser, ".online-name input", "Ann");
    await snap(browser, "online-start");
    await press(browser, "button=Open a lobby");
    await (await $('textarea[aria-label="Your invite code"]')).waitForExist({ timeout: 30000 });
    await snap(browser, "online-lobby");
  });

  it("gets the game from the host and joins", async () => {
    const code = await (await $('textarea[aria-label="Your invite code"]')).getValue();
    assert.match(code, /^HB2-/);
    await press(ben, "button=Join a match…");
    // The lobby shows by itself on the same network, and the code leads there too.
    await there(ben, "//ul[@aria-label='Lobbies on your network']//b[text()='Ann']", { timeout: 60000 });
    await type(ben, 'input[aria-label="Invite code"]', code);
    await press(ben, "form.online-row button");
    const card = await ben.$('[aria-label="The host\'s game"]');
    await card.waitForExist({ timeout: 30000 });
    assert.match(await card.getText(), /Ann plays Five Realms 1\.0\.0.*You don't have this game/s);
    await snap(ben, "online-other-game");
    await press(ben, "button*=Get it from Ann");
    await there(ben, "p*=Published by", { timeout: 60000 });
    await snap(ben, "online-install");
    // Installing checks every effect of the game, which takes a debug build about
    // four seconds, so what comes after has to be waited for.
    await press(ben, "button=Install");
    // Its creator's terms come before the game, and the way to Ann is kept.
    await there(ben, "h1=Five Realms", { timeout: 60000 });
    assert.ok((await invoke(ben, "open_game", { id: "demo.five-realms" })).err, "no game without its creator's terms");
    assert.equal(await agree(ben), "Five Realms");
    // The game opens. Ann has to know who comes, then only a deck is missing.
    await type(ben, ".online-name input", "Ben");
    pictures[1] = await wear(ben, "Ben", 1);
    await press(ben, "button=Join the lobby");
    await there(ben, "h3=Ann's lobby", { timeout: 30000 });
    await there(ben, "[aria-label=\"Ann's picture\"]", { timeout: 30000 });
    await there(browser, "[aria-label=\"Ben's picture\"]", { timeout: 30000 });
    await snap(ben, "online-joined");
    await press(ben, "button*=Play with");
  });

  it("shows both the match, each with their own hand only", async () => {
    for (const who of [browser, ben]) await there(who, ".game-table", { timeout: 60000 });
    const [a, b] = [await table(browser), await table(ben)];
    assert.deepEqual([a.seat, b.seat], [0, 1]);
    assert.deepEqual(a.players, ["Ann", "Ben"]);
    // Both see both pictures.
    for (const [who, t] of [[browser, a], [ben, b]]) {
      assert.deepEqual(t.faces, pictures.map((avatarCardId) => ({ avatarCardId })));
      for (const p of [0, 1]) await there(who, `[data-player="${p}"] .front-avatar-card`, { timeout: 30000 });
    }
    for (const [t, own] of [[a, 0], [b, 1]]) {
      const hand = (p) => t.view.zones.find((z) => z.role === "hand" && z.owner === p);
      assert.ok(hand(own).cards.length > 0);
      assert.ok((hand(1 - own).cards ?? []).every((c) => c.hidden));
    }
    // No seed and no deck lists reach a screen.
    assert.equal(JSON.stringify(b).includes('"seed"'), false);
    await snap(browser, "online-match-host");
    await snap(ben, "online-match-guest");
  });

  it("plays turns through the buttons of whoever may act", async () => {
    const before = (await table(browser)).version;
    for (let i = 0; i < 12; i++) {
      const t = await table(browser);
      const who = [browser, ben][t.toAct];
      const name = ["Pass", "Next phase", "End turn"];
      const pressed = await browser.waitUntil(
        async () => {
          await settle(who);
          return who.execute((names) => {
            const b = [...document.querySelectorAll(".game-table button")].find((x) => !x.disabled && names.some((n) => x.textContent.trim() === n || x.getAttribute("aria-label") === n));
            if (!b) return false;
            b.click();
            return true;
          }, name);
        },
        { timeout: 20000, timeoutMsg: `player ${t.toAct} had nothing to press` },
      );
      assert.ok(pressed);
      await browser.waitUntil(async () => (await table(browser)).version > t.version && (await table(ben)).version > t.version, { timeout: 20000, timeoutMsg: "the match did not move on" });
    }
    assert.ok((await table(browser)).version >= before + 12);
    await snap(ben, "online-turns");
  });

  it("goes on after both left, first the guest and then the host", async () => {
    const leave = async (who) => {
      await press(who, "//button[normalize-space()='Leave the match']");
      await press(who, "[role=dialog] button.danger, [role=alertdialog] button.danger");
      await there(who, ".game-table", { reverse: true, timeout: 30000 });
    };
    const back = async (who) => {
      // Leaving leads to the page with the lobbies or, for some, to the game's own first page.
      const first = "button=Play online";
      const unfinished = '[aria-label="Unfinished match"]';
      const shown = async (selector) => (await who.$(selector)).isExisting();
      await who.waitUntil(async () => (await shown(unfinished)) || (await shown(first)), { timeout: 30000 });
      if (!(await shown(unfinished))) await press(who, first);
      await there(who, '[aria-label="Unfinished match"]', { timeout: 30000 });
      await snap(who, "online-unfinished");
      await press(who, "button=Go on");
      await there(who, ".game-table", { timeout: 60000 });
    };
    const { version } = await table(browser);
    await leave(ben);
    await there(browser, "//*[@role='status'][contains(., 'you can claim the win in')]", { timeout: 60000 });
    await snap(browser, "online-away");
    await back(ben);
    assert.equal((await table(ben)).version, version);
    await leave(browser);
    await there(ben, "//*[@role='status'][contains(., 'The match stopped')]", { timeout: 30000 });
    await snap(ben, "online-paused");
    // The host's app is not there for a while.
    await settle(ben);
    await press(ben, "//button[normalize-space()='Leave the match' or normalize-space()='Leave the table']");
    await back(browser);
    await back(ben);
    for (const who of [browser, ben]) assert.equal((await table(who)).version, version);
  });

  it("ends for both, checks the match and lets both leave", async () => {
    await settle(ben);
    await ben.execute(() => [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === "Concede").click());
    for (const who of [browser, ben]) {
      await there(who, "//*[contains(text(), 'it checks out')]", { timeout: 60000 });
      assert.equal((await table(who)).fair, true);
    }
    await snap(browser, "online-over");
    for (const who of [browser, ben]) {
      await press(who, "button=Leave the table");
      await there(who, ".game-table", { reverse: true });
      assert.equal(await table(who), null);
    }
  });
});
