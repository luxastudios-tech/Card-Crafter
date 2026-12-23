// The cards table in the real app: typing, filling, the system clipboard, a cell
// that can not be saved, and the search.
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

describe("the cards table", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Table Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Table Game");
  });

  const cell = (row, col) => $(`[data-cell="${row}:${col}"]`);
  // Read from the page: the driver sees no text in cells that clip theirs.
  const text = (row, col) => browser.execute((at) => document.querySelector(`[data-cell="${at}"]`)?.textContent ?? null, `${row}:${col}`);
  const column = (label) => browser.execute((l) => [...document.querySelectorAll("[data-head]")].findIndex((h) => h.textContent.replace(" *", "") === l), label);
  const all = () => invoke("list_cards", { query: {} });

  it("types, fills down and copies cells, then saves", async () => {
    await nav("Cards");
    await heading("Cards");
    await (await $("button=Table")).click();
    await $('[aria-label="Cards as a table"]').waitForDisplayed();
    const attack = await column("Attack");
    assert.ok(attack > 0);
    const names = [await text(0, 0), await text(1, 0), await text(2, 0), await text(3, 0)];
    await (await cell(0, attack)).click();
    await browser.keys(["7"]);
    await browser.keys(["Enter"]);
    assert.equal(await text(0, attack), "7");
    // Three cells down from the one typed in, filled from it.
    await browser.keys(["ArrowUp"]);
    await browser.keys(["Shift", "ArrowDown"]);
    await browser.keys(["Shift", "ArrowDown"]);
    await browser.keys(["Control", "d"]);
    await browser.waitUntil(async () => (await text(2, attack)) === "7", { timeoutMsg: "filled down" });
    // Copy the three and paste them one row lower: the clipboard of the system is used.
    await browser.keys(["Control", "c"]);
    await browser.pause(200);
    await (await cell(1, attack)).click();
    await browser.keys(["Control", "v"]);
    await browser.waitUntil(async () => (await text(3, attack)) === "7", { timeoutMsg: "pasted" });
    assert.ok(!(await all()).some((c) => names.includes(c.name) && c.values.attack === 7 && c.name === names[3]), "nothing is saved yet");

    // A cell that can not be saved.
    await (await cell(3, attack)).click();
    await browser.keys(["l", "o", "t", "s"]);
    await browser.keys(["Enter"]);
    await browser.waitUntil(async () => (await (await cell(3, attack)).getAttribute("class")).includes("bad"), { timeout: 10000, timeoutMsg: "the bad cell turns red" });
    await (await cell(3, attack)).click();
    await browser.pause(400);
    await snap("card-table");
    await (await $("button=Save changes")).click();
    await browser.waitUntil(async () => (await $("main").getText()).includes("was not saved"), { timeout: 10000, timeoutMsg: "the good cards are saved" });
    const now = await all();
    for (const n of names.slice(0, 3)) assert.equal(now.find((c) => c.name === n).values.attack, 7, n);
    assert.notEqual(now.find((c) => c.name === names[3]).values.attack, 7);
    assert.equal(await text(3, attack), "lots");
  });

  it("follows the search and scrolls through every card", async () => {
    await browser.execute(() => document.querySelector(".sheet-box").scrollTo(0, 0));
    await (await $("button=Discard…")).click();
    await (await $('[role="dialog"]').$("button=Discard")).click();
    const before = await browser.execute(() => Number(document.querySelector('[role="grid"]').getAttribute("aria-rowcount")));
    await browser.execute(() => {
      const b = document.querySelector(".sheet-box");
      b.scrollTop = b.scrollHeight;
    });
    await (await cell(before - 2, 0)).waitForDisplayed();
    await browser.pause(400);
    await snap("card-table-end");
    await (await $('input[type="search"]')).setValue("golem");
    await browser.waitUntil(async () => (await browser.execute(() => Number(document.querySelector('[role="grid"]')?.getAttribute("aria-rowcount")))) < before, { timeout: 10000, timeoutMsg: "the search narrows the table" });
    await browser.waitUntil(async () => /golem/i.test((await text(0, 0)) ?? ""), { timeout: 5000, timeoutMsg: "its rows are shown" });
  });
});
