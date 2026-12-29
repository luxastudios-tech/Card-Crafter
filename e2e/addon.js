// The purchases addon for tests: built, packed and signed with a throwaway
// key, and a creator's Cloudflare account on this computer to run it with.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const plugin = path.join(root, "plugins", "purchases");
const win = process.platform === "win32";

/** Where the stand-in listens. Fixed, because the apps start before it does. */
export const PORTS = { apiPort: 47393, storePort: 47392 };
export const STORE = `http://127.0.0.1:${PORTS.storePort}/`;

/** Only when its tests run: `{file, key}`. The apps trust the key by their environment. */
export function buildAddon(dir, specs) {
  if (!specs.some((s) => s.includes("purchases") || s.includes("*"))) return null;
  const run = (cmd, args, cwd = root) => execFileSync(cmd, args, { cwd, stdio: ["ignore", "pipe", "inherit"], encoding: "utf8" });
  fs.mkdirSync(dir, { recursive: true });
  run("cargo", ["build", "-q", "--locked"], plugin);
  const [raw, file] = [path.join(dir, "unsigned.cfplugin"), path.join(dir, "purchases.cfplugin")];
  run(win ? "python" : "python3", [path.join(plugin, "pack.py"), path.join(plugin, "target", "debug", `cardforge-purchases${win ? ".exe" : ""}`), win ? "windows-x86_64" : "linux-x86_64", raw]);
  const key = run("cargo", ["run", "-q", "-p", "cardforge-core", "--example", "plugin_package", "--", "sign-test", raw, file, path.join(dir, "key")]).trim();
  Object.assign(process.env, { CARDFORGE_PLUGIN_KEY: key, E2E_ADDON: file, CARDFORGE_CLOUDFLARE_API: `http://127.0.0.1:${PORTS.apiPort}`, CARDFORGE_CLOUDFLARE_STORE: STORE });
  return { file, key };
}

export async function startCloud(store) {
  const { startCloud } = await import(path.join(plugin, "service", "standin.js"));
  return startCloud({ ...PORTS, store });
}

/** What the creator's Homebrew asks its store. */
export async function askStore(admin, what, body) {
  const r = await fetch(`${STORE}v1/admin/${what}`, { method: "POST", headers: { authorization: `Bearer ${admin}` }, body: JSON.stringify(body) });
  return r.json();
}
