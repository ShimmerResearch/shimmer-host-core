// Serves Shimmer Capture (Rust) on http://localhost:8129/ (Web Bluetooth needs a secure context,
// which localhost is).
//
//   npm run example:capture            (from bindings/typescript; builds the binding first)
//   PORT=8130 node examples/capture/serve.mjs
//
// This folder is the site root, as the page expects, and two paths are not copies:
// - /vendor/host-core/ is the binding's own build (bindings/typescript/dist) and the core's
//   module (target/wasm32-unknown-unknown/release/shimmer_host_core.wasm, or the file
//   SHIMMER_HOST_CORE_WASM names), so the page always runs what this checkout builds;
// - /traces/<name>.trace is that trace from conformance/traces's family folders, which the recorded
//   sensor (?mock=1) answers from.
//
// Only for trying the page on this machine: it listens on 127.0.0.1 alone.

import { createReadStream, existsSync, readdirSync } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));
const traces = fileURLToPath(new URL("../../../../conformance/traces/", import.meta.url));
// conformance/traces has a folder for each product family; the page asks for a trace by its name.
const traceFolders = readdirSync(traces, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  fileURLToPath(new URL("../../../../target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", import.meta.url));
const port = Number(process.env.PORT ?? 8129);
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
  ".trace": "text/plain; charset=utf-8",
};

const inside = (file, dir) => file.startsWith(dir.endsWith(sep) ? dir : dir + sep);

/** The file a path names, or null for none. */
function resolve(path) {
  // dist/ has a folder per product family (dist/logandstream/protocol.js), which its modules import.
  const vendored = path.match(/^\/vendor\/host-core\/((?:[\w-]+\/)*[\w.-]+)$/);
  if (vendored) {
    const name = vendored[1];
    if (name === "shimmer_host_core.wasm") return wasm;
    const file = normalize(join(dist, name));
    return inside(file, dist) ? file : null;
  }
  const trace = path.match(/^\/traces\/([\w.-]+\.trace)$/);
  if (trace) {
    const file = traceFolders.map((f) => normalize(join(traces, f, trace[1]))).find((f) => existsSync(f));
    return file !== undefined && inside(file, traces) ? file : null;
  }
  const file = normalize(join(root, path.endsWith("/") ? path + "index.html" : path));
  return inside(file, root) ? file : null;
}

createServer(async (req, res) => {
  const url = new URL(req.url ?? "/", "http://localhost");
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
  console.log(`Shimmer Capture (Rust): http://localhost:${port}/  (?mock=1 for a recorded sensor; Ctrl+C to stop)`);
});
