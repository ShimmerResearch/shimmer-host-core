/**
 * Shimmer Capture on the shimmer-logandstream library alone: the LogAndStream protocol and the
 * device model in Rust, built as WebAssembly, behind the binding's `ShimmerSession` and its Web
 * Bluetooth link. No other Shimmer code runs on this page.
 *
 * The library does the protocol: the handshake, the stream, the decoding and calibration, the
 * configuration write, the data-rate test, the battery and the status. This file does the page:
 * it opens a link, hands it to a session, and shows what the session reports. The plot, the log,
 * the theme and the tabs are the shared modules in common/.
 *
 * `?mock=1` adds a recorded sensor, `TraceSensor`, which answers from this repository's
 * conformance traces (served at traces/): a real Shimmer3R's side of a session, for trying the
 * page with no hardware.
 */

import {
  EventType,
  Format,
  LogAndStream,
  ShimmerSession,
  State,
  TraceSensor,
  nameOf,
  openBleLink,
  requestShimmer,
} from "./vendor/logandstream/index.js";
import { createStreamPlot } from "./common/plot.js";
import { initThemeToggle } from "./common/theme.js";
import {
  $,
  createGate,
  createLog,
  downloadBlob,
  fmtDuration,
  fmtHz,
  initTabs,
  showToast,
} from "./common/ui-chrome.js";

const WASM_URL = "./vendor/logandstream/shimmer_logandstream.wasm";
/** The recorded sensor's answers: the first trace that records a write answers it. */
const MOCK_TRACES = [
  "shimmer3r_session",
  "status_read_on_demand_while_ready",
  "config_sampling_rate_written",
  "data_rate_test",
];
/** The data-rate test's steady rate starts this far in, past the link's first second. */
const STEADY_FROM_MS = 1000;
/** The data-rate test in progress: where its steady rate starts counting. */
let rateTest = null;
/** Opening a BLE link soon after the last one closed can fail; see openBleLink. */
const OPEN_ATTEMPTS = 4;
const RETRY_MS = 3000;

const params = new URLSearchParams(location.search);
const log = createLog($("log"), {
  filterInput: $("logFilter"),
  severitySelect: $("logSeverity"),
  clearButton: $("btnLogClear"),
  copyButton: $("btnLogCopy"),
  downloadButton: $("btnLogDownload"),
  countEl: $("logCount"),
  fileName: "shimmer-capture-log.txt",
  toast: showToast,
});
const gate = createGate();
const plot = createStreamPlot($("plots"), { windowSec: Number($("selWindow").value) });
initTabs();
initThemeToggle($("themeBtn"));

/** @type {LogAndStream | null} */
let lib = null;
/** @type {ShimmerSession | null} */
let session = null;
/** A step is in flight: the controls that start another wait. */
let busy = false;
/** The stream being shown: the frame the plot takes, and the counters. */
let stream = null;
/** @type {{ channels: readonly {name: string, format: number, units: string}[], rows: Float64Array[], startedMs: number, device: string } | null} */
let recorder = null;
/** The last data-rate test's result, for a test driving the page. */
let lastDataRate = null;

const kindOf = (c) => (c.format === Format.CALIBRATED ? "cal" : "raw");

/** The plot's view of a session's channels, one field per column, and the x axis. */
function planStream(channels, rateHz) {
  const fields = channels.map((c) => ({ name: c.name, unit: c.units, kind: kindOf(c), value: NaN }));
  const find = (name) => channels.findIndex((c) => c.name === name && c.format === Format.CALIBRATED);
  // Time of day when the library gives the host's plot time, else the device's own clock.
  const unixAt = find("System_Timestamp_Plot");
  const deviceAt = find("Timestamp");
  return {
    frame: { fields },
    xAt: unixAt >= 0 ? unixAt : deviceAt,
    xIsUnix: unixAt >= 0,
    // The share of the samples due since the start that arrived, by the device's timestamps.
    receivedAt: find("Packet_Reception_Rate_Trial"),
    received: NaN,
    // Where samples went missing, by the device's timestamps: a step longer than one period.
    deviceAt,
    periodMs: 1000 / rateHz,
    lastDeviceMs: NaN,
    gaps: [],
    missing: 0,
    samples: 0,
    discarded: 0,
    startedMs: performance.now(),
    rate: { at: performance.now(), samples: 0, hz: NaN },
  };
}

// ---------------------------------------------------------------------------
// The BLE link's settings. The browser and Windows choose them, and a web page can neither read
// nor set them. Served by this example's serve.mjs on Windows 11, the page asks the server, which
// asks Windows on its behalf (link-helper.ps1), and shows what the link runs at.
//
// "Fast" is Windows' throughput-optimized setting, a 15 ms interval. Windows otherwise gives
// Chrome 45-60 ms: about 30 KiB/s from a Shimmer3R where 15 ms gives about 115, and at 256 Hz a
// Shimmer3 then drops samples. It is asked for once the device is ready: asked for during service
// discovery, it stopped Chrome opening a Shimmer3's link.
// ---------------------------------------------------------------------------

/** Whether this page's server can reach the link (serve.mjs on Windows): null until asked. */
let linkHelper = null;
/** The link being shown: its device's name, and its latest settings. */
let linkState = null;
let linkPoll = 0;

async function linkCall(action, params = {}) {
  const query = new URLSearchParams(params).toString();
  const read = action === "available" || action === "settings";
  const res = await fetch(`./link/${action}${query ? "?" + query : ""}`, { method: read ? "GET" : "POST" });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.json();
}

function showLink() {
  const now = $("linkNow");
  const why = $("linkWhy");
  $("selLink").disabled = !linkHelper;
  if (!linkHelper) {
    now.textContent = "not shown";
    why.textContent =
      "The browser and Windows choose this link's settings, and a web page can neither read nor set them. " +
      "Served by this example's serve.mjs on Windows 11, the page asks for the fast setting itself.";
    return;
  }
  const st = linkState?.settings;
  if (!linkState || !st) {
    now.textContent = "–";
    why.textContent = "";
    return;
  }
  if (!st.ok) {
    now.textContent = `not read: ${st.error}`;
    return;
  }
  if (!st.connected) {
    now.textContent = "not connected";
    return;
  }
  const phy = st.phyTx === st.phyRx ? st.phyTx : `${st.phyTx} out, ${st.phyRx} in`;
  now.textContent = `${st.intervalMs} ms interval, ${phy} PHY, MTU ${st.mtu ?? "?"}, timeout ${st.timeoutMs / 1000} s`;
  why.textContent =
    st.asked === "fast"
      ? "Fast: this page's server holds Windows' throughput-optimized request (15 ms) for the link. Windows may take a second to change it."
      : "Windows' choice. For Chrome it is often 45-60 ms: about 30 KiB/s from a Shimmer3R, and a Shimmer3 at 256 Hz drops samples.";
}

async function linkStart(s) {
  if (!linkHelper) return showLink();
  linkState = { name: s.link.name, settings: null };
  linkState.settings = await linkCall("open", { name: linkState.name }).catch((e) => ({ ok: false, error: e.message }));
  if (linkState.settings.ok) await linkMode($("selLink").value);
  else log.warn(`link: its settings cannot be read: ${linkState.settings.error}`);
  showLink();
  clearInterval(linkPoll);
  linkPoll = setInterval(linkRead, 2000);
}

async function linkMode(mode) {
  const l = linkState;
  if (!l) return;
  const st = await linkCall("mode", { name: l.name, mode }).catch((e) => ({ ok: false, error: e.message }));
  if (linkState !== l) return;
  l.settings = st;
  if (!st.ok) log.warn(`link: ${st.error}`);
  else if (mode === "fast") log.log(`link: asked Windows for its 15 ms throughput setting (${st.requestStatus})`);
  else log.log("link: Windows chooses the interval");
  showLink();
}

async function linkRead() {
  const l = linkState;
  if (!l) return;
  const st = await linkCall("settings", { name: l.name }).catch((e) => ({ ok: false, error: e.message }));
  if (linkState !== l) return;
  const before = l.settings;
  l.settings = st;
  if (st.ok && st.connected && (before?.intervalMs !== st.intervalMs || before?.phyTx !== st.phyTx || before?.mtu !== st.mtu)) {
    log.log(`link: ${st.intervalMs} ms interval, ${st.phyTx} PHY, MTU ${st.mtu}`);
  }
  showLink();
}

/** Releases the request before the page lets the link go: a request held keeps Windows' link up. */
async function linkStop() {
  clearInterval(linkPoll);
  const l = linkState;
  linkState = null;
  showLink();
  if (l) await Promise.race([linkCall("close", { name: l.name }).catch(() => {}), new Promise((r) => setTimeout(r, 3000))]);
}

// ---------------------------------------------------------------------------
// The page's state
// ---------------------------------------------------------------------------

function render() {
  const s = session;
  const state = s?.state ?? State.DISCONNECTED;
  const ready = s !== null && s.identity !== null && (state === State.READY || state === State.STREAMING);
  const working = busy || (s !== null && state !== State.READY && state !== State.STREAMING);
  gate.apply({
    connected: ready,
    streaming: state === State.STREAMING && !busy,
    recording: recorder !== null && s !== null,
    busy: working,
  });
  $("btnBle").disabled = lib === null || s !== null || busy;
  $("btnMock").disabled = lib === null || s !== null || busy;
  $("btnDisconnect").disabled = s === null;
  const pill = $("statePill");
  pill.textContent = s ? nameOf(State, state).toLowerCase() : "disconnected";
  pill.className = "pill" + (state === State.STREAMING ? " on" : state === State.FAILED ? " err" : "");
  $("recPill").textContent = recorder ? `recording, ${recorder.rows.length} samples` : "not recording";
  $("recPill").className = "pill" + (recorder ? " on" : "");
}

function showSensor() {
  const s = session;
  const parts = (s?.identity ?? "").split(", ");
  $("idName").textContent = s?.link.name ?? "–";
  $("idHw").textContent = s?.identity ? parts[0] : "–";
  $("idFw").textContent = s?.identity ? (parts.find((p) => p.startsWith("LogAndStream")) ?? "–") : "–";
  $("idRate").textContent = s?.identity ? fmtHz(s.samplingRate) : "–";
  if (!s) {
    $("idBatt").textContent = "–";
    $("idStatus").textContent = "–";
  }
}

const STATUS_FLAGS = [
  ["docked", "docked"],
  ["sensing", "sensing"],
  ["streaming", "streaming"],
  ["sdLogging", "logging to SD"],
  ["sdPresent", "SD card in"],
  ["sdError", "SD error"],
  ["rtcSet", "clock set"],
  ["redLedOn", "red LED"],
  ["usbPluggedIn", "USB"],
];

function showStatus(status) {
  const host = $("idStatus");
  host.replaceChildren();
  for (const [key, label] of STATUS_FLAGS) {
    const v = status[key];
    if (v === null) continue; // the firmware does not say
    const span = document.createElement("span");
    span.className = v ? "on" : "off";
    span.textContent = (v ? "✓ " : "✗ ") + label;
    host.append(span);
  }
}

// ---------------------------------------------------------------------------
// The session's events
// ---------------------------------------------------------------------------

function onEvent(e, s) {
  if (s !== session) return;
  switch (e.type) {
    case EventType.STATE_CHANGED:
      render();
      break;
    case EventType.INITIALISED:
      log.log(`ready: ${e.message}`);
      break;
    case EventType.BATTERY:
      $("idBatt").textContent = e.message;
      break;
    case EventType.STATUS:
      showStatus(e.status);
      break;
    case EventType.DISCARDED:
      if (stream) stream.discarded++;
      log.warn(`discarded: ${e.message}`);
      break;
    case EventType.DATA_RATE_PROGRESS: {
      const d = e.dataRate;
      if (rateTest && !rateTest.from && d.elapsedMs >= STEADY_FROM_MS) rateTest.from = { bytes: d.bytes, elapsedMs: d.elapsedMs };
      const steady = steadyKibPerS(d);
      $("rateTestPill").textContent =
        `${d.kibPerS.toFixed(1)} KiB/s average so far${Number.isFinite(steady) ? `, ${steady.toFixed(1)} steady` : ""}, ${d.packets} packets`;
      break;
    }
    case EventType.ERROR:
      log.error(`the library failed: ${e.message}`);
      break;
    case EventType.LINK_LOST:
      log.warn(`link lost: ${e.message}`);
      break;
  }
}

function onSample(values, s) {
  if (s !== session) return;
  if (recorder) recorder.rows.push(values.slice());
  const st = stream;
  if (!st) return;
  st.samples++;
  if (st.receivedAt >= 0) st.received = values[st.receivedAt];
  if (st.deviceAt >= 0) {
    const t = values[st.deviceAt];
    const step = t - st.lastDeviceMs;
    if (step > st.periodMs * 1.5) {
      const missing = Math.round(step / st.periodMs) - 1;
      st.missing += missing;
      // Kept to the first 100: enough to see the pattern, bounded on a bad link.
      if (st.gaps.length < 100) st.gaps.push({ atMs: performance.now(), afterSample: st.samples - 1, missing });
    }
    st.lastDeviceMs = t;
  }
  const { fields } = st.frame;
  for (let k = 0; k < fields.length; k++) fields[k].value = values[k];
  if (st.xAt >= 0) plot.push(st.frame, values[st.xAt] / 1000, { unix: st.xIsUnix });
}

function onEnded(reason, s) {
  if (s !== session) return;
  log.error(`the session ended: ${reason}`);
  showToast(`The sensor disconnected: ${reason}`, "err");
  void finish();
}

// ---------------------------------------------------------------------------
// Steps
// ---------------------------------------------------------------------------

/** Runs one step against the session, with the controls held while it runs. */
async function step(what, run) {
  const s = session;
  if (!s || busy) return;
  busy = true;
  render();
  try {
    await run(s);
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    log.error(`${what} failed: ${message}`);
    if (s === session) showToast(`${what} failed: ${message}`, "err");
  } finally {
    busy = false;
    render();
  }
}

async function connect(open, how) {
  if (session || busy || !lib) return;
  busy = true;
  render();
  let link;
  try {
    link = await open();
  } catch (e) {
    busy = false;
    render();
    const message = e instanceof Error ? e.message : String(e);
    // The chooser's Cancel is a NotFoundError too, and not worth a toast.
    if (/cancel/i.test(message)) log.log("the chooser was cancelled");
    else {
      log.error(`could not open the link: ${message}`);
      showToast(`Could not open the link: ${message}`, "err");
    }
    return;
  }
  log.log(`${how}: ${link.name}; the handshake`);
  const s = new ShimmerSession(lib, link, { onEvent, onSample, onEnded });
  session = s;
  showSensor();
  render();
  try {
    await s.start();
    showSensor();
    $("selRate").value = String(s.samplingRate);
    if (how === "BLE") await linkStart(s);
    else $("linkNow").textContent = "a recorded sensor: no radio link";
  } catch (e) {
    if (s === session) {
      log.error(`the handshake failed: ${e instanceof Error ? e.message : String(e)}`);
      await finish();
    }
  } finally {
    busy = false;
    render();
  }
}

function openBle() {
  return requestShimmer().then((device) => {
    log.log(`opening ${device.name ?? device.id}`);
    return openBleLink(device, {
      attempts: OPEN_ATTEMPTS,
      retryMs: RETRY_MS,
      onRetry: (e, n) =>
        log.warn(`attempt ${n} to open the link failed (${e instanceof Error ? e.message : e}); again in ${RETRY_MS / 1000} s`),
    });
  });
}

async function openRecorded() {
  const traces = await Promise.all(
    MOCK_TRACES.map(async (name) => {
      const res = await fetch(`./traces/${name}.trace`);
      if (!res.ok) throw new Error(`traces/${name}.trace: HTTP ${res.status}`);
      return res.text();
    }),
  );
  return new TraceSensor(traces);
}

/** The session is over, by Disconnect or by the link: tidy the page, keep what was recorded. */
async function finish() {
  const s = session;
  session = null;
  await linkStop();
  if (recorder) saveRecording("the session ended");
  endStream();
  showSensor();
  render();
  if (s) await s.close();
  render();
}

async function disconnect() {
  const s = session;
  if (!s) return;
  if (s.state === State.STREAMING) {
    try {
      await s.stopStreaming();
    } catch {
      // Closing is what was asked for; the link goes either way.
    }
  }
  if (s !== session) return;
  log.log("disconnected");
  await finish();
}

function beginStream(s) {
  stream = planStream(s.channels, s.samplingRate);
  plot.setSchema(stream.frame.fields, s.samplingRate);
  plot.setTimeAxis(stream.xIsUnix ? "clock" : "elapsed");
  plot.setKind($("selKind").value);
  showStats();
}

function endStream() {
  stream = null;
  showStats();
}

// ---------------------------------------------------------------------------
// Statistics, a few times a second while streaming
// ---------------------------------------------------------------------------

function showStats() {
  const st = stream;
  const host = $("stats");
  if (!st) {
    host.replaceChildren();
    return;
  }
  const now = performance.now();
  if (now - st.rate.at >= 1000) {
    st.rate.hz = ((st.samples - st.rate.samples) * 1000) / (now - st.rate.at);
    st.rate.at = now;
    st.rate.samples = st.samples;
  }
  const expected = session?.samplingRate ?? NaN;
  const low = Number.isFinite(st.rate.hz) && st.rate.hz < expected * 0.9;
  const rows = [
    ["Samples", String(st.samples), ""],
    ["Rate", fmtHz(Number.isFinite(st.rate.hz) ? Math.round(st.rate.hz * 10) / 10 : NaN), low ? "warn" : ""],
    ["Expected", fmtHz(expected), ""],
    ["Received", Number.isFinite(st.received) ? `${st.received.toFixed(1)} %` : "–", st.received < 99 ? "warn" : ""],
    ["Streaming for", fmtDuration(now - st.startedMs), ""],
    ["Discarded", String(st.discarded), st.discarded ? "warn" : ""],
  ];
  host.replaceChildren(
    ...rows.map(([label, value, cls]) => {
      const div = document.createElement("div");
      div.dataset.stat = label.toLowerCase().replaceAll(" ", "-");
      const l = document.createElement("span");
      l.className = "stat-label";
      l.textContent = label;
      const v = document.createElement("span");
      v.className = "stat-value" + (cls ? " " + cls : "");
      v.textContent = value;
      div.append(l, v);
      return div;
    }),
  );
}
setInterval(() => {
  if (stream) showStats();
  if (recorder) render();
}, 250);

// ---------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------

function startRecording() {
  const s = session;
  if (!s || recorder) return;
  recorder = { channels: s.channels, rows: [], startedMs: Date.now(), device: s.link.name };
  log.log("recording");
  render();
}

/** Names, formats and units, then a row per sample: the Java driver's columns, in its order. */
function saveRecording(why) {
  const r = recorder;
  recorder = null;
  render();
  if (!r) return;
  if (!r.rows.length) {
    log.log(`recording stopped (${why}): nothing to save`);
    return;
  }
  const head = [
    r.channels.map((c) => c.name).join(","),
    r.channels.map((c) => (c.format === Format.CALIBRATED ? "CAL" : "RAW")).join(","),
    r.channels.map((c) => c.units).join(","),
  ];
  const lines = head.concat(r.rows.map((row) => row.join(",")));
  const stamp = new Date(r.startedMs).toISOString().replace(/[:.]/g, "-").slice(0, 19);
  const name = `shimmer-${r.device.replace(/[^\w-]+/g, "_")}-${stamp}.csv`;
  downloadBlob(name, new Blob([lines.join("\n") + "\n"], { type: "text/csv" }));
  log.log(`saved ${r.rows.length} samples to ${name} (${why})`);
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

$("btnBle").addEventListener("click", () => connect(openBle, "BLE"));
$("btnMock").addEventListener("click", () => connect(openRecorded, "recorded sensor"));
$("btnDisconnect").addEventListener("click", () => disconnect());

$("btnStreamStart").addEventListener("click", () =>
  step("starting the stream", async (s) => {
    // Before the start: the first samples can arrive with its ACK.
    beginStream(s);
    try {
      await s.startStreaming();
    } catch (e) {
      endStream();
      throw e;
    }
    log.log(`streaming at ${fmtHz(s.samplingRate)}`);
  }),
);
$("btnStreamStop").addEventListener("click", () =>
  step("stopping the stream", async (s) => {
    if (recorder) saveRecording("the stream stopped");
    await s.stopStreaming();
    const samples = stream?.samples ?? 0;
    endStream();
    log.log(`stopped after ${samples} samples`);
  }),
);

$("btnRecStart").addEventListener("click", startRecording);
$("btnRecStop").addEventListener("click", () => saveRecording("stopped"));

$("btnBattery").addEventListener("click", () =>
  step("reading the battery", async (s) => {
    const b = await s.readBattery();
    log.log(`battery: ${b.volts.toFixed(2)} V, ${b.percent < 0 ? "not a battery" : `${b.percent.toFixed(0)} %`}`);
  }),
);
$("btnStatus").addEventListener("click", () =>
  step("reading the status", async (s) => {
    await s.readStatus();
    log.log("status read");
  }),
);

$("btnRate").addEventListener("click", () =>
  step("writing the sampling rate", async (s) => {
    const r = await s.setSamplingRate(Number($("selRate").value));
    $("ratePill").textContent = `${fmtHz(r.samplingRate)}${r.complete ? "" : ", not all written"}`;
    $("ratePill").className = "pill" + (r.complete ? " on" : " warn");
    log.log(`sampling rate: ${r.message}`);
    showSensor();
  }),
);

/** KiB/s from STEADY_FROM_MS into the test to `d`; NaN before there is a second of it. */
function steadyKibPerS(d) {
  const from = rateTest?.from;
  if (!from || d.elapsedMs - from.elapsedMs < 1000) return NaN;
  return (d.bytes - from.bytes) / 1024 / ((d.elapsedMs - from.elapsedMs) / 1000);
}

$("btnRateTest").addEventListener("click", () =>
  step("the data-rate test", async (s) => {
    const seconds = Number($("selRateTestS").value);
    rateTest = { from: null };
    $("rateTestPill").textContent = "measuring…";
    $("rateTestPill").className = "pill";
    // A Shimmer3's RN4678 drops the link in this test at 15 ms (as on Android): Windows' choice
    // for the test, and fast again after it.
    const relax = /^Shimmer3 /.test(s.identity ?? "") && linkState?.settings?.asked === "fast";
    if (relax) {
      log.log("link: Windows' choice for the data-rate test, as a Shimmer3 drops the link in it at 15 ms");
      await linkMode("default");
      await new Promise((r) => setTimeout(r, 2000));
    }
    let r;
    try {
      r = await s.dataRateTest(seconds * 1000);
    } finally {
      if (relax && session === s) await linkMode("fast");
    }
    const steady = steadyKibPerS(r);
    rateTest = null;
    lastDataRate = { ...r, seconds, steadyKibPerS: Number.isFinite(steady) ? steady : null };
    $("rateTestPill").textContent =
      `${r.kibPerS.toFixed(1)} KiB/s average${Number.isFinite(steady) ? `, ${steady.toFixed(1)} steady` : ""}, ` +
      `${r.packets} packets, ${r.missingPackets} missing, ${r.droppedBytes} bytes dropped`;
    $("rateTestPill").className = "pill" + (r.complete && !r.missingPackets && !r.droppedBytes ? " on" : " warn");
    log.log(
      `data-rate test, ${seconds} s: ${r.message}` +
        `${Number.isFinite(steady) ? `; steady ${steady.toFixed(2)} KiB/s from ${STEADY_FROM_MS / 1000} s in` : ""}`,
    );
  }),
);

$("selLink").addEventListener("change", (e) => linkMode(e.target.value));
$("selWindow").addEventListener("change", (e) => plot.setWindow(Number(e.target.value)));
$("selKind").addEventListener("change", (e) => plot.setKind(e.target.value));
$("btnClearPlots").addEventListener("click", () => plot.clear({ keepOrigin: true }));

// For a test driving the page (a headless browser, the HIL): what the page shows, as values.
globalThis.capture = {
  get state() {
    return session ? nameOf(State, session.state) : "DISCONNECTED";
  },
  get identity() {
    return session?.identity ?? null;
  },
  get samples() {
    return stream?.samples ?? 0;
  },
  /** Percent of the samples due that arrived, this stream; null when not streaming. */
  get received() {
    return stream && Number.isFinite(stream.received) ? stream.received : null;
  },
  get discarded() {
    return stream?.discarded ?? 0;
  },
  /** Samples missing this stream by the device's timestamps, and where: page time (performance.now) and sample count. */
  get missing() {
    return stream?.missing ?? 0;
  },
  get gaps() {
    return stream?.gaps ?? [];
  },
  get samplingRate() {
    return session?.identity ? session.samplingRate : null;
  },
  get recording() {
    return recorder?.rows.length ?? null;
  },
  get busy() {
    return busy;
  },
  get dataRate() {
    return lastDataRate;
  },
  /** The BLE link's settings as last read, or null where the page cannot read them. */
  get link() {
    return linkState?.settings ?? null;
  },
};

// ---------------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------------

if (params.get("mock") === "1") $("btnMock").hidden = false;
linkHelper = await linkCall("available")
  .then((a) => a.available === true)
  .catch(() => false);
showLink();
if (!globalThis.navigator?.bluetooth) {
  $("banner").className = "banner warn";
  $("banner").textContent =
    "This browser has no Web Bluetooth, so it cannot reach a sensor: use Chrome or Edge." +
    (params.get("mock") === "1" ? " The recorded sensor still works." : " Add ?mock=1 for a recorded sensor.");
}
render();
try {
  lib = await LogAndStream.load(fetch(WASM_URL));
  $("libPill").textContent = `shimmer-logandstream ${lib.version}`;
  $("libPill").className = "pill on";
  log.log(`library loaded: shimmer-logandstream ${lib.version}, C ABI ${lib.abiVersion}`);
} catch (e) {
  $("libPill").textContent = "library not loaded";
  $("libPill").className = "pill err";
  $("banner").className = "banner err";
  $("banner").textContent = `The library did not load (${e instanceof Error ? e.message : e}). Build it first; see README.md.`;
}
render();
