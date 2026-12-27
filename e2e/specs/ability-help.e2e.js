// Help while making a card: rules text that writes itself, the ability
// checker, and trying an ability on a pretend board.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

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
async function call(cmd, args) {
  const r = await browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
}
async function press(el) {
  await el.waitForExist();
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
}
const effect = (id, target, params) => ({ do: "effect", effect: id, target, params });

describe("Homebrew help with abilities", () => {
  let card, text, abilities, health;
  const open = async (tab = true) => {
    await nav("Cards");
    await heading("Cards");
    await browser.execute((id) => (window.location.hash = `#/cards/${id}`), card.id);
    if (tab) await press(await $('button[role="tab"]=Card configuration'));
  };
  const saveWith = async (list) => {
    const now = await call("get_card", { id: card.id });
    await call("save_card", { card: { id: now.id, cardTypeId: now.cardTypeId, name: now.name, values: { ...now.values, [abilities]: list }, parkedValues: now.parkedValues } });
  };

  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("writes the rules text from the abilities, and keeps it right", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Helped Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Helped Game");
    const setup = await call("get_setup");
    card = (await call("list_cards", { query: {} })).find((c) => c.name === "Flame Imp");
    const type = setup.cardTypes.find((t) => t.id === card.cardTypeId);
    abilities = type.data.fields.find((f) => f.kind === "abilities").id;
    text = type.data.fields.find((f) => f.kind === "longText");
    health = type.data.fields.find((f) => /health/i.test(f.label)).id;
    await saveWith([{ id: "zap", name: "Zap", trigger: { event: "played" }, targets: [{ key: "t", filter: { owner: "opponent" } }], steps: [effect("cardforge.damage", "t", { amount: 1, field: health })] }]);

    await open();
    await press(await $(`input[aria-label="${text.label}: write it from the abilities"]`));
    const box = await $(`textarea[aria-label="${text.label}"]`);
    await browser.waitUntil(async () => /1 damage/.test(await box.getValue()), { timeoutMsg: "the text is written" });
    assert.equal(await box.isEnabled(), false);
    await snap("ability-help-1-text");
    await press(await $("button=Save"));
    await browser.waitUntil(async () => /1 damage/.test((await call("get_card", { id: card.id })).values[text.id] ?? ""), { timeoutMsg: "the text is saved" });
  });

  it("tries an ability on a pretend board", async () => {
    await press(await $("button*=Zap"));
    const panel = await $('section[aria-label="Try it here"]');
    await press(await panel.$("button=Try it here"));
    const choice = await panel.$('[aria-label="Choice"]');
    await choice.waitForDisplayed();
    const units = await choice.$$("label").map(async (l) => [l, await l.getText()]);
    assert.ok(units.length > 0);
    // A card with more than 1 Health, so that it stays.
    const [pick] = units.find(([, t]) => /Aurelius|Golem|Velira|Mage|Sentinel/.test(t)) ?? units[0];
    await press(await pick.$("input"));
    await press(await choice.$("button=Confirm"));
    const after = await panel.$('section[aria-label="After"]');
    await browser.waitUntil(async () => (await after.isExisting()) && /Health \d+ → \d+/i.test(await after.getText()), { timeoutMsg: "the board shows the damage" });
    assert.equal(await choice.isExisting(), false);
    await panel.scrollIntoView({ block: "center" });
    await snap("ability-help-2-try");
    // Nothing of it is a match.
    assert.equal(await call("test_match_view", { viewer: { type: "developer" } }), null);
  });

  it("points at an ability that can't work", async () => {
    await saveWith([{ id: "lost", name: "Lost", trigger: { event: "played" }, targets: [{ key: "t", filter: { owner: "opponent", tag: "Nobody has this" } }], steps: [effect("cardforge.damage", "t", { amount: 1, field: health })] }]);
    await nav("Effects");
    await heading("Effects");
    const list = await $('ul[aria-label="What the checker found"]');
    await list.waitForDisplayed();
    assert.match(await list.getText(), /Flame Imp[\s\S]*Lost/);
    await list.scrollIntoView({ block: "center" });
    await snap("ability-help-3-checker");
    await press(await list.$("a=Flame Imp"));
    // The card editor draws itself anew while it loads, and WebKit then loses
    // the element between finding and naming it. Look again until it stays.
    let hint;
    await browser.waitUntil(
      async () => {
        try {
          hint = await $('ul[aria-label="Ability checker"]');
          return await hint.isDisplayed();
        } catch (e) {
          if (/stale element/i.test(e.message)) return false;
          throw e;
        }
      },
      { timeoutMsg: "the hint shows" },
    );
    await snap("ability-help-4-hint");
    await press(await hint.$("button=It's fine"));
    await browser.waitUntil(async () => !(await hint.isExisting()), { timeoutMsg: "the hint is gone" });
  });
});
