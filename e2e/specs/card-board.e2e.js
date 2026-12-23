// The status board in the real app: drag a card to a column, change the
// columns, and find cards by status.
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

describe("status board", () => {
  let scout;
  const column = (name) => $(`section[aria-label="${name}"]`);
  const inColumn = (name) => browser.execute((n) => [...document.querySelectorAll(`section[aria-label="${n}"] .board-name`)].map((b) => b.textContent), name);
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Board Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Board Game");
    scout = (await invoke("list_cards", { query: {} })).find((c) => c.name === "Ember Scout");
  });

  it("drags a card to another column", async () => {
    await nav("Cards");
    await heading("Cards");
    await (await $("button=Board")).click();
    await (await column("Needs art")).waitForDisplayed();
    const tile = await (await column("No status")).$("button=Ember Scout");
    await tile.waitForDisplayed();
    await tile.scrollIntoView({ block: "center" });
    const from = await browser.execute((e) => (({ x, y }) => ({ x, y }))(e.getBoundingClientRect()), tile);
    const to = await browser.execute((e) => (({ x, y }) => ({ x, y }))(e.getBoundingClientRect()), await column("Needs art"));
    await browser
      .action("pointer")
      .move({ x: Math.round(from.x) + 10, y: Math.round(from.y) + 6 })
      .down()
      .move({ x: Math.round(to.x) + 40, y: Math.round(to.y) + 90, duration: 200 })
      .up()
      .perform();
    await browser.waitUntil(async () => (await inColumn("Needs art")).includes("Ember Scout"), { timeoutMsg: "the card moved" });
    assert.equal((await invoke("card_notes"))[scout.id].status, "needs_art");
    await heading("Cards");
    // The menu on a card does the same.
    const other = (await inColumn("No status"))[0];
    await (await $(`select[aria-label="Status of ${other}"]`)).selectByVisibleText("Testing");
    await browser.waitUntil(async () => (await inColumn("Testing")).length === 1);
    await browser.pause(400);
    await snap("card-board");
  });

  it("changes the columns and filters by status", async () => {
    await (await $("button=Edit columns…")).click();
    const dialog = await $('[role="dialog"]');
    await (await dialog.$('button[aria-label="Remove Testing"]')).click();
    assert.match(await dialog.getText(), /1 card in "Testing" will have no status/);
    await (await dialog.$("button=Save")).click();
    await dialog.waitForExist({ reverse: true });
    await (await column("Testing")).waitForExist({ reverse: true });
    assert.deepEqual((await invoke("card_board")).map((c) => c.name), ["Idea", "Needs art", "Done"]);
    await (await $('//label[starts-with(normalize-space(.), "Status")]/select')).selectByVisibleText("Needs art");
    await (await $("button=List")).click();
    const rows = () => $$('table[aria-label="Cards"] tbody tr');
    await browser.waitUntil(async () => (await rows()).length === 1);
    assert.match(await (await rows())[0].getText(), /Ember Scout/);
    await (await $("button=Clear filters")).click();
  });
});
