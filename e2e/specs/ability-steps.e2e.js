// Dice, repeats, "later" and remembered choices: built in the card editor,
// saved, then played on the test bench.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const FLAME_IMP = "Flame Imp";
const dev = { type: "developer" };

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
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
async function press(el) {
  await el.waitForExist();
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
}
/** Set the nth control with this label in the open ability, the way React listens for it.
 * On a busy computer the driver can run this while the page is still being drawn, and React
 * then doesn't hear it and puts the old value back. So it reads the value again afterwards. */
async function set(label, value, n = 0) {
  assert.equal(await control(label, value, n, true), "ok");
  for (let again = 0; ; again++) {
    await browser.pause(60);
    const now = await control(label, value, n, false);
    if (now === "ok") return;
    assert.ok(again < 5, now);
    await control(label, value, n, true);
  }
}
const control = (label, value, n, write) =>
  browser.execute(
    (label, value, n, write) => {
      const all = [...document.querySelectorAll(".ability-form select, .ability-form input:not([type=checkbox])")].filter((e) => {
        const text = e.getAttribute("aria-label") ?? [...(e.closest("label")?.childNodes ?? [])].filter((x) => x.nodeType === 3).map((x) => x.textContent).join("");
        return text.trim() === label;
      });
      const el = all[n];
      // A choice can take its own control away; setting it said "ok" before that.
      if (!el) return write ? `no "${label}" number ${n}` : "ok";
      if (!write) return el.value === value ? "ok" : `"${label}" is "${el.value}" instead of "${value}"`;
      if (el.tagName === "SELECT" && ![...el.options].some((o) => o.value === value)) return `"${label}" has no ${value}: ${[...el.options].map((o) => o.value)}`;
      const proto = el.tagName === "SELECT" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, "value").set.call(el, value);
      el.dispatchEvent(new Event(el.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
      return "ok";
    },
    label,
    value,
    n,
    write,
  );
const addStep = async (n) => press((await $(".ability-form").$$("button=Add step"))[n]);
const view = async () => (await invoke("test_match_view", { viewer: dev })).ok.view;
const command = async (player, cmd) => {
  const r = await invoke("test_match_command", { player, command: cmd, viewer: dev });
  assert.ok(r.ok, JSON.stringify(r.err));
  assert.ok(!r.ok.error, r.ok.error);
  return r.ok.view;
};

describe("Homebrew dice, repeats, later and remembered choices", () => {
  let card;
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("builds the steps in the card editor and saves them", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Dice Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Dice Game");
    await nav("Cards");
    await heading("Cards");
    card = (await invoke("list_cards", { query: {} })).ok.find((c) => c.name === FLAME_IMP);
    assert.ok(card, "the demo has a Flame Imp");
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), card.id);
    await press(await $('button[role="tab"]=Card configuration'));
    await press(await $("button=Add ability"));

    await set("Name (optional)", "Lucky draw");
    await set("Trigger", "activated");
    // Remember an element, roll a die, repeat that many times: draw, and draw again next turn.
    await addStep(0);
    await set("Step", "remember");
    await set("Remember", "element");
    await set("Remember it as", "color");
    await addStep(0);
    await set("Step", "rollDice", 1);
    await set("Sides", "4");
    await addStep(0);
    await set("Step", "repeat", 2);
    await set("Times comes from", "result");
    await addStep(0);
    await set("Effect", "cardforge.draw");
    await snap("ability-steps-editor");
    await addStep(1);
    await set("Step", "later", 4);
    await addStep(1);
    await set("Effect", "cardforge.draw", 1);
    await (await $(".ability-form")).scrollIntoView({ block: "end" });
    await snap("ability-steps-editor-end");

    await press(await $("button=Save"));
    let saved;
    await browser.waitUntil(
      async () => {
        saved = (await invoke("get_card", { id: card.id })).ok;
        return JSON.stringify(saved).includes("Lucky draw");
      },
      { timeoutMsg: "the card is saved with the ability" },
    );
    const ability = Object.values(saved.values)
      .flatMap((v) => (Array.isArray(v) ? v : []))
      .find((a) => a.name === "Lucky draw");
    assert.deepEqual(ability.steps.map((s) => s.do), ["remember", "rollDice", "repeat", "later"]);
    assert.deepEqual(ability.steps[2].times, { $result: ability.steps[1].key });
  });

  it("plays them on the test bench", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('input[aria-label="Seed"]')).setValue("7");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await press(await $("button=Start match"));
    await (await $('section[aria-label="Player 1"]')).waitForDisplayed();
    let v = await view();
    const cards = (p) => v.zones.filter((z) => z.owner === p).flatMap((z) => z.cards ?? []);
    const imp = cards(0).find((c) => c.name === FLAME_IMP);
    const hand = (p) => v.zones.find((z) => z.zone === "hand" && z.owner === p).count;
    while (v.phase.name !== "Main") v = await command(0, { type: "nextPhase" });
    v = await command(0, { type: "moveCard", instance: imp.instance, zone: "field", owner: 0 });
    const before = hand(0);
    const id = cards(0)
      .find((c) => c.instance === imp.instance)
      .activated.find((a) => a.name === "Lucky draw").id;
    v = await command(0, { type: "activate", instance: imp.instance, ability: id });
    assert.equal(v.choice?.options.length > 1, true, "asks for an element");
    v = await command(0, { type: "choose", options: [0] });

    const log = v.log.map((l) => l.text).join("\n");
    const rolled = Number(/rolled a 4-sided die: (\d)/.exec(log)?.[1]);
    assert.ok(rolled >= 1 && rolled <= 4, log);
    assert.equal(hand(0) - before, rolled, "one card for each time");
    assert.equal(v.later.length, 1);
    assert.equal(cards(0).find((c) => c.instance === imp.instance).memory[0].key, "color");

    // The screen shows what waits and what the card remembers.
    await press(await $("button=See as Player 1"));
    await press(await $("button=See everything"));
    await press(await $("summary*=Waiting to happen (1)"));
    await (await $("li*=at the start of Player 1's next turn")).waitForDisplayed();
    await press(await $(`button[aria-label="${FLAME_IMP} (#${imp.instance})"]`));
    await (await $("span.badge*=color:")).waitForDisplayed();
    await snap("ability-steps-bench");

    v = await command(0, { type: "endTurn" });
    for (let i = 0; i < 6 && v.activePlayer === 0; i++) v = await command(0, { type: "nextPhase" });
    v = await command(1, { type: "endTurn" });
    for (let i = 0; i < 6 && v.activePlayer === 1; i++) v = await command(1, { type: "nextPhase" });
    assert.equal(v.later ?? null, null, "it happened");
  });
});
