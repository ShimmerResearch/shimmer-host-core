/**
 * The Verisense example page (browser/verisense.html) on a real Verisense, over Web Bluetooth or Web
 * Serial, in Chrome started for the run.
 *
 *     npm run example:build                                        (from bindings/typescript)
 *     node examples/verisense-hil.mjs --unit Verisense-00-E12345672F31
 *     node examples/verisense-hil.mjs --unit Verisense-00-E12345672F31 --usb
 *
 * Over Bluetooth, Chrome runs headless and its chooser is answered over the DevTools protocol
 * (`DeviceAccess`), as Capture's HIL does it (capture/hil.mjs): no window opens. A unit that asks to
 * pair is one a person has to pair, in the computer's own prompt: the page says so when it is
 * waiting, and this prints it. Web Serial's chooser has no such answer, so --usb opens a window, where a
 * person picks the port once; the runs after it in the same window use it again.
 *
 * It runs `--repeat` connections, each reading the status, the clock and the BLE link's parameters,
 * streaming for `--seconds` and reading the status again, and prints each one's log and then every
 * result as JSON (to `--out` too, if given). It exits non-zero if any failed. Nothing on the unit is
 * changed: no configuration, clock or logged data is written.
 */

import { spawn } from "node:child_process";
import { access, mkdir, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: opts } = parseArgs({
  options: {
    unit: { type: "string" },
    usb: { type: "boolean", default: false },
    seconds: { type: "string", default: "10" },
    repeat: { type: "string", default: "1" },
    // Between one connection's end and the next: a device takes a moment to advertise again.
    "rest-s": { type: "string", default: "3" },
    "chooser-s": { type: "string", default: "60" },
    chrome: { type: "string" },
    headed: { type: "boolean", default: false },
    port: { type: "string", default: "8136" },
    cdp: { type: "string", default: "9336" },
    out: { type: "string" },
  },
});
if (!opts.unit) {
  console.error("--unit <advertised name> says which Verisense");
  process.exit(2);
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const children = [];
const start = (command, args, env) => {
  const child = spawn(command, args, { env: { ...process.env, ...env }, stdio: ["ignore", "ignore", "inherit"] });
  children.push(child);
  return child;
};
const stopAll = () => children.splice(0).forEach((c) => c.kill());
process.on("exit", stopAll);

const candidates = [
  opts.chrome,
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
].filter(Boolean);
let chrome = null;
for (const c of candidates) {
  if (chrome === null && (await access(c).then(() => true, () => false))) chrome = c;
}
if (chrome === null) throw new Error("no Chrome or Edge found: pass --chrome <path>");

async function waitFor(url, ms) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(200)) {
    if (await fetch(url).then((r) => r.ok, () => false)) return;
  }
  throw new Error(`${url} did not answer within ${ms / 1000} s`);
}

const page = `http://localhost:${opts.port}/browser/verisense.html?name=${encodeURIComponent(opts.unit)}`;
start(process.execPath, [fileURLToPath(new URL("serve.mjs", import.meta.url))], { PORT: opts.port });
const profile = join(tmpdir(), `verisense-web-hil-${process.pid}`);
await mkdir(profile, { recursive: true });
start(chrome, [
  ...(opts.usb || opts.headed ? [] : ["--headless=new"]),
  "--no-first-run",
  "--no-default-browser-check",
  `--remote-debugging-port=${opts.cdp}`,
  `--user-data-dir=${profile}`,
  "about:blank",
]);
await waitFor(page, 15000);
await waitFor(`http://127.0.0.1:${opts.cdp}/json/version`, 15000);

const target = await (await fetch(`http://127.0.0.1:${opts.cdp}/json/new?about:blank`, { method: "PUT" })).json();
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => ((ws.onopen = resolve), (ws.onerror = reject)));
let nextId = 0;
const waiting = new Map();
let onPrompt = () => {};
const pageErrors = [];
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id) {
    const p = waiting.get(msg.id);
    waiting.delete(msg.id);
    if (msg.error) p.reject(new Error(JSON.stringify(msg.error)));
    else p.resolve(msg.result);
  } else if (msg.method === "DeviceAccess.deviceRequestPrompted") onPrompt(msg.params);
  else if (msg.method === "Runtime.exceptionThrown") {
    pageErrors.push(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text);
  }
};
const send = (method, params = {}) =>
  new Promise((resolve, reject) => {
    waiting.set(++nextId, { resolve, reject });
    ws.send(JSON.stringify({ id: nextId, method, params }));
  });
/** An expression in the page, run as a user's click would run it, which both choosers ask for. */
async function evaluate(expression) {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
await send("Page.enable");
await send("Runtime.enable");
if (!opts.usb) await send("DeviceAccess.enable");
await send("Page.navigate", { url: page });
const button = opts.usb ? "usb" : "ble";
const ready = `document.getElementById(${JSON.stringify(button)})?.disabled === false`;
for (const end = Date.now() + 20000; !(await evaluate(ready).catch(() => false)); await sleep(200)) {
  if (Date.now() > end) throw new Error(`the page did not load: ${pageErrors.join("; ") || "no error"}`);
}
await evaluate(`document.getElementById("seconds").value = ${JSON.stringify(opts.seconds)}`);

/** The page's log, printed as it grows. */
let shown = 0;
async function showLog() {
  const text = await evaluate(`document.getElementById("log").textContent`);
  if (text.length > shown) process.stdout.write(text.slice(shown));
  shown = text.length;
}

const results = [];
for (let i = 1; i <= Number(opts.repeat); i++) {
  if (i > 1) await sleep(Number(opts["rest-s"]) * 1000);
  console.log(`--- connection ${i} of ${opts.repeat}, over ${opts.usb ? "USB" : "Bluetooth"}`);
  const clicked = Date.now();
  let chosenMs = null;
  let listed = [];
  onPrompt = (params) => {
    listed = params.devices.map((d) => d.name);
    const device = params.devices.find((d) => (d.name ?? "").startsWith(opts.unit));
    if (!device || chosenMs !== null) return;
    chosenMs = Date.now() - clicked;
    void send("DeviceAccess.selectPrompt", { id: params.id, deviceId: device.id });
  };
  if (opts.usb && i === 1) console.log("Pick the Verisense's port in the Chrome window.");
  await evaluate(`document.getElementById(${JSON.stringify(button)}).click()`);
  const begun = `document.getElementById("stop").disabled === false || document.getElementById("result").textContent !== ""`;
  let failure = null;
  for (const end = Date.now() + Number(opts["chooser-s"]) * 1000; !(await evaluate(begun)); await sleep(200)) {
    if (Date.now() < end) continue;
    failure = `${opts.unit} was not chosen within ${opts["chooser-s"]} s (the chooser listed ${JSON.stringify(listed)})`;
    break;
  }
  if (failure === null) {
    // Connecting can take the pairing time and two retries; then the stream.
    const end = Date.now() + 180000 + Number(opts.seconds) * 1000;
    while (!(await evaluate(ready))) {
      await showLog();
      if (Date.now() > end) {
        failure = "the page did not finish";
        break;
      }
      await sleep(500);
    }
  }
  await showLog();
  const text = await evaluate(`document.getElementById("result").textContent`);
  results.push({ connection: i, chosenMs, ...(text ? JSON.parse(text) : { ok: false, failure }) });
  if (failure !== null) break;
}

const ok = results.every((r) => r.ok) && pageErrors.length === 0;
const report = JSON.stringify({ unit: opts.unit, link: opts.usb ? "USB" : "BLE", ok, pageErrors, results }, null, 2);
console.log(report);
if (opts.out) await writeFile(opts.out, report);
await send("Browser.close").catch(() => {});
stopAll();
process.exit(ok ? 0 : 1);
