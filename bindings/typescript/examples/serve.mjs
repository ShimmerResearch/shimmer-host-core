// Serves the browser example on http://localhost:8080/browser/ (Web Bluetooth needs a secure
// context, which localhost is), with the core built as WebAssembly at /shimmer_logandstream.wasm.
//
//   npm run example:browser            (builds the example first)
//   PORT=8081 node examples/serve.mjs
//
// The module is target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm, or the file
// SHIMMER_LOGANDSTREAM_WASM names. Only for trying the example: it serves this folder to this
// machine and nothing else.

import { createReadStream } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  fileURLToPath(new URL("../../../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", import.meta.url));
const port = Number(process.env.PORT ?? 8080);
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".map": "application/json",
  ".wasm": "application/wasm",
};

createServer(async (req, res) => {
  const path = decodeURIComponent(new URL(req.url ?? "/", "http://localhost").pathname);
  let file;
  if (path === "/shimmer_logandstream.wasm") file = wasm;
  else if (path === "/" || path === "/browser") file = null;
  else file = normalize(root + path.replace(/\/$/, "/index.html"));
  if (file === null) {
    res.writeHead(302, { location: "/browser/" }).end();
    return;
  }
  // Nothing outside this folder, the module apart.
  if (file !== wasm && !file.startsWith(root.endsWith(sep) ? root : root + sep)) {
    res.writeHead(403).end();
    return;
  }
  try {
    if (!(await stat(file)).isFile()) throw new Error("not a file");
  } catch {
    res.writeHead(404).end(`not found: ${path}`);
    return;
  }
  res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
  createReadStream(file).pipe(res);
}).listen(port, "127.0.0.1", () => {
  console.log(`http://localhost:${port}/browser/  (Ctrl+C to stop)`);
});
