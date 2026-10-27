// Serves Shimmer Capture (Rust) on http://localhost:8129/ (Web Bluetooth needs a secure context,
// which localhost is).
//
//   npm run example:capture            (from bindings/typescript; builds the binding first)
//   PORT=8130 node examples/capture/serve.mjs
//
// This folder is the site root, as the page expects, and two paths are not copies:
// - /vendor/logandstream/ is the binding's own build (bindings/typescript/dist) and the core's
//   module (target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm, or the file
//   SHIMMER_LOGANDSTREAM_WASM names), so the page always runs what this checkout builds;
// - /traces/ is conformance/traces, which the recorded sensor (?mock=1) answers from.
// And on Windows, /link/ asks Windows for the BLE link's settings on the page's behalf
// (link-helper.ps1), as no web page can.
//
// Only for trying the page on this machine: it listens on 127.0.0.1 alone.

import { spawn } from "node:child_process";
import { createReadStream, readFileSync } from "node:fs";
import { stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));
const traces = fileURLToPath(new URL("../../../../conformance/traces/", import.meta.url));
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  fileURLToPath(new URL("../../../../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", import.meta.url));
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
  const vendored = path.match(/^\/vendor\/logandstream\/([\w.-]+)$/);
  if (vendored) {
    const name = vendored[1];
    if (name === "shimmer_logandstream.wasm") return wasm;
    const file = normalize(join(dist, name));
    return inside(file, dist) ? file : null;
  }
  const trace = path.match(/^\/traces\/([\w.-]+\.trace)$/);
  if (trace) {
    const file = normalize(join(traces, trace[1]));
    return inside(file, traces) ? file : null;
  }
  const file = normalize(join(root, path.endsWith("/") ? path + "index.html" : path));
  return inside(file, root) ? file : null;
}

// ---------------------------------------------------------------------------
// The BLE link's settings, on Windows 11: link-helper.ps1 asks Windows for them on the page's
// behalf and reads them back, since a web page can do neither. One helper per device, named as
// Web Bluetooth names it.
//
//   GET  /link/available               {available}: whether this server can help
//   POST /link/open?name=<device>      start a helper for that device; its settings
//   POST /link/mode?name=…&mode=fast   ask for the 15 ms interval; mode=default releases it
//   GET  /link/settings?name=…         the link's settings now
//   POST /link/close?name=…            release everything, and stop the helper
// ---------------------------------------------------------------------------

const helperScript = fileURLToPath(new URL("./link-helper.ps1", import.meta.url));
const helpers = new Map();

function startHelper() {
  // -EncodedCommand rather than -File: no execution policy applies to it.
  const encoded = Buffer.from(readFileSync(helperScript, "utf8"), "utf16le").toString("base64");
  const child = spawn("powershell.exe", ["-NoProfile", "-NonInteractive", "-EncodedCommand", encoded], {
    stdio: ["pipe", "pipe", "ignore"],
    windowsHide: true,
  });
  const waiting = [];
  let buffered = "";
  child.stdout.setEncoding("utf8");
  child.stdout.on("data", (chunk) => {
    buffered += chunk;
    for (let at; (at = buffered.indexOf("\n")) >= 0; ) {
      const line = buffered.slice(0, at).trim();
      buffered = buffered.slice(at + 1);
      if (line.startsWith("{")) waiting.shift()?.(JSON.parse(line));
    }
  });
  child.on("exit", () => {
    for (const w of waiting.splice(0)) w({ ok: false, error: "the link helper stopped" });
  });
  let chain = Promise.resolve();
  // One command at a time, each answered by one line.
  const ask = (command) =>
    (chain = chain.then(
      () =>
        new Promise((resolve) => {
          if (child.exitCode !== null) return resolve({ ok: false, error: "the link helper stopped" });
          const timer = setTimeout(() => {
            // A late answer would be taken for the next command's: stop the helper instead.
            child.kill();
            resolve({ ok: false, error: `the link helper did not answer ${command.split(" ")[0]} within 15 s` });
          }, 15000);
          waiting.push((answer) => {
            clearTimeout(timer);
            resolve(answer);
          });
          child.stdin.write(command + "\n");
        }),
    ));
  return { child, ask };
}

async function link(url) {
  const name = (url.searchParams.get("name") ?? "").replace(/[\r\n]/g, "");
  const action = url.pathname.slice("/link/".length);
  if (action === "available") return { available: process.platform === "win32" };
  if (process.platform !== "win32") return { ok: false, error: "only on Windows" };
  if (!name) return { ok: false, error: "no device name" };
  if (action === "open") {
    helpers.get(name)?.child.kill();
    const helper = startHelper();
    helpers.set(name, helper);
    return helper.ask(`open ${name}`);
  }
  const helper = helpers.get(name);
  if (!helper) return { ok: false, error: `no helper for ${name}` };
  if (action === "mode") return helper.ask(url.searchParams.get("mode") === "fast" ? "fast" : "default");
  if (action === "settings") return helper.ask("read");
  if (action === "close") {
    helpers.delete(name);
    const answer = await helper.ask("close");
    setTimeout(() => helper.child.kill(), 2000);
    return answer;
  }
  return { ok: false, error: `no such call: ${action}` };
}

process.on("exit", () => {
  for (const h of helpers.values()) h.child.kill();
});
for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => process.exit(0));

createServer(async (req, res) => {
  const url = new URL(req.url ?? "/", "http://localhost");
  if (url.pathname.startsWith("/link/")) {
    const answer = await link(url).catch((e) => ({ ok: false, error: String(e) }));
    res.writeHead(200, { "content-type": "application/json", "cache-control": "no-store" }).end(JSON.stringify(answer));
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
  console.log(`Shimmer Capture (Rust): http://localhost:${port}/  (?mock=1 for a recorded sensor; Ctrl+C to stop)`);
});
