// Responding: turning it on in Rules, a Response-speed card type, and the
// Respond panel on the test bench with Pass for each player.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";


// Rules sections start collapsed: open one by its id.
async function openRulesSection(id) {
  const head = await $(`[data-section="${id}"] > button`);
  await head.waitForExist();
  if ((await head.getAttribute("aria-expanded")) !== "true") await head.click();
}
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
const FLAME_IMP = "cf0de007-0000-4000-8000-000000000009";
// Click through anything that briefly covers an element (toasts).
const press = async (el) => {
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
};
const respond = () => $('[role="region"][aria-label="Respond"]');
// Pass for whoever holds priority until `done` is true.
async function passUntil(done, what) {
  for (let i = 0; i < 12; i++) {
    if (await done()) return;
    const panel = await respond();
    if (await panel.isExisting()) await press(await panel.$("button=Pass"));
    await browser.pause(150);
  }
  assert.ok(await done(), what);
}

describe("CardForge responding", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("turns responding on in Rules and makes Spells Response speed", async () => {
    await heading("Welcome to CardForge");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    // The dialog can re-render as it opens; look its parts up fresh each time.
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Respond Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Respond Game");
    await nav("Game setup");
    await heading("Game setup");
    await press(await $('button[role="tab"]=Rules'));
    await openRulesSection("turns");
    await press(await (await $("label*=Players may respond")).$("input"));
    await press(await (await $("label*=Skip players who have nothing")).$("input"));
    await press(await $('input[aria-label="Respond before End ends"]'));
    await press(await $("button=Save rules"));
    await browser.waitUntil(async () => {
      const r = await invoke("get_setup", {});
      return r.ok?.rules?.turn?.responses?.enabled === true;
    }, { timeoutMsg: "rules saved with responding on" });
    const r = await invoke("get_setup", {});
    assert.equal(r.ok.rules.turn.responses.autoPass, false);
    assert.equal(r.ok.rules.phases.find((p) => p.id === "end").responseWindow, true);
    await (await $("legend=Responding")).scrollIntoView();
    await snap("responses-rules");

    await press(await $('button[role="tab"]*=Card types'));
    await press(await (await $('ul[aria-label="Card types list"]')).$("strong=Spell"));
    const speed = await $('select[aria-label="Speed"]');
    await speed.scrollIntoView({ block: "center" });
    // Set the value the way React listens for it (a covering toast can block a real click).
    await browser.execute((el) => {
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(el, "response");
      el.dispatchEvent(new Event("change", { bubbles: true }));
    }, speed);
    await press(await (await $(".editor-panel form")).$("button=Save"));
    await browser.waitUntil(async () => {
      const s = await invoke("get_setup", {});
      return s.ok.cardTypes.find((t) => t.name === "Spell")?.data.speed === "response";
    }, { timeoutMsg: "Spell saved as Response speed" });
    await (await $('select[aria-label="Speed"]')).scrollIntoView();
    await snap("responses-card-type");
  });

  it("asks Player 2, then Player 1, before Flame Imp's ability resolves", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    for (let i = 0; i < 2; i++) await press(await $("button=Next phase"));
    await browser.waitUntil(async () => (await $("h1=Test bench").$("..").getText()).includes("Main"), { timeoutMsg: "Main phase" });
    await press(await $('button[aria-label="Raise Fire pool of Player 1"]'));
    await browser.waitUntil(async () => (await (await $('strong[aria-label="Fire pool of Player 1"]')).getText()) === "1", { timeoutMsg: "Fire added" });
    const v = await invoke("test_match_view", { viewer: { type: "developer" } });
    const imp = v.ok.view.zones.filter((z) => z.owner === 0).flatMap((z) => z.cards ?? []).find((c) => c.cardId === FLAME_IMP);
    assert.ok(imp, "a Flame Imp is in Player 1's cards");
    await invoke("test_match_command", { player: 0, command: { type: "moveCard", instance: imp.instance, zone: "hand", owner: 0 }, viewer: { type: "developer" } });
    await press(await $("button=See as Player 1"));
    await press(await $("button=See everything"));
    await press(await $(`button[aria-label="Flame Imp (#${imp.instance})"]`));
    await press(await (await $('aside[aria-label="Card details"]')).$("button=Play"));

    const panel = await $('[role="region"][aria-label="Respond"]');
    await panel.waitForDisplayed();
    assert.match(await panel.getText(), /Player 2 may respond to/);
    assert.equal(await (await $('strong[aria-label="Health of Player 2"]')).getText(), "20", "nothing resolved yet");
    await (await respond()).scrollIntoView({ block: "start" });
    await snap("responses-bench-respond");
    await press(await panel.$("button=Pass"));
    await browser.waitUntil(async () => /Player 1 may respond/.test(await (await respond()).getText()), { timeoutMsg: "Player 1 is asked next" });
    // Flame Imp has two "when played" abilities; each gets its own round of passing.
    await passUntil(async () => (await (await $('strong[aria-label="Health of Player 2"]')).getText()) === "19", "Flame Imp dealt 1 damage after everyone passed");
    assert.equal(await (await respond()).isExisting(), false, "nothing left to respond to");
    await (await $("ol.bench-log")).$("li*=Player 2 passed.").waitForDisplayed();
    await snap("responses-bench-resolved");
  });

  it("offers a window at the end of the End phase", async () => {
    await press(await $("button=End turn"));
    const panel = await respond();
    await panel.waitForDisplayed();
    assert.match(await panel.getText(), /Player 2 may respond to the end of the End phase/);
    await (await respond()).scrollIntoView({ block: "start" });
    await snap("responses-bench-end-phase");
    await passUntil(async () => (await $("h1=Test bench").$("..").getText()).includes("Turn 2"), "the turn ended after both passed");
  });
});
