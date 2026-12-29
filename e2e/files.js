// A small web server that hands out the files of a folder, as a creator's
// web host does.
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

/** `folder` can be changed while it runs; `asked` lists what was fetched. */
export async function serveFolder(folder, port = 0) {
  const site = { folder, asked: [], slow: 0 };
  const server = http.createServer((req, res) => {
    const name = path.basename(new URL(req.url, "http://x").pathname) || "index.html";
    site.asked.push(name);
    const file = path.join(site.folder, name);
    setTimeout(() => {
      if (!fs.existsSync(file)) return res.writeHead(404).end("not found");
      res.writeHead(200).end(fs.readFileSync(file));
    }, site.slow);
  });
  await new Promise((ok, no) => server.once("error", no).listen(port, "127.0.0.1", ok));
  site.address = `http://127.0.0.1:${server.address().port}/`;
  site.stop = () => {
    server.closeAllConnections();
    return new Promise((done) => server.close(done));
  };
  return site;
}
