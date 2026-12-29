// End-to-end tests against the real CardForge Player binary via tauri-driver.
// Build first: `npx tauri build --debug --no-bundle` from crates/cardforge-player.
//
// The Player runs as a standalone export: CARDFORGE_PLAYER_BUNDLE_DIR points at
// a folder holding the published demo game, as an exported zip would. The demo
// files (v1.0.0, an update v1.1.0 from the same publisher and v1.2.0 from
// another) are made with the publish_demo example unless E2E_PLAYER_GAMES
// names a folder that already has them.
import { execFileSync } from "node:child_process";
import { generateKeyPairSync } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { buildAddon, STORE } from "./addon.js";
import { config as base } from "./wdio.conf.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const exe = process.platform === "win32" ? "cardforge-player.exe" : "cardforge-player";
const application = process.env.CARDFORGE_PLAYER_APP ?? path.resolve(here, "..", "target", "debug", exe);

// Made once by the launcher; its test workers load this file again and inherit the folder.
export const playerRoot = process.env.E2E_PLAYER_ROOT ?? fs.mkdtempSync(path.join(os.tmpdir(), "cardforge-player-e2e-"));
process.env.E2E_PLAYER_ROOT = playerRoot;
export const games = process.env.E2E_PLAYER_GAMES ?? path.join(playerRoot, "games-src");
const bundle = path.join(playerRoot, "bundle");
process.env.CARDFORGE_PLAYER_DATA_ROOT = path.join(playerRoot, "data");
process.env.CARDFORGE_PLAYER_BUNDLE_DIR = bundle;
process.env.E2E_PLAYER_GAMES = games;

/** Where updates.e2e.js serves the files of the game made for it. */
export const updatesAddress = "http://127.0.0.1:47391/";

function publishDemo(out, version, keyDir, ...extra) {
  const args = ["run", "-q", "-p", "cardforge-core", "--example", "publish_demo", "--", out, version];
  if (keyDir) args.push(keyDir);
  args.push(...extra);
  execFileSync("cargo", args, { cwd: path.resolve(here, ".."), stdio: "inherit" });
}

export const config = {
  ...base,
  specs: ["./specs/player/**/*.e2e.js"],
  exclude: [],
  capabilities: [{ maxInstances: 1, "tauri:options": { application } }],
  onPrepare: (config) => {
    if (!fs.existsSync(application)) {
      throw new Error(`CardForge Player binary not found at ${application}. Run "npx tauri build --debug --no-bundle" in crates/cardforge-player first.`);
    }
    if (!fs.existsSync(path.join(games, "five-realms-1.0.0.cfgame"))) {
      publishDemo(games, "1.0.0");
      publishDemo(path.join(games, "next"), "1.1.0", path.join(games, "demo-key"), "--rewards", "--tester");
      publishDemo(path.join(games, "other"), "1.2.0");
    }
    // The preview's own game.
    const trial = path.join(playerRoot, "preview", "game");
    publishDemo(trial, "1.0.0", path.join(playerRoot, "preview", "key"), "--rewards", "--live");
    // A game that looks for updates at a web server on this computer.
    const online = path.join(playerRoot, "updates");
    publishDemo(path.join(online, "game"), "1.0.0", path.join(online, "key"), "--rewards", "--live", "--address", updatesAddress);
    publishDemo(path.join(online, "next"), "1.1.0", path.join(online, "key"), "--rewards", "--live", "--address", updatesAddress);
    // A game that sells for real money, through a store on this computer.
    const shop = path.join(playerRoot, "purchases");
    const addon = buildAddon(path.join(shop, "addon"), config.specs.flat());
    if (addon) {
      const { publicKey, privateKey } = generateKeyPairSync("ed25519");
      const key = publicKey.export({ format: "der", type: "spki" }).subarray(-32).toString("base64");
      const store = { key, secret: privateKey.export({ format: "der", type: "pkcs8" }).toString("base64"), admin: "a test's own secret" };
      fs.writeFileSync(path.join(shop, "store.json"), JSON.stringify(store));
      publishDemo(path.join(shop, "game"), "1.0.0", path.join(shop, "key"), "--rewards", "--store", STORE, key, addon.file);
    }
    fs.mkdirSync(bundle, { recursive: true });
    fs.copyFileSync(path.join(games, "five-realms-1.0.0.cfgame"), path.join(bundle, "five-realms-1.0.0.cfgame"));
    console.log(`Using isolated Player data root ${process.env.CARDFORGE_PLAYER_DATA_ROOT}`);
  },
  // The preview runs apart from the other tests, the way Homebrew opens it.
  beforeSession: (_config, _caps, specs) => {
    if (specs.some((s) => s.includes("preview"))) {
      process.env.CARDFORGE_PLAYER_DATA_ROOT = path.join(playerRoot, "preview");
      process.env.CARDFORGE_PLAYER_BUNDLE_DIR = path.join(playerRoot, "preview", "game");
      process.env.CARDFORGE_PREVIEW = JSON.stringify({ persona: "new", day: "2030-12-20" });
    }
    if (specs.some((s) => s.includes("updates"))) {
      process.env.CARDFORGE_PLAYER_DATA_ROOT = path.join(playerRoot, "updates");
      process.env.CARDFORGE_PLAYER_BUNDLE_DIR = path.join(playerRoot, "updates", "game");
    }
    if (specs.some((s) => s.includes("purchases"))) {
      process.env.CARDFORGE_PLAYER_DATA_ROOT = path.join(playerRoot, "purchases");
      process.env.CARDFORGE_PLAYER_BUNDLE_DIR = path.join(playerRoot, "purchases", "game");
    }
    base.beforeSession();
  },
  onComplete: () => {
    if (!process.env.E2E_PRINT_LOGS) return;
    const logs = path.join(playerRoot, "data", "logs");
    if (!fs.existsSync(logs)) return console.log(`No Player log folder at ${logs} (the Player may never have started).`);
    for (const f of fs.readdirSync(logs)) console.log(`--- ${f}\n${fs.readFileSync(path.join(logs, f), "utf8").slice(-4000)}`);
  },
};
