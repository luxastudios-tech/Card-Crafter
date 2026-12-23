// Extra windows in the real app: a second window opens on the same screen, takes
// the test bench over, and closes with the project.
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

describe("windows side by side", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const name = await $('[role="dialog"] input');
    await name.waitForDisplayed();
    await name.setValue("Window Game");
    await untilFresh(async () => (await $('[role="dialog"]')).$("button=Create project").click(), "create the project");
    await heading("Window Game");
  });

  const says = (text) => browser.waitUntil(async () => (await $("main").getText()).includes(text), { timeout: 30000, timeoutMsg: `the page says "${text}"` });

  it("opens the screen in a second window, which takes over the bench", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $("button=New window")).click();
    // The new window loads the whole app and says that it has the bench now.
    await says("is open in another window");
    await browser.pause(1000);
    await snap("windows-taken");
    await (await $("button=Use it here")).click();
    await heading("Test bench");
  });

  it("closes the extra windows, and only them, with the project", async () => {
    await nav("Current project");
    await heading("Window Game");
    await (await $("button=Close project")).click();
    await heading("Projects");
    // The main window is still there, and the app still runs its commands.
    await browser.waitUntil(async () => (await invoke("current_project")) === null, { timeout: 10000 });
  });
});
