/**
 * The web HIL over Web Serial: Shimmer Capture (Rust) on a Shimmer docked on USB, or on a
 * multi-slot base (Base6, Base15), in Chrome, driven over the DevTools protocol as hil.mjs drives
 * it over Bluetooth.
 *
 *     node examples/capture/hil-serial.mjs --transport usb --allow     (once per profile: pick the port)
 *     node examples/capture/hil-serial.mjs --transport usb [--unit Shimmer3R-2F31] [--write]
 *     node examples/capture/hil-serial.mjs --transport base --allow    (once per profile: pick B, then D)
 *     node examples/capture/hil-serial.mjs --transport base [--slot 2]
 *     node examples/capture/hil-serial.mjs --transport usb --mock      (no hardware: the recorded sensor)
 *     node examples/capture/hil-serial.mjs --transport base --mock     (no hardware: the recorded Base6)
 *
 * (from bindings/typescript, with the binding and the module built, as for `npm run example:capture`.)
 *
 * Web Serial's port chooser has no DevTools answer. So, as hil.mjs does for Bluetooth Classic, a
 * bench Chrome with a profile of its own (one per transport) holds the ports a person allowed once
 * with --allow, and outlives the run. A script installed before the page's own records, at --allow,
 * which of the allowed ports each pick was and its USB vendor and product IDs; every later run
 * answers the page's requestPort with the same ports, from navigator.serial.getPorts(), with no
 * chooser, and refuses a port whose IDs differ. A USB plan's one pick answers every connect, so
 * --write's reconnects open the same port. A pick that shares its IDs with another allowed port (a
 * dock's two ports) is replayed only in the bench Chrome --allow made it in (dockPickProblem). The page's own code runs unchanged: the runner clicks its
 * buttons and reads what it shows and its `capture` handle (app.js).
 *
 * The bench Chrome a run reuses has to be its profile's: the runner records the Chrome it starts in
 * the profile, and refuses a Chrome on the DevTools port that another profile, or a person, started.
 *
 * It starts the example's server and, if none is running, the bench Chrome, runs the items below in
 * order, prints PASS, FAIL or NOT_COVERED for each, writes hil/out/<time>-web-serial/report.json in
 * the Python HIL's format (hil/README.md; hil/out/<time>-web-serial-mock/ with --mock), with the
 * page's own log beside it in page-log.txt, and exits non-zero if anything failed. It writes nothing to a unit unless --write is given.
 *
 * Items, --transport usb (a Shimmer3R's USB-C port, or a Shimmer3 in its dock):
 *   usb.connect        Connect USB: the sensor identified (hardware, firmware, MAC, rate)
 *   usb.reads          the battery, the clock, the Bluetooth module's version, the configuration
 *   usb.greyed_out     every control the dock protocol cannot serve is disabled, saying why
 *   usb.config_write   --write only: rtc_error_leds toggled, read back, restored, and checked on a fresh link
 * Items, --transport base (the base's command port, channel B, and the Shimmer's UART, channel D):
 *   base.connect       the base's version, its slot count and occupancy, the slot routed
 *   base.select        a held slot without its SD card selected, settled, its Shimmer docked, its battery read
 *   base.release       every slot released: the docked device ends and none is routed
 * And over either: the Python HIL's streaming and Bluetooth items as not_covered, saying why, and
 * web.page_errors only when the page threw.
 */

import { spawn } from "node:child_process";
import { access, mkdir, readFile, writeFile } from "node:fs/promises";
import { homedir, release, tmpdir, type as osType } from "node:os";
import { isAbsolute, join, relative, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

// ---------------------------------------------------------------------------
// The offline parts: the arguments, the checks' arithmetic, the report (hil-serial.test.mjs)
// ---------------------------------------------------------------------------

export const TRANSPORTS = ["usb", "base"];
export const SCHEMA = "shimmer-host-core-hil-report/1";
/** Between two links of our own, as the Python HIL rests (hil/conftest.py SETTLE_S). */
export const REST_MS = 8000;
/** The battery a unit on the bench must read, as the Python HIL's smoke.quick (hil/README.md). */
export const BATTERY_V = [3.0, 4.5];
/** The least time a slot select takes: the base's 1.5 s settle (bindings/HOST.md, the base's link). */
export const SETTLE_MIN_MS = 1500;
/** The configuration setting --write toggles and restores, as the Python, C#, Swift and Java USB HILs do. */
export const WRITE_SETTING = "rtc_error_leds";
/** Item precedence in a report: the worst of an item's runs wins (hil/conftest.py RANK). */
const RANK = { pass: 0, not_covered: 1, fail: 2 };

/** What the dock protocol cannot do, each greyed out over USB with a title saying why (app.js
 * NOT_OVER_USB, and the module's update, which is BLE's alone). */
export const GREYED_OVER_USB = [
  "btnStatus",
  "btnStreamStart",
  "btnStreamStop",
  "btnRecStart",
  "btnRecStop",
  "btnRate",
  "btnRateTest",
  "btnSdLogStart",
  "btnSdLogStop",
  "btnSdConfig",
  "btnCalWrite",
  "btnCalDefaults",
  "btnCalRevert",
  "btnSdOpen",
  "btnSdDownload",
  "btnLed",
  "btnNamesReboot",
  "btnMarkersOn",
  "btnMarkersOff",
  "btnEventStatus",
  "btnAudioStatus",
  "btnModuleUpdate",
];

const NO_STREAM = "the dock protocol cannot stream: run hil.mjs over BLE or Bluetooth Classic";
/** The Python HIL's items this link cannot run, and why: reported, not failed. */
export function notCoveredItems(transport) {
  const over = transport === "base" ? "a base's slot is a docked device, and " : "over USB ";
  return [
    ["smoke.quick", `${over}${NO_STREAM}`],
    ["stream.rest", `${over}${NO_STREAM}`],
    ["stream.in_stream", `${over}${NO_STREAM}`],
    ["link.reconnect_loop", `${over}${NO_STREAM}; a fresh link's handshake is ${transport}.connect`],
    ["link.data_rate", "the data-rate test measures a Bluetooth link"],
    ["classic.idle_start", "a Bluetooth Classic check"],
    ["config.sampling_rate", transport === "usb" ? "a Bluetooth write; over USB, usb.config_write (--write)" : "a Bluetooth write; this runner writes nothing to a unit over a base"],
  ];
}

export const USAGE =
  "usage: hil-serial.mjs --transport usb|base [--unit <name>] [--write (usb only)] [--slot <n> (base only)]\n" +
  "                      [--allow | --mock] [--port 8136] [--cdp <port>] [--chrome <path>] [--profile <dir>] [--out <dir>]";

/** The command line, checked; throws with what is wrong. */
export function parseOptions(argv) {
  const { values } = parseArgs({
    args: argv,
    options: {
      transport: { type: "string" },
      unit: { type: "string" },
      write: { type: "boolean", default: false },
      slot: { type: "string" },
      allow: { type: "boolean", default: false },
      mock: { type: "boolean", default: false },
      port: { type: "string", default: "8136" },
      cdp: { type: "string" },
      chrome: { type: "string" },
      profile: { type: "string" },
      out: { type: "string" },
    },
  });
  if (!TRANSPORTS.includes(values.transport ?? "")) throw new Error(`--transport must be usb or base, not ${values.transport ?? "missing"}`);
  if (values.write && values.transport !== "usb") throw new Error("--write is for --transport usb: a base's items write nothing to a unit");
  if (values.slot !== undefined && values.transport !== "base") throw new Error("--slot is for --transport base");
  if (values.allow && values.mock) throw new Error("--allow picks a real port; --mock uses none");
  if (values.allow && values.write) throw new Error("--allow only picks the ports: run again with --write");
  const slot = values.slot === undefined ? null : Number(values.slot);
  if (slot !== null && !(Number.isInteger(slot) && slot >= 1 && slot <= 15)) throw new Error(`--slot must be 1 to 15, not ${values.slot}`);
  // DevTools: 9355 for USB's bench Chrome, 9356 for the base's, 9357 for --mock's own headless one.
  const cdp = Number(values.cdp ?? (values.mock ? 9357 : values.transport === "usb" ? 9355 : 9356));
  return { ...values, slot, cdp, port: Number(values.port) };
}

/** Why a battery reading fails, or null. */
export function batteryProblem(volts) {
  return volts >= BATTERY_V[0] && volts <= BATTERY_V[1] ? null : `battery ${Number.isFinite(volts) ? volts.toFixed(2) : "unread"} V outside ${BATTERY_V[0].toFixed(1)}-${BATTERY_V[1].toFixed(1)} V`;
}

/** The volts in what the page shows for the battery ("3.97 V, 85 %"), or NaN. */
export function voltsOf(text) {
  return Number(/([0-9.]+) V\b/.exec(text ?? "")?.[1] ?? NaN);
}

/** The controls not greyed out over USB, or greyed out without saying why. `controls` maps an id to
 * { disabled, title }. */
export function greyedOutProblems(controls) {
  const problems = [];
  for (const id of GREYED_OVER_USB) {
    const c = controls[id];
    if (!c) problems.push(`${id} is not on the page`);
    else if (!c.disabled) problems.push(`${id} is enabled`);
    else if (!/over USB|only over BLE/.test(c.title)) problems.push(`${id} is disabled without saying why (${JSON.stringify(c.title)})`);
  }
  return problems;
}

/** What is wrong with what a base said of itself. `b` is `capture.base`. */
export function baseProblems(b) {
  const problems = [];
  if (!b) return ["no base"];
  if (b.state !== "READY") problems.push(`the base is ${b.state}`);
  if (!b.identity) problems.push("the base did not identify itself");
  if (!(Number.isInteger(b.slotCount) && b.slotCount > 0)) problems.push(`slot count ${b.slotCount}`);
  else if (!Array.isArray(b.occupancy) || b.occupancy.length !== b.slotCount) {
    problems.push(`occupancy for ${b.occupancy?.length ?? 0} slots, not ${b.slotCount}`);
  }
  return problems;
}

/** The slot base.select takes: the one asked for, if it holds a Shimmer, else the first that does;
 * null with none. */
export function slotToSelect(occupancy, asked = null) {
  if (asked !== null) return occupancy[asked - 1] ? asked : null;
  const i = occupancy.indexOf(true);
  return i < 0 ? null : i + 1;
}

/** The unit's platform, as the Python HIL's rig names it, from the hardware the page shows. */
export function platformOf(hardware) {
  return /^Shimmer3R\b/.test(hardware ?? "") ? "shimmer3r" : /^Shimmer3\b/.test(hardware ?? "") ? "shimmer3" : "unknown";
}

/**
 * Why a unit named with --unit is not the unit on the link, or null. A name such as
 * "Shimmer3R-2F31" carries the last four hex digits of the unit's MAC, as the unit advertises it;
 * over USB nothing else ties the name to the unit, so a name that does not match the MAC read at
 * connect would credit the run to another unit. A name with no group of four hex digits is not
 * checked.
 */
export function unitNameProblem(name, mac) {
  if (!name || !/^[0-9A-F]{12}$/i.test(mac ?? "")) return null;
  const groups = name.split(/[^0-9A-Za-z]+/).filter((t) => /^[0-9A-F]{4}$/i.test(t));
  if (groups.length === 0) return null;
  const tail = mac.slice(-4).toUpperCase();
  if (groups.some((g) => g.toUpperCase() === tail)) return null;
  return `--unit ${name} is not this unit: its MAC is ${mac.toUpperCase()}, so its name ends ${tail}`;
}

/** A report's results: one per item, the worst of its runs, its notes joined (hil/conftest.py
 * Session.record and report). */
export class Results {
  items = new Map();
  record(id, status, note) {
    if (!(status in RANK)) throw new Error(`status ${status}`);
    const r = this.items.get(id) ?? { id, status: "pass", notes: [], runs: 0 };
    r.runs++;
    if (RANK[status] > RANK[r.status]) r.status = status;
    r.notes.push(note);
    this.items.set(id, r);
  }
  has(id, status) {
    return this.items.get(id)?.status === status;
  }
  get failed() {
    return [...this.items.values()].filter((r) => r.status === "fail").length;
  }
  toJSON() {
    return [...this.items.values()]
      .sort((a, b) => a.id.localeCompare(b.id))
      .map((r) => ({ id: r.id, status: r.status, runs: r.runs, note: r.notes.join("; ").slice(0, 2000) }));
  }
}

/** The report, in hil/SPEC.md's schema. */
export function buildReport({ transport, mock, commit, library, browser, os = `${osType()} ${release()}`, started, now = new Date(), units, results }) {
  return {
    schema: SCHEMA,
    kind: "automated",
    binding: "web",
    subject: `shimmer-host-core: Shimmer Capture (Rust) in Chrome (Web Serial, ${transport === "base" ? "a multi-slot base" : "USB"}${mock ? ", the recorded sensor" : ""})`,
    commit,
    library,
    browser,
    os,
    // Never the host's name or the user's: hil/SPEC.md.
    bench: "unnamed",
    operator: "",
    created: now.toISOString().replace(/\.\d+Z$/, "Z"),
    duration_s: Math.round((now.getTime() - started) / 1000),
    units,
    results: results.toJSON(),
  };
}

/** A path as the report gives it (the library's): relative to the checkout when inside it, else
 * under `~` when inside the home folder, so that no user's name is in a report (hil/SPEC.md). */
export function reportedPath(path, root = fileURLToPath(ROOT), home = homedir()) {
  if (!path) return null;
  for (const [base, prefix] of [[root, ""], [home, "~/"]]) {
    const r = relative(base, path);
    if (r && !r.startsWith("..") && !isAbsolute(r)) return prefix + r.split(sep).join("/");
  }
  return path;
}

/** The report's folder name: hil/out/<time>-web-serial[-mock]. */
export function outName(now, mock) {
  const stamp = now.toISOString().replace(/[-:]/g, "").replace("T", "-").slice(0, 15);
  return `${stamp}-web-serial${mock ? "-mock" : ""}`;
}

/**
 * Installed before the page's scripts: answers the page's navigator.serial.requestPort. With no
 * plan (--allow) the chooser opens as usual, and each pick is recorded as its place in getPorts();
 * with a plan, each call returns the next planned port, with no chooser.
 */
export const SERIAL_PICKS = `(() => {
  const serial = globalThis.navigator?.serial;
  if (!serial || globalThis.hilSerial) return;
  const chooser = serial.requestPort.bind(serial);
  const hil = { plan: null, ids: null, picked: [], info: [] };
  const idsOf = (port) => {
    const i = port.getInfo ? port.getInfo() : {};
    return { usbVendorId: i.usbVendorId ?? null, usbProductId: i.usbProductId ?? null };
  };
  serial.requestPort = async (options) => {
    if (hil.plan === null) {
      const port = await chooser(options);
      hil.picked.push((await serial.getPorts()).indexOf(port));
      hil.info.push(idsOf(port));
      return port;
    }
    const ports = await serial.getPorts();
    // One pick (USB) answers every connect, so a reconnect opens the same port; a base's picks
    // answer in turn.
    const n = hil.plan.length === 1 ? 0 : hil.picked.length;
    const at = hil.plan[n];
    if (at === undefined || !ports[at]) {
      throw new Error("pick " + (hil.picked.length + 1) + " is not among the " + ports.length + " ports this profile allows: run with --allow again");
    }
    const want = hil.ids?.[n];
    const got = idsOf(ports[at]);
    if (!want || want.usbVendorId !== got.usbVendorId || want.usbProductId !== got.usbProductId) {
      throw new Error("pick " + (hil.picked.length + 1) + " is port " + at + " of " + ports.length + ", USB " + JSON.stringify(got) +
        ", not the " + (want ? "USB " + JSON.stringify(want) : "port") + " --allow recorded: run with --allow again");
    }
    hil.picked.push(at);
    return ports[at];
  };
  globalThis.hilSerial = hil;
})();`;

// ---------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------

const ROOT = new URL("../../../../", import.meta.url);
const SERVE = fileURLToPath(new URL("./serve.mjs", import.meta.url));
const PLAN_FILE = "hil-serial-ports.json";
/** The bench Chrome the runner started with this profile: its DevTools port and browser address. */
const CHROME_FILE = "hil-serial-chrome.json";
const CHROME_CANDIDATES = [
  process.env.CHROME,
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "/usr/bin/google-chrome",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function main() {
  let opts;
  try {
    opts = parseOptions(process.argv.slice(2));
  } catch (e) {
    console.error(`${e instanceof Error ? e.message : e}\n${USAGE}`);
    process.exit(2);
  }
  const TRANSPORT = opts.transport;
  const MOCK = opts.mock;
  const started = Date.now();
  const at = () => `${((Date.now() - started) / 1000).toFixed(1).padStart(6)} s`;

  // --- The server and Chrome ---------------------------------------------------------------
  const children = [];
  const start = (cmd, args, env, stdio, detached = false) => {
    const child = spawn(cmd, args, { env: { ...process.env, ...env }, stdio, detached });
    if (detached) child.unref();
    else children.push(child);
    return child;
  };
  const stopAll = () => {
    for (const c of children) if (c.exitCode === null) c.kill();
  };
  process.on("exit", stopAll);
  const waitFor = async (url, ms) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(250)) {
      try {
        if ((await fetch(url)).ok) return;
      } catch {
        /* not up yet */
      }
    }
    throw new Error(`${url} never came up`);
  };

  const BASE = `http://localhost:${opts.port}/${MOCK ? "?mock=1" : ""}`;
  const CDP = `http://127.0.0.1:${opts.cdp}`;
  // --mock: a fresh headless Chrome of its own. Otherwise the bench Chrome of this transport, which
  // holds the ports allowed, started detached if none is running, and left running.
  const profile = MOCK
    ? join(tmpdir(), `shimmer-web-serial-hil-${process.pid}`)
    : (opts.profile ?? fileURLToPath(new URL(`hil/out/web-serial-${TRANSPORT}-chrome-profile/`, ROOT)));
  // Before anything starts: a run needs the ports --allow recorded.
  const plan = MOCK || opts.allow ? null : await readPlan(profile, TRANSPORT);
  if (!MOCK && !opts.allow && plan === null) {
    console.error(`No ports allowed for --transport ${TRANSPORT} in ${profile}: run with --allow first.`);
    process.exit(2);
  }
  start(process.execPath, [SERVE], { PORT: String(opts.port) }, ["ignore", "ignore", "inherit"]);
  const chromePath = await (async () => {
    for (const c of [opts.chrome, ...CHROME_CANDIDATES].filter(Boolean)) {
      try {
        await access(c);
        return c;
      } catch {
        /* next */
      }
    }
    throw new Error("no Chrome or Edge found: pass --chrome <path>");
  })();
  const chromeUp = () => fetch(`${CDP}/json/version`).then((r) => r.ok, () => false);
  await mkdir(profile, { recursive: true });
  const chromeArgs = [
    ...(MOCK ? ["--headless=new"] : []),
    "--disable-gpu",
    "--no-first-run",
    "--no-default-browser-check",
    `--remote-debugging-port=${opts.cdp}`,
    `--user-data-dir=${profile}`,
    "about:blank",
  ];
  const reused = !MOCK && (await chromeUp());
  if (MOCK) start(chromePath, chromeArgs, {}, "ignore");
  else if (!reused) start(chromePath, chromeArgs, {}, "ignore", true);
  await waitFor(BASE, 15000);
  await waitFor(`${CDP}/json/version`, 15000);
  const browser = await (await fetch(`${CDP}/json/version`)).json();
  if (!MOCK) {
    // A Chrome already on the DevTools port may hold another profile's ports, so a run there would
    // open another unit: reuse only the Chrome this runner started with this profile.
    const problem = reused ? benchChromeProblem(await readJson(join(profile, CHROME_FILE)), browser, opts.cdp) : null;
    if (problem) {
      stopAll();
      console.error(problem);
      process.exit(2);
    }
    if (!reused) await writeFile(join(profile, CHROME_FILE), JSON.stringify({ cdp: opts.cdp, browser: browser.webSocketDebuggerUrl }, null, 2) + "\n");
  }

  // --- DevTools ------------------------------------------------------------------------------
  const target = await (await fetch(`${CDP}/json/new?about:blank`, { method: "PUT" })).json();
  const closeTab = () => fetch(`${CDP}/json/close/${target.id}`).catch(() => {});
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => ((ws.onopen = resolve), (ws.onerror = reject)));
  let nextId = 0;
  const pending = new Map();
  const pageErrors = [];
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id) {
      const p = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) p.reject(new Error(JSON.stringify(msg.error)));
      else p.resolve(msg.result);
    } else if (msg.method === "Runtime.exceptionThrown") {
      pageErrors.push(msg.params.exceptionDetails.exception?.description ?? msg.params.exceptionDetails.text);
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = ++nextId;
      pending.set(id, { resolve, reject });
      ws.send(JSON.stringify({ id, method, params }));
    });
  /** An expression in the page, run as a click would run it. */
  const evaluate = async (expression) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true, replMode: true });
    if (r.exceptionDetails) {
      const d = r.exceptionDetails;
      throw new Error(d.exception?.description ?? `${d.text} ${JSON.stringify(d.exception?.value ?? null)}`);
    }
    return r.result.value;
  };
  await send("Page.enable");
  await send("Runtime.enable");
  if (!MOCK) await send("Page.addScriptToEvaluateOnNewDocument", { source: SERIAL_PICKS });

  // --- The page --------------------------------------------------------------------------------
  const text = (id) => evaluate(`document.getElementById(${JSON.stringify(id)}).textContent`);
  const click = (id) =>
    evaluate(`(() => { const b = document.getElementById(${JSON.stringify(id)});
      if (b.disabled) throw new Error("${id} is disabled"); b.click(); return true; })()`);
  const clickSlot = (slot, label) =>
    evaluate(`(() => { const b = [...document.querySelectorAll('#baseSlots [data-slot="${slot}"] button')].find((b) => b.textContent === ${JSON.stringify(label)});
      if (!b) throw new Error("slot ${slot} has no ${label} button"); if (b.disabled) throw new Error("slot ${slot}'s ${label} is disabled"); b.click(); return true; })()`);
  const lastLog = async (n = 3) =>
    (await evaluate(`[...document.querySelectorAll('#log .log-line')].map(l => l.textContent)`)).slice(-n).join(" / ");
  const until = async (expression, ms, what) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) {
      if (await evaluate(expression).catch(() => false)) return;
    }
    throw new Error(`timed out after ${ms / 1000} s waiting for ${what}; the log: ${await lastLog()}`);
  };
  const idle = (state) => `capture.state === "${state}" && !capture.busy`;
  const baseIdle = `capture.base && !capture.base.busy && !capture.busy`;
  const sensor = async () => ({
    name: await text("idName"),
    hw: await text("idHw"),
    fw: await text("idFw"),
    rate: await text("idRate"),
    mac: await evaluate("capture.macAddress"),
    summary: await evaluate("capture.identity"),
  });

  await send("Page.navigate", { url: BASE });
  await until(`typeof capture !== "undefined" && document.getElementById("libPill").textContent.startsWith("shimmer-host-core ")`, 20000, "the page and its library");
  const serial = await evaluate(`"serial" in navigator`);
  console.log(
    `${at()} ${browser.Browser}${MOCK ? " headless" : ""}; the page at ${BASE}; ${TRANSPORT === "usb" ? "USB" : "a multi-slot base"} over Web Serial` +
      `${MOCK ? ", the recorded sensor" : opts.allow ? ", allowing ports" : ""}`,
  );

  const finish = async (code) => {
    const closed = new Promise((resolve) => (ws.onclose = resolve));
    ws.close();
    await closed;
    await closeTab();
    stopAll();
    process.exit(code);
  };

  if (opts.allow) {
    const picks = TRANSPORT === "usb" ? 1 : 2;
    console.log(
      `${at()} In the Chrome window: ${
        TRANSPORT === "usb"
          ? 'press "Connect USB" and pick the unit\'s port'
          : 'press "Connect base" and pick the command port (channel B, the second), then a held slot\'s "Select" and pick the Shimmer\'s UART (channel D, the fourth)'
      }. Waiting up to 10 minutes.`,
    );
    const ready = TRANSPORT === "usb" ? idle("READY") : `capture.base?.docked && ${idle("READY")}`;
    await until(`hilSerial.picked.length >= ${picks} && ${ready}`, 600000, "the ports picked and the unit READY");
    const picked = await evaluate("hilSerial.picked");
    const ids = await evaluate("hilSerial.info");
    // Awaited inside the expression: in REPL mode, an expression that is a promise comes back as
    // the promise object, which serializes as {}.
    const allowed = await evaluate("(await navigator.serial.getPorts()).length");
    if (TRANSPORT === "usb") await click("btnDisconnect");
    else await click("btnBaseDisconnect");
    // The bench Chrome the picks were made in: a pick that shares its USB IDs with another allowed
    // port (a dock's two ports) holds only in this Chrome (dockPickProblem).
    const planned = { transport: TRANSPORT, picks: picked.slice(0, picks), ids: ids.slice(0, picks), allowed, chrome: browser.webSocketDebuggerUrl };
    await writeFile(join(profile, PLAN_FILE), JSON.stringify(planned, null, 2) + "\n");
    console.log(
      `${at()} Allowed ${allowed} port${allowed === 1 ? "" : "s"}; picks ${JSON.stringify(picked.slice(0, picks))} (USB ${JSON.stringify(ids.slice(0, picks))}) saved to ${join(profile, PLAN_FILE)}. ` +
        `Leave the bench Chrome (DevTools port ${opts.cdp}) open; runs without --allow reuse it.`,
    );
    return finish(0);
  }
  if (plan) {
    // Before any port is opened: a pick Chrome cannot tell from another allowed port is refused in
    // a bench Chrome other than the one --allow picked it in.
    const infos = await evaluate(`(await navigator.serial.getPorts()).map((p) => { const i = p.getInfo(); return { usbVendorId: i.usbVendorId ?? null, usbProductId: i.usbProductId ?? null }; })`);
    const problem = dockPickProblem(plan, infos, browser.webSocketDebuggerUrl);
    if (problem) {
      console.error(problem);
      return finish(2);
    }
    await evaluate(`hilSerial.plan = ${JSON.stringify(plan.picks)}; hilSerial.ids = ${JSON.stringify(plan.ids ?? null)}; true`);
  }

  // --- The items -----------------------------------------------------------------------------
  const results = new Results();
  const unitLabel = () => opts.unit ?? identity?.mac ?? "the unit";
  let identity = null;
  let baseIdentity = null;
  const record = (id, status, note) => {
    const where = `${TRANSPORT === "base" ? (opts.unit ?? "the base") : unitLabel()} ${TRANSPORT}${MOCK ? " (recorded)" : ""}`;
    results.record(id, status, `${where}: ${note}`);
    console.log(`${at()} ${status.toUpperCase().padEnd(11)} ${id}  ${note}`);
  };
  /** Runs an item; one whose precondition did not pass is not_covered, not failed. */
  const item = async (id, needs, body) => {
    const missing = needs.find((n) => !results.has(n, "pass"));
    if (missing) return record(id, "not_covered", `needs ${missing}, which did not pass`);
    try {
      const { problems = [], note, status } = await body();
      record(id, status ?? (problems.length ? "fail" : "pass"), `${problems.length ? problems.join("; ") + " | " : ""}${note}`);
    } catch (e) {
      record(id, "fail", e instanceof Error ? e.message : String(e));
      if (process.env.HIL_DEBUG) console.log(e?.stack ?? e);
    }
  };
  const readBattery = async () => {
    await evaluate(`document.getElementById("idBatt").textContent = ""`);
    await click("btnBattery");
    await until(`/ V\\b/.test(document.getElementById("idBatt").textContent) && !capture.busy`, 10000, "the battery");
    return text("idBatt");
  };

  const connectUsb = async () => {
    const clicked = Date.now();
    await click(MOCK ? "btnMockUsb" : "btnUsb");
    // The click sets the page busy at once: idle and DISCONNECTED again means the link or the
    // identification failed.
    await until(`(${idle("READY")} && capture.identity) || ${idle("DISCONNECTED")}`, 30000, "READY over USB");
    if ((await evaluate("capture.state")) !== "READY") throw new Error(`the page did not connect: ${await lastLog()}`);
    return Date.now() - clicked;
  };
  const disconnectUsb = async () => {
    await click("btnDisconnect");
    await until(`capture.state === "DISCONNECTED" && !capture.busy && document.getElementById("btnDisconnect").disabled`, 10000, "the page to disconnect");
  };
  const setting = (key) =>
    evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="${key}"]'); return s ? Number(s.value) : null; })()`);
  const chooseSetting = (key, value) =>
    evaluate(`(() => { const s = document.querySelector('#cfgSettings [data-setting="${key}"]'); s.value = "${value}"; s.dispatchEvent(new Event("change")); return true; })()`);
  const writeConfiguration = async () => {
    await evaluate(`document.getElementById("cfgResult").textContent = ""`);
    // Write asks the person to confirm the change list (DEV-1542); a headless page cannot answer a
    // native dialog, so the runner answers it for the person who asked for --write.
    await evaluate(`globalThis.confirm = () => true`);
    await click("btnCfgWrite");
    await until(`/written/.test(document.getElementById("cfgResult").textContent) && !capture.busy`, 20000, "the write's result");
    return text("cfgResult");
  };

  if (TRANSPORT === "usb") {
    await item("usb.connect", [], async () => {
      if (!MOCK && !serial) return { problems: ["this Chrome has no Web Serial"], note: "" };
      const ms = await connectUsb();
      identity = await sensor();
      const problems = [];
      if (!identity.summary) problems.push("no identity");
      if (!/^[0-9A-F]{12}$/.test(identity.mac ?? "")) problems.push(`MAC ${identity.mac}`);
      if (!/^Shimmer3/.test(identity.hw)) problems.push(`hardware ${identity.hw}`);
      const named = unitNameProblem(opts.unit, identity.mac);
      if (named) problems.push(named);
      return { problems, note: `${identity.name}: READY in ${(ms / 1000).toFixed(1)} s; ${identity.hw}, ${identity.fw}, MAC ${identity.mac}, ${identity.rate}` };
    });

    await item("usb.reads", ["usb.connect"], async () => {
      const problems = [];
      const battery = await readBattery();
      const bp = batteryProblem(voltsOf(battery));
      if (bp) problems.push(bp);
      await click("btnClockRead");
      await until(`/round trip/.test(document.getElementById("clockDiff").textContent) && !capture.busy`, 10000, "the clock");
      const clock = `${await text("clockDevice")}, ${await text("clockDiff")} from this computer's`;
      await click("btnBtVersion");
      await until(`capture.bluetoothModule !== null && !capture.busy`, 10000, "the Bluetooth module's version");
      const module = await evaluate("capture.bluetoothModule");
      if (!module || module === "not reported") problems.push(`Bluetooth module: ${module}`);
      // The dock protocol reads the configuration as it connects; the page edits what it read.
      const config = await evaluate("capture.configuration");
      if (!config) problems.push("no configuration read");
      else if (config.changed !== 0) problems.push(`the configuration as read differs from the edit by ${config.changed} bytes`);
      await until(idle("READY"), 5000, "READY");
      return {
        problems,
        note: `battery ${battery}; clock ${clock}; Bluetooth module ${module}; configuration read, sensors on: ${config?.sensors.join(", ") || "none"}`,
      };
    });

    await item("usb.greyed_out", ["usb.connect"], async () => {
      const controls = await evaluate(
        `Object.fromEntries(${JSON.stringify(GREYED_OVER_USB)}.map((id) => { const b = document.getElementById(id); return [id, b && { disabled: b.disabled, title: b.title }]; }).filter(([, c]) => c))`,
      );
      const problems = greyedOutProblems(controls);
      return { problems, note: `${GREYED_OVER_USB.length - problems.length} of ${GREYED_OVER_USB.length} controls greyed out, each saying why` };
    });

    await item("usb.config_write", ["usb.connect"], async () => {
      if (!opts.write) return { status: "not_covered", note: "opt-in: run with --write" };
      await evaluate(`document.querySelector('.tabs [data-tab="tabConfig"]')?.click(); true`);
      const original = await setting(WRITE_SETTING);
      if (original !== 0 && original !== 1) return { problems: [`${WRITE_SETTING} is ${original}, not 0 or 1`], note: "" };
      const problems = [];
      const steps = [];
      // The recorded sensor answers every read with the recording's configuration, so --mock runs
      // each step but cannot check what is read back: it is noted, not failed.
      const readBack = (problem) => (MOCK ? steps.push(`not checked against the recording: ${problem}`) : problems.push(problem));
      await chooseSetting(WRITE_SETTING, 1 - original);
      const changed = await evaluate("capture.configuration.changed");
      if (changed !== 1) {
        await click("btnCfgRevert");
        return { problems: [`toggling ${WRITE_SETTING} changes ${changed} bytes, not 1: nothing written`], note: "" };
      }
      let wrote = false;
      try {
        steps.push(`${WRITE_SETTING} ${original} -> ${1 - original}: ${await writeConfiguration()}`);
        wrote = true;
        if ((await evaluate("capture.state")) === "READY") {
          const back = await setting(WRITE_SETTING);
          if (back !== 1 - original) readBack(`read back ${back}, not ${1 - original}`);
        }
      } finally {
        // Restored whatever happened, on this link if it is up, else on a fresh one.
        if ((await evaluate("capture.state")) !== "READY") {
          steps.push(`the link dropped after the write (the page's log: ${await lastLog(4)})`);
          // After a dropped link the page reconnects by itself, which greys out Connect USB.
          // Disconnect cancels that, so the restore runs on a link of the runner's own.
          if ((await evaluate("capture.state")) !== "DISCONNECTED" || (await evaluate(`!document.getElementById("btnDisconnect").disabled`))) await disconnectUsb();
          await sleep(REST_MS);
          await connectUsb();
          if (wrote) {
            await evaluate(`document.querySelector('.tabs [data-tab="tabConfig"]')?.click(); true`);
            const back = await setting(WRITE_SETTING);
            steps.push(`a new link after ${REST_MS / 1000} s reads ${back}`);
            if (back !== 1 - original) readBack(`after the dropped link, a new link reads ${back}, not ${1 - original}`);
          }
        }
        await evaluate(`document.querySelector('.tabs [data-tab="tabConfig"]')?.click(); true`);
        if ((await setting(WRITE_SETTING)) !== original) {
          await chooseSetting(WRITE_SETTING, original);
          steps.push(`restored to ${original}: ${await writeConfiguration()}`);
        }
      }
      const restored = await setting(WRITE_SETTING);
      if (restored !== original) readBack(`restored, read back ${restored}, not ${original}`);
      // The restore checked on a fresh link, as the Python HIL does.
      await disconnectUsb();
      await sleep(REST_MS);
      await connectUsb();
      const fresh = await setting(WRITE_SETTING);
      if (fresh !== original) readBack(`a fresh link reads ${fresh}, not ${original}`);
      steps.push(`a fresh link after ${REST_MS / 1000} s reads ${fresh}`);
      return { problems, note: steps.join("; ") };
    });

    if ((await evaluate("capture.state").catch(() => "DISCONNECTED")) !== "DISCONNECTED") await disconnectUsb().catch(() => {});
  } else {
    let slot = null;
    await item("base.connect", [], async () => {
      if (!MOCK && !serial) return { problems: ["this Chrome has no Web Serial"], note: "" };
      const clicked = Date.now();
      await click(MOCK ? "btnMockBase" : "btnBase");
      // Connect base is disabled while the base connects: enabled again with no base, it failed.
      const button = MOCK ? "btnMockBase" : "btnBase";
      await until(
        `capture.base ? capture.base.state === "READY" && ${baseIdle} : !document.getElementById("${button}").disabled`,
        15000,
        "the base READY",
      );
      const b = await evaluate("capture.base");
      if (!b) return { problems: [`the base did not connect: ${await lastLog()}`], note: "" };
      baseIdentity = b.identity;
      const held = b.occupancy.map((h, i) => (h ? i + 1 : null)).filter(Boolean);
      const shown = await evaluate(`document.querySelectorAll("#baseSlots .base-slot").length`);
      const problems = baseProblems(b);
      if (shown !== b.slotCount) problems.push(`${shown} slots shown, not ${b.slotCount}`);
      slot = slotToSelect(b.occupancy, opts.slot);
      return {
        problems,
        note: `READY in ${((Date.now() - clicked) / 1000).toFixed(1)} s: ${b.identity}; slot(s) ${held.join(", ") || "none"} hold a Shimmer; routed: ${b.active ? `slot ${b.active.slot}` : "none"}`,
      };
    });

    await item("base.select", ["base.connect"], async () => {
      if (slot === null) {
        return { status: "not_covered", note: opts.slot ? `slot ${opts.slot} holds no Shimmer` : "no slot holds a Shimmer" };
      }
      const clicked = Date.now();
      await clickSlot(slot, "Select");
      await until(`capture.base?.docked && ${idle("READY")} && ${baseIdle}`, 30000, `slot ${slot}'s Shimmer READY`);
      const ms = Date.now() - clicked;
      const b = await evaluate("capture.base");
      identity = await sensor();
      const problems = [];
      if (b.active?.slot !== slot || b.active.access !== 0) problems.push(`routed: ${JSON.stringify(b.active)}, not slot ${slot} without its SD card`);
      if (ms < SETTLE_MIN_MS) problems.push(`docked ${ms} ms after the select, under the ${SETTLE_MIN_MS} ms settle`);
      if (!/^Shimmer3/.test(identity.hw)) problems.push(`hardware ${identity.hw}`);
      const battery = await readBattery();
      const bp = batteryProblem(voltsOf(battery));
      if (bp) problems.push(bp);
      return {
        problems,
        note: `slot ${slot} without its SD card: docked READY ${(ms / 1000).toFixed(1)} s after the select; ${identity.hw}, ${identity.fw}, MAC ${identity.mac}; battery ${battery}`,
      };
    });

    await item("base.release", ["base.connect"], async () => {
      await click("btnBaseRelease");
      await until(`capture.base.active === null && ${baseIdle}`, 15000, "no slot routed");
      const b = await evaluate("capture.base");
      const problems = [];
      if (b.docked) problems.push("the docked device did not end");
      if ((await evaluate("capture.state")) !== "DISCONNECTED") problems.push(`the page's sensor is ${await evaluate("capture.state")}`);
      if (b.steps.at(-1) !== "release all") problems.push(`the steps: ${b.steps.join(" | ")}`);
      return { problems, note: `none routed; the steps: ${b.steps.join(" | ")}` };
    });

    if (await evaluate("capture.base !== null").catch(() => false)) {
      await click("btnBaseDisconnect").catch(() => {});
      await until("capture.base === null", 5000, "the base disconnected").catch(() => {});
    }
  }
  for (const [id, why] of notCoveredItems(TRANSPORT)) record(id, "not_covered", why);
  if (pageErrors.length) record("web.page_errors", "fail", pageErrors.slice(0, 3).join(" | "));

  // --- The report ----------------------------------------------------------------------------
  const units = [];
  if (TRANSPORT === "base") {
    units.push({ name: opts.unit ?? "base", platform: "base", transports: ["base"], identity: baseIdentity });
  }
  if (identity) {
    units.push({
      name: TRANSPORT === "usb" ? unitLabel() : identity.mac,
      platform: platformOf(identity.hw) === "unknown" ? "" : platformOf(identity.hw),
      mac: identity.mac,
      transports: [TRANSPORT],
      identity: identity.summary,
    });
  } else if (TRANSPORT === "usb") {
    units.push({ name: unitLabel(), platform: "", transports: ["usb"], identity: null });
  }
  const now = new Date();
  const outDir = opts.out ?? fileURLToPath(new URL(`hil/out/${outName(now, MOCK)}/`, ROOT));
  await mkdir(outDir, { recursive: true });
  const report = buildReport({ transport: TRANSPORT, mock: MOCK, commit: await commit(), library: await library(), browser: browser.Browser, started, now, units, results });
  await writeFile(join(outDir, "report.json"), JSON.stringify(report, null, 2) + "\n");
  // The page's own log, kept beside the report: a run that fails, or that drops the link, is read from it.
  const pageLog = await evaluate(`[...document.querySelectorAll('#log .log-line')].map((l) => l.textContent)`).catch(() => []);
  await writeFile(join(outDir, "page-log.txt"), pageLog.join("\n") + "\n");
  console.log(`${at()} ${report.results.length - results.failed}/${report.results.length} not failed; ${join(outDir, "report.json")}`);
  return finish(results.failed ? 1 : 0);
}

/** The ports --allow recorded for this transport's profile, or null. */
async function readPlan(profile, transport) {
  const plan = await readJson(join(profile, PLAN_FILE));
  return plan?.transport === transport && Array.isArray(plan.picks) ? plan : null;
}

async function readJson(path) {
  try {
    return JSON.parse(await readFile(path, "utf8"));
  } catch {
    return null;
  }
}

/**
 * Why a plan's picks cannot be replayed safely in this bench Chrome, or null. Web Serial reports a
 * port's USB vendor and product IDs and nothing else, so two allowed ports with the same IDs (a
 * dock's FTDI chip has two) are told apart only by their place in getPorts(), and a newly started
 * Chrome can list them in another order. On a Shimmer3 dock the other port can hold the unit
 * stopped until it is undocked. So such a pick is replayed only in the bench Chrome --allow made it
 * in (`plan.chrome`, its browser address); `infos` are getPorts()' IDs now.
 */
export function dockPickProblem(plan, infos, browserUrl) {
  const same = (a, b) => a && b && a.usbVendorId === b.usbVendorId && a.usbProductId === b.usbProductId;
  const shared = (plan.ids ?? []).some((want) => infos.filter((got) => same(got, want)).length > 1);
  if (!shared || (plan.chrome && plan.chrome === browserUrl)) return null;
  return (
    "This profile allows two or more ports with the same USB IDs (a dock's two ports), which Chrome lists in no fixed order, " +
    "and this bench Chrome is not the one --allow picked them in, so a run could open the wrong one. " +
    "Run with --allow again in this Chrome, and pick the unit's port (on a Shimmer3 dock, the second of the two)."
  );
}

/**
 * Why the Chrome on the DevTools port is not this profile's bench Chrome, or null if it is: the
 * runner recorded `recorded` in the profile when it started that Chrome, and `browser` is what the
 * port answers now (/json/version).
 */
export function benchChromeProblem(recorded, browser, cdp) {
  if (recorded?.browser && recorded.browser === browser?.webSocketDebuggerUrl) return null;
  return (
    `The Chrome on DevTools port ${cdp} is not this profile's bench Chrome: another --profile, or a person, started it, ` +
    `and its allowed ports are not this profile's. Close that Chrome, or pass another --cdp.`
  );
}

async function library() {
  try {
    const { loadWasm } = await import(new URL("bindings/typescript/dist/wasm.js", ROOT).href);
    const wasm =
      process.env.SHIMMER_HOST_CORE_WASM ?? fileURLToPath(new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", ROOT));
    const lib = await loadWasm(await readFile(wasm));
    return { version: lib.version, abi: lib.abiVersion, path: reportedPath(wasm) };
  } catch (e) {
    return { version: null, abi: null, path: null, error: e instanceof Error ? e.message : String(e) };
  }
}

async function commit() {
  const git = (...args) =>
    new Promise((resolve) => {
      const p = spawn("git", ["-C", fileURLToPath(ROOT), ...args], { stdio: ["ignore", "pipe", "ignore"] });
      let s = "";
      p.stdout.on("data", (d) => (s += d));
      p.on("close", () => resolve(s.trim()));
      p.on("error", () => resolve(""));
    });
  const head = await git("rev-parse", "HEAD");
  return head ? head + ((await git("status", "--porcelain", "--untracked-files=no")) ? "+dirty" : "") : "unknown";
}

// Run only as a program: imported (by its tests), it opens nothing.
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
