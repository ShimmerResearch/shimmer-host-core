/**
 * The web HIL (DEV-1345): Shimmer Capture (Rust) on a real Shimmer over Web Bluetooth, or over
 * Bluetooth Classic through Web Serial, in headless Chrome.
 *
 * verify.mjs proves the page against the recorded sensor; this proves it against a real unit and
 * real firmware, through the browser's own Bluetooth. Web Bluetooth connects only once a person
 * picks the device in Chrome's chooser, so the chooser is answered over the DevTools protocol
 * instead: `DeviceAccess.deviceRequestPrompted` lists what it found, and `DeviceAccess.selectPrompt`
 * picks the unit named. Headless Chrome on Windows has Web Bluetooth and the PC's adapter, so no
 * window opens; on macOS too, run from a terminal app that macOS lets use Bluetooth.
 *
 *     node examples/capture/hil.mjs --unit Shimmer3R-2F31          (from bindings/typescript)
 *     npm run hil:capture -- --unit Shimmer3R-2F31 --seconds 20
 *
 * Bluetooth Classic, through Web Serial: Chrome's port chooser has no DevTools answer. Chrome
 * keeps a Bluetooth port a person allowed for as long as that Chrome runs (it does not save it in
 * the profile), and the page reconnects it with no chooser. So --allow-classic starts a bench
 * Chrome that outlives the test, on its own DevTools port (--cdp, by default 9345), where a person
 * allows the unit's port once. Runs with --classic attach to that Chrome, each in a tab of its
 * own, until it is closed. One allowed port only: Web Serial gives no name, so with two the page
 * cannot tell which is which.
 *
 *     node examples/capture/hil.mjs --unit Shimmer3-3E36 --allow-classic    (once: pick the port)
 *     node examples/capture/hil.mjs --unit Shimmer3-3E36 --classic
 *
 * It starts the example's server and Chrome itself, runs the items below in order, prints PASS,
 * FAIL or NOT_COVERED for each, writes hil/out/<time>-web/report.json in hil/SPEC.md's format,
 * and exits non-zero if anything failed. Build the binding and the module first, as for
 * `npm run example:capture`.
 *
 * The unit and the PC's Bluetooth adapter are shared with the other HILs: claim them first. The
 * page has no SD card controls, and this writes no configuration: the unit is left as it was found.
 *
 * Items (hil/SPEC.md):
 *   smoke.quick         one BLE link: battery, stream 5 s, stop, stream 5 s, stop, disconnect
 *   link.reconnect_loop five fresh BLE links, each streaming 5 s
 *   web.connect         the chooser lists the unit, it is picked, and the handshake identifies it
 *   web.battery_status  Read battery, then Read status
 *   web.stream          Start stream, then --seconds of it: the rate, the samples received, none discarded
 *   web.stop            Stop stream: READY again
 *   web.data_rate       the firmware's throughput test
 *   web.reconnect       Disconnect, a rest, then connect again through the chooser
 *   web.page_errors     only when the page threw
 */

import { spawn } from "node:child_process";
import { access, mkdir, readFile, writeFile } from "node:fs/promises";
import { release, tmpdir, type as osType } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { reportedPath } from "./hil-serial.mjs";

const { values: opts } = parseArgs({
  options: {
    unit: { type: "string" },
    seconds: { type: "string", default: "10" },
    chrome: { type: "string" },
    port: { type: "string", default: "8135" },
    // DevTools: 9335 for BLE, 9345 for the bench Chrome of Bluetooth Classic.
    cdp: { type: "string" },
    out: { type: "string" },
    "chooser-s": { type: "string", default: "30" },
    // Under 90 % of this the data-rate item fails; no floor by default.
    "baseline-kibps": { type: "string" },
    // Comma-separated HIL item ids. With none, run the browser suite plus the two cross-binding checks.
    items: { type: "string" },
    // A Chrome window rather than headless, to compare the two.
    headed: { type: "boolean", default: false },
    // Bluetooth Classic, through the serial port allowed once with --allow-classic.
    classic: { type: "boolean", default: false },
    "allow-classic": { type: "boolean", default: false },
    // The bench Chrome's profile, kept apart from any other Chrome on the PC.
    profile: { type: "string" },
  },
});
if (!opts.unit) {
  console.error("usage: hil.mjs --unit <the start of the unit's BLE name, e.g. Shimmer3R-2F31> [--seconds 10]");
  process.exit(2);
}

const ROOT = new URL("../../../../", import.meta.url);
const TRANSPORT = opts.classic || opts["allow-classic"] ? "classic" : "ble";
const CDP = opts.cdp ?? (TRANSPORT === "classic" ? "9345" : "9335");
/** Bluetooth Classic's Chrome outlives each run: it holds the port a person allowed. */
const BENCH_CHROME = TRANSPORT === "classic";
const SERVE = fileURLToPath(new URL("./serve.mjs", import.meta.url));
const SECONDS = Number(opts.seconds);
const ALL_ITEMS = [
  "smoke.quick",
  "link.reconnect_loop",
  "web.connect",
  "web.battery_status",
  "web.stream",
  "web.stop",
  "web.data_rate",
  "web.reconnect",
];
const SELECTED_ITEMS = new Set(opts.items ? opts.items.split(",").map((s) => s.trim()).filter(Boolean) : ALL_ITEMS);
/** Between two links of our own, as the Python HIL rests (hil/SPEC.md; hil/conftest.py SETTLE_S). */
const REST_MS = 8000;
/** When this run last closed a link: the next opens only REST_MS after it. */
let linkClosedAt = 0;
async function rest() {
  const wait = linkClosedAt + REST_MS - Date.now();
  if (wait > 0) await sleep(wait);
}
/** How far the stream's rate may be from the configured one. */
const RATE_TOLERANCE = 0.02;
/** The least share of the samples due that must arrive, in percent. */
const RECEIVED_MIN = 99;
const CHROME_CANDIDATES = [
  opts.chrome,
  process.env.CHROME,
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "/usr/bin/google-chrome",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
].filter(Boolean);

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const started = Date.now();
const at = () => `${((Date.now() - started) / 1000).toFixed(1).padStart(6)} s`;

/**
 * Counts what Chrome delivers to the page, beneath all of the page's own code: every
 * characteristicvaluechanged event on every characteristic the page listens to, with its size and
 * the silences between them. Installed before the page's scripts on every load, so the page's BLE
 * wrapper cannot see or change it. With it, a sample the library never decoded can be told apart
 * from one whose bytes never reached the page.
 */
const BLE_TAP = `(() => {
  const C = globalThis.BluetoothRemoteGATTCharacteristic;
  if (!C || globalThis.bleTap) return;
  const tap = { bytes: 0, notifications: 0, largest: 0, lastAtMs: NaN, silences: [] };
  const tapped = new WeakSet();
  function count(e) {
    const v = e.target.value;
    if (!v) return;
    const now = performance.now();
    const quiet = now - tap.lastAtMs;
    if (quiet > 100 && tap.silences.length < 200) tap.silences.push({ endMs: now, ms: Math.round(quiet) });
    tap.lastAtMs = now;
    tap.bytes += v.byteLength;
    tap.notifications++;
    if (v.byteLength > tap.largest) tap.largest = v.byteLength;
  }
  const add = C.prototype.addEventListener;
  C.prototype.addEventListener = function (type, listener, options) {
    if (type === "characteristicvaluechanged" && !tapped.has(this)) {
      tapped.add(this);
      add.call(this, type, count);
    }
    return add.call(this, type, listener, options);
  };
  tap.snapshot = () => ({ bytes: tap.bytes, notifications: tap.notifications, atMs: performance.now() });
  tap.since = (m) => ({
    bytes: tap.bytes - m.bytes,
    notifications: tap.notifications - m.notifications,
    largest: tap.largest,
    // Silences that began after the mark: the quiet before the stream's first notification is not one.
    silences: tap.silences.filter((q) => q.endMs - q.ms >= m.atMs),
  });
  globalThis.bleTap = tap;
})();`;

/**
 * The stream's bytes, accounted for: what Chrome delivered against what the library decoded, and
 * the device's gaps against Chrome's silences. `wire` is the bytes per sample the delivered bytes
 * give; a residual larger than a notification or two means bytes reached the page that did not
 * become samples.
 */
function account(tap, samples, gaps, periodMs) {
  const wire = Math.round(tap.bytes / samples);
  const residual = tap.bytes - samples * wire;
  const tolerance = 2 * Math.max(tap.largest, wire);
  const missing = gaps.reduce((n, g) => n + g.missing, 0);
  // A gap the device's timestamps show, right after Chrome went quiet: the link stalled, and the
  // samples made while it was stalled never came.
  const afterSilence = gaps.filter((g) => tap.silences.some((q) => Math.abs(q.endMs - g.atMs) < 50)).length;
  const longest = tap.silences.reduce((m, q) => Math.max(m, q.ms), 0);
  const verdict =
    Math.abs(residual) <= tolerance
      ? `every byte Chrome delivered became samples, so the ${missing} missing never reached the page`
      : `${residual} bytes reached the page but did not become samples`;
  return {
    wire,
    residual,
    missing,
    afterSilence,
    longestSilenceMs: longest,
    note:
      `Chrome delivered ${tap.bytes} bytes in ${tap.notifications} notifications (largest ${tap.largest}), ` +
      `${samples} samples of ${wire} bytes, residual ${residual}: ${verdict}; ` +
      `${gaps.length} gap${gaps.length === 1 ? "" : "s"} by the device's timestamps (${gaps.map((g) => g.missing).join(", ") || "none"}), ` +
      `${afterSilence} right after a silence; Chrome silent over 100 ms ${tap.silences.length} times, longest ${longest} ms ` +
      `(${Math.round(longest / periodMs)} samples' worth)`,
  };
}

// ---------------------------------------------------------------------------
// The server, Chrome, and the DevTools connection
// ---------------------------------------------------------------------------

const children = [];
function start(cmd, args, env, stdio) {
  const child = spawn(cmd, args, { env: { ...process.env, ...env }, stdio });
  children.push(child);
  return child;
}
function stopAll() {
  for (const c of children) if (c.exitCode === null) c.kill();
}
process.on("exit", stopAll);

async function waitFor(url, ms) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(250)) {
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      /* not up yet */
    }
  }
  throw new Error(`${url} never came up`);
}

const BASE = `http://localhost:${opts.port}/`;
start(process.execPath, [SERVE], { PORT: opts.port }, ["ignore", "ignore", "inherit"]);
const chromePath = await (async () => {
  for (const c of CHROME_CANDIDATES) {
    try {
      await access(c);
      return c;
    } catch {
      /* next */
    }
  }
  throw new Error("no Chrome or Edge found: pass --chrome <path>");
})();
// A fresh profile for BLE. For Bluetooth Classic the bench Chrome's own, kept apart from any other.
const profile = BENCH_CHROME
  ? (opts.profile ?? fileURLToPath(new URL("hil/out/web-chrome-profile/", ROOT)))
  : join(tmpdir(), `shimmer-web-hil-${process.pid}`);
const chromeArgs = [
  ...(opts.headed || BENCH_CHROME ? [] : ["--headless=new"]),
  "--disable-gpu",
  "--no-first-run",
  "--no-default-browser-check",
  `--remote-debugging-port=${CDP}`,
  `--user-data-dir=${profile}`,
  "about:blank",
];
const chromeUp = () =>
  fetch(`http://127.0.0.1:${CDP}/json/version`).then(
    (r) => r.ok,
    () => false,
  );
if (!BENCH_CHROME) {
  await mkdir(profile, { recursive: true });
  start(chromePath, chromeArgs, {}, "ignore");
} else if (!(await chromeUp())) {
  if (!opts["allow-classic"]) {
    console.error(
      `No bench Chrome on DevTools port ${CDP}. Run with --allow-classic first, allow the unit's port in ` +
        "the window it opens, and leave that window open.",
    );
    stopAll();
    process.exit(2);
  }
  // Not one of `children`: it outlives this run, and holds the allowed port for the next.
  await mkdir(profile, { recursive: true });
  spawn(chromePath, chromeArgs, { detached: true, stdio: "ignore" }).unref();
}
await waitFor(BASE, 15000);
await waitFor(`http://127.0.0.1:${CDP}/json/version`, 15000);
const browser = await (await fetch(`http://127.0.0.1:${CDP}/json/version`)).json();

const target = await (await fetch(`http://127.0.0.1:${CDP}/json/new?about:blank`, { method: "PUT" })).json();
/** This run's tab, closed at the end: in the bench Chrome, the rest of the browser stays. */
const closeTab = () => fetch(`http://127.0.0.1:${CDP}/json/close/${target.id}`).catch(() => {});
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => ((ws.onopen = resolve), (ws.onerror = reject)));
let nextId = 0;
const pending = new Map();
const listeners = new Set();
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id) {
    const p = pending.get(msg.id);
    pending.delete(msg.id);
    if (msg.error) p.reject(new Error(JSON.stringify(msg.error)));
    else p.resolve(msg.result);
  } else for (const l of listeners) l(msg);
};
const send = (method, params = {}) =>
  new Promise((resolve, reject) => {
    const id = ++nextId;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
/** An expression in the page, run as a user's click would run it (Web Bluetooth needs that). */
async function evaluate(expression) {
  const r = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
    userGesture: true,
    replMode: true,
  });
  if (r.exceptionDetails) {
    const d = r.exceptionDetails;
    throw new Error(d.exception?.description ?? `${d.text} ${JSON.stringify(d.exception?.value ?? d.exception ?? null)}`);
  }
  return r.result.value;
}
const pageErrors = [];
listeners.add((msg) => {
  if (msg.method === "Runtime.exceptionThrown") {
    pageErrors.push(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text);
  }
});
await send("Page.enable");
await send("Runtime.enable");
await send("DeviceAccess.enable");
await send("Page.addScriptToEvaluateOnNewDocument", { source: BLE_TAP });

// ---------------------------------------------------------------------------
// The page, through what it shows and its `capture` handle (app.js)
// ---------------------------------------------------------------------------

const page = () =>
  evaluate(`({ state: capture.state, busy: capture.busy, identity: capture.identity, samples: capture.samples,
    received: capture.received, discarded: capture.discarded, missing: capture.missing, samplingRate: capture.samplingRate,
    dataRate: capture.dataRate })`);
const text = (id) => evaluate(`document.getElementById(${JSON.stringify(id)}).textContent`);
const click = (id) =>
  evaluate(`(() => { const b = document.getElementById(${JSON.stringify(id)});
    if (b.disabled) throw new Error("${id} is disabled"); b.click(); return true; })()`);
const lastLog = async (n = 3) =>
  (await evaluate(`[...document.querySelectorAll('#log .log-line')].map(l => l.textContent)`)).slice(-n).join(" / ");
const logLines = () => evaluate(`[...document.querySelectorAll('#log .log-line')].map(l => l.textContent)`);

async function until(test, ms, what) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(250)) if (await test()) return;
  throw new Error(`timed out after ${ms / 1000} s waiting for ${what}; the log: ${await lastLog()}`);
}
const settled = (state) => async () => {
  const p = await page();
  return p.state === state && !p.busy;
};

async function openPage() {
  await send("Page.navigate", { url: BASE });
  // Connect BLE is enabled once the library has loaded.
  await until(
    () => evaluate(`typeof capture !== "undefined" && !document.getElementById("btnBle").disabled`).catch(() => false),
    20000,
    "the page and its library",
  );
}

/** Click Connect BLE and answer the chooser with the unit. Resolves with what it took. */
async function connectBle() {
  let chosen = null;
  let listed = [];
  const onPrompt = async (msg) => {
    if (msg.method !== "DeviceAccess.deviceRequestPrompted" || chosen) return;
    listed = msg.params.devices.map((d) => d.name);
    const device = msg.params.devices.find((d) => (d.name ?? "").startsWith(opts.unit));
    if (!device) return;
    chosen = { name: device.name, after: Date.now() - clicked };
    await send("DeviceAccess.selectPrompt", { id: msg.params.id, deviceId: device.id });
  };
  listeners.add(onPrompt);
  await rest();
  const logFrom = (await logLines()).length;
  const clicked = Date.now();
  try {
    await click("btnBle");
    await until(
      () => chosen !== null,
      Number(opts["chooser-s"]) * 1000,
      `${opts.unit} in the chooser (it listed ${JSON.stringify(listed)})`,
    );
    await until(
      async () => {
        const p = await page();
        if (p.state === "READY" && !p.busy && p.identity) return true;
        // Back to DISCONNECTED and idle: the link or the handshake failed.
        if (p.state === "DISCONNECTED" && !p.busy) throw new Error(`the page did not connect: ${await lastLog()}`);
        return false;
      },
      60000,
      "the handshake",
    );
    const retries = (await logLines()).slice(logFrom).filter((l) => /to open the link failed/.test(l)).length;
    return { chooserMs: chosen.after, connectMs: Date.now() - clicked, device: chosen.name, retries };
  } finally {
    listeners.delete(onPrompt);
  }
}

/** What a stream at `rateHz` needs of the link: each packet is its data, a type byte and a 1-byte CRC. */
function needs(rateHz) {
  const size = Number(/packet size (\d+)/.exec(unitIdentity?.summary ?? "")?.[1]);
  if (!Number.isFinite(size) || !rateHz) return "the packet size is not known";
  return `a stream at ${rateHz} Hz of ${size + 2}-byte packets needs ${((rateHz * (size + 2)) / 1024).toFixed(1)} KiB/s`;
}

/** Click Reconnect Bluetooth Classic: the one serial port this profile allows, with no chooser. */
async function connectClassic() {
  const allowed = await evaluate("capture.allowedClassicPorts");
  if (allowed !== 1) {
    throw new Error(
      allowed === 0
        ? "no Bluetooth Classic port is allowed in the bench Chrome: run with --allow-classic"
        : `${allowed} Bluetooth Classic ports are allowed in the bench Chrome, and Web Serial cannot tell them apart`,
    );
  }
  await rest();
  const clicked = Date.now();
  await click("btnClassicAgain");
  await until(
    async () => {
      const p = await page();
      if (p.state === "READY" && !p.busy && p.identity) return true;
      if (p.state === "DISCONNECTED" && !p.busy) throw new Error(`the page did not connect: ${await lastLog()}`);
      return false;
    },
    60000,
    "the handshake",
  );
  return { chooserMs: 0, connectMs: Date.now() - clicked, device: "the allowed serial port", retries: 0 };
}

const connect = TRANSPORT === "classic" ? connectClassic : connectBle;

async function disconnect() {
  try {
    await click("btnDisconnect");
    await until(settled("DISCONNECTED"), 15000, "the page to disconnect");
  } finally {
    linkClosedAt = Date.now();
  }
}

// ---------------------------------------------------------------------------
// The items
// ---------------------------------------------------------------------------

const results = [];
let unitIdentity = null;
function record(id, status, note) {
  results.push({ id, status, runs: 1, note: `${opts.unit} ${TRANSPORT}: ${note}`.slice(0, 2000) });
  console.log(`${at()} ${status.toUpperCase().padEnd(11)} ${id}  ${note}`);
}
/** Runs an item; a later item whose precondition failed is not_covered, not failed. */
async function item(id, needs, body) {
  if (!SELECTED_ITEMS.has(id)) return;
  const missing = needs.find((n) => !results.some((r) => r.id === n && r.status === "pass"));
  if (missing) return record(id, "not_covered", `needs ${missing}, which did not pass`);
  try {
    const { ok, note, status } = await body();
    record(id, status ?? (ok ? "pass" : "fail"), note);
  } catch (e) {
    record(id, "fail", e instanceof Error ? e.message : `threw ${JSON.stringify(e) ?? String(e)}`);
    if (process.env.HIL_DEBUG) console.log(e?.stack ?? e);
  }
}

console.log(
  `${at()} ${browser.Browser} ${opts.headed || BENCH_CHROME ? "headed" : "headless"}; the page at ${BASE}; ` +
    `unit ${opts.unit} over ${TRANSPORT === "classic" ? "Bluetooth Classic (Web Serial)" : "BLE"}`,
);
await openPage();

if (opts["allow-classic"]) {
  // Once per bench Chrome: a person picks the unit's port in its chooser, and it keeps it while it runs.
  console.log(
    `${at()} In the Chrome window: press "Connect Bluetooth Classic" and pick ${opts.unit}'s port. ` +
      "Waiting up to 10 minutes for the page to be READY.",
  );
  await until(
    async () => (await page()).state === "READY" && !(await page()).busy,
    600000,
    "the page to be READY over Bluetooth Classic",
  );
  await disconnect();
  const allowed = await evaluate("capture.allowedClassicPorts");
  console.log(
    `${at()} Allowed: ${allowed} Bluetooth Classic port${allowed === 1 ? "" : "s"} in the bench Chrome ` +
      `(DevTools port ${CDP}). Leave its window open, minimised if you like: runs with --classic reuse ` +
      `${allowed === 1 ? "the port" : "one, if only one"} until that Chrome is closed.`,
  );
  const closed = new Promise((resolve) => (ws.onclose = resolve));
  ws.close();
  await closed;
  await closeTab();
  stopAll();
  process.exit(allowed === 1 ? 0 : 1);
}

const support = await evaluate(`({ bluetooth: "bluetooth" in navigator, serial: "serial" in navigator,
  available: navigator.bluetooth ? await navigator.bluetooth.getAvailability() : false })`);

/** The rate a unit samples at: on a Shimmer3R an odd clock divider samples one tick early
 * (hil/SPEC.md, the stream checks; DEV-1238). */
function effectiveRateHz(platform, rateHz) {
  const divider = Math.round(32768 / rateHz);
  return platform === "shimmer3r" && divider % 2 ? 32768 / (2 * Math.floor(divider / 2)) : 32768 / divider;
}

function platformOf(identity) {
  const hw = identity?.hw ?? "";
  return /^Shimmer3R\b/.test(hw) ? "shimmer3r" : /^Shimmer3\b/.test(hw) ? "shimmer3" : "unknown";
}

/**
 * hil/SPEC.md's stream figures, over the samples of one interval, each [device timestamp ms, page
 * time ms, accel magnitude or null] (`capture.recentSamples`): missing and repeated by the device's
 * timestamps, the rate by their median step, the longest silence between arrivals, the mean accel.
 */
function figures(samples, expectedHz) {
  const periodMs = 1000 / expectedHz;
  const steps = [];
  let missing = 0;
  let repeated = 0;
  let longestSilenceMs = 0;
  for (let i = 1; i < samples.length; i++) {
    const step = samples[i][0] - samples[i - 1][0];
    steps.push(step);
    if (step === 0) repeated++;
    if (step > 1.5 * periodMs) missing += Math.round(step / periodMs) - 1;
    longestSilenceMs = Math.max(longestSilenceMs, samples[i][1] - samples[i - 1][1]);
  }
  steps.sort((a, b) => a - b);
  const m = steps.length >> 1;
  const median = steps.length % 2 ? steps[m] : (steps[m - 1] + steps[m]) / 2;
  const accel = samples.map((x) => x[2]).filter((a) => a !== null);
  return {
    samples: samples.length,
    missing,
    repeated,
    expectedHz,
    measuredHz: steps.length ? 1000 / median : 0,
    longestSilenceMs,
    accelMs2: accel.length ? accel.reduce((a, b) => a + b, 0) / accel.length : null,
  };
}

function streamProblems(s, { maxLossPercent, rateTolerance, maxSilenceMs, accelToleranceMs2 = null }) {
  if (s.samples < 2) return [`only ${s.samples} sample(s) arrived`];
  const lossPercent = (100 * s.missing) / (s.samples + s.missing);
  const problems = [];
  if (lossPercent > maxLossPercent) problems.push(`${s.missing} samples missing (${lossPercent.toFixed(2)} %, over ${maxLossPercent} %)`);
  if (s.repeated) problems.push(`a timestamp repeated ${s.repeated} time(s)`);
  if (Math.abs(s.measuredHz - s.expectedHz) > rateTolerance * s.expectedHz) {
    problems.push(`the rate is ${s.measuredHz.toFixed(3)} Hz, not ${s.expectedHz.toFixed(3)}`);
  }
  if (s.longestSilenceMs > maxSilenceMs) problems.push(`the stream went silent for ${(s.longestSilenceMs / 1000).toFixed(1)} s`);
  if (s.discarded) problems.push(`${s.discarded} discarded event${s.discarded === 1 ? "" : "s"}`);
  if (s.lost) problems.push(`${s.lost} samples passed the page's buffer unread, so the figures are short of them`);
  if (accelToleranceMs2 !== null && s.accelMs2 !== null && Math.abs(s.accelMs2 - 9.81) > accelToleranceMs2) {
    problems.push(`accel at rest is ${s.accelMs2.toFixed(2)} m/s^2, more than ${accelToleranceMs2} from 9.81`);
  }
  return problems;
}

/**
 * Starts a stream, takes `seconds` of it, and stops it. Every figure is over the same interval:
 * the samples that arrived from the mark after STREAMING to the end of `seconds`, read from the
 * page's bounded buffer as they come (`capture.recentSamples`).
 */
async function checkedStream(seconds, limits) {
  await evaluate(`document.querySelector('.tabs [data-tab="tabStream"]').click(); true`);
  await click("btnStreamStart");
  await until(settled("STREAMING"), 15000, "the stream to start");
  const first = await page();
  let since = (await evaluate("capture.recentSamples(0)")).count;
  const window = [];
  let lost = 0;
  for (const end = Date.now() + seconds * 1000; Date.now() < end; ) {
    await sleep(Math.min(250, Math.max(0, end - Date.now())));
    const r = await evaluate(`capture.recentSamples(${since})`);
    window.push(...r.samples);
    lost += r.lost;
    since = r.count;
  }
  const p = await page();
  const f = figures(window, effectiveRateHz(platformOf(unitIdentity), p.samplingRate));
  const summary = { ...f, discarded: p.discarded - first.discarded, lost };
  let stopError = null;
  try {
    await click("btnStreamStop");
    await until(settled("READY"), 10000, "READY after Stop");
  } catch (error) {
    stopError = error instanceof Error ? error.message : String(error);
  }
  const total = f.samples + f.missing;
  const loss = total ? (100 * f.missing) / total : 0;
  const accel = f.accelMs2 === null ? "" : `, accel ${f.accelMs2.toFixed(2)} m/s^2`;
  const note =
    `${f.samples} samples, ${f.missing} missing (${loss.toFixed(2)} %), ${f.measuredHz.toFixed(3)} Hz measured against ` +
    `${f.expectedHz.toFixed(3)}, longest silence ${f.longestSilenceMs.toFixed(0)} ms${accel}`;
  const problems = streamProblems(summary, limits);
  if (stopError) problems.push(`stop did not return READY: ${stopError}`);
  return { summary, note, problems };
}

await item("smoke.quick", [], async () => {
  // hil/SPEC.md: one link, two streams. Reconnecting is link.reconnect_loop's question.
  if (TRANSPORT !== "ble") return { status: "not_covered", note: "smoke.quick is a BLE check" };
  if (!support.bluetooth || !support.available) return { ok: false, note: `Web Bluetooth ${support.bluetooth}, adapter available ${support.available}` };
  await connectBle();
  const problems = [];
  const notes = [];
  try {
    unitIdentity = { hw: await text("idHw"), fw: await text("idFw"), rate: await text("idRate"), summary: (await page()).identity };
    await evaluate(`document.getElementById("idBatt").textContent = ""`);
    await click("btnBattery");
    await until(async () => / V\b/.test(await text("idBatt")), 10000, "the battery");
    const volts = Number(/([0-9.]+) V\b/.exec(await text("idBatt"))?.[1]);
    if (!(volts >= 3 && volts <= 4.5)) problems.push(`battery ${volts.toFixed(2)} V outside 3.0-4.5 V`);
    notes.push(`${unitIdentity.summary}; battery ${volts.toFixed(2)} V`);
    for (const n of [1, 2]) {
      const run = await checkedStream(5, { maxLossPercent: 20, rateTolerance: 0.01, maxSilenceMs: 2000 });
      notes.push(`stream ${n}: ${run.note}`);
      problems.push(...run.problems.map((p) => `stream ${n}: ${p}`));
      if (run.problems.some((p) => p.startsWith("stop did not"))) break;
    }
  } finally {
    if ((await page().catch(() => ({}))).state !== "DISCONNECTED") await disconnect().catch(() => {});
  }
  return { ok: problems.length === 0, note: `${problems.length ? problems.join("; ") + " | " : ""}${notes.join("; ")}` };
});

await item("link.reconnect_loop", [], async () => {
  if (TRANSPORT !== "ble") return { status: "not_covered", note: "link.reconnect_loop is a BLE check" };
  const notes = [];
  const problems = [];
  for (let cycle = 1; cycle <= 5; cycle++) {
    try {
      await connectBle();
      unitIdentity ??= { hw: await text("idHw"), fw: await text("idFw"), rate: await text("idRate"), summary: (await page()).identity };
      const run = await checkedStream(5, { maxLossPercent: 1, rateTolerance: 0.01, maxSilenceMs: 1000, accelToleranceMs2: 1 });
      notes.push(`cycle ${cycle}: ${run.note}`);
      problems.push(...run.problems.map((p) => `cycle ${cycle}: ${p}`));
      if ((await page()).state !== "DISCONNECTED") await disconnect();
      if (run.problems.some((p) => p.startsWith("stop did not"))) break;
    } catch (error) {
      problems.push(`cycle ${cycle} of 5: ${error instanceof Error ? error.message : String(error)}`);
      if ((await page().catch(() => ({}))).state !== "DISCONNECTED") await disconnect().catch(() => {});
      break;
    }
  }
  return { ok: problems.length === 0, note: `${problems.length ? problems.join("; ") + " | " : ""}${notes.join("; ")}` };
});

await item("web.connect", [], async () => {
  if (TRANSPORT === "classic" && !support.serial) return { ok: false, note: "this Chrome has no Web Serial" };
  if (TRANSPORT === "ble" && (!support.bluetooth || !support.available)) {
    return { ok: false, note: `Web Bluetooth ${support.bluetooth}, adapter available ${support.available}` };
  }
  const c = await connect();
  unitIdentity = { hw: await text("idHw"), fw: await text("idFw"), rate: await text("idRate"), summary: (await page()).identity };
  return {
    ok: true,
    note:
      `${c.device} chosen ${c.chooserMs} ms after the click, READY in ${(c.connectMs / 1000).toFixed(1)} s` +
      `${c.retries ? ` after ${c.retries} failed attempt${c.retries === 1 ? "" : "s"} to open the link` : ""}: ` +
      `${unitIdentity.hw}, ${unitIdentity.fw}, ${unitIdentity.rate}`,
  };
});

await item("web.battery_status", ["web.connect"], async () => {
  await evaluate(`document.getElementById("idBatt").textContent = ""`);
  await click("btnBattery");
  await until(async () => / V\b/.test(await text("idBatt")), 10000, "the battery");
  await until(settled("READY"), 5000, "READY");
  await evaluate(`document.getElementById("idStatus").replaceChildren()`);
  await click("btnStatus");
  await until(() => evaluate(`document.querySelectorAll("#idStatus span").length >= 8`), 10000, "the status");
  await until(settled("READY"), 5000, "READY");
  const flags = await evaluate(`[...document.querySelectorAll("#idStatus span.on")].map(s => s.textContent.slice(2)).join(", ")`);
  return { ok: true, note: `${await text("idBatt")}; status: ${flags || "no flags set"}` };
});

await item("web.stream", ["web.connect"], async () => {
  await evaluate(`document.querySelector('.tabs [data-tab="tabStream"]').click(); true`);
  const clicked = Date.now();
  await click("btnStreamStart");
  await until(settled("STREAMING"), 15000, "the stream to start");
  const startMs = Date.now() - clicked;
  const first = await page();
  const mark = await evaluate("bleTap.snapshot()");
  const t0 = Date.now();
  await sleep(SECONDS * 1000);
  const p = await page();
  const tap = await evaluate(`bleTap.since(${JSON.stringify(mark)})`);
  const gaps = (await evaluate("capture.gaps")).filter((g) => g.atMs >= mark.atMs);
  // What Chrome delivered is counted beneath the page for BLE only: Web Serial's reads are the page's.
  const bytes =
    TRANSPORT === "ble"
      ? account(tap, p.samples - first.samples, gaps, 1000 / p.samplingRate)
      : { note: `${gaps.length} gap${gaps.length === 1 ? "" : "s"} by the device's timestamps (${gaps.map((g) => g.missing).join(", ") || "none"})` };
  const rate = ((p.samples - first.samples) * 1000) / (Date.now() - t0);
  const expected = p.samplingRate;
  const problems = [];
  if (p.state !== "STREAMING") problems.push(`the page is ${p.state}`);
  if (!(Math.abs(rate - expected) <= expected * RATE_TOLERANCE)) problems.push(`rate ${rate.toFixed(1)} Hz`);
  if (!(p.received >= RECEIVED_MIN)) problems.push(`${p.received?.toFixed(1)} % received`);
  if (p.discarded) problems.push(`${p.discarded} discarded`);
  // In order and complete, but slower than the unit makes them: the samples are arriving late.
  const lagging = rate < expected * (1 - RATE_TOLERANCE) && p.received >= RECEIVED_MIN;
  return {
    ok: problems.length === 0,
    note:
      `${problems.length ? problems.join("; ") + " | " : ""}${p.samples} samples, ${rate.toFixed(1)} Hz over ${SECONDS} s ` +
      `(configured ${expected} Hz), ${p.received?.toFixed(1)} % received, ${p.discarded} discarded; STREAMING ${startMs} ms after Start` +
      `${lagging ? `; the samples arrive in order but slower than the unit makes them, so the stream fell behind (${needs(expected)})` : ""}` +
      `. ${bytes.note}`,
  };
});

await item("web.stop", ["web.stream"], async () => {
  const clicked = Date.now();
  await click("btnStreamStop");
  await until(settled("READY"), 10000, "READY");
  return { ok: true, note: `READY ${Date.now() - clicked} ms after Stop` };
});

await item("web.data_rate", ["web.connect"], async () => {
  // A stream that web.stop did not end would refuse the test.
  if ((await page()).state === "STREAMING") {
    await click("btnStreamStop");
    await until(settled("READY"), 10000, "READY");
  }
  await evaluate(`document.querySelector('.tabs [data-tab="tabTest"]').click(); true`);
  const mark = await evaluate("bleTap.snapshot()");
  await click("btnRateTest");
  await until(async () => (await page()).dataRate !== null && (await settled("READY")()), 30000, "the test's result");
  const r = (await page()).dataRate;
  const tap = await evaluate(`bleTap.since(${JSON.stringify(mark)})`);
  const delivered =
    TRANSPORT === "ble"
      ? `Chrome delivered ${tap.bytes} bytes in ${tap.notifications} notifications (largest ${tap.largest})`
      : "over Bluetooth Classic";
  const floor = opts["baseline-kibps"] ? 0.9 * Number(opts["baseline-kibps"]) : 0;
  const ok = r.complete && r.kibPerS > floor;
  const expected = (await page()).samplingRate;
  const steady = r.steadyKibPerS === null ? "" : `; steady ${r.steadyKibPerS.toFixed(2)} KiB/s from 1 s in`;
  return { ok, note: `${r.message}${steady}${floor ? ` (floor ${floor.toFixed(1)} KiB/s)` : ""}; ${delivered}; ${needs(expected)}` };
});

await item("web.reconnect", ["web.connect"], async () => {
  // A link an earlier item lost has already left the page disconnected. connect() rests first.
  if ((await page()).state !== "DISCONNECTED") await disconnect();
  const c = await connect();
  return {
    ok: true,
    note:
      `disconnected, rested ${REST_MS / 1000} s, and READY again in ${(c.connectMs / 1000).toFixed(1)} s` +
      `${c.retries ? ` after ${c.retries} failed attempt${c.retries === 1 ? "" : "s"} to open the link` : ""}`,
  };
});

if ((await page().catch(() => ({}))).state !== "DISCONNECTED") await disconnect().catch(() => {});
if (pageErrors.length) record("web.page_errors", "fail", pageErrors.slice(0, 3).join(" | "));

// ---------------------------------------------------------------------------
// The report, in hil/SPEC.md's format
// ---------------------------------------------------------------------------

async function library() {
  const { loadWasm } = await import(new URL("bindings/typescript/dist/wasm.js", ROOT).href);
  const wasm =
    process.env.SHIMMER_LOGANDSTREAM_WASM ??
    fileURLToPath(new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", ROOT));
  const lib = await loadWasm(await readFile(wasm));
  return { version: lib.version, abi: lib.abiVersion, path: reportedPath(wasm) };
}
async function commit() {
  const git = (...args) =>
    new Promise((resolve) => {
      const p = spawn("git", ["-C", fileURLToPath(ROOT), ...args], { stdio: ["ignore", "pipe", "ignore"] });
      let s = "";
      p.stdout.on("data", (d) => (s += d));
      p.on("close", () => resolve(s.trim()));
    });
  const head = await git("rev-parse", "HEAD");
  return head ? head + ((await git("status", "--porcelain", "--untracked-files=no")) ? "+dirty" : "") : "unknown";
}

const platform = platformOf(unitIdentity);
const stamp = new Date().toISOString().replace(/[-:]/g, "").replace("T", "-").slice(0, 15);
const outDir = opts.out ?? fileURLToPath(new URL(`hil/out/${stamp}-web/`, ROOT));
await mkdir(outDir, { recursive: true });
const report = {
  schema: "shimmer-logandstream-hil-report/1",
  kind: "automated",
  binding: "web",
  subject: `shimmer-logandstream: Shimmer Capture (Rust) in Chrome (${TRANSPORT === "classic" ? "Web Serial" : "Web Bluetooth"})`,
  commit: await commit(),
  library: await library(),
  browser: browser.Browser,
  os: `${osType()} ${release()}`,
  // Never the host's name or the user's: hil/SPEC.md.
  bench: "unnamed",
  operator: "",
  created: new Date().toISOString().replace(/\.\d+Z$/, "Z"),
  duration_s: Math.round((Date.now() - started) / 1000),
  units: [{ name: opts.unit, platform: platform === "unknown" ? "" : platform, transports: [TRANSPORT], identity: unitIdentity?.summary ?? null }],
  results: results.sort((a, b) => a.id.localeCompare(b.id)),
};
await writeFile(join(outDir, "report.json"), JSON.stringify(report, null, 2) + "\n");
const failed = results.filter((r) => r.status === "fail").length;
console.log(`${at()} ${results.length - failed}/${results.length} not failed; ${join(outDir, "report.json")}`);
// The socket closed before exiting: on Windows, process.exit() with it still closing trips libuv.
const closed = new Promise((resolve) => (ws.onclose = resolve));
ws.close();
await closed;
await closeTab();
stopAll();
process.exit(failed ? 1 : 0);
