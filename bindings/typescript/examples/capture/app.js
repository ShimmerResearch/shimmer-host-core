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
  SdDataFileError,
  ShimmerSession,
  State,
  TraceSensor,
  allowedSerialPorts,
  nameOf,
  openBleLink,
  openSerialLink,
  requestSerialPort,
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
  $("btnClassic").disabled = lib === null || s !== null || busy || !globalThis.navigator?.serial;
  // With more than one port allowed, which is which is not known: Web Serial gives no name.
  $("btnClassicAgain").hidden = allowedPorts.length === 0;
  $("btnClassicAgain").disabled = lib === null || s !== null || busy || allowedPorts.length !== 1;
  $("btnClassicAgain").title =
    allowedPorts.length > 1 ? `${allowedPorts.length} ports are allowed: pick one with Connect Bluetooth Classic` : "";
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
// The link's bytes, logged as TX and RX lines while "Log the link's bytes" is on (off by
// default: a stream fills the log in seconds)
// ---------------------------------------------------------------------------

let logBytes = false;
/** The bytes of a chunk a log line shows; the count says how many there were. */
const BYTES_SHOWN = 48;

function bytesLine(direction, bytes) {
  const shown = Array.from(bytes.subarray(0, BYTES_SHOWN), (b) => b.toString(16).padStart(2, "0")).join(" ");
  const count = `${bytes.length} byte${bytes.length === 1 ? "" : "s"}`;
  return `${direction} ${count}: ${shown}${bytes.length > BYTES_SHOWN ? " …" : ""}`;
}

/** `link`, with each write and each chunk received logged while logBytes is on. */
function loggedLink(link) {
  const logged = {
    name: link.name,
    onBytes: null,
    onClosed: null,
    write(bytes) {
      if (logBytes) log.log(bytesLine("TX", bytes));
      return link.write(bytes);
    },
    close: () => link.close(),
  };
  link.onBytes = (bytes) => {
    if (logBytes) log.log(bytesLine("RX", bytes));
    logged.onBytes?.(bytes);
  };
  link.onClosed = (reason) => logged.onClosed?.(reason);
  return logged;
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
  link = loggedLink(link);
  log.log(`${how}: ${link.name}; the handshake`);
  const s = new ShimmerSession(lib, link, { onEvent, onSample, onEnded });
  session = s;
  showSensor();
  render();
  try {
    await s.start();
    showSensor();
    $("selRate").value = String(s.samplingRate);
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

/** The Shimmer serial ports Chrome already allows this page: Reconnect opens the one, if one. */
let allowedPorts = [];

async function refreshAllowedPorts() {
  allowedPorts = await allowedSerialPorts().catch(() => []);
  render();
}

function openAllowedClassic() {
  log.log("opening the serial port allowed before; the computer makes the Bluetooth connection now");
  return openSerialLink(allowedPorts[0], { name: "Bluetooth Classic serial port" });
}

/** Bluetooth Classic, through the paired Shimmer's serial port: Web Serial gives no name. */
function openClassic() {
  return requestSerialPort().then((port) => {
    log.log("opening the serial port; the computer makes the Bluetooth connection now");
    return openSerialLink(port, { name: "Bluetooth Classic serial port" });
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

let plotPaused = false;

/** Stops or restarts the plot's drawing. Samples still arrive, and the CSV still records them. */
function setPlotPaused(paused) {
  plotPaused = paused;
  if (paused) plot.pause();
  else plot.resume();
  $("btnPausePlot").textContent = paused ? "Resume plot" : "Pause plot";
}

function beginStream(s) {
  if (plotPaused) setPlotPaused(false);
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
function csvBlob(channels, rows) {
  const head = [
    channels.map((c) => c.name).join(","),
    channels.map((c) => (c.format === Format.CALIBRATED ? "CAL" : "RAW")).join(","),
    channels.map((c) => c.units).join(","),
  ];
  const lines = head.concat(rows.map((row) => row.join(",")));
  return new Blob([lines.join("\n") + "\n"], { type: "text/csv" });
}

function saveRecording(why) {
  const r = recorder;
  recorder = null;
  render();
  if (!r) return;
  if (!r.rows.length) {
    log.log(`recording stopped (${why}): nothing to save`);
    return;
  }
  const stamp = new Date(r.startedMs).toISOString().replace(/[:.]/g, "-").slice(0, 19);
  const name = `shimmer-${r.device.replace(/[^\w-]+/g, "_")}-${stamp}.csv`;
  downloadBlob(name, csvBlob(r.channels, r.rows));
  log.log(`saved ${r.rows.length} samples to ${name} (${why})`);
}

// ---------------------------------------------------------------------------
// A file from the SD card, read by the library (SdDataFile) as Consensys imports it
// ---------------------------------------------------------------------------

/** The file read last: its name, channels and records, for the CSV. */
let sdFile = null;

/** Reads `file` in this page; resolves with what it holds, or rejects with why it is refused. */
async function importSdFile(file) {
  if (!lib) throw new Error("the library has not loaded");
  sdFile = null;
  $("btnSdCsv").disabled = true;
  $("sdName").textContent = file.name;
  for (const id of ["sdHeader", "sdRate", "sdRecords", "sdDuration"]) $(id).textContent = "–";
  const reader = lib.sdDataFile();
  const rows = [];
  let header = null;
  const take = (events) => {
    for (const e of events) {
      if (e.type === EventType.SAMPLE) rows.push(e.values.slice());
      else if (e.type === EventType.INITIALISED) header = e.message;
      else if (e.type === EventType.DISCARDED) log.warn(`SD file ${file.name}: ${e.message}`);
    }
  };
  try {
    const chunks = file.stream().getReader();
    let read = 0;
    for (;;) {
      const { value, done } = await chunks.read();
      if (done) break;
      take(reader.receive(value));
      read += value.length;
      $("sdPill").textContent = `reading, ${Math.round((100 * read) / Math.max(1, file.size))} %`;
      // Let the page draw between chunks: a long file is many of them.
      await new Promise((r) => setTimeout(r, 0));
    }
    take(reader.finish());
    sdFile = { name: file.name, channels: reader.channels, rows, header };
    const summary = {
      name: file.name,
      header,
      samplingRate: reader.samplingRate,
      records: reader.records,
      droppedRecords: reader.droppedRecords,
      channels: reader.channels.length,
    };
    $("sdHeader").textContent = header ?? "–";
    $("sdRate").textContent = fmtHz(summary.samplingRate);
    $("sdRecords").textContent =
      `${summary.records}${summary.droppedRecords ? `, and ${summary.droppedRecords} dropped` : ""}`;
    $("sdDuration").textContent = summary.samplingRate ? fmtDuration((summary.records / summary.samplingRate) * 1000) : "–";
    $("sdPill").textContent = "read";
    $("sdPill").className = "pill on";
    $("btnSdCsv").disabled = rows.length === 0;
    log.log(`SD file ${file.name}: ${summary.records} records at ${fmtHz(summary.samplingRate)}; ${header ?? ""}`);
    return summary;
  } catch (e) {
    const why = e instanceof SdDataFileError ? `not read by the library: ${e.message}` : (e?.message ?? String(e));
    $("sdPill").textContent = "refused";
    $("sdPill").className = "pill err";
    log.error(`SD file ${file.name}: ${why}`);
    throw new Error(why);
  } finally {
    reader.close();
  }
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

$("btnBle").addEventListener("click", () => connect(openBle, "BLE"));
$("btnClassic").addEventListener("click", () => connect(openClassic, "Bluetooth Classic").then(refreshAllowedPorts));
$("btnClassicAgain").addEventListener("click", () => connect(openAllowedClassic, "Bluetooth Classic"));
globalThis.navigator?.serial?.addEventListener?.("connect", refreshAllowedPorts);
globalThis.navigator?.serial?.addEventListener?.("disconnect", refreshAllowedPorts);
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
    const r = await s.dataRateTest(seconds * 1000);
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

$("selWindow").addEventListener("change", (e) => plot.setWindow(Number(e.target.value)));
$("selKind").addEventListener("change", (e) => plot.setKind(e.target.value));
$("btnClearPlots").addEventListener("click", () => plot.clear({ keepOrigin: true }));
$("btnPausePlot").addEventListener("click", () => setPlotPaused(!plotPaused));
$("chkBytes").addEventListener("change", (e) => {
  logBytes = e.target.checked;
  log.log(logBytes ? "logging the link's bytes (TX and RX)" : "no longer logging the link's bytes");
});
$("sdFile").addEventListener("change", (e) => {
  const file = e.target.files?.[0];
  if (file) importSdFile(file).catch(() => {});
});
$("btnSdCsv").addEventListener("click", () => {
  if (!sdFile) return;
  downloadBlob(`${sdFile.name.replace(/[^\w.-]+/g, "_")}.csv`, csvBlob(sdFile.channels, sdFile.rows));
  log.log(`saved ${sdFile.rows.length} records of ${sdFile.name} as CSV`);
});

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
  /** How many Shimmer serial ports Chrome allows this page, with no chooser. */
  get allowedClassicPorts() {
    return allowedPorts.length;
  },
  get busy() {
    return busy;
  },
  /** Reads a File as an SD data file, as the SD file tab does. */
  importSdFile: (file) => importSdFile(file),
  get dataRate() {
    return lastDataRate;
  },
};

// ---------------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------------

if (params.get("mock") === "1") $("btnMock").hidden = false;
await refreshAllowedPorts();
if (!globalThis.navigator?.bluetooth && !globalThis.navigator?.serial) {
  $("banner").className = "banner warn";
  $("banner").textContent =
    "This browser has neither Web Bluetooth nor Web Serial, so it cannot reach a sensor: use Chrome or Edge." +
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
