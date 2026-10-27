/**
 * The web HIL (DEV-1345): Shimmer Capture on a real Shimmer3R over Web Bluetooth, in headless Chrome.
 *
 * verify.mjs proves the page against the mock; this proves it against a real unit and real
 * firmware, through the browser's own Bluetooth. Web Bluetooth connects only once a person picks the
 * device in Chrome's chooser, so the chooser is answered over the DevTools protocol instead:
 * `DeviceAccess.deviceRequestPrompted` lists what it found, and `DeviceAccess.selectPrompt` picks
 * the unit named. Headless Chrome on Windows has Web Bluetooth and the PC's adapter, so no window
 * opens.
 *
 *     node examples/capture/common/dev/hil.mjs --unit Shimmer3R-2F31      (from bindings/typescript)
 *     npm run hil:capture -- --unit Shimmer3R-2F31 --seconds 20
 *
 * It starts the example's server and Chrome itself, runs the items below in order, prints PASS,
 * FAIL or NOT_COVERED for each, writes hil/out/<time>-web/report.json in the Python HIL's format
 * (hil/README.md), and exits non-zero if anything failed. Build the binding and the module first,
 * as for `npm run example:capture`.
 *
 * The unit and the PC's Bluetooth adapter are shared with the other HILs: claim them first. The
 * page is never asked to log to, read or clear the unit's SD card, which may hold someone's data.
 *
 * Items:
 *   web.connect      the chooser lists the unit, it is picked, and the page connects and identifies it
 *   web.stream_core  Start stream hands the link to the core, which streams --seconds (loss, rate)
 *   web.hand_back    Stop stream gives the link back, and the SDK reads the unit again
 *   web.data_rate    the page's throughput test, through the SDK, on the link it took back
 *   web.reconnect    Disconnect, then connect again through the chooser
 *   web.stream_sdk   the same stream through the SDK (?core=sdk), for comparison
 */

import { spawn } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: opts } = parseArgs({
  options: {
    unit: { type: "string" },
    seconds: { type: "string", default: "10" },
    chrome: { type: "string" },
    port: { type: "string", default: "8135" },
    cdp: { type: "string", default: "9335" },
    out: { type: "string" },
    "chooser-s": { type: "string", default: "30" },
    // Under this throughput the data-rate item fails; none by default.
    "baseline-kbps": { type: "string" },
  },
});
if (!opts.unit) {
  console.error(
    "usage: hil.mjs --unit <the start of the unit's BLE name, e.g. Shimmer3R-2F31> [--seconds 10]",
  );
  process.exit(2);
}

const ROOT = new URL("../../../../../../", import.meta.url);
const SERVE = fileURLToPath(new URL("../../serve.mjs", import.meta.url));
const SECONDS = Number(opts.seconds);
/** Between two links of our own, as the Python HIL rests (hil/conftest.py SETTLE_S). */
const REST_MS = 8000;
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

// ---------------------------------------------------------------------------
// The server, Chrome, and the DevTools connection
// ---------------------------------------------------------------------------

const children = [];
function start(cmd, args, env = {}) {
  const child = spawn(cmd, args, {
    env: { ...process.env, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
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
start(process.execPath, [SERVE], {
  PORT: opts.port,
  CAPTURE_CORE_DEFAULT: "off",
});
const chromePath = await (async () => {
  const { access } = await import("node:fs/promises");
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
const profile = join(tmpdir(), `shimmer-web-hil-${process.pid}`);
start(chromePath, [
  "--headless=new",
  "--disable-gpu",
  "--no-first-run",
  "--no-default-browser-check",
  `--remote-debugging-port=${opts.cdp}`,
  `--user-data-dir=${profile}`,
  "about:blank",
]);
await waitFor(BASE, 15000);
await waitFor(`http://127.0.0.1:${opts.cdp}/json/version`, 15000);
const browser = await (
  await fetch(`http://127.0.0.1:${opts.cdp}/json/version`)
).json();

const target = await (
  await fetch(`http://127.0.0.1:${opts.cdp}/json/new?about:blank`, {
    method: "PUT",
  })
).json();
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise(
  (resolve, reject) => ((ws.onopen = resolve), (ws.onerror = reject)),
);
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
/** An expression in the page, as a click from the user would run it (Web Bluetooth needs that). */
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
    throw new Error(
      d.exception?.description ??
        `${d.text} ${JSON.stringify(d.exception?.value ?? d.exception ?? null)}`,
    );
  }
  return r.result.value;
}
const pageErrors = [];
listeners.add((msg) => {
  if (msg.method === "Runtime.exceptionThrown") {
    pageErrors.push(
      msg.params.exceptionDetails.exception?.description ??
        msg.params.exceptionDetails.text,
    );
  }
});
await send("Page.enable");
await send("Runtime.enable");
await send("DeviceAccess.enable");

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

const logLines = () =>
  evaluate(
    `[...document.querySelectorAll('#log .log-line')].map(l => l.textContent)`,
  );
async function until(test, ms, what) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(250))
    if (await test()) return;
  throw new Error(`timed out after ${ms / 1000} s waiting for ${what}`);
}
async function logSince(n, pattern, ms, what) {
  let found = null;
  await until(
    async () => {
      found = (await logLines()).slice(n).find((l) => pattern.test(l)) ?? null;
      return found !== null;
    },
    ms,
    what,
  );
  return found;
}
const stats = () =>
  evaluate(`Object.fromEntries([...document.querySelectorAll('#stats > div')].map(d =>
    [d.querySelector('.stat-label').textContent, d.querySelector('.stat-value').textContent]))`);
const identity = () =>
  evaluate(
    `({ name: idName.textContent, hw: idHw.textContent, fw: idFw.textContent, link: idLink.textContent })`,
  );
const connected = async () => /Shimmer3R/.test((await identity()).hw);

async function openPage(core) {
  await send("Page.navigate", { url: `${BASE}?core=${core}` });
  await until(
    () =>
      evaluate(
        `document.readyState === 'complete' && !!document.getElementById('btnBle')`,
      ),
    15000,
    "the page",
  );
}

/** Click Connect BLE and answer the chooser with the unit. Resolves with what it took. */
async function connectBle() {
  let chosen = null;
  let listed = [];
  const onPrompt = async (msg) => {
    if (msg.method !== "DeviceAccess.deviceRequestPrompted" || chosen) return;
    listed = msg.params.devices.map((d) => d.name);
    const device = msg.params.devices.find((d) =>
      (d.name ?? "").startsWith(opts.unit),
    );
    if (!device) return;
    chosen = { name: device.name, after: Date.now() - clicked };
    await send("DeviceAccess.selectPrompt", {
      id: msg.params.id,
      deviceId: device.id,
    });
  };
  listeners.add(onPrompt);
  const clicked = Date.now();
  try {
    await evaluate(`document.getElementById('btnBle').click(); true`);
    await until(
      () => chosen !== null,
      Number(opts["chooser-s"]) * 1000,
      `${opts.unit} in the chooser (it listed ${JSON.stringify(listed)})`,
    );
    await until(connected, 60000, "the page to connect and identify the unit");
    // The page's own post-connect reads go on after the identity lands.
    await sleep(3000);
    return {
      chooserMs: chosen.after,
      connectMs: Date.now() - clicked,
      device: chosen.name,
    };
  } finally {
    listeners.delete(onPrompt);
  }
}

async function disconnect() {
  await evaluate(`document.getElementById('btnDisconnect').click(); true`);
  await until(
    async () => !(await connected()),
    15000,
    "the page to disconnect",
  );
}

/** Start stream, wait `seconds` of it, and read the stats strip. */
async function streamFor(seconds, startedPattern) {
  const n = (await logLines()).length;
  await evaluate(`document.querySelector('.tabs [data-tab="tabStream"]').click();
    document.getElementById('btnStreamStart').click(); true`);
  await logSince(n, startedPattern, 60000, "the stream to start");
  await sleep(seconds * 1000);
  return stats();
}

/** The stats strip's verdict on a stream: loss and rate. */
function judgeStream(cells, seconds) {
  const loss = parseFloat(cells.Loss);
  const rate = parseFloat(cells.Rate);
  const expected = parseFloat(cells.Expected);
  const frames = Number(String(cells.Frames).replace(/,/g, ""));
  const problems = [];
  if (!(loss <= 1)) problems.push(`loss ${cells.Loss}`);
  if (!(Math.abs(rate - expected) <= expected * 0.01))
    problems.push(`rate ${cells.Rate} against ${cells.Expected}`);
  if (!(frames >= expected * seconds * 0.9))
    problems.push(`${frames} frames in ${seconds} s at ${cells.Expected}`);
  return {
    problems,
    note: `${frames} frames, ${cells.Rate} (configured ${cells.Expected}), loss ${cells.Loss}`,
  };
}

// ---------------------------------------------------------------------------
// The items
// ---------------------------------------------------------------------------

const results = [];
let unitIdentity = null;
function record(id, status, note) {
  results.push({
    id,
    status,
    runs: 1,
    note: `${opts.unit} ble: ${note}`.slice(0, 2000),
  });
  console.log(`${at()} ${status.toUpperCase().padEnd(11)} ${id}  ${note}`);
}
/** Runs an item; a later item whose precondition failed is not_covered, not failed. */
async function item(id, needs, body) {
  const missing = needs.find(
    (n) => !results.some((r) => r.id === n && r.status === "pass"),
  );
  if (missing)
    return record(id, "not_covered", `needs ${missing}, which did not pass`);
  try {
    const { ok, note } = await body();
    record(id, ok ? "pass" : "fail", note);
  } catch (e) {
    record(
      id,
      "fail",
      e instanceof Error
        ? e.message
        : `threw ${JSON.stringify(e) ?? String(e)}`,
    );
    if (process.env.HIL_DEBUG) console.log(e?.stack ?? e);
  }
}

console.log(
  `${at()} ${browser.Browser} headless; the page at ${BASE}; unit ${opts.unit}`,
);
await openPage("rust");
const bt = await evaluate(`({ bluetooth: 'bluetooth' in navigator,
  available: navigator.bluetooth ? await navigator.bluetooth.getAvailability() : false })`);

await item("web.connect", [], async () => {
  if (!bt.bluetooth || !bt.available)
    return {
      ok: false,
      note: `Web Bluetooth ${bt.bluetooth}, adapter available ${bt.available}`,
    };
  const c = await connectBle();
  unitIdentity = await identity();
  return {
    ok: true,
    note: `${c.device} chosen ${c.chooserMs} ms after the click, connected in ${(c.connectMs / 1000).toFixed(1)} s: ${unitIdentity.hw}, ${unitIdentity.fw}`,
  };
});

let coreLogFrom = 0;
await item("web.stream_core", ["web.connect"], async () => {
  coreLogFrom = (await logLines()).length;
  const cells = await streamFor(
    SECONDS,
    /streaming to this host through the core/,
  );
  const retries = (await logLines())
    .slice(coreLogFrom)
    .filter((l) => /core: .* failed .*trying again/.test(l));
  const { problems, note } = judgeStream(cells, SECONDS);
  return {
    ok: problems.length === 0,
    note: `${problems.length ? problems.join("; ") + " | " : ""}${note}${retries.length ? `; the link took ${retries.length} retr${retries.length === 1 ? "y" : "ies"} to open` : ""}`,
  };
});

await item("web.hand_back", ["web.stream_core"], async () => {
  const n = (await logLines()).length;
  const t = Date.now();
  await evaluate(`document.getElementById('btnStreamStop').click(); true`);
  const line = await logSince(
    n,
    /core: the SDK has the link again|core: the SDK could not take the link back/,
    60000,
    "the hand-back",
  );
  const lost = (await logLines()).slice(n).filter((l) => /link lost/.test(l));
  const ok =
    /has the link again/.test(line) && lost.length === 0 && (await connected());
  return {
    ok,
    note: `${ok ? "the SDK has the link again" : line} after ${((Date.now() - t) / 1000).toFixed(1)} s${lost.length ? `; ${lost[0]}` : ""}`,
  };
});

await item("web.data_rate", ["web.hand_back"], async () => {
  const r = await evaluate(`await (async () => {
    document.getElementById('tabBtnTest').click();
    await new Promise(r => setTimeout(r, 300));
    const btn = document.getElementById('btnLinkTest');
    if (btn.disabled) return { refused: btn.title || document.getElementById('linkTestNote').textContent };
    btn.click();
    await new Promise(r => setTimeout(r, 500));
    for (let i = 0; i < 300 && btn.disabled; i++) await new Promise(r => setTimeout(r, 100));
    return { pill: document.getElementById('linkSpeedPill').textContent,
      note: document.getElementById('linkTestNote').textContent };
  })()`);
  if (r.refused)
    return { ok: false, note: `the page refused it: ${r.refused}` };
  const kbps = parseFloat(r.pill);
  const floor = opts["baseline-kbps"] ? 0.9 * Number(opts["baseline-kbps"]) : 0;
  const ok = Number.isFinite(kbps) && kbps > floor;
  return {
    ok,
    note: `${r.pill}${floor ? ` (floor ${floor.toFixed(1)})` : ""}${r.note ? `; ${r.note}` : ""}`,
  };
});

await item("web.reconnect", ["web.connect"], async () => {
  await disconnect();
  await sleep(REST_MS);
  const c = await connectBle();
  return {
    ok: true,
    note: `disconnected, rested ${REST_MS / 1000} s, and connected again in ${(c.connectMs / 1000).toFixed(1)} s`,
  };
});

await item("web.stream_sdk", ["web.connect"], async () => {
  if (await connected()) await disconnect();
  await sleep(REST_MS);
  await openPage("sdk");
  await connectBle();
  const cells = await streamFor(
    SECONDS,
    /streaming to this host$|streaming to this host\b(?! through)/,
  );
  await evaluate(`document.getElementById('btnStreamStop').click(); true`);
  await sleep(1500);
  const { problems, note } = judgeStream(cells, SECONDS);
  return {
    ok: problems.length === 0,
    note: `through the SDK: ${problems.length ? problems.join("; ") + " | " : ""}${note}`,
  };
});

if (await connected().catch(() => false)) await disconnect().catch(() => {});
if (pageErrors.length)
  record("web.page_errors", "fail", pageErrors.slice(0, 3).join(" | "));

// ---------------------------------------------------------------------------
// The report, in the Python HIL's format (hil/conftest.py Session.report)
// ---------------------------------------------------------------------------

async function library() {
  const { LogAndStream } = await import(
    new URL("bindings/typescript/dist/index.js", ROOT).href
  );
  const wasm =
    process.env.SHIMMER_LOGANDSTREAM_WASM ??
    fileURLToPath(
      new URL(
        "target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm",
        ROOT,
      ),
    );
  const lib = await LogAndStream.load(await readFile(wasm));
  return { version: lib.version, abi: lib.abiVersion, path: wasm };
}
async function commit() {
  const git = (...args) =>
    new Promise((resolve) => {
      const p = spawn("git", ["-C", fileURLToPath(ROOT), ...args], {
        stdio: ["ignore", "pipe", "ignore"],
      });
      let s = "";
      p.stdout.on("data", (d) => (s += d));
      p.on("close", () => resolve(s.trim()));
    });
  const head = await git("rev-parse", "HEAD");
  return head
    ? head +
        ((await git("status", "--porcelain", "--untracked-files=no"))
          ? "+dirty"
          : "")
    : "unknown";
}

const stamp = new Date()
  .toISOString()
  .replace(/[-:]/g, "")
  .replace("T", "-")
  .slice(0, 15);
const outDir =
  opts.out ?? fileURLToPath(new URL(`hil/out/${stamp}-web/`, ROOT));
await mkdir(outDir, { recursive: true });
const report = {
  schema: "shimmer-logandstream-hil-report/1",
  kind: "automated",
  subject: "shimmer-logandstream: Shimmer Capture in Chrome (Web Bluetooth)",
  commit: await commit(),
  library: await library(),
  browser: browser.Browser,
  bench: process.env.COMPUTERNAME ?? "",
  operator: process.env.USERNAME ?? process.env.USER ?? "",
  created: new Date().toISOString().replace(/\.\d+Z$/, "Z"),
  duration_s: Math.round((Date.now() - started) / 1000),
  units: [
    {
      name: opts.unit,
      platform: "shimmer3r",
      transports: ["ble"],
      identity: unitIdentity,
    },
  ],
  results: results.sort((a, b) => a.id.localeCompare(b.id)),
};
await writeFile(
  join(outDir, "report.json"),
  JSON.stringify(report, null, 2) + "\n",
);
const failed = results.filter((r) => r.status === "fail").length;
console.log(
  `${at()} ${results.length - failed}/${results.length} not failed; ${join(outDir, "report.json")}`,
);
ws.close();
stopAll();
process.exit(failed ? 1 : 0);
