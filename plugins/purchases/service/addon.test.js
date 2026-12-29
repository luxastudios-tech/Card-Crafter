// The addon's program, built before, against the real service and a stand-in
// for Cloudflare's API that takes only what the documentation allows.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { after, before, test } from "node:test";
import { createInterface } from "node:readline";
import { Miniflare } from "miniflare";

const program = process.env.ADDON ?? new URL(`../target/debug/cardforge-purchases${process.platform === "win32" ? ".exe" : ""}`, import.meta.url).pathname;
const TOKEN = "cf-token";
const cloud = { accounts: [{ id: "acc1", name: "Me" }], databases: [], subdomain: null, script: null, enabled: false, calls: [] };
let mf, api, addon, store;

async function cloudflare(req, body) {
  const url = new URL(req.url, "http://x");
  const no = (status, code, message) => ({ status, body: { success: false, errors: [{ code, message }], result: null } });
  const yes = (result) => ({ status: 200, body: { success: true, errors: [], result } });
  if (req.headers.authorization !== `Bearer ${TOKEN}`) return no(400, 6003, "Invalid request headers");
  const call = `${req.method} ${url.pathname}`;
  cloud.calls.push(call);
  if (call === "GET /accounts") return yes(cloud.accounts);
  const m = call.match(/^(\w+) \/accounts\/acc1(\/.*)$/);
  if (!m) return no(404, 7003, "no route");
  const json = () => JSON.parse(body);
  switch (`${m[1]} ${m[2].replace(/homebrew-store-[0-9a-f]{8}/, "NAME")}`) {
    case "GET /d1/database":
      return yes(cloud.databases.filter((d) => d.name.includes(url.searchParams.get("name"))));
    case "POST /d1/database": {
      const d = { uuid: "0000-db", name: json().name };
      cloud.databases.push(d);
      return yes(d);
    }
    case "PUT /workers/scripts/NAME": {
      const form = await new Response(body, { headers: { "content-type": req.headers["content-type"] } }).formData();
      const meta = JSON.parse(await form.get("metadata").text());
      const main = form.get(meta.main_module);
      assert.equal(main.type, "application/javascript+module");
      const of = (type) => meta.bindings.filter((b) => b.type === type);
      assert.equal(of("d1")[0].database_id, "0000-db");
      cloud.script = {
        modules: [{ type: "ESModule", path: meta.main_module, contents: await main.text() }],
        compatibilityDate: meta.compatibility_date,
        d1Databases: { [of("d1")[0].name]: "db" },
        bindings: Object.fromEntries(of("secret_text").map((b) => [b.name, b.text])),
      };
      return yes({ id: "x" });
    }
    case "GET /workers/subdomain":
      return cloud.subdomain ? yes({ subdomain: cloud.subdomain }) : no(404, 10007, "no subdomain");
    case "PUT /workers/subdomain":
      cloud.subdomain = json().subdomain;
      return yes(json());
    case "POST /workers/scripts/NAME/subdomain":
      assert.equal(json().enabled, true);
      await mf.setOptions({ ...cloud.script, port: Number(store.port) });
      return yes(json());
  }
  return no(404, 7003, "no route");
}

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
  mf = new Miniflare({ modules: true, script: "export default { fetch: () => new Response('nothing yet') }" });
  store = await mf.ready;
  api = createServer((req, res) => {
    const parts = [];
    req.on("data", (d) => parts.push(d)).on("end", async () => {
      const r = await cloudflare(req, Buffer.concat(parts)).catch((e) => ({ status: 500, body: { success: false, errors: [{ code: 1, message: String(e) }] } }));
      res.writeHead(r.status, { "content-type": "application/json" }).end(JSON.stringify(r.body));
    });
  });
  await new Promise((r) => api.listen(0, "127.0.0.1", r));
  addon = start({ CARDFORGE_CLOUDFLARE_API: `http://127.0.0.1:${api.address().port}`, CARDFORGE_CLOUDFLARE_STORE: `http://127.0.0.1:${store.port}/` });
});
after(async () => {
  assert.equal(await addon.end(), 0);
  api.close();
  await mf.dispose();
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
  assert.match((await addon.ask("store.check", { ...own, address: `http://127.0.0.1:${api.address().port}/` })).error, /no store|said no/);
  assert.match((await addon.ask("store.redeem", { address: "http://127.0.0.1:9/", game: "g", device: "d", code: "c" })).error, /can't be reached/);
  assert.match((await addon.ask("store.redeem", { address: "http://example.com/", game: "g", device: "d", code: "c" })).error, /can't be reached/);
  assert.match((await addon.ask("nothing", {})).error, /can't do/);
});
