// The addon's program, built before, against the real service and a stand-in
// for Cloudflare's API that takes only what the documentation allows.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { after, before, test } from "node:test";
import { createInterface } from "node:readline";
import { startCloud, TOKEN } from "./standin.js";

const program = process.env.ADDON ?? new URL(`../target/debug/cardforge-purchases${process.platform === "win32" ? ".exe" : ""}`, import.meta.url).pathname;
let host, addon, cloud;

function start(env) {
  const p = spawn(program, { env: { ...process.env, ...env }, stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map();
  let next = 1;
  createInterface({ input: p.stdout }).on("line", (l) => {
    const m = JSON.parse(l);
    const w = waiting.get(m.id);
    if (m.progress) w.stages.push(m.progress.stage);
    else w.done({ ...m, stages: w.stages });
  });
  return {
    ask: (method, params) =>
      new Promise((done) => {
        waiting.set(next, { done, stages: [] });
        p.stdin.write(`${JSON.stringify({ id: next++, method, params })}\n`);
      }),
    end: () => new Promise((r) => (p.on("exit", r), p.stdin.end())),
  };
}

before(async () => {
  host = await startCloud();
  cloud = host.cloud;
  addon = start({ CARDFORGE_CLOUDFLARE_API: host.api, CARDFORGE_CLOUDFLARE_STORE: host.store });
});
after(async () => {
  assert.equal(await addon.end(), 0);
  await host.stop();
});

let keys, own;

test("sets up a store on an empty account", async () => {
  assert.equal((await addon.ask("hello", {})).result.name, "purchases");
  keys = (await addon.ask("store.keys", {})).result;
  const wrong = await addon.ask("store.setup", { ...keys, token: "other" });
  assert.match(wrong.error, /does not accept this token/);
  const r = await addon.ask("store.setup", { ...keys, token: ` ${TOKEN}\n` });
  assert.equal(r.error, undefined);
  assert.equal(r.result.answers, true);
  assert.deepEqual(r.stages, ["account", "database", "service", "address", "check"]);
  assert.match(cloud.subdomain, /^games-[0-9a-f]{10}$/);
  own = { address: r.result.address, admin: keys.admin, key: keys.key };
});

test("sells a code, and undoes the sale", async () => {
  const manage = (what, w) => addon.ask("store.manage", { ...own, do: what, with: { game: "me.g", ...w } });
  const { codes } = (await manage("codes", { item: "s/i", count: 1, computers: 1 })).result;
  const use = (device) => addon.ask("store.redeem", { address: own.address, game: "me.g", device, code: codes[0] });
  const { order } = JSON.parse((await use("pc1")).result.content);
  assert.match((await use("pc2")).error, /as many computers/);
  assert.equal((await manage("list", {})).result.sales[0].used, 1);
  await manage("cancel", { order });
  const s = await addon.ask("store.status", { address: own.address, game: "me.g", device: "pc1", orders: [order] });
  assert.deepEqual(JSON.parse(s.result.content).cancelled, [order]);
  assert.match((await use("pc1")).error, /cancelled/);
});

test("setting up again keeps the sales", async () => {
  const r = await addon.ask("store.setup", { ...keys, token: TOKEN });
  assert.equal(r.result.answers, true);
  assert.equal(cloud.databases.length, 1);
  assert.equal(cloud.calls.filter((c) => c === "PUT /accounts/acc1/workers/subdomain").length, 1);
});

test("asks which account when there are several", async () => {
  cloud.accounts.push({ id: "acc2", name: "Work" });
  assert.deepEqual((await addon.ask("store.setup", { ...keys, token: TOKEN })).result.accounts.map((a) => a.name), ["Me", "Work"]);
  assert.equal((await addon.ask("store.setup", { ...keys, token: TOKEN, account: "acc1" })).result.answers, true);
});

test("notices a store with another key, and one that is not there", async () => {
  const other = (await addon.ask("store.keys", {})).result;
  assert.equal((await addon.ask("store.check", own)).result.current, true);
  assert.match((await addon.ask("store.check", { ...own, key: other.key })).error, /another key/);
  assert.match((await addon.ask("store.check", { ...own, admin: other.admin })).error, /does not accept this computer/);
  assert.match((await addon.ask("store.check", { ...own, address: `${host.api}/` })).error, /no store|said no/);
  assert.match((await addon.ask("store.redeem", { address: "http://127.0.0.1:9/", game: "g", device: "d", code: "c" })).error, /can't be reached/);
  assert.match((await addon.ask("store.redeem", { address: "http://example.com/", game: "g", device: "d", code: "c" })).error, /can't be reached/);
  assert.match((await addon.ask("nothing", {})).error, /can't do/);
});
