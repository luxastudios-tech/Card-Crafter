// The set planner in the real app: slots that fill with the project's cards, and
// a new card that starts with what a slot asks for.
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

describe("set planner", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Plan Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Plan Game");
  });

  it("plans a set, fills it with the cards and makes a missing one", async () => {
    await nav("Set planner");
    await heading("Set planner");
    await (await $("button=New plan")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("First set");
    await (await $("button=Create plan")).click();
    await (await $("button=Add many slots…")).click();
    const dialog = await $('[role="dialog"]');
    await (await dialog.$('//label[starts-with(normalize-space(.), "Common")]/input')).setValue("4");
    await (await dialog.$("button=Add slots")).click();
    await dialog.waitForExist({ reverse: true });
    const rows = () => $$('table[aria-label="Slots"] tbody tr');
    const setup = await invoke("get_setup");
    await browser.waitUntil(async () => (await rows()).length === setup.elements.length);
    await (await $('select[aria-label="Card type of slot 1"]')).selectByVisibleText("Unit");
    await browser.waitUntil(async () => ((await invoke("studio_document", { key: "set_plans" }))?.[0]?.slots.length ?? 0) === setup.elements.length, { timeoutMsg: "the plan is saved" });
    await browser.pause(400);
    await snap("set-planner");

    // A slot of its own that no card fills yet.
    await (await $("button=Add a slot")).click();
    const n = setup.elements.length + 1;
    await (await $(`select[aria-label="Card type of slot ${n}"]`)).selectByVisibleText("Land");
    await (await $(`select[aria-label="Element of slot ${n}"]`)).selectByVisibleText(setup.elements[0].name);
    await (await $(`select[aria-label="Rarity of slot ${n}"]`)).selectByVisibleText("Common");
    await (await $(`button[aria-label="Make a card for slot ${n}"]`)).click();
    await heading("New card");
    await (await $('//label[starts-with(normalize-space(.), "Name")]/input')).setValue("Planned Land");
    await untilFresh(async () => (await $('form button[type="submit"]')).click(), "save the card");
    await heading("Planned Land");
    const made = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Planned Land");
    assert.deepEqual(made.values.element, [setup.elements[0].id]);
    // The plan is still there with every slot.
    await nav("Set planner");
    await browser.waitUntil(async () => (await rows()).length === n);
  });
});
