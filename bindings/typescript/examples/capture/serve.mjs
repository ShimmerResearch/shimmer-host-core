// Serves Shimmer Capture, streaming through this repository's library, on http://localhost:8129/.
//
//   npm run example:capture            (from bindings/typescript; builds the binding first)
//   PORT=8130 node examples/capture/serve.mjs
//
// This folder is the site root, as the page expects. /vendor/logandstream/ is not a copy: its
// JavaScript is the binding's own build (bindings/typescript/dist) and its module the core's
// (target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm, or the file
// SHIMMER_LOGANDSTREAM_WASM names), so the page always runs what this checkout builds.
//
// The page streams through the core with ?core=rust; this server adds it to any address that has
// no `core` of its own, so the core is the default here. ?core=sdk streams through the SDK as
// the public page does. CAPTURE_CORE_DEFAULT=off leaves addresses alone, for the verification
// pass, which sets `core` itself where it means to.
//
// Only for trying the page on this machine: it listens on 127.0.0.1 alone.

import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  fileURLToPath(new URL("../../../../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", import.meta.url));
const port = Number(process.env.PORT ?? 8129);
const coreDefault = process.env.CAPTURE_CORE_DEFAULT !== "off";
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json",
  ".map": "application/json",
  ".md": "text/markdown; charset=utf-8",
  ".svg": "image/svg+xml",
  ".wasm": "application/wasm",
  ".bin": "application/octet-stream",
};

const inside = (file, dir) => file.startsWith(dir.endsWith(sep) ? dir : dir + sep);

/** The file a path names, or null for none. */
function resolve(path) {
  const vendored = path.match(/^\/vendor\/logandstream\/([\w.-]+)$/);
  if (vendored) {
    const name = vendored[1];
    if (name === "shimmer_logandstream.wasm") return wasm;
    const file = normalize(join(dist, name));
    return inside(file, dist) ? file : null;
  }
  const file = normalize(join(root, path.endsWith("/") ? path + "index.html" : path));
  return inside(file, root) ? file : null;
}

createServer(async (req, res) => {
  const url = new URL(req.url ?? "/", "http://localhost");
  if (coreDefault && (url.pathname === "/" || url.pathname === "/index.html") && !url.searchParams.has("core")) {
    url.searchParams.set("core", "rust");
    res.writeHead(302, { location: url.pathname + url.search }).end();
    return;
  }
  const file = resolve(decodeURIComponent(url.pathname));
  try {
    if (file === null || !(await stat(file)).isFile()) throw new Error("not a file");
  } catch {
    res.writeHead(404).end(`not found: ${url.pathname}`);
    return;
  }
  res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
  createReadStream(file).pipe(res);
}).listen(port, "127.0.0.1", () => {
  console.log(`Shimmer Capture, through the core: http://localhost:${port}/  (Ctrl+C to stop)`);
});
