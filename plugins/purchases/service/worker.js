// Homebrew receipt service. A creator runs it on their own Cloudflare
// account; the purchases addon sets it up. It knows the codes a creator
// made, and answers a code with a signed receipt for one computer.
//
// It keeps no names, addresses or payments: only a hash of each code, what
// the code is for, and a random name for each computer that used it.
//
// Needs: a D1 database bound as DB, and two secrets:
//   STORE_KEY     Ed25519 private key, PKCS #8, base64
//   ADMIN_SECRET  what the creator's Homebrew proves itself with

const VERSION = 1;
const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const MAX_BODY = 64 * 1024;
const TABLES = [
  `CREATE TABLE IF NOT EXISTS orders (
    id TEXT PRIMARY KEY, code TEXT NOT NULL UNIQUE, hint TEXT NOT NULL, game TEXT NOT NULL, item TEXT NOT NULL,
    note TEXT NOT NULL, computers INTEGER NOT NULL, made TEXT NOT NULL, cancelled TEXT)`,
  `CREATE TABLE IF NOT EXISTS uses (
    order_id TEXT NOT NULL, device TEXT NOT NULL, at TEXT NOT NULL, PRIMARY KEY (order_id, device)) WITHOUT ROWID`,
  `CREATE INDEX IF NOT EXISTS orders_by_game ON orders (game, made, id)`,
];

/** Something to tell the person, with a word the addon knows it by. */
class Refusal extends Error {
  constructor(why, status = 400) {
    super(why);
    this.status = status;
  }
}

const encoder = new TextEncoder();
const hex = (bytes) => [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, "0")).join("");
const base64 = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes)));
const fromBase64 = (text) => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
const sha256 = async (text) => hex(await crypto.subtle.digest("SHA-256", encoder.encode(text)));
const now = () => new Date().toISOString();

const text = (v, max, what) => {
  if (typeof v !== "string" || !v || v.length > max) throw new Refusal(`bad ${what}`);
  return v;
};
const whole = (v, min, max, what) => {
  if (!Number.isInteger(v) || v < min || v > max) throw new Refusal(`bad ${what}`);
  return v;
};
const list = (v, max, what) => {
  if (!Array.isArray(v) || v.length > max || v.some((x) => typeof x !== "string" || !x || x.length > 64)) throw new Refusal(`bad ${what}`);
  return v;
};

async function sign(env, answer) {
  const key = await crypto.subtle.importKey("pkcs8", fromBase64(env.STORE_KEY), { name: "Ed25519" }, false, ["sign"]);
  const content = JSON.stringify(answer);
  return { content, signature: base64(await crypto.subtle.sign({ name: "Ed25519" }, key, encoder.encode(content))) };
}

/** 80 random bits, so guessing one is hopeless. */
function newCode() {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  const letters = [...bytes].map((b) => ALPHABET[b & 31]).join("");
  return `HB.${letters.match(/.{4}/g).join("-")}`;
}

// ------------------------------------------------------------- for players

async function redeem(env, b) {
  const game = text(b.game, 120, "game");
  const device = text(b.device, 64, "device");
  const code = await sha256(text(b.code, 40, "code"));
  const order = await env.DB.prepare("SELECT * FROM orders WHERE code = ?").bind(code).first();
  if (!order) throw new Refusal("unknown", 404);
  if (order.game !== game) throw new Refusal("otherGame", 404);
  if (order.cancelled) throw new Refusal("cancelled", 410);
  // Counting and adding in one statement, so two computers at the same
  // moment cannot both take the last place.
  await env.DB.prepare(
    `INSERT INTO uses (order_id, device, at) SELECT ?1, ?2, ?3
     WHERE (SELECT COUNT(*) FROM uses WHERE order_id = ?1) < ?4 ON CONFLICT DO NOTHING`,
  )
    .bind(order.id, device, now(), order.computers)
    .run();
  const mine = await env.DB.prepare("SELECT at FROM uses WHERE order_id = ? AND device = ?").bind(order.id, device).first();
  if (!mine) throw new Refusal("used", 409);
  return { receipt: await sign(env, { format: "homebrew.receipt", game, order: order.id, item: order.item, device, issued: mine.at }) };
}

async function status(env, b) {
  const game = text(b.game, 120, "game");
  const device = text(b.device, 64, "device");
  const asked = list(b.orders, 500, "orders");
  const { results } = await env.DB.prepare(
    `SELECT j.value AS id FROM json_each(?1) j JOIN orders o ON o.id = j.value AND o.game = ?2
     WHERE o.cancelled IS NOT NULL`,
  )
    .bind(JSON.stringify(asked), game)
    .all();
  return { status: await sign(env, { format: "homebrew.status", game, device, at: now(), cancelled: results.map((r) => r.id) }) };
}

// --------------------------------------------------------- for the creator

async function makeCodes(env, b) {
  const game = text(b.game, 120, "game");
  const item = text(b.item, 130, "item");
  const count = whole(b.count, 1, 1000, "count");
  const computers = whole(b.computers, 1, 100, "computers");
  const note = typeof b.note === "string" ? b.note.slice(0, 200) : "";
  const made = now();
  const codes = Array.from({ length: count }, newCode);
  const rows = await Promise.all(codes.map(async (c) => ({ id: crypto.randomUUID(), code: await sha256(c), hint: c.slice(-4) })));
  await env.DB.prepare(
    `INSERT INTO orders (id, code, hint, game, item, note, computers, made)
     SELECT json_extract(value, '$.id'), json_extract(value, '$.code'), json_extract(value, '$.hint'), ?2, ?3, ?4, ?5, ?6 FROM json_each(?1)`,
  )
    .bind(JSON.stringify(rows), game, item, note, computers, made)
    .run();
  return { codes };
}

async function listCodes(env, b) {
  const game = text(b.game, 120, "game");
  const skip = whole(b.skip ?? 0, 0, 10_000_000, "skip");
  const find = typeof b.find === "string" ? b.find.trim().slice(0, 60) : "";
  // A whole code finds its sale; anything else is looked for in the notes.
  const code = find ? await sha256(find.toUpperCase()) : "";
  const { results } = await env.DB.prepare(
    `SELECT o.id, o.hint, o.item, o.note, o.computers, o.made, o.cancelled, (SELECT COUNT(*) FROM uses u WHERE u.order_id = o.id) AS used
     FROM orders o WHERE o.game = ?1 AND (?2 = '' OR o.code = ?3 OR o.hint = upper(?2) OR instr(lower(o.note), lower(?2)) > 0)
     ORDER BY o.made DESC, o.id LIMIT 101 OFFSET ?4`,
  )
    .bind(game, find, code, skip)
    .all();
  return { sales: results.slice(0, 100), more: results.length > 100 };
}

async function cancel(env, b) {
  const r = await env.DB.prepare("UPDATE orders SET cancelled = COALESCE(cancelled, ?) WHERE id = ?").bind(now(), text(b.order, 64, "order")).run();
  if (!r.meta.changes) throw new Refusal("unknown", 404);
  return {};
}

/** Lets a code be used on new computers, for a player who lost theirs. */
async function free(env, b) {
  await env.DB.prepare("DELETE FROM uses WHERE order_id = ?").bind(text(b.order, 64, "order")).run();
  return {};
}

/** Makes the tables, and proves that the key works. */
async function check(env, b) {
  await env.DB.batch(TABLES.map((t) => env.DB.prepare(t)));
  return { version: VERSION, proof: await sign(env, { format: "homebrew.check", question: text(b.question, 64, "question") }) };
}

const PLAYER = { redeem, status };
const CREATOR = { check, codes: makeCodes, list: listCodes, cancel, free };

async function answer(request, env) {
  const { pathname } = new URL(request.url);
  const [, area, name] = pathname.match(/\/v1\/(admin\/)?([a-z]+)$/) ?? [];
  if (request.method === "GET" && !name) return new Response("This is the receipt service of a game made with Homebrew. There is nothing to see here: enter your code in the game.\n");
  const todo = (area ? CREATOR : PLAYER)[Object.hasOwn(area ? CREATOR : PLAYER, name) ? name : ""];
  if (!todo) throw new Refusal("not found", 404);
  if (request.method !== "POST") throw new Refusal("use POST", 405);
  if (area) {
    const given = (request.headers.get("authorization") ?? "").replace(/^Bearer /, "");
    // Comparing hashes tells nothing about the secret through time.
    if (!env.ADMIN_SECRET || (await sha256(given)) !== (await sha256(env.ADMIN_SECRET))) throw new Refusal("not allowed", 401);
  }
  const raw = await request.text();
  if (raw.length > MAX_BODY) throw new Refusal("too long", 413);
  let body;
  try {
    body = JSON.parse(raw);
  } catch {
    throw new Refusal("not JSON");
  }
  if (!body || typeof body !== "object") throw new Refusal("not JSON");
  return Response.json(await todo(env, body));
}

export default {
  async fetch(request, env) {
    let r;
    try {
      r = await answer(request, env);
    } catch (e) {
      if (!(e instanceof Refusal)) console.error(e);
      r = e instanceof Refusal ? Response.json({ error: e.message }, { status: e.status }) : Response.json({ error: "failed" }, { status: 500 });
    }
    r.headers.set("cache-control", "no-store");
    return r;
  },
};
