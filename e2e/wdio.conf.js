// End-to-end tests against the real CardForge binary via tauri-driver.
// Build first: `npx tauri build --debug --no-bundle` (from the repo root).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { startDriver } from "./driver.js";
import { buildAddon } from "./addon.js";
import { agree } from "./terms.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const exe = process.platform === "win32" ? "cardforge-app.exe" : "cardforge-app";
const application = process.env.CARDFORGE_APP ?? path.resolve(here, "..", "target", "debug", exe);

// Every run uses a fresh, isolated profile so tests never touch real user data.
export const dataRoot = fs.mkdtempSync(path.join(os.tmpdir(), "cardforge-e2e-"));
process.env.CARDFORGE_DATA_ROOT = dataRoot;

let tauriDriver;

export const config = {
  runner: "local",
  hostname: "127.0.0.1",
  port: 4444,
  specs: ["./specs/**/*.e2e.js"],
  exclude: ["./specs/player/**"],
  maxInstances: 1,
  capabilities: [{ maxInstances: 1, "tauri:options": { application } }],
  logLevel: "warn",
  reporters: ["spec"],
  framework: "mocha",
  mochaOpts: { ui: "bdd", timeout: 120000 },
  waitforTimeout: 15000,

  onPrepare: (config) => {
    if (!fs.existsSync(application)) {
      throw new Error(`CardForge binary not found at ${application}. Run "npx tauri build --debug --no-bundle" first.`);
    }
    buildAddon(path.join(dataRoot, "addon"), config.specs.flat());
    console.log(`Using isolated data root ${dataRoot}`);
  },
  beforeSession: () => {
    const args = process.env.NATIVE_DRIVER ? ["--native-driver", process.env.NATIVE_DRIVER] : [];
    tauriDriver = startDriver(args, { stdio: [null, process.stdout, process.stderr], env: { ...process.env, CARDFORGE_DATA_ROOT: dataRoot } });
  },
  afterSession: async () => {
    await tauriDriver?.stop();
  },
  // A script from the driver can run before the page has finished what the
  // last one started (its pending promises). React's redraw then happens in
  // the middle of an event the script sends, and the value it carried is
  // lost. A person's events never come that early, so wait for the page first.
  before: async () => {
    browser.overwriteCommand("execute", async (execute, ...script) => {
      await browser.executeAsync((done) => setTimeout(done, 0));
      return execute(...script);
    });
    // New projects in these tests get the plain demo; ready.e2e.js makes the
    // whole game. The dialog remembers the last choice here.
    await browser.waitUntil(() => browser.execute(() => document.readyState === "complete" && !!document.querySelector("h1")), { timeout: 60000 });
    // The first session of a run meets the terms of use, as a new person
    // does. A standalone game goes on to the terms of its creator.
    const look = async (title) => {
      if (!process.env.E2E_SCREENSHOTS) return;
      fs.mkdirSync(process.env.E2E_SCREENSHOTS, { recursive: true });
      await browser.pause(300);
      await browser.saveScreenshot(path.join(process.env.E2E_SCREENSHOTS, `terms-${title.toLowerCase().replaceAll(" ", "-")}.png`));
    };
    while (await agree(browser, look)) await browser.waitUntil(() => browser.execute(() => !!document.querySelector("h1")), { timeout: 60000 });
    await browser.execute(() => {
      localStorage.setItem("cardforge.readyMade", "off");
      // The view of the card list an earlier spec ended with.
      localStorage.removeItem("cards-view");
    });
  },
  // On CI, show CardForge's own log to help diagnose sessions that fail to start.
  onComplete: () => {
    if (!process.env.E2E_PRINT_LOGS) return;
    const logs = path.join(dataRoot, "logs");
    if (!fs.existsSync(logs)) return console.log(`No CardForge log folder at ${logs} (the app may never have started).`);
    for (const f of fs.readdirSync(logs)) console.log(`--- ${f}\n${fs.readFileSync(path.join(logs, f), "utf8").slice(-4000)}`);
  },
};
