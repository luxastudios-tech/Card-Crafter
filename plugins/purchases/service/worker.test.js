// Runs the service in Cloudflare's own runtime, with a real D1 database.
import assert from "node:assert/strict";
import { generateKeyPairSync, verify } from "node:crypto";
import { after, before, test } from "node:test";
import { Miniflare } from "miniflare";

const keys = generateKeyPairSync("ed25519");
const SECRET = "a long secret";
const post = async (path, body, headers = {}) => {
  const r = await mf.dispatchFetch(`http://store.test/v1/${path}`, { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body), headers });
  return { status: r.status, ...(await r.json()) };
};
const admin = (path, body, secret = SECRET) => post(`admin/${path}`, body, { authorization: `Bearer ${secret}` });
const open = (s) => {
  assert.ok(verify(null, Buffer.from(s.content), keys.publicKey, Buffer.from(s.signature, "base64")), "signed by the store");
  return JSON.parse(s.content);
};
const make = async (more = {}) => (await admin("codes", { game: "me.game", item: "market/bundle", count: 1, computers: 1, ...more })).codes;
const redeem = (code, device = "pc1", game = "me.game") => post("redeem", { game, code, device });

let mf;
before(async () => {
  mf = new Miniflare({
    modules: true,
    scriptPath: new URL("worker.js", import.meta.url).pathname,
    compatibilityDate: "2026-08-01",
    d1Databases: ["DB"],
    bindings: { STORE_KEY: keys.privateKey.export({ format: "der", type: "pkcs8" }).toString("base64"), ADMIN_SECRET: SECRET },
  });
  await admin("check", { question: "hello" });
});
after(() => mf.dispose());

test("signs what the creator's Homebrew asks, to prove its key", async () => {
  const r = await admin("check", { question: "q1" });
  assert.equal(r.version, 1);
  assert.deepEqual(open(r.proof), { format: "homebrew.check", question: "q1" });
});

test("only the creator makes codes", async () => {
  const body = { game: "me.game", item: "x/y", count: 1, computers: 1 };
  assert.equal((await admin("codes", body, "wrong")).status, 401);
  assert.equal((await post("admin/codes", body)).status, 401);
  assert.equal((await admin("codes", { ...body, count: 100000 })).error, "bad count");
});

test("a code gives a signed receipt, and the same one again", async () => {
  const [code] = await make();
  assert.match(code, /^HB(\.[0-9A-HJKMNP-TV-Z]{4})(-[0-9A-HJKMNP-TV-Z]{4}){3}$/);
  const first = open((await redeem(code)).receipt);
  assert.deepEqual({ ...first, order: 0, issued: 0 }, { format: "homebrew.receipt", game: "me.game", order: 0, item: "market/bundle", device: "pc1", issued: 0 });
  assert.deepEqual(open((await redeem(code)).receipt), first);
});

test("only on as many computers as allowed, also all at once", async () => {
  const [code] = await make({ computers: 3 });
  const all = await Promise.all(Array.from({ length: 12 }, (_, i) => redeem(code, `pc${i}`)));
  assert.equal(all.filter((r) => r.receipt).length, 3);
  assert.ok(all.filter((r) => !r.receipt).every((r) => r.status === 409 && r.error === "used"));
});

test("freeing a code lets a new computer in", async () => {
  const [code] = await make({ note: "Lost laptop" });
  await redeem(code, "old");
  assert.equal((await redeem(code, "new")).error, "used");
  const [sale] = (await admin("list", { game: "me.game", find: "lost LAP" })).sales;
  assert.equal(sale.used, 1);
  await admin("free", { order: sale.id });
  assert.ok((await redeem(code, "new")).receipt);
});

test("a cancelled sale is refused and told to games that ask", async () => {
  const [code, kept] = await make({ count: 2, note: "Refunded" });
  const order = open((await redeem(code)).receipt).order;
  const other = open((await redeem(kept)).receipt).order;
  const ask = async (game = "me.game") => open((await post("status", { game, device: "pc1", orders: [order, other, "nothing"] })).status);
  assert.deepEqual((await ask()).cancelled, []);
  await admin("cancel", { order });
  assert.deepEqual((await ask()).cancelled, [order]);
  assert.deepEqual((await ask("me.other")).cancelled, []);
  assert.equal((await redeem(code)).error, "cancelled");
  assert.equal((await admin("cancel", { order: "nothing" })).status, 404);
});

test("many codes at once, none twice, found by code and in pages", async () => {
  const codes = await make({ game: "me.big", count: 1000, note: "Batch 100%_" });
  assert.equal(new Set(codes).size, 1000);
  const page = await admin("list", { game: "me.big", skip: 0 });
  assert.deepEqual([page.sales.length, page.more], [100, true]);
  assert.equal((await admin("list", { game: "me.big", skip: 900 })).more, false);
  const found = await admin("list", { game: "me.big", find: codes[7].toLowerCase() });
  assert.deepEqual([found.sales.length, found.sales[0].hint], [1, codes[7].slice(-4)]);
  assert.equal((await admin("list", { game: "me.big", find: "%_" })).sales.length, 100);
  assert.ok(!JSON.stringify(page).includes(codes[0]), "codes are never shown again");
});

test("says no to everything else", async () => {
  assert.equal((await redeem("HB.0000-0000-0000-0000")).error, "unknown");
  const [code] = await make();
  assert.equal((await redeem(code, "pc1", "me.other")).error, "otherGame");
  assert.equal((await post("redeem", "not json")).status, 400);
  assert.equal((await post("redeem", {})).error, "bad game");
  assert.equal((await post("constructor", {})).status, 404);
  assert.equal((await post("redeem", "x".repeat(70000))).status, 413);
  const page = await mf.dispatchFetch("http://store.test/");
  assert.match(await page.text(), /made with Homebrew/);
  assert.equal((await mf.dispatchFetch("http://store.test/v1/redeem")).status, 405);
});
