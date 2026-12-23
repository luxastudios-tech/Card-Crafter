// Named checkpoints in the real app: a moment is kept, cards change and go,
// and only the ticked ones are put back.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
// Retries a step that can hit an element React has just re-created.
const untilFresh = (step, timeoutMsg) =>
  browser.waitUntil(
    async () => {
      try {
        return (await step()) !== false;
      } catch (e) {
        if (/stale|not found|not interactable/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeoutMsg },
  );
const nav = (label) => untilFresh(async () => (await $(`nav[aria-label="Main"]`).$(`a=${label}`)).click(), `navigate to ${label}`);
async function heading(text) {
  const h = await $(`h1=${text}`);
  await h.waitForDisplayed();
  return h;
}
const invoke = async (cmd, args = {}) => {
  const r = await browser.executeAsync((cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((ok) => done({ ok }), (err) => done({ err })), cmd, args);
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
};

describe("checkpoints", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Checkpoint Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Checkpoint Game");
  });

  it("keeps a moment, shows what changed and puts back one card", async () => {
    await nav("Cards");
    await heading("Cards");
    await (await $("button=Checkpoints…")).click();
    let dialog = await $('[role="dialog"][aria-label="Checkpoints"]');
    await dialog.waitForDisplayed();
    await (await dialog.$('input[placeholder="Before the Fire rework"]')).setValue("Before the Fire rework");
    await (await dialog.$("button=Make checkpoint")).click();
    await browser.waitUntil(async () => /Kept \d+ cards/.test(await dialog.getText()), { timeout: 15000, timeoutMsg: "the checkpoint is made" });
    await (await dialog.$("button=Close")).click();

    const all = await invoke("list_cards", { query: {} });
    const [scout, kindle, golem] = ["Ember Scout", "Kindle", "Iron Golem"].map((n) => all.find((c) => c.name === n));
    await browser.pause(1100);
    for (const [c, name] of [[scout, "Ember Captain"], [kindle, "Big Kindle"]]) await invoke("save_card", { card: { id: c.id, cardTypeId: c.cardTypeId, name, values: c.values, templateId: c.templateId ?? null, layout: c.layout } });
    await invoke("trash_cards", { ids: [golem.id] });
    await invoke("delete_cards_forever", { ids: [golem.id], confirmed: true });

    await (await $("button=Checkpoints…")).click();
    dialog = await $('[role="dialog"][aria-label="Checkpoints"]');
    const rows = await dialog.$('[aria-label="Cards that changed"]');
    await rows.waitForDisplayed({ timeout: 15000 });
    assert.equal((await rows.$$("li").length), 3);
    await (await rows.$("button=Ember Scout")).click();
    await (await rows.$('input[aria-label="Put back Ember Scout"]')).click();
    await (await rows.$('input[aria-label="Put back Iron Golem"]')).click();
    await browser.pause(500);
    await snap("checkpoints");
    await (await dialog.$("button=Put back 2 cards")).click();
    await browser.waitUntil(async () => (await dialog.getText()).includes("Put back 2 cards from"), { timeout: 15000, timeoutMsg: "two cards go back" });
    const names = (await invoke("list_cards", { query: {} })).map((c) => c.name);
    assert.ok(names.includes("Ember Scout") && names.includes("Iron Golem") && names.includes("Big Kindle"));
    assert.ok(!names.includes("Ember Captain") && !names.includes("Kindle"));
    await (await dialog.$("button=Close")).click();
  });
});
