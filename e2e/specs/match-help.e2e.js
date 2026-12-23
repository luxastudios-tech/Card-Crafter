// Help and testing tools around a match: highlights, arrows, explained
// numbers and keywords, the coach, and playtest notes that survive the match.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
};
const nav = (label) =>
  browser.waitUntil(
    async () => {
      try {
        await press(await $(`nav[aria-label="Main"]`).$(`a=${label}`));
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
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const dev = { type: "developer" };
const state = async () => (await invoke("test_match_view", { viewer: dev })).ok;
async function send(player, command) {
  const r = await invoke("test_match_command", { player, command, viewer: dev });
  assert.ok(r.ok && !r.ok.error, JSON.stringify(r.err ?? r.ok.error));
  return r.ok;
}
const all = (v) => v.view.zones.flatMap((z) => (z.cards ?? []).map((c) => ({ ...c, zone: z.zone })));
async function put(player, name, zone) {
  const c = all(await state()).find((x) => x.owner === player && x.name === name && ["deck", "hand"].includes(x.zone));
  assert.ok(c, `${name} in the deck or hand of Player ${player + 1}`);
  await send(player, { type: "moveCard", instance: c.instance, zone, owner: null, position: "top" });
  return c.instance;
}
const card = (i) => $(`[data-instance="${i}"]`);

describe("Homebrew match help", () => {
  let imp;
  let warden;

  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("marks what can be played and explains keywords and numbers", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Help Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Help Game");
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    for (let i = 0; i < 6; i++) {
      const s = await state();
      if (s.view.mulligan === undefined) break;
      await send(s.view.mulligan, { type: "choose", options: [0] });
    }
    for (let i = 0; i < 6 && (await state()).view.phase.id !== "main"; i++) await send(0, { type: "nextPhase" });
    imp = await put(0, "Ember Scout", "field");
    warden = await put(1, "Moss Golem", "field");
    await put(1, "Pebble Golem", "field");
    await send(0, { type: "setValue", instance: imp, field: "attack", value: 3 });
    await browser.refresh();
    await heading("Test bench");
    await (await card(imp)).waitForDisplayed();
    const lit = await browser.execute(() => [...document.querySelectorAll(".can-act")].map((e) => Number(e.dataset.instance)));
    const hints = (await state()).hints;
    assert.deepEqual([...new Set(lit)].sort(), [...new Set([...hints.play, ...hints.activate].map((x) => x.instance))].sort());
    assert.ok(lit.includes(imp), "a Unit that can attack is marked");
    await (await card(imp)).scrollIntoView({ block: "center" });
    await (await card(imp)).moveTo();
    const help = await $(".card-help");
    await help.waitForDisplayed();
    const text = await help.getProperty("textContent");
    assert.match(text, /Attack 3/);
    assert.match(text, /1 printed/);
    assert.match(text, /Swift/);
    await browser.pause(400);
    await snap("match-help-card");
  });

  it("draws an arrow from an attack to what it hits", async () => {
    await press(await card(imp));
    const attack = await $('aside[aria-label="Card details"]').$("button.can-use");
    await attack.waitForDisplayed();
    await snap("match-help-inspector");
    // Watch for arrows from before the click: they show for a moment only.
    await browser.execute(() => {
      window.__arrows = new Set();
      new MutationObserver(() => document.querySelectorAll("[data-arrow]").forEach((a) => window.__arrows.add(a.dataset.arrow))).observe(document.body, { childList: true, subtree: true });
    });
    await press(attack);
    await browser.pause(300);
    if ((await state()).view.choice) {
      await press(await $('[role="region"][aria-label="Choice"]').$("input"));
      await browser.pause(200);
      await snap("match-help-arrow-pick");
      await press(await $('[role="region"][aria-label="Choice"]').$("button=Confirm"));
      await browser.pause(300);
    }
    await snap("match-help-arrow");
    const seen = await browser.execute(() => [...window.__arrows]);
    assert.ok(seen.some((a) => a.startsWith(`target:c${imp}>`)), `an arrow from the attacker (${seen})`);
  });

  it("suggests a move", async () => {
    await press(await $("button=Suggest a move"));
    const tip = await $('[aria-label="Suggested move"]');
    await tip.waitForDisplayed({ timeout: 30000 });
    await snap("match-help-coach");
    const before = (await state()).commands;
    await press(await tip.$("button=Do it"));
    await browser.waitUntil(async () => (await state()).commands === before + 1, { timeoutMsg: "the suggested move was played" });
  });

  it("pins a note that can be jumped back to, also after the match", async () => {
    const step = (await state()).tools.history.length;
    await browser.keys("n");
    const box = await $("form.match-note-form textarea");
    await box.waitForDisplayed();
    await box.setValue("The Golem blocks too much");
    await snap("match-help-note");
    await press(await $("button=Save note"));
    await box.waitForExist({ reverse: true });
    await press(await $("button=End turn"));
    await browser.waitUntil(async () => (await state()).tools.history.length > step);
    const list = await $('section[aria-label="Playtest notes"]');
    await press(await list.$("button*=Turn"));
    await (await $('[role="region"][aria-label="Looking back"]')).waitForDisplayed();
    assert.match(await (await $('[role="region"][aria-label="Looking back"]')).getText(), new RegExp(`step ${step} of`));
    await snap("match-help-notes");
    await press(await $("button=Back to now"));
    await press(await $("button=New match"));
    const replays = await $('ul[aria-label="Saved replays"]');
    await replays.waitForDisplayed();
    assert.match(await replays.getText(), /1 note/);
    await press(await replays.$('button[aria-label$="on the bench"]'));
    await (await $('section[aria-label="Playtest notes"]')).waitForDisplayed();
    assert.match(await (await $('section[aria-label="Playtest notes"]')).getText(), /The Golem blocks too much/);
  });
});
