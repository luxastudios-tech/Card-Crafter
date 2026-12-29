// A creator's Cloudflare account on this computer, for tests: its API takes
// only what the documentation allows, and runs what was uploaded in
// Cloudflare's own runtime.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { Miniflare } from "miniflare";

export const TOKEN = "cf-token";

/** `store`: a service that is there already, `{key, secret, admin}`. */
export async function startCloud({ apiPort = 0, storePort = 0, store: ready } = {}) {
  const cloud = { accounts: [{ id: "acc1", name: "Me" }], databases: [], subdomain: null, script: null, calls: [] };
  const nothing = { modules: true, script: "export default { fetch: () => new Response('nothing yet') }" };
  const contents = readFileSync(new URL("worker.js", import.meta.url), "utf8");
  const mf = new Miniflare(
    ready
      ? { modules: [{ type: "ESModule", path: "worker.js", contents }], compatibilityDate: "2026-08-01", d1Databases: { DB: "db" }, bindings: { STORE_KEY: ready.secret, ADMIN_SECRET: ready.admin }, port: storePort }
      : { ...nothing, port: storePort },
  );
  const port = Number((await mf.ready).port);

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
        await mf.setOptions({ ...cloud.script, port });
        return yes(json());
    }
    return no(404, 7003, "no route");
  }

  const api = createServer((req, res) => {
    const parts = [];
    req.on("data", (d) => parts.push(d)).on("end", async () => {
      const r = await cloudflare(req, Buffer.concat(parts)).catch((e) => ({ status: 500, body: { success: false, errors: [{ code: 1, message: String(e) }] } }));
      res.writeHead(r.status, { "content-type": "application/json" }).end(JSON.stringify(r.body));
    });
  });
  await new Promise((ok, no) => api.once("error", no).listen(apiPort, "127.0.0.1", ok));
  return {
    cloud,
    api: `http://127.0.0.1:${api.address().port}`,
    store: `http://127.0.0.1:${port}/`,
    stop: async () => {
      api.closeAllConnections();
      api.close();
      await mf.dispose();
    },
  };
}
