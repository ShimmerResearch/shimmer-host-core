/**
 * Shimmer Capture on the shimmer-host-core library alone: the LogAndStream protocol and the
 * device model in Rust, built as WebAssembly, behind the binding's `ShimmerSession` and its Web
 * Bluetooth and Web Serial links. No other Shimmer code runs on this page.
 *
 * The library does the protocol: the handshake, the stream, the decoding and calibration, the
 * configuration write, the data-rate test, the factory self-test, the battery and the status, the
 * device's clock, the red LED, the Bluetooth module's version, logging to the SD card, the card's
 * files over Bluetooth, the device's names, the event markers and audio recording, and the
 * configuration, edited as the Java driver edits it. Over USB (a
 * Shimmer3R's USB-C port, or a dock's, through Web Serial) it speaks the dock protocol instead, through
 * `DockSession`: the battery, the clock, the configuration, the names, the factory test and the
 * Bluetooth module's version, with the rest greyed out, saying why. A multi-slot dock (a Base6 or a
 * Base15) is two of those ports: its command port, through `SmartDockSession`, selects a slot, and
 * that slot's Shimmer is then a docked device on the base's other port, the Shimmer's UART. This
 * file does the page: it
 * picks a link, hands it to a session to open, and shows what the session reports. The plot, the log,
 * the theme and the tabs are the shared modules in common/.
 *
 * `?mock=1` adds a recorded sensor, `TraceSensor`, which answers from this repository's
 * conformance traces (served at traces/): a real Shimmer3R's side of a session, for trying the
 * page with no hardware; and the same sensor on USB, answering the dock protocol from the dock
 * traces; and a recorded base, answering its command port from the smart dock traces, with that
 * sensor in each slot.
 */

import {
  DockSession,
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  Format,
  LogAndStream,
  NameField,
  RawByteLines,
  ShimmerSession,
  SlotAccess,
  SmartDockSession,
  State,
  TraceSensor,
  monotonicMs,
  nameOf,
  tapLink,
} from "./vendor/host-core/index.js";
import { loadWasm } from "./vendor/host-core/wasm.js";
import {
  BleLink,
  SerialLink,
  UsbSerialLink,
  allowedSerialPorts,
  requestBasePort,
  requestSerialPort,
  requestShimmer,
  requestUsbSerialPort,
} from "./vendor/host-core/web.js";
import {
  FACTORY_SUITES,
  MarkersView,
  STOP_FINISHING_REASON,
  StreamFigures,
  SILENT_DOCK_PORT_HINT,
  WRONG_CLASSIC_PORT_HINT,
  applyStoppedText,
  askedText,
  batteryText,
  clockSetHeldReason,
  changedBytes as changedBytesOf,
  csvLine,
  isSilentDockPort,
  driftSlope,
  factoryVerdict,
  importStamp,
  calibrationSummary,
  staleLnAccelWarning,
  localMinute,
  markerLabels,
  plainLabel,
  platformSupport,
  probeMarkersAndAudio,
  rawTimestampAt,
  parseCsvLayout,
  platformOf,
  recordingFailedText,
  recordingHeader,
  recordingLayout,
  recordingRow,
  streamClockText,
  recordingName,
  sdChild,
  sdCompanionKindsOf,
  sdCompanionUnverified,
  sdDeletableRoots,
  sdDeleteVerified,
  sdDownloadPlan,
  sdListCompanions,
  sdLogBlockedReason,
  calibrationDumpName,
  calibrationDumpProblem,
  calibrationFileKind,
  calibrationFileName,
  calibrationFileText,
  configurationImageName,
  configurationImageProblem,
  configurationReadVerdict,
  hexRows,
  INFOMEM_CALIBRATION_NOTE,
  readUsbIdentity,
  parseCalibrationFile,
  readBackVerdict,
  sdParent,
  GATED_SETTINGS,
  heldSensors,
  sensorGroups,
  sdTransferRefusal,
  sdDownloadStoppedText,
  sdUnverified,
  steadyKibPerS,
  transportAdvice,
  writeChecked,
} from "./vendor/host-core/capture.js";
import { createStreamPlot } from "./common/plot.js";
import { initThemeToggle } from "./common/theme.js";
import {
  $,
  createGate,
  createLog,
  downloadBlob,
  el,
  fmtBytes,
  fmtDuration,
  fmtHz,
  initTabs,
  showToast,
} from "./common/ui-chrome.js";

const WASM_URL = "./vendor/host-core/shimmer_host_core.wasm";
/** The recorded sensor's answers: the first trace that records a write answers it. */
const MOCK_TRACES = [
  // The event markers and audio view, first: the recorded Shimmer3R's handshake with its firmware
  // version set to v1.01.026, which has both (and the module's update, offered from v1.01.022), the
  // two probes, the view's configuration write, the markers and the two statuses. Then the list as
  // it was: the same handshake at v1.01.022, which the first now answers, and the unit as it was
  // recorded.
  "events_and_audio_view",
  "if820_shimmer3r_v1_01_022",
  "shimmer3r_session",
  "status_read_on_demand_while_ready",
  "config_sampling_rate_written",
  "data_rate_test",
  "clock_read_and_set",
  "bt_version_read",
  "red_led_toggled",
  "logging_started",
  "logging_stopped",
  "streaming_and_logging_started_and_stopped",
  "streaming_and_logging_stopped_from_ready",
  "crc_mode_each_mode_sent_and_framed_after",
  "expansion_board_written",
  "sd_log_config_updated",
  "calibration_written",
  // The SD card view: down to a session, its two files downloaded, then deleted with their folders.
  "sd_card_browsed",
  // The files written beside them: the session's event files left on the card with the backup
  // layout on; then another session downloaded with its event files, WAVs and fingerprint files
  // with it off, and all deleted with their folders.
  "sd_card_companions",
  // The names: read, the Acme names written and read back, the reboot armed, the stock restored.
  "names_view",
  // The factory test, one suite each; the LED states (3) are answered by the first, the LEDs'.
  "factory_test_leds",
  "factory_test_chips_pass",
  "factory_test_everything_fail",
];
/** The recorded sensor on USB: what each app does over the dock protocol (bindings/CAPTURE.md). */
const MOCK_USB_TRACES = ["dock_capture_view"];

/** The recorded base: its command port answers from these, and each slot's Shimmer from
 * MOCK_USB_TRACES (bindings/CAPTURE.md). */
const MOCK_BASE_TRACES = ["smart_dock_capture_view"];

/** What the dock protocol cannot do, and why, for the controls greyed out over USB. */
const NOT_OVER_USB = {
  btnStatus: "not over USB: the dock protocol has no status read",
  btnStreamStart: "not over USB: the dock protocol cannot stream; connect over BLE or Bluetooth Classic",
  btnStreamStop: "not over USB: the dock protocol cannot stream",
  btnRecStart: "not over USB: the dock protocol cannot stream",
  btnRecStop: "not over USB: the dock protocol cannot stream",
  btnRate: "over USB, set the sampling rate in Configure",
  btnRateTest: "not over USB: the data-rate test measures a Bluetooth link",
  btnSdLogStart: "not over USB: the sensor does not log while docked or on USB",
  btnSdLogStop: "not over USB: the sensor does not log while docked or on USB",
  btnSdConfig: "not over USB: the dock protocol has no command for the SD card's configuration file",
  btnCalWrite: "not over USB: the dock protocol reaches no calibration dump",
  btnCalDefaults: "not over USB: the dock protocol reaches no calibration dump",
  btnCalRevert: "not over USB: the dock protocol reaches no calibration dump",
  btnCalSave: "not over USB: the dock protocol reaches no calibration dump",
  btnCalLoad: "not over USB: the dock protocol reaches no calibration dump",
  btnCalDumpSave: "not over USB: the dock protocol reaches no calibration dump",
  btnCalDumpWrite: "not over USB: the dock protocol reaches no calibration dump",
  btnCalRead: "not over USB: the dock protocol reaches no calibration dump",
  btnSdOpen: "not over USB: the SD card is read over Bluetooth; on USB it is the computer's drive",
  btnSdDownload: "not over USB: the SD card is read over Bluetooth",
  btnLed: "not over USB: the dock protocol has no LED command",
  btnNamesReboot: "not over USB: the reboot on disconnect is a Bluetooth command; the sensor takes new names at its next Bluetooth start",
  btnMarkersOn: "not over USB: the event markers are sent over Bluetooth; the dock protocol has none of it",
  btnMarkersOff: "not over USB: the event markers are sent over Bluetooth; the dock protocol has none of it",
  btnEventStatus: "not over USB: the event channel's status is read over Bluetooth",
  btnAudioStatus: "not over USB: the audio recorder's status is read over Bluetooth",
  btnCrc: "not over USB: the link's checksum is a Bluetooth command",
  selCrc: "not over USB: the link's checksum is a Bluetooth command",
  btnStreamLogStart: "not over USB: the dock protocol cannot stream",
  btnStreamLogStop: "not over USB: the dock protocol cannot stream",
  btnModuleUpdate: "only over BLE",
  moduleImage: "only over BLE",
};
const overUsb = (s) => s instanceof DockSession;

/** The data-rate test's steady rate starts this far in, past the link's first second. */
const STEADY_FROM_MS = 1000;
/** The data-rate test in progress: where its steady rate starts counting. */
let rateTest = null;
/** Opening a BLE link soon after the last one closed can fail; see BleLink. */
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
const plot = createStreamPlot($("plots"), { windowSec: Number($("selWindow").value), markerLabels });
initTabs();
initThemeToggle($("themeBtn"));

/** @type {LogAndStream | null} */
let lib = null;
/** The base connected, if one: its session on the command port; how to open the Shimmer's UART
 * (picked at the first slot select); the docked device it made, while it lasts; the slot changes'
 * steps, in order, for the check. */
let base = null;
let baseBusy = false;
/** @type {ShimmerSession | null} */
let session = null;
/** A step is in flight: the controls that start another wait. */
/** The module's update: the image picked ({ name, bytes }); the update under way, to cancel; its
 * last result; and the session's end, held while the update runs. */
let moduleImage = null;
let moduleUpdate = null;
let moduleResult = null;
let endDuringUpdate = null;
let busy = false;
/** The stream being shown: the frame the plot takes, and the counters. */
let stream = null;
/** The recording under way: its file, its columns, the rows counted, and the lines not yet written. */
let recorder = null;
/** Automatic reconnect (DEV-1542): the reconnect under way, if one (the library's `Reconnector`, driven by `driveReconnect`);
 * how the Bluetooth link last connected opens again ({ reopen, release, label, mock }), null over
 * USB, where a cable does not go out of range; the link now in use; Cancel pressed, which stops a
 * drop from starting another; whether the sensor last said it logs to its SD card; and, for the
 * recorded sensor, how many of the next tries to refuse, for a test. */
let reconnect = null;
let pendingReconnect = false;
let busyOwner = null;
let lastLink = null;
let currentLink = null;
let reconnectBlocked = false;
let deviceLogging = false;
let mockRefusals = 0;
/** `?mock=1` tests: drop the link once an SD download has this many bytes (null: never). */
let dropSdAfter = null;
/** How each Bluetooth link opens again: a new link to the same device, with no chooser. */
const reopenOf = new WeakMap();
const AUTO_RECONNECT_KEY = "shimmerCaptureAutoReconnect";
/** The last data-rate test's result, for a test driving the page. */
let lastDataRate = null;
/** The last factory test's result and the device it ran on. */
let lastFactoryTest = null;
/** The Bluetooth module's version, once read. */
let btVersion = null;
/** The Shimmer's name, read from its configuration over USB, which has no Bluetooth name to show. */
let usbName = null;
/** The last read of the configuration from the device: the session, its bytes and how many differ
 * from the copy the page holds. Marked in the hex view; never put into the held copy. */
let configRead = null;
/** The clock drift being measured: its samples, and the timer that takes them. */
let drift = null;
/** The device's configuration under edit (`Configuration`), and what the last change noted. */
let edit = null;
/** The identity the edit was taken as, where it is not the device's own (a test's board): null for
 * the device's. The ExG register banks' editor builds the edit again from bytes, as this one. */
let editIdentity = null;
let editNotes = [];
/** How many bytes of the edit the firmware's checks changed, at the last Write; null before one. */
let firmwareChecks = null;
/** The event markers and audio view of the sensor connected: what the probes said, the markers and
 * the two statuses. */
let markers = new MarkersView();
plot.setMarkers(markers.plot.list);
/** The list shows every record that has arrived. */
let markersDrawn = true;

/** The sensors' names, as bindings/CAPTURE.md gives them; a sensor not here shows its key. */
const SENSOR_NAMES = {
  accel_ln: "Low-noise accelerometer",
  gyro: "Gyroscope",
  mag: "Magnetometer",
  accel_wr: "Wide-range accelerometer",
  alt_accel: "High-g accelerometer",
  alt_mag: "Second magnetometer",
  pressure: "Pressure and temperature",
  battery: "Battery voltage",
  ext_exp_adc_a7: "External ADC A7",
  ext_exp_adc_a6: "External ADC A6",
  ext_exp_adc_a15: "External ADC A15",
  int_exp_adc_a1: "Internal ADC A1",
  int_exp_adc_a12: "Internal ADC A12",
  int_exp_adc_a13: "Internal ADC A13",
  int_exp_adc_a14: "Internal ADC A14",
  gsr: "GSR",
  ppg: "PPG",
  ecg: "ECG",
  emg: "EMG",
  exg_test: "ExG test signal",
  exg_respiration: "Respiration",
  exg_three_unipolar: "ExG three unipolar inputs",
  exg_custom: "ExG custom",
  bridge_amp: "Bridge amplifier",
  resistance_amp: "Resistance amplifier",
  skin_temperature_probe: "Skin temperature probe",
};

const kindOf = (c) => (c.format === Format.CALIBRATED ? "cal" : "raw");

/** The stream's figures (the package's StreamFigures), with the plot's view of its channels: one
 * field per column; and where its raw Timestamp is, which places the event markers on the plot. */
function planStream(channels, rateHz) {
  const fields = channels.map((c) => ({ name: c.name, unit: c.units, kind: kindOf(c), value: NaN }));
  return Object.assign(new StreamFigures(channels, rateHz, performance.now()), {
    frame: { fields },
    recent: planRecent(channels),
    rawAt: rawTimestampAt(channels),
  });
}

/** For a test driving the page (the HIL): the last RECENT samples' device timestamp (ms), page
 * arrival time (performance.now) and accel magnitude, in a ring the test reads as it goes
 * (`capture.recentSamples`). Bounded, so a long stream costs no more than a short one. */
const RECENT = 4096;
function planRecent(channels) {
  const at = (name) => channels.findIndex((c) => c.name === name && c.format === Format.CALIBRATED);
  const accel = ["Accel_LN", "Accel_WR"].map((p) => ["X", "Y", "Z"].map((a) => at(`${p}_${a}`))).find((v) => v.every((i) => i >= 0));
  return { count: 0, deviceAt: at("Timestamp"), accelAt: accel ?? null, ring: new Array(RECENT) };
}
function keepRecent(r, values, nowMs) {
  const a = r.accelAt;
  const accel = a ? Math.hypot(values[a[0]], values[a[1]], values[a[2]]) : null;
  r.ring[r.count % RECENT] = [r.deviceAt >= 0 ? values[r.deviceAt] : NaN, nowMs, accel];
  r.count++;
}

// ---------------------------------------------------------------------------
// The page's state
// ---------------------------------------------------------------------------

const CFG_READ_TITLE = $("btnCfgRead").title;
const CAL_READ_TITLE = $("btnCalRead").title;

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
  $("btnUsb").disabled = lib === null || s !== null || busy || !globalThis.navigator?.serial;
  $("btnMockUsb").disabled = lib === null || s !== null || busy;
  $("btnDisconnect").disabled = s === null && reconnect === null;
  if (reconnect !== null || pendingReconnect) {
    for (const id of ["btnBle", "btnClassic", "btnClassicAgain", "btnMock", "btnUsb", "btnMockUsb"]) $(id).disabled = true;
  }
  // A file is opened by the library, with or without a sensor.
  $("btnMarkersOpen").disabled = lib === null;
  renderBase();
  if (edit && changedBytes() === 0) $("btnCfgWrite").disabled = true;
  if (!sdCard?.selected.size) $("btnSdDownload").disabled = true;
  const moduleWhy = moduleBlocked();
  if (moduleWhy !== null) $("btnModuleUpdate").disabled = true;
  $("btnModuleUpdate").title = moduleWhy ?? "";
  // The clock waits while the sensor senses (the stream or its log) and while a stop finishes.
  // Reading the configuration waits as Write does: not while the sensor senses. Over USB the dock's own reason stands.
  if (!overUsb(s)) {
    const readWhy = configReadHeld();
    if (readWhy !== null) $("btnCfgRead").disabled = $("btnCalRead").disabled = true;
    $("btnCfgRead").title = readWhy ?? CFG_READ_TITLE;
    $("btnCalRead").title = readWhy ?? CAL_READ_TITLE;
  }
  const clockWhy = clockHeld();
  if (clockWhy !== null) $("btnClockSet").disabled = true;
  $("btnClockSet").title = clockWhy ?? "";
  $("clockHeld").hidden = clockWhy === null;
  $("clockHeld").textContent = clockWhy ?? "";
  // Why the sensor would not log, from its own status and configuration.
  const sdWhy = sdTransferBlocked();
  for (const id of ["btnSdOpen", "btnSdDownload", "btnSdResume", "btnSdDelete"]) {
    if (sdWhy !== null) $(id).disabled = true;
    $(id).title = sdWhy ?? "";
  }
  $("sdTransferBlocked").hidden = sdWhy === null;
  $("sdTransferBlocked").textContent = sdWhy ?? "";
  const logWhy = sdLogBlocked();
  $("sdLogBlocked").hidden = logWhy === null;
  $("sdLogBlocked").textContent = logWhy ?? "";
  const srWhy = srUnavailableReason();
  if (srWhy !== null) $("btnSrWrite").disabled = true;
  $("btnSrWrite").title = srWhy ?? "";
  $("srNote").textContent = srWhy ?? "";
  $("btnDisconnect").textContent = reconnect !== null || (s !== null && connecting === s) ? "Cancel" : "Disconnect";
  showCrc();
  // The event markers and the two statuses, each only where its probe said yes.
  for (const [id, why] of [
    ["btnMarkersOn", markers.eventsBlocked],
    ["btnMarkersOff", markers.eventsBlocked],
    ["btnEventStatus", markers.eventsBlocked],
    ["btnAudioStatus", markers.audioBlocked],
  ]) {
    if (why !== null) $(id).disabled = true;
    $(id).title = why ?? "";
  }
  // Write once the record has been read, every name as typed one the sensor takes.
  if (!session?.protocol.names || nameProblems().some((p) => p !== null)) $("btnNamesWrite").disabled = true;
  const resumable = sdRun !== null && sdRun.done.size < sdRun.files.length && sdRun.mac === (s?.macAddress ?? null);
  // Resume needs the run, not the card's listing: a reconnect makes a new session with no listing.
  if (!resumable) $("btnSdResume").disabled = true;
  if (!sdRun?.verified.size || sdCard === null) $("btnSdDelete").disabled = true;
  // Over USB: what the dock protocol cannot do, greyed out, saying why.
  for (const [id, why] of Object.entries(NOT_OVER_USB)) {
    const control = $(id);
    if (overUsb(s)) {
      control.disabled = true;
      control.title = why;
    } else if (control.title === why) control.title = "";
  }
  const pill = $("statePill");
  pill.textContent = s ? nameOf(State, state).toLowerCase() : "disconnected";
  pill.className = "pill" + (state === State.STREAMING ? " on" : state === State.FAILED ? " err" : "");
  $("recPill").textContent = recorder ? `recording, ${recorder.rows} samples` : "not recording";
  $("recPill").className = "pill" + (recorder ? " on" : "");
}

function showSensor() {
  const s = session;
  const parts = (s?.identity ?? "").split(", ");
  $("idName").textContent = (overUsb(s) ? usbName : null) ?? s?.link.name ?? "–";
  $("idHw").textContent = s?.identity ? parts[0] : "–";
  $("idFw").textContent = s?.identity ? (parts.find((p) => p.startsWith("LogAndStream")) ?? "–") : "–";
  $("idRate").textContent = s?.identity ? fmtHz(s.samplingRate) : "–";
  $("idMac").textContent = s?.macAddress ?? "–";
  $("idBt").textContent = s ? (btVersion ?? "not read") : "–";
  renderMarkers();
  // The dock protocol has no status read: said, not left as a dash.
  if (overUsb(s) && $("idStatus").children.length === 0) $("idStatus").textContent = "not over USB: the dock protocol has no status read";
  if (!s) {
    $("idBatt").textContent = "–";
    $("idStatus").textContent = "–";
    $("ledPill").textContent = "–";
    $("sdLogPill").textContent = "–";
    $("sdLogPill").className = "pill";
    $("ledPill").className = "pill";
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
/** The status's two audio flags, shown where the firmware records audio: one that does not sends
 * them clear. */
const AUDIO_FLAGS = [
  ["audioRecording", "recording audio"],
  ["audioFault", "audio fault"],
];

function showStatus(status) {
  deviceLogging = status.sdLogging;
  $("sdLogPill").textContent = status.sdLogging ? "logging" : "not logging";
  $("sdLogPill").className = "pill" + (status.sdLogging ? " on" : "");
  $("ledPill").textContent = status.redLedOn ? "on" : "off";
  $("ledPill").className = "pill" + (status.redLedOn ? " err" : "");
  const host = $("idStatus");
  host.replaceChildren();
  for (const [key, label] of [...STATUS_FLAGS, ...(markers.audio === true ? AUDIO_FLAGS : [])]) {
    const v = status[key];
    if (v === null) continue; // the firmware does not say
    const span = document.createElement("span");
    span.className = v ? "on" : "off";
    span.textContent = (v ? "✓ " : "✗ ") + label;
    host.append(span);
  }
}


// ---------------------------------------------------------------------------
// Held and told: the rules of src/capture.ts, shown (DEV-1542)
// ---------------------------------------------------------------------------

/** How long, after a stop this page sent, it waits for the sensor to say it has stopped sensing
 * before it lets the held controls go anyway. The bench sensors said so 4-5 s after the stop when
 * asked, and pushed nothing to say it for 5-9 s, which is why the page asks. `&stopLimitMs=` shortens
 * it for the recorded sensor, so a check need not wait. */
const STOP_CHECK_LIMIT_MS = (() => {
  const ms = Number(params.get("stopLimitMs"));
  return params.get("mock") === "1" && Number.isFinite(ms) && ms > 0 ? ms : 15000;
})();
const STOP_CHECK_FIRST_MS = 300;
const STOP_CHECK_EVERY_MS = 1000;
/** A stop this page sent that is still finishing (the sensor still says it senses), or null. */
let stopping = null;
/** The session whose connect the person cancelled with Disconnect, and the one still connecting. */
let cancelledConnect = null;
let connecting = null;
/** The session the stale-calibration warning has been given for: once per connection. */
let staleWarnedFor = null;
let batteryTimer = null;

/** The device's identity, over Bluetooth or the dock. */
const identityOf = (s) => s?.deviceIdentity ?? s?.protocol?.deviceIdentity ?? null;

/** Why the clock is not set now (DEV-1549): sensing, by the stream or the log, or a stop finishing. */
/** Why the configuration is not read now, or null: the firmware refuses configuration commands while it senses. */
function configReadHeld() {
  const s = session;
  if (!s || overUsb(s)) return null;
  const streaming = s.state === State.STREAMING;
  const logging = s.status?.sdLogging === true;
  if (streaming || logging) {
    const what = streaming && logging ? "the stream and SD logging" : streaming ? "the stream" : "SD logging";
    return `Stop ${what} first: the sensor refuses configuration commands while it senses.`;
  }
  return stopping !== null ? STOP_FINISHING_REASON : null;
}

function clockHeld() {
  const s = session;
  if (!s || overUsb(s)) return null;
  return clockSetHeldReason(s.state === State.STREAMING, s.status?.sdLogging === true, stopping !== null);
}

/** Whether the sensor's own stored configuration says logging is off (log triggers None, 2). */
function loggingDisabledInConfiguration() {
  const c = session?.identity && !overUsb(session) ? session.editConfiguration() : null;
  if (!c) return null;
  try {
    return c.settings.some((st) => st.key === "log_triggers") ? c.get("log_triggers") === 2 : null;
  } catch {
    return null;
  } finally {
    c.close();
  }
}

/** Why the sensor would not log now, from its own word (DEV-1542, #31); null if nothing says. */
/** For a test with the recorded sensor: an identity to judge SD transfer by, as another unit's. */
let identityOverride = null;

/** Why the sensor cannot transfer SD files over Bluetooth, from its identity; null when it can, or
 * when there is nothing to judge (not connected, or over USB, where the card is the computer's drive). */
function sdTransferBlocked() {
  const s = session;
  if (!s || overUsb(s) || !s.identity) return null;
  const id = identityOverride ?? identityOf(s);
  return sdTransferRefusal(id?.hardwareVersion ?? null, id ? { major: id.firmwareMajor, minor: id.firmwareMinor, internal: id.firmwareInternal } : null);
}

function sdLogBlocked() {
  const s = session;
  if (!s || overUsb(s) || !s.identity) return null;
  return sdLogBlockedReason(s.status, loggingDisabledInConfiguration());
}

/** A stop that ends sensing is about to go out: hold what needs the sensor stopped until it says it
 * has (DEV-1553). Set before the command, because a status can arrive before the command returns. */
function beginStopping(s) {
  endStopping();
  if (overUsb(s)) return;
  stopping = { s, since: Date.now(), timer: null, seenSensing: false, failure: null };
  render();
}

/** The stop was acknowledged. `status` is what was read after it, if anything was: a sensor that
 * already says it has stopped needs no wait; otherwise ask it shortly, because the firmware sends
 * nothing for a change a Bluetooth command caused. */
function stopSent(status) {
  if (!stopping) return;
  if (status && !status.sensing) return finishStopping();
  if (status) noteStopFinishing();
  scheduleStopCheck(STOP_CHECK_FIRST_MS);
}

function endStopping() {
  if (stopping?.timer != null) clearTimeout(stopping.timer);
  stopping = null;
}

/** Said once: the sensor reports sensing with the log closed. Not a warning: it is the stop. */
function noteStopFinishing() {
  if (!stopping || stopping.seenSensing) return;
  stopping.seenSensing = true;
  log.log(
    "the sensor is still finishing the stop: it reports sensing with logging and streaming off. What needs it stopped waits until it says it has.",
  );
}

function finishStopping() {
  const st = stopping;
  endStopping();
  if (st?.seenSensing) log.log(`the sensor has finished the stop, ${((Date.now() - st.since) / 1000).toFixed(1)} s after it was sent`);
  render();
}

function scheduleStopCheck(ms) {
  if (!stopping) return;
  if (stopping.timer != null) clearTimeout(stopping.timer);
  stopping.timer = setTimeout(stopCheckTick, ms);
}

/** Reads the status while a stop finishes, until the sensor says it has stopped sensing or the limit
 * passes. A status pushed that says so first ends it the same way (onEvent). */
async function stopCheckTick() {
  const st = stopping;
  if (!st) return;
  st.timer = null;
  const s = st.s;
  if (s !== session || s.state === State.DISCONNECTED) return endStopping();
  if (Date.now() - st.since >= STOP_CHECK_LIMIT_MS) return giveUpStopping();
  // A read that would meet another step waits a round instead of raising a "busy" error.
  if (busy || s.state !== State.READY) return scheduleStopCheck(STOP_CHECK_EVERY_MS);
  busy = true;
  render();
  let status = null;
  try {
    status = await s.readStatus();
  } catch (e) {
    st.failure = e instanceof Error ? e.message : String(e);
  } finally {
    busy = false;
    render(); // the status that came in mid-read drew the controls held
  }
  if (stopping !== st) return;
  if (status && !status.sensing) return finishStopping();
  if (status) noteStopFinishing();
  scheduleStopCheck(STOP_CHECK_EVERY_MS);
}

/** The sensor has not said it stopped within the limit: let the held controls go rather than hold
 * them for good, and say what the page last knew. The firmware still refuses configuration commands
 * while it senses, with its own NACK. */
function giveUpStopping() {
  const st = stopping;
  endStopping();
  const secs = Math.round(STOP_CHECK_LIMIT_MS / 1000);
  if (st?.s.status?.sensing === true) {
    log.warn(
      `the sensor still reports it is sensing ${secs} s after this page stopped it, so the stop may not have finished. It refuses configuration commands while it senses; Read status asks it again.`,
    );
  } else if (st?.failure) {
    log.warn(`the sensor did not answer a status read in the ${secs} s after the stop (${st.failure}), so this page cannot tell whether it has finished. Read status asks it again.`);
  }
  render();
}

/** The battery, read every so often besides the library's own read every 60 s. */
function setBatteryEvery() {
  clearInterval(batteryTimer);
  batteryTimer = null;
  const seconds = Number($("selBatteryEvery").value);
  if (seconds > 0 && session) batteryTimer = setInterval(batteryTick, seconds * 1000);
}

async function batteryTick() {
  const s = session;
  if (!s || busy || !s.identity || (s.state !== State.READY && s.state !== State.STREAMING)) return;
  busy = true;
  render();
  try {
    await s.readBattery();
  } catch (e) {
    log.warn(`the battery read failed: ${e instanceof Error ? e.message : e}`);
  } finally {
    busy = false;
    render();
  }
}

/** Once per connection: the library's warning that a Shimmer3's low-noise accelerometer still has
 * the pre-2025 default calibration (`calibrationWarnings`, over Bluetooth and over the dock), or
 * null. The values stay as stored, shown and used. */
function staleWarning(s) {
  return s?.identity ? staleLnAccelWarning(s.calibrationWarnings) : null;
}
/** One line at stream start saying which calibration each sensor group's numbers use. */
function logCalibrationSummary(s) {
  const line = overUsb(s) ? null : calibrationSummary(s.calibrations, s.channels.map((c) => c.name), s.calibrationWarnings, rangeInUse);
  if (line) log.log(line);
  // What the time axis is anchored to, and the sensor's offset from the host if a clock was read: the library's.
  if (!overUsb(s) && stream && !stream.unix) log.log(streamClockText(null, false));
}

/** The last clock read of the session, for the General tab and to read it once per session. */
let lastClock = null;

function warnStaleCalibration(s) {
  const warning = staleWarnedFor === s ? null : staleWarning(s);
  if (!warning) return;
  staleWarnedFor = s;
  log.warn(warning.message);
  showToast(warning.message, "warn");
}

/** What the browser can reach, said where it cannot, or only after a step easy to miss. */
const support = platformSupport(
  globalThis.navigator?.userAgent ?? "",
  globalThis.navigator?.maxTouchPoints ?? 0,
  !!globalThis.navigator?.bluetooth,
  !!globalThis.navigator?.serial,
);
const advice = { ble: transportAdvice(support, "ble"), classic: transportAdvice(support, "classic"), usb: transportAdvice(support, "usb") };

// ---------------------------------------------------------------------------
// The session's events
// ---------------------------------------------------------------------------

/** Sessions whose link was lost, so an SD download that ends then can say why. */
const lostSessions = new WeakSet();

function onEvent(e, s) {
  if (s !== session) return;
  if (markers.onEvent(e, s)) {
    // A record is listed with the next tick, a few times a second: a TTL input can send many. The
    // plot draws its markers with its next frame.
    if (e.type === EventType.EVENT_RECORD) {
      markersDrawn = false;
      plot.setMarkers(markers.plot.list);
    } else {
      renderMarkers();
      render(); // the view's controls follow what the probes said
    }
  }
  switch (e.type) {
    case EventType.STATE_CHANGED:
      render();
      break;
    case EventType.INITIALISED:
      log.log(`ready: ${e.message}`);
      break;
    case EventType.BATTERY:
      $("idBatt").textContent = e.battery ? batteryText(e.battery) : e.message;
      $("idBatt").title = `Read at ${new Date().toLocaleTimeString()}`;
      break;
    case EventType.STATUS:
      showStatus(e.status);
      // A status that says the sensor has stopped sensing ends the wait for a stop to finish.
      if (stopping && stopping.s === s && !e.status.sensing) finishStopping();
      else render(); // what is held follows the status: logging, docked, USB, the card
      break;
    case EventType.DISCARDED:
      if (stream) stream.discarded++;
      log.warn(`discarded: ${e.message}`);
      break;
    case EventType.DATA_RATE_PROGRESS: {
      const d = e.dataRate;
      if (rateTest && !rateTest.from && d.elapsedMs >= STEADY_FROM_MS) rateTest.from = { bytes: d.bytes, elapsedMs: d.elapsedMs };
      const steady = steadyKibPerS(rateTest?.from, d);
      $("rateTestPill").textContent =
        `${d.kibPerS.toFixed(1)} KiB/s average so far${Number.isFinite(steady) ? `, ${steady.toFixed(1)} steady` : ""}, ${d.packets} packets`;
      break;
    }
    case EventType.SD_RESULT:
      // Each SD call says how it ended where it is made; a refusal before sending is said here.
      if (e.sd.status === null && !e.sd.complete) log.warn(e.message);
      break;
    // The event markers and audio recording. A record is listed, not logged: a TTL input sends many.
    case EventType.AUDIO_SUPPORT:
      log.log(e.message);
      // The status read in the handshake came before this: its audio flags show from now.
      if (s.status) showStatus(s.status);
      break;
    case EventType.EVENT_STREAM_RESULT:
      if (e.eventStream.complete) log.log(e.message);
      else log.warn(e.message);
      break;
    case EventType.EVENT_CHANNEL_STATUS:
      log.log(`event status: ${e.message}`);
      break;
    case EventType.AUDIO_STATUS:
      log.log(`audio status: ${e.message}`);
      break;
    case EventType.ERROR:
      log.error(`the library failed: ${e.message}`);
      break;
    case EventType.LINK_LOST:
      lostSessions.add(s);
      log.warn(`link lost: ${e.message}`);
      break;
  }
}

function onSample(values, s) {
  if (s !== session) return;
  const hostMs = Date.now();
  const st = stream;
  // On the sensor's clock, the library's plot time is that clock's time: the recording's Timestamp_Unix_CAL.
  if (st?.unix) {
    st.unixMs = values[st.rtAt];
    if (!st.clockLogged && session?.timeline) {
      st.clockLogged = true;
      log.log(streamClockText(session.timeline, true));
    }
  }
  if (recorder) record(values, hostMs, st?.unixMs);
  if (!st) return;
  const now = performance.now();
  st.sample(values, now);
  keepRecent(st.recent, values, now);
  const { fields } = st.frame;
  for (let k = 0; k < fields.length; k++) fields[k].value = values[k];
  if (st.xAt < 0) return;
  const x = values[st.xAt] / 1000;
  plot.push(st.frame, x, { unix: st.xIsUnix });
  // The latest sample, from which each event record is placed.
  if (st.rawAt >= 0) markers.plot.sample(values[st.rawAt], x);
}

function onEnded(reason, s) {
  if (!s || s !== session) return;
  // The module's update drops the link itself when it stalls, and reconnects: the end waits.
  if (moduleUpdate !== null) {
    endDuringUpdate = reason;
    log.log(`the link ended (${reason}); the module's update goes on`);
    return;
  }
  // What was running, for the automatic reconnect to put back: read before finish() clears it.
  const before = { streaming: stream !== null, sdLogging: deviceLogging, recording: recorder !== null };
  if (reconnect !== null) {
    // One of the reconnect's own tries lost the link part-way through its handshake: the try fails
    // and the reconnect goes on.
    log.warn(`the link dropped again while reconnecting (${reason})`);
    void finish();
    return;
  }
  log.error(`the session ended: ${reason}`);
  // A first connect that has not completed has no link to come back to: establish()'s own catch
  // reports "could not connect" and finishes. Reconnecting here would reopen whatever link the
  // previous session left in lastLink, a different device.
  if (connecting === s) return;
  const link = lastLink;
  if (link !== null && autoReconnectApplies()) {
    pendingReconnect = true;
    render();
    void finish().then(
      () => {
        pendingReconnect = false;
        if (reconnectBlocked) {
          render();
          return;
        }
        startReconnect(link, before, reason);
      },
      () => {
        pendingReconnect = false;
        render();
      },
    );
    return;
  }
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

async function connect(open, how, usb = false) {
  if (session || busy || !lib) return;
  reconnectBlocked = false;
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
  try {
    await establish(link, how, usb, false);
  } finally {
    busy = false;
    render();
  }
}

// ---------------------------------------------------------------------------
// The raw byte log (a tap on the link: bindings/CAPTURE.md)
// ---------------------------------------------------------------------------

/** Off until ticked: every chunk written to the sensor and read from it, as hex lines in the event
 * log (TX and RX, which the log's "TX / RX" filter picks out). Streaming frames are counted, not
 * printed, unless "include data packets" is ticked, and lines a second are capped. */
const rawLines = new RawByteLines();
/** The tap on the session's link: its `tap.enabled` follows the checkbox. */
let rawTap = null;

function onRawChunk(chunk) {
  for (const line of rawLines.add(chunk)) log.log(line);
}

function showRawBytes() {
  if (rawTap) rawTap.enabled = $("chkRawBytes").checked;
  $("chkRawData").disabled = !$("chkRawBytes").checked;
}

$("chkRawBytes").addEventListener("change", () => {
  if (!$("chkRawBytes").checked) for (const line of rawLines.flush()) log.log(line);
  else log.log("raw byte logging on: every chunk crossing the link is listed as TX or RX");
  showRawBytes();
});
$("chkRawData").addEventListener("change", () => {
  if ($("chkRawData").checked) for (const line of rawLines.flush()) log.log(line);
  rawLines.includeDataPackets = $("chkRawData").checked;
});

/** Opens `link` and runs the handshake and what follows it; false if the sensor did not connect. A
 * `quiet` try (one of a reconnect's) says so in the log only: the reconnect says the rest. */
async function establish(link, how, usb, quiet, attemptState = null) {
  if (attemptState?.abandoned) return false;
  log.log(`${how}: ${link.name}; opening the link, then ${usb ? "identifying the sensor" : "the handshake"}`);
  // The session's link is tapped; the page keeps the plain one (the reconnect opens that again).
  const tapped = tapLink(link, { onChunk: onRawChunk });
  rawTap = tapped.tap;
  showRawBytes();
  const s = usb ? new DockSession(lib, tapped, { onEvent, onEnded }) : new ShimmerSession(lib, tapped, { onEvent, onSample, onEnded, sensorClockTime: true });
  if (attemptState) attemptState.session = s;
  session = s;
  connecting = s;
  currentLink = link;
  // Nothing of an earlier session can be reconnected from this attempt: lastLink is set again only
  // once this connect has completed.
  lastLink = null;
  showSensor();
  render();
  try {
    await s.start();
    if (attemptState?.abandoned || s !== session) throw new Error("the try was abandoned");
    showSensor();
    $("selRate").value = String(s.samplingRate);
    // Asked once, at READY, over Bluetooth: whether the firmware records audio and has the event
    // markers. Neither changes the sensor, and they decide which settings its configuration has, so
    // the configuration is taken after them.
    if (!usb) {
      try {
        await probeMarkersAndAudio(s);
      } catch (e) {
        if (attemptState?.abandoned || s !== session || s.state !== State.READY) throw e;
        log.warn(`event markers and audio: ${e instanceof Error ? e.message : e}`);
      }
    }
    // The Bluetooth module's version, with the rest of the identity: the one part of a sensor a host
    // cannot otherwise see. A sensor that does not answer costs a warning, not the connection.
    if (!usb) {
      try {
        btVersion = (await s.readBluetoothModuleVersion()).trim() || "not reported";
        log.log(`Bluetooth module: ${btVersion}`);
      } catch (e) {
        if (attemptState?.abandoned || s !== session || s.state !== State.READY) throw e;
        btVersion = "not read";
        log.warn(`Bluetooth module version: ${e instanceof Error ? e.message : e}`);
      }
    }
    if (usb) await identifyOverUsb(s);
    if (attemptState?.abandoned || s !== session) throw new Error("the try was abandoned");
    showSensor();
    takeEdit();
    setBatteryEvery();
    warnStaleCalibration(s);
    if (!usb) {
      const why = sdTransferBlocked();
      log.log(why === null ? "SD file transfer supported by this firmware" : `SD file transfer unavailable: ${why}`);
    }
    renderSr();
    if (!usb) $("selCrc").value = String(s.crcMode);
    lastLink = reopenOf.get(link) ?? null;
    return true;
  } catch (e) {
    if (attemptState?.abandoned) {
      if (session === s) {
        session = null;
        currentLink = null;
        showSensor();
      }
      await s.close().catch(() => {});
      return false;
    }
    if (cancelledConnect === s) {
      // Disconnect, which read Cancel, was pressed while connecting (DEV-1524): the end is the
      // person's own, and no error.
      log.log("connecting was cancelled");
    } else if (s === session) {
      // The link did not open (the session says so), or the handshake failed.
      const message = e instanceof Error ? e.message : String(e);
      log.error(`could not connect: ${message}`);
      if (!quiet) showToast(`Could not connect: ${message}`, "err");
      if (how === "Bluetooth Classic" && /handshake/i.test(message)) log.warn(WRONG_CLASSIC_PORT_HINT);
      if (usb && isSilentDockPort(message)) log.warn(SILENT_DOCK_PORT_HINT);
      await finish();
    }
    return false;
  } finally {
    if (connecting === s) connecting = null;
    if (cancelledConnect === s) cancelledConnect = null;
  }
}

/** What the Bluetooth connection shows of a unit, over USB: its name, the module's version, the
 * battery (charging state with it) and the clock. Each is its own read, and one that fails is a
 * warning in the log, never a failed connect. Nothing is written to the unit. */
async function identifyOverUsb(s) {
  const id = await readUsbIdentity(s);
  if (s !== session || s.state !== State.READY) throw new Error("the link was lost while the sensor was identified");
  // A base's slot keeps its own label: which slot it is matters more than the name the unit holds.
  usbName = /^base slot/.test(s.link.name) ? null : id.name;
  btVersion = id.bluetooth ?? "not read";
  if (id.name) log.log(`Shimmer name: ${id.name}`);
  if (id.bluetooth) log.log(`Bluetooth module: ${id.bluetooth}`);
  if (id.battery) {
    $("idBatt").textContent = id.battery;
    $("idBatt").title = `Read at ${new Date().toLocaleTimeString()}`;
    log.log(`battery: ${id.battery}`);
  }
  for (const problem of id.problems) log.warn(`over USB, ${problem}`);
  try {
    const c = await readClock(s);
    showClock(c);
    log.log(`the sensor's clock: ${new Date(c.deviceMs).toISOString()}, ${fmtSeconds(c.offsetMs)} from this computer's`);
  } catch (e) {
    if (s !== session || s.state !== State.READY) throw e;
    log.warn(`over USB, clock: ${e instanceof Error ? e.message : e}`);
  }
}

function openBle() {
  return requestShimmer().then((device) => {
    log.log(`chose ${device.name ?? device.id}`);
    const open = (attempts) =>
      new BleLink(device, {
        attempts,
        retryMs: RETRY_MS,
        // The Shimmer3R's RX flow characteristic, as the firmware's protocol notes ask: subscribing tells the
        // module this host honours its flow control, which a bulk transfer such as an SD download relies on.
        rxFlow: true,
        onRetry: (e, n) =>
          log.warn(`attempt ${n} to open the link failed (${e instanceof Error ? e.message : e}); again in ${RETRY_MS / 1000} s`),
      });
    const link = open(OPEN_ATTEMPTS);
    // A reconnect's tries are the library's to space, so each opens once. Over BLE a connect that
    // never settles ends when the device is disconnected (a Windows connect can wait for ever).
    reopenOf.set(link, { reopen: () => open(1), release: () => device.gatt?.disconnect(), label: "BLE" });
    return link;
  });
}

/** The Shimmer serial ports Chrome already allows this page: Reconnect opens the one, if one. */
let allowedPorts = [];

async function refreshAllowedPorts() {
  allowedPorts = await allowedSerialPorts().catch(() => []);
  render();
}

function openAllowedClassic() {
  log.log("the serial port allowed before; the computer makes the Bluetooth connection as it opens");
  return Promise.resolve(classicLink(allowedPorts[0]));
}

/** Bluetooth Classic, through the paired Shimmer's serial port: Web Serial gives no name. */
function openClassic() {
  return requestSerialPort().then((port) => {
    log.log("the serial port chosen; the computer makes the Bluetooth connection as it opens");
    return classicLink(port);
  });
}

/** A Bluetooth Classic link on `port`, which a reconnect opens again: the serial port's open has its
 * own time limit, shorter than a try's, so there is nothing to release. */
function classicLink(port) {
  const link = new SerialLink(port, { name: "Bluetooth Classic serial port" });
  reopenOf.set(link, { reopen: () => classicLink(port), release: () => {}, label: "Bluetooth Classic" });
  return link;
}

/** USB, through the port Web Serial gives: a Shimmer3R's USB-C port, or a dock's. */
function openUsb() {
  return requestUsbSerialPort().then((port) => {
    log.log("the USB serial port chosen; it speaks the dock protocol");
    return new UsbSerialLink(port, { name: "USB serial port" });
  });
}

/** `?mock=1` only: a USB port that opens and never answers, as the first of a dock's two serial ports. */
let mockSilentUsb = false;

async function openRecordedUsb() {
  if (mockSilentUsb) {
    return {
      name: "USB Serial Port (silent)",
      description: "Recorded",
      open: () => Promise.resolve(),
      write: () => Promise.resolve(),
      close: () => Promise.resolve(),
    };
  }
  const traces = await Promise.all(
    MOCK_USB_TRACES.map(async (name) => {
      const res = await fetch(`./traces/${name}.trace`);
      if (!res.ok) throw new Error(`traces/${name}.trace: HTTP ${res.status}`);
      return res.text();
    }),
  );
  return new TraceSensor(lib, traces, { name: "Shimmer3R (recorded, USB)" });
}

async function openRecorded() {
  const traces = await Promise.all(
    MOCK_TRACES.map(async (name) => {
      const res = await fetch(`./traces/${name}.trace`);
      if (!res.ok) throw new Error(`traces/${name}.trace: HTTP ${res.status}`);
      return res.text();
    }),
  );
  const link = new TraceSensor(lib, traces);
  // One device across its links: what was written to it stays. `?mock=1` only; a test refuses the
  // next tries with `capture.refuseTries(n)` and drops the link with `capture.dropLink()`.
  reopenOf.set(link, { reopen: () => (mockRefusals-- > 0 ? refusingLink(link.name) : link.sensor.link()), release: () => {}, label: "the recorded sensor" });
  return link;
}

/** A recorded sensor's link that never opens, as a device out of range. */
function refusingLink(name) {
  return {
    name,
    description: "Recorded",
    open: () => Promise.reject(new Error("the recorded sensor is out of range")),
    write: () => Promise.reject(new Error("the link is closed")),
    close: () => Promise.resolve(),
  };
}

/** The session is over, by Disconnect or by the link: tidy the page, keep what was recorded. */
async function finish() {
  const s = session;
  session = null;
  if (s !== null && s === base?.docked) {
    base.docked = null;
    base.steps.push("docked device ended");
  }
  stopDrift("the session ended");
  endStopping();
  clearInterval(batteryTimer);
  batteryTimer = null;
  deviceLogging = false;
  lastClock = null;
  currentLink = null;
  {
    const flushed = rawLines.flush();
    if ($("chkRawBytes").checked) for (const line of flushed) log.log(line);
  }
  rawTap = null;
  btVersion = null;
  usbName = null;
  configRead = null;
  edit?.close();
  edit = null;
  editNotes = [];
  renderConfig();
  renderCalibration();
  showImageBanner(null);
  loadedCal.clear();
  loadedCalFile = null;
  loadedDump = null;
  renderDump();
  sdCard = null;
  renderSd();
  namesResult = null;
  takeNames();
  $("namesResult").textContent = "not written";
  $("namesResult").className = "pill";
  markers = new MarkersView();
  plot.setMarkers(markers.plot.list);
  firmwareChecks = null;
  $("cfgChecks").textContent = "not checked";
  $("cfgStopped").hidden = true;
  renderSr();
  if (recorder) saveRecording("the session ended");
  endStream();
  showSensor();
  render();
  if (s) await s.close();
  render();
}

async function disconnect() {
  // While a reconnect runs, this is its Cancel.
  if (reconnect !== null) return cancelReconnect();
  const s = session;
  if (!s) return;
  // While connecting this button reads Cancel: the connect that was cut short ends quietly.
  if (connecting === s) {
    cancelledConnect = s;
    log.log("cancelling the connection");
  }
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

// ---------------------------------------------------------------------------
// Automatic reconnect (DEV-1542)
// ---------------------------------------------------------------------------
//
// The library plans it (`lib.reconnector()`, driven by `driveReconnect` below): when to try, when a try has
// run too long, when to give up. The page supplies a try, which is the connect the buttons run, on
// the device or port it kept, and puts back what was running from the library's plan: on a lost
// link the firmware stops the stream and leaves an SD log running, and the CSV recording was closed
// with the link, so a new one is begun.

function autoReconnectApplies() {
  return $("chkAutoReconnect").checked && lastLink !== null && !reconnectBlocked && moduleUpdate === null;
}

function showReconnect(text) {
  $("reconnectText").textContent = text;
  $("reconnectBanner").hidden = false;
}

function hideReconnect() {
  $("reconnectBanner").hidden = true;
  $("reconnectText").textContent = "";
}

/** `?mock=1` only: the waits, shortened so that a test need not sit through them. */
function reconnectPolicy() {
  const ms = Number(params.get("reconnectMs"));
  if (params.get("mock") !== "1" || !(ms >= 0) || params.get("reconnectMs") === null) return {};
  return { initialDelayMs: ms, retryDelayMs: ms, backoffFactor: 1, maxDelayMs: ms };
}

/**
 * Runs the library's `Reconnector` over timers: it waits, calls `options.attempt` for each try the
 * library starts, and reports how it ended, until a try connects, `cancel()` is called, or the policy
 * gives up. `done` resolves with { outcome, attempts, elapsedMs, lastError }; it never rejects.
 */
function driveReconnect(options) {
  const startedMs = monotonicMs();
  const reconnector = lib.reconnector(startedMs, options.policy ?? {});
  const errors = new Map();
  let attempts = 0;
  let lastError;
  let timer = null;
  let ended = false;
  let finish;
  const done = new Promise((resolve) => (finish = resolve));
  const act = (actions) => {
    for (const a of actions) {
      if (a.kind === "start") {
        const attempt = a.attempt;
        attempts = Math.max(attempts, attempt);
        options.attempt({ attempt }).then(
          () => {
            if (!ended) act(reconnector.attemptSucceeded(attempt, monotonicMs()));
            else options.abandon?.({ attempt, reason: "cancelled", late: true });
          },
          (error) => {
            errors.set(attempt, error);
            if (!ended) act(reconnector.attemptFailed(attempt, monotonicMs()));
          },
        );
      } else if (a.kind === "abandon") {
        options.abandon?.({ attempt: a.attempt, reason: a.reason, late: false });
      } else if (a.kind === "failed") {
        const error = a.timedOut ? null : (errors.get(a.attempt) ?? null);
        if (!a.timedOut) lastError = error;
        options.onAttemptFailed?.({ attempt: a.attempt, error, timedOut: a.timedOut, nextDelayMs: a.nextDelayMs });
      } else if (a.kind === "closeLate") {
        options.abandon?.({ attempt: a.attempt, reason: "timeout", late: true });
      } else if (a.kind === "finished") {
        ended = true;
        if (timer !== null) clearTimeout(timer);
        const result = { outcome: a.outcome, attempts, elapsedMs: monotonicMs() - startedMs, lastError };
        reconnector.close();
        finish(result);
        return;
      }
    }
    schedule();
  };
  const schedule = () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    if (ended) return;
    const deadline = reconnector.nextDeadline;
    if (deadline === null) return;
    timer = setTimeout(() => {
      timer = null;
      if (!ended) act(reconnector.tick(monotonicMs()));
    }, Math.max(0, deadline - monotonicMs()));
  };
  schedule();
  return {
    cancel: () => {
      if (!ended) act(reconnector.cancel());
    },
    done,
  };
}

function startReconnect(link, before, reason) {
  log.warn(`the link dropped (${reason}); reconnecting over ${link.label} automatically, Cancel stops it`);
  showReconnect(`The link dropped. Reconnecting over ${link.label}…`);
  const attemptsByNo = new Map();
  reconnect = driveReconnect({
    policy: reconnectPolicy(),
    attempt: async ({ attempt }) => {
      const state = { abandoned: false, session: null };
      attemptsByNo.set(attempt, state);
      showReconnect(`The link dropped. Reconnecting over ${link.label} (try ${attempt})…`);
      await reconnectOnce(link, state);
    },
    abandon: ({ attempt, reason: why, late }) => abandonReconnect(link, attemptsByNo.get(attempt) ?? null, attempt, why, late),
    onAttemptFailed: ({ attempt, error, timedOut, nextDelayMs }) => {
      const what = timedOut ? "took too long" : `failed: ${error instanceof Error ? error.message : (error ?? "no reason")}`;
      log.log(`reconnect try ${attempt} ${what}${nextDelayMs === null ? "" : `; next in ${Math.round(nextDelayMs / 1000)} s`}`);
      if (nextDelayMs !== null) {
        showReconnect(
          `The link dropped. Try ${attempt} ${timedOut ? "took too long" : "failed"}; trying again in ${Math.round(nextDelayMs / 1000)} s…`,
        );
      }
    },
  });
  render();
  void reconnect.done.then((result) => onReconnectDone(result, before));
}

/** One try: the connect the buttons run, on the device or port the page kept. Throws unless the
 * sensor is connected and answered its handshake. */
async function reconnectOnce(link, attemptState) {
  if (attemptState?.abandoned) throw new Error("the try was abandoned");
  if (busy) throw new Error("the previous try is still ending");
  busy = true;
  busyOwner = attemptState;
  render();
  try {
    const next = link.reopen();
    // The link that comes back can be reconnected in its turn.
    reopenOf.set(next, link);
    const ok = await establish(next, link.label, false, true, attemptState);
    if (attemptState?.abandoned) throw new Error("the try was abandoned");
    if (!ok || !session) throw new Error("the sensor did not come back");
  } finally {
    if (busyOwner === attemptState) {
      busy = false;
      busyOwner = null;
    }
    render();
  }
}

/** Releases a try the reconnect has given up on, or closes the session/link that came back after. */
function abandonReconnect(link, attemptState, attempt, why, late) {
  if (attemptState) {
    attemptState.abandoned = true;
    if (busyOwner === attemptState) {
      busy = false;
      busyOwner = null;
    }
    const owned = attemptState.session;
    if (owned && owned === session) {
      session = null;
      currentLink = null;
      if (connecting === owned) connecting = null;
      if (cancelledConnect === owned) cancelledConnect = null;
      showSensor();
    }
    if (owned) void owned.close().catch(() => {});
  }
  if (late) {
    log.log(`reconnect try ${attempt} connected after it was given up on; closing that link`);
    render();
    return;
  }
  log.log(`reconnect try ${attempt} ${why === "timeout" ? "took too long" : "cancelled"}; releasing it`);
  try {
    link.release();
  } catch {
    // Nothing to release.
  }
  render();
}

function cancelReconnect() {
  // Set until the next connect the user starts: the cancelled try's own link closing is not a drop.
  reconnectBlocked = true;
  reconnect?.cancel();
}

async function onReconnectDone(result, before) {
  reconnect = null;
  hideReconnect();
  render();
  if (result.outcome === "cancelled") {
    log.log("automatic reconnect cancelled");
    if (session) await finish();
    return;
  }
  if (result.outcome !== "connected") {
    const why = result.lastError instanceof Error ? result.lastError.message : (result.lastError ?? "");
    log.error(`automatic reconnect gave up${why ? `: ${why}` : ""}`);
    showToast("The sensor did not come back. Connect again by hand.", "err");
    return;
  }
  log.log(
    `reconnected after ${result.attempts} ${result.attempts === 1 ? "try" : "tries"}, ${(result.elapsedMs / 1000).toFixed(1)} s after the drop`,
  );
  await resumeAfterReconnect(before);
}

/** Puts back what was running when the link dropped, as the library plans it from what the sensor
 * says now. */
async function resumeAfterReconnect(before) {
  await step("resuming after the reconnect", async (s) => {
    let status = null;
    try {
      status = await s.readStatus();
    } catch (e) {
      log.warn(`could not read the sensor's status (${e instanceof Error ? e.message : e}), so what it still does is not known`);
    }
    const action = lib.planStreamResume({ streaming: before.streaming, sdLogging: before.sdLogging }, status);
    if (before.streaming && before.sdLogging && status === null) {
      log.warn("could not read whether the SD log is still running, so only the stream is restarted");
    }
    if (action === "none") {
      if (before.streaming) log.warn("the sensor reports it is still streaming, so no start was sent");
      showToast("Reconnected to the sensor", "ok");
    } else {
      const withSd = action === "startStreamingAndLogging";
      log.log(
        withSd
          ? "restarting the stream and the SD log, which ended with the link"
          : before.sdLogging
            ? "restarting the stream; the SD log went on through the drop"
            : "restarting the stream",
      );
      await readClockBeforeStream(s);
      beginStream(s);
      try {
        await (withSd ? s.startStreamingAndLogging() : s.startStreaming());
      } catch (e) {
        endStream();
        showToast("Reconnected, but the stream did not restart", "warn");
        throw e;
      }
      log.log(`streaming at ${fmtHz(s.samplingRate)}`);
      logCalibrationSummary(s);
      // The status read at the reconnect said the sensor was not yet streaming: read it again now.
      try {
        await s.readStatus();
      } catch {
        // It refreshes with the next read.
      }
      showToast("Reconnected and streaming again", "ok");
    }
    // The file closed with the link, whole. The recording goes on in a new one, held and saved at
    // the end: a file picker needs a click, and none was made.
    if (before.recording && stream !== null) {
      log.log("the CSV recording was closed when the link dropped, its file saved; recording goes on in a new file");
      await startRecording({ held: true });
    } else if (before.recording) {
      log.warn("the CSV recording was closed when the link dropped, its file saved; press Start recording for a new one");
    }
  });
}

function beginStream(s) {
  stream = planStream(s.channels, s.samplingRate);
  // The sensor's clock, read before the stream, is the RealTime channel (the session's `sensorClockTime`):
  // each sample's time on the sensor's clock, which the recording's Timestamp_Unix_CAL column takes. The
  // library places the stream at its first sample (`s.timeline`); with no RealTime channel (USB, or
  // sensorClockTime off) there is no such column.
  stream.rtAt = s.channels.findIndex((c) => c.name === "RealTime");
  stream.unix = stream.xIsUnix && stream.rtAt >= 0 && lastClock?.session === s;
  stream.clockLogged = false;
  stream.unixMs = undefined;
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
  const rows = st
    .figures(performance.now(), session?.samplingRate ?? NaN)
    .map((f) => [f.label, f.value, f.warn ? "warn" : ""]);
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
  if (!markersDrawn) renderMarkers();
}, 250);

// ---------------------------------------------------------------------------
// Recording
// ---------------------------------------------------------------------------

// The recording, as shimmer-capture-web writes it (bindings/CAPTURE.md): a row of names
// (HostTime_ms, TIMESTAMP, each channel _CAL or _RAW), a row of units, then a row per sample; RFC 4180
// cells, CRLF. Written to the file as it records where the browser can (the File System Access API),
// else held and saved at the end.




const CSV_LAYOUT_KEY = "shimmerCaptureCsvLayout";

/** The layout the Record card asks for. */
const csvLayout = () => parseCsvLayout($("selCsvLayout").value);

/** Reads the sensor's clock before a stream, once for a session, as shimmer-capture-web reads it on
 * connect: a stream cannot be asked for it, and the recording's Timestamp_Unix_CAL needs it. A sensor
 * that does not answer streams without one. */
async function readClockBeforeStream(s) {
  if (overUsb(s) || lastClock?.session === s) return;
  try {
    await readClock(s);
  } catch (e) {
    log.warn(`the sensor's clock was not read before the stream (${e instanceof Error ? e.message : e}); a recording will have no Timestamp_Unix_CAL`);
  }
}

async function startRecording({ held = false } = {}) {
  const s = session;
  if (!s || recorder) return;
  const startedMs = Date.now();
  const name = recordingName(s.identity, s.macAddress, startedMs);
  let writable = null;
  // From the click itself: the picker needs the gesture, so nothing is awaited before it.
  if (typeof globalThis.showSaveFilePicker === "function" && !held) {
    try {
      const handle = await globalThis.showSaveFilePicker({
        suggestedName: name,
        types: [{ description: "CSV", accept: { "text/csv": [".csv"] } }],
      });
      writable = await handle.createWritable();
    } catch (e) {
      if (e?.name === "AbortError") {
        log.log("the recording was not started: no file chosen");
        return;
      }
      log.warn(`the file cannot be written as it records (${e instanceof Error ? e.message : e}): held, and saved at the end`);
    }
  }
  if (session !== s || !stream || s.state !== State.STREAMING || recorder) {
    await writable?.close();
    return;
  }
  const layout = csvLayout();
  const withUnix = layout === "capture-web" && stream?.unix === true;
  if (layout === "capture-web" && !withUnix) {
    log.warn("the recording has no Timestamp_Unix_CAL: the sensor's clock was not read before this stream, so there is no real wall-clock time to write");
  }
  const { ticks, columns } = recordingLayout(layout, s.channels, platformOf(s.identity), withUnix);
  recorder = { name, ticks, columns, rows: 0, writable, lines: [], written: Promise.resolve(), failed: null, timer: null };
  recorder.lines.push(recordingHeader(recorder));
  if (writable) recorder.timer = setInterval(() => flushRecording(recorder), 250);
  log.log(`recording to ${name}${writable ? ", written as it records" : ""}: ${columns.length + 2} columns, ${layout === "capture-web" ? "as shimmer-capture-web writes them" : "the library's"}`);
  render();
}

/** One sample's row: when this host received it, the device's ticks, then the values. */
function record(values, hostMs, unixMs) {
  const r = recorder;
  r.lines.push(recordingRow(r, values, hostMs, unixMs));
  r.rows++;
}

/** Hands the rows held to the file. A write that fails ends the recording, keeping what the file has. */
function flushRecording(r) {
  if (!r.writable || !r.lines.length || r.failed) return r.written;
  const text = r.lines.join("");
  r.lines = [];
  r.written = r.written
    .then(() => r.writable.write(text))
    .catch((e) => {
      if (r.failed !== null) return;
      r.failed = e instanceof Error ? e.message : String(e);
      // Rows were lost: said where it is seen, for long enough to read, and the recording ends.
      const text = recordingFailedText(r.name, r.failed);
      log.error(text);
      showToast(text, "err", { ttlMs: 30000 });
      if (recorder === r) void saveRecording("a write failed");
    });
  return r.written;
}

async function saveRecording(why) {
  const r = recorder;
  recorder = null;
  render();
  if (!r) return;
  clearInterval(r.timer);
  if (r.writable) {
    await flushRecording(r);
    await r.writable.close().catch(() => {});
    if (r.failed) log.error(`${r.name} is incomplete: a write failed (${r.failed})`);
    else log.log(`saved ${r.rows} samples to ${r.name} (${why})`);
    return;
  }
  if (!r.rows) {
    log.log(`recording stopped (${why}): nothing to save`);
    return;
  }
  downloadBlob(r.name, new Blob(r.lines, { type: "text/csv" }));
  log.log(`saved ${r.rows} samples to ${r.name} (${why})`);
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
$("btnUsb").addEventListener("click", () => connect(openUsb, "USB", true));
$("btnMockUsb").addEventListener("click", () => connect(openRecordedUsb, "recorded sensor on USB", true));
$("btnDisconnect").addEventListener("click", () => disconnect());

$("btnStreamStart").addEventListener("click", () =>
  step("starting the stream", async (s) => {
    await readClockBeforeStream(s);
    // Before the start: the first samples can arrive with its ACK.
    beginStream(s);
    try {
      await s.startStreaming();
    } catch (e) {
      endStream();
      throw e;
    }
    log.log(`streaming at ${fmtHz(s.samplingRate)}`);
    logCalibrationSummary(s);
  }),
);
$("btnStreamStop").addEventListener("click", () =>
  step("stopping the stream", async (s) => {
    if (recorder) saveRecording("the stream stopped");
    // A log left running keeps the sensor sensing; only a stop that ends sensing is waited for.
    const waits = s.status?.sdLogging !== true;
    if (waits) beginStopping(s);
    try {
      await s.stopStreaming();
    } catch (e) {
      endStopping();
      throw e;
    }
    const samples = stream?.samples ?? 0;
    endStream();
    log.log(`stopped after ${samples} samples`);
    if (waits) stopSent(null);
  }),
);
$("btnStreamLogStart").addEventListener("click", () =>
  step("starting the stream and logging", async (s) => {
    // As Start logging does: the clock first, from this computer's, unless the sensor logs already.
    if (s.status?.sdLogging !== true) {
      await s.setRealTimeClock();
      lastClock = null;
    }
    await readClockBeforeStream(s);
    beginStream(s);
    try {
      await s.startStreamingAndLogging();
    } catch (e) {
      endStream();
      throw e;
    }
    log.log(`streaming at ${fmtHz(s.samplingRate)} and logging to the SD card`);
    logCalibrationSummary(s);
    // The sensor logs only if it can, and says so nowhere but its status.
    try {
      const status = await s.readStatus();
      if (status.sdLogging) log.log("the sensor is logging to its SD card");
      else notLogging(status);
    } catch (e) {
      log.warn(`the status read after the start failed: ${e instanceof Error ? e.message : e}`);
    }
  }),
);
$("btnStreamLogStop").addEventListener("click", () =>
  step("stopping the stream and logging", async (s) => {
    if (recorder) saveRecording("the stream stopped");
    beginStopping(s);
    try {
      await s.stopStreamingAndLogging();
    } catch (e) {
      endStopping();
      throw e;
    }
    const samples = stream?.samples ?? 0;
    endStream();
    log.log(`stopped the stream and the log after ${samples} samples`);
    let status = null;
    try {
      status = await s.readStatus();
    } catch {
      // Asked again by the wait for the stop to finish.
    }
    stopSent(status);
  }),
);

/** A logging command, then the status, which alone says whether the sensor logs. */
async function loggingCommand(s, run, { stops = false } = {}) {
  if (stops) beginStopping(s);
  let r;
  try {
    r = await run();
  } catch (e) {
    if (stops) endStopping();
    throw e;
  }
  if (r.complete) log.log(r.message);
  else log.warn(r.message);
  let status;
  try {
    status = await s.readStatus();
  } catch (e) {
    if (stops) stopSent(null);
    throw e;
  }
  if (status.sdLogging) log.log("the sensor is logging to its SD card");
  else if (stops) log.log("the sensor is not logging to its SD card");
  else notLogging(status);
  if (stops) stopSent(status);
}

/** A start the sensor acknowledged but did not log: its status says why, where it can (DEV-1542). */
function notLogging(status) {
  const why = sdLogBlockedReason(status, loggingDisabledInConfiguration());
  log.warn(`the sensor is not logging to its SD card${why ? `: ${why}` : ""}`);
  if (why) showToast(why, "warn");
}

$("btnSdLogStart").addEventListener("click", () =>
  step("starting SD logging", (s) =>
    loggingCommand(s, async () => {
      const r = await s.startLogging();
      if (r.complete) lastClock = null;
      return r;
    }),
  ),
);
$("btnSdLogStop").addEventListener("click", () =>
  step("stopping SD logging", (s) => loggingCommand(s, () => s.stopLogging(), { stops: true })),
);
$("btnSdConfig").addEventListener("click", () =>
  step("updating the SD card's configuration file", async (s) => {
    const r = await s.updateSdLogConfig();
    if (r.complete) log.log(r.message);
    else log.warn(r.message);
  }),
);

$("btnRecStart").addEventListener("click", () => startRecording());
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
$("btnRefreshDevice").addEventListener("click", () =>
  step("refreshing the device's state", async (s) => {
    log.log(`battery: ${batteryText(await s.readBattery())}`);
    if (!overUsb(s)) await s.readStatus();
    showClock(await readClock(s));
    log.log("the battery, the status and the clock read");
  }),
);
$("selBatteryEvery").addEventListener("change", setBatteryEvery);

/** The link's checksum mode and the frames it has failed. */
function showCrc() {
  const s = session;
  let text = "–";
  let failed = 0;
  try {
    if (s?.identity && !overUsb(s)) {
      failed = s.crcFailures;
      text = `${s.crcMode ? `${s.crcMode} byte${s.crcMode > 1 ? "s" : ""}` : "off"}, ${failed} failed`;
    }
  } catch {
    // A session that has ended has no link to ask.
  }
  $("crcPill").textContent = text;
  $("crcPill").className = "pill" + (failed > 0 ? " warn" : "");
}
$("btnCrc").addEventListener("click", () =>
  step("setting the link's checksum mode", async (s) => {
    const r = await s.setCrcMode(Number($("selCrc").value));
    if (r.complete) log.log(r.message);
    else log.warn(r.message);
    $("selCrc").value = String(s.crcMode);
  }),
);
$("btnPause").addEventListener("click", () => {
  const pausing = $("btnPause").textContent === "Pause plot";
  if (pausing) plot.pause();
  else plot.resume();
  $("btnPause").textContent = pausing ? "Resume plot" : "Pause plot";
});

$("btnRate").addEventListener("click", () =>
  step("writing the sampling rate", async (s) => {
    const r = await s.setSamplingRate(Number($("selRate").value));
    $("ratePill").textContent = `${fmtHz(r.samplingRate)}${r.complete ? "" : ", not all written"}`;
    $("ratePill").className = "pill" + (r.complete ? " on" : " warn");
    log.log(r.message);
    showSensor();
    takeEdit();
  }),
);

/** KiB/s from STEADY_FROM_MS into the test to `d`; NaN before there is a second of it. */

$("btnRateTest").addEventListener("click", () =>
  step("the data-rate test", async (s) => {
    const seconds = Number($("selRateTestS").value);
    rateTest = { from: null };
    $("rateTestPill").textContent = "measuring…";
    $("rateTestPill").className = "pill";
    const r = await s.dataRateTest(seconds * 1000);
    const steady = steadyKibPerS(rateTest?.from, r);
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


/** The report, with PASS, FAIL and WARNING picked out. */
function showFactoryReport(report) {
  const host = $("factoryReport");
  host.replaceChildren();
  for (const part of report.split(/(\bPASS\b|\bFAIL\b|\bWARNING\b)/)) {
    if (part === "PASS" || part === "FAIL" || part === "WARNING") {
      const b = document.createElement("b");
      b.className = part === "PASS" ? "ok" : part === "FAIL" ? "err" : "warn";
      b.textContent = part;
      host.append(b);
    } else host.append(part);
  }
  host.hidden = report.length === 0;
}

$("btnFactoryTest").addEventListener("click", () =>
  step("the factory test", async (s) => {
    const suite = Number($("selFactorySuite").value);
    $("factoryPill").textContent = `running ${FACTORY_SUITES[suite]}…`;
    $("factoryPill").className = "pill";
    $("factoryReport").hidden = true;
    log.log(`factory test: ${FACTORY_SUITES[suite]}; the sensor answers nothing else until it ends`);
    let r;
    try {
      r = await s.factoryTest(suite);
    } catch (e) {
      $("factoryPill").textContent = "failed";
      $("factoryPill").className = "pill err";
      throw e;
    }
    const { text, tone } = factoryVerdict(r);
    const cls = tone ? ` ${tone}` : "";
    lastFactoryTest = { ...r, device: s.link.name, at: new Date() };
    $("factoryPill").textContent = text;
    $("factoryPill").className = "pill" + cls;
    showFactoryReport(r.report);
    $("btnFactoryCopy").disabled = $("btnFactorySave").disabled = r.report.length === 0;
    const line = `factory test, ${text}`;
    if (cls === " err") log.error(line);
    else if (cls === " warn") log.warn(line);
    else log.log(line);
  }),
);
$("btnFactoryCopy").addEventListener("click", async () => {
  if (!lastFactoryTest) return;
  try {
    await navigator.clipboard.writeText(lastFactoryTest.report);
    showToast("the report is on the clipboard");
  } catch (e) {
    showToast(`the report was not copied: ${e instanceof Error ? e.message : e}`, "err");
  }
});
$("btnFactorySave").addEventListener("click", () => {
  const r = lastFactoryTest;
  if (!r) return;
  const stamp = r.at.toISOString().slice(0, 19).replace(/:/g, "-");
  const name = `shimmer-factory-test-${r.device.replace(/[^\w-]+/g, "_")}-${stamp}.txt`;
  downloadBlob(name, new Blob([r.report], { type: "text/plain" }));
  log.log(`saved the factory test's report to ${name}`);
});

// ---------------------------------------------------------------------------
// The device's clock, the red LED, the Bluetooth module
// ---------------------------------------------------------------------------

/** A time in this computer's local time, to the millisecond. */
const fmtTime = (ms) => {
  const d = new Date(ms);
  return `${d.toLocaleString()}.${String(d.getMilliseconds()).padStart(3, "0")}`;
};
/** A clock difference: "+1.234 s", or past a minute "−31 d 14:16:14.931". */
function fmtSeconds(ms) {
  const sign = ms >= 0 ? "+" : "−";
  const a = Math.abs(ms) / 1000;
  if (a < 60) return `${sign}${a.toFixed(3)} s`;
  const d = Math.floor(a / 86400);
  const h = Math.floor((a % 86400) / 3600);
  const m = Math.floor((a % 3600) / 60);
  const sec = (a % 60).toFixed(3).padStart(6, "0");
  return `${sign}${d ? `${d} d ` : ""}${h}:${String(m).padStart(2, "0")}:${sec}`;
}

/** Reads the device's clock; with this computer's at the middle of the round trip. */
async function readClock(s) {
  const sent = Date.now();
  const deviceMs = await s.readRealTimeClock();
  const back = Date.now();
  const hostMs = (sent + back) / 2;
  lastClock = { session: s, deviceMs, hostMs, offsetMs: deviceMs - hostMs, readAtMs: back };
  return { deviceMs, hostMs, offsetMs: deviceMs - hostMs, roundTripMs: back - sent };
}

function showClock(c) {
  $("clockDevice").textContent = fmtTime(c.deviceMs);
  $("clockHost").textContent = fmtTime(c.hostMs);
  $("clockDiff").textContent = `${fmtSeconds(c.offsetMs)} (round trip ${c.roundTripMs} ms)`;
}

$("btnClockRead").addEventListener("click", () =>
  step("reading the clock", async (s) => {
    const c = await readClock(s);
    showClock(c);
    log.log(`the sensor's clock: ${new Date(c.deviceMs).toISOString()}, ${fmtSeconds(c.offsetMs)} from this computer's`);
  }),
);
$("btnClockSet").addEventListener("click", () =>
  step("setting the clock", async (s) => {
    const held = clockHeld();
    if (held !== null) return log.warn(`the clock was not set: ${held}`);
    await s.setRealTimeClock();
    lastClock = null;
    const c = await readClock(s);
    showClock(c);
    log.log(`the sensor's clock set from this computer's; it reads ${fmtSeconds(c.offsetMs)} from it`);
  }),
);
$("btnLed").addEventListener("click", () =>
  step("toggling the red LED", async (s) => {
    const r = await s.toggleLed();
    log.log(r.message);
    const status = await s.readStatus();
    log.log(`the red LED is ${status.redLedOn ? "on" : "off"}`);
  }),
);
// ---------------------------------------------------------------------------
// The connection strip
// ---------------------------------------------------------------------------

/** Brings the strip in line with the fields above it: the link pill (its colour too), the sensor's
 * name and battery, what the sensor does for this page, and a reconnect under way. Mirrored, so
 * that nothing that sets those fields has to know the strip exists. */
function updateConnStrip() {
  const pill = $("statePill");
  const link = $("stripLink");
  link.textContent = pill.textContent;
  link.className = pill.className;
  const known = (id) => {
    const text = ($(id).textContent ?? "").trim();
    return text === "–" ? "" : text;
  };
  $("stripName").textContent = known("idName");
  $("stripBatt").textContent = known("idBatt");
  const doing = [];
  if (session?.state === State.STREAMING) doing.push("streaming");
  if (deviceLogging) doing.push("SD logging");
  if (recorder) doing.push("recording");
  $("stripActivity").textContent = doing.join(" · ");
  $("stripActivity").hidden = doing.length === 0;
  const reconnecting = !$("reconnectBanner").hidden;
  $("stripReconnect").textContent = reconnecting ? $("reconnectText").textContent : "";
  $("stripReconnect").hidden = !reconnecting;
}

{
  const watch = new MutationObserver(updateConnStrip);
  for (const id of ["statePill", "idName", "idBatt", "recPill", "sdLogPill", "reconnectBanner", "reconnectText"]) {
    watch.observe($(id), { childList: true, characterData: true, subtree: true, attributes: true, attributeFilter: ["class", "hidden"] });
  }
  updateConnStrip();
  // Shown exactly while the Sensor link card is out of view.
  const linkCard = $("btnBle").closest(".card");
  if (linkCard && "IntersectionObserver" in globalThis) {
    new IntersectionObserver((entries) => $("connStrip").classList.toggle("show", !entries[0].isIntersecting)).observe(linkCard);
  }
}

$("btnBtVersion").addEventListener("click", () =>
  step("reading the Bluetooth module's version", async (s) => {
    btVersion = (await s.readBluetoothModuleVersion()).trim() || "not reported";
    showSensor();
    log.log(`Bluetooth module: ${btVersion}`);
  }),
);

// ---------------------------------------------------------------------------
// The Bluetooth module's update (bindings/CAPTURE.md)
// ---------------------------------------------------------------------------

/** Why the module cannot be updated now; null if it can. */
function moduleBlocked() {
  const s = session;
  if (!s) return "not connected";
  if (overUsb(s) || !s.link.moduleUpdate) return "only over BLE";
  const why = s.identity ? s.protocol.if820Unsupported() : "not connected";
  if (why !== null) return why;
  return moduleImage ? null : "pick the module's image first";
}

function showModuleResult(r) {
  moduleResult = r;
  $("modulePill").textContent = r.complete ? "taken: the module restarts" : r.cancelled ? "cancelled" : "not updated";
  $("modulePill").className = "pill" + (r.complete ? " on" : r.cancelled ? "" : " err");
  $("moduleStatus").textContent = r.message;
  const how = `${fmtBytes(r.bytes)}, CRC-32 ${r.crc32.toString(16).padStart(8, "0")}, ${r.chunk}-byte writes, ${(r.durationMs / 1000).toFixed(1)} s`;
  if (r.complete) log.log(`the module's update: ${r.message} (${how})`);
  else log.warn(`the module's update: ${r.message} (${how})`);
}

async function takeModuleImage(name, bytes) {
  moduleImage = { name, bytes };
  $("modulePill").textContent = `${name}, ${fmtBytes(bytes.length)}`;
  $("modulePill").className = "pill";
  render();
}

$("moduleImage").addEventListener("change", async () => {
  const file = $("moduleImage").files?.[0];
  if (file) await takeModuleImage(file.name, new Uint8Array(await file.arrayBuffer()));
});
$("btnModuleUpdate").addEventListener("click", async () => {
  const image = moduleImage;
  const s = session;
  if (!image || !s) return;
  const ask = `Update the Bluetooth module of ${s.link.name} with ${image.name} (${fmtBytes(image.bytes.length)})?`;
  if (!globalThis.confirm(ask)) return;
  await step("updating the Bluetooth module", async (s) => {
    const abort = new AbortController();
    moduleUpdate = abort;
    $("btnModuleCancel").disabled = false;
    $("modulePill").textContent = "updating";
    $("modulePill").className = "pill";
    try {
      showModuleResult(
        await s.updateModule(image.bytes, {
          signal: abort.signal,
          onProgress: (sent, total) => {
            $("moduleProgress").max = total;
            $("moduleProgress").value = sent;
          },
          onStatus: (text) => {
            $("moduleStatus").textContent = text;
            log.log(text);
          },
        }),
      );
    } finally {
      moduleUpdate = null;
      $("btnModuleCancel").disabled = true;
    }
  });
  if (endDuringUpdate !== null) {
    const why = endDuringUpdate;
    endDuringUpdate = null;
    if (session !== null) onEnded(why, session);
  }
});
$("btnModuleCancel").addEventListener("click", () => {
  log.log("cancelling the module's update");
  moduleUpdate?.abort();
});

// ---------------------------------------------------------------------------
// The SD card over Bluetooth (bindings/CAPTURE.md)
// ---------------------------------------------------------------------------

/** What has been read of the card: its free space, each folder listed by its path ("/" the root),
 * the folder shown, and the entries ticked there. */
let sdCard = null;
/** The last download: the sensor's MAC, where it went (the folder, the import stamp, the layout),
 * each file with its size on the card (with the layout off, the files written beside each data
 * file after it), those done, those verified; how many files written beside them it left on the
 * card, and the roots a delete may take an emptied folder from. Kept, to resume, until another. */
let sdRun = null;
/** The download under way: its progress, for the bar. */
let sdTransfer = null;




/** Every entry of a folder, 16 at a time, kept for the view. */
async function sdList(s, path) {
  const entries = await s.sdListAll(path);
  sdCard.folders.set(path, entries);
  return entries;
}

function renderSd() {
  const card = sdCard;
  const crumbs = $("sdCrumbs");
  const tree = $("sdTree");
  if (!card) {
    $("sdFreePill").textContent = "not read";
    $("sdFreePill").className = "pill";
    crumbs.replaceChildren();
    tree.replaceChildren(el("div", { class: "muted" }, "Read the card to see its files."));
  } else {
    const [freeKib, totalKib] = card.free;
    $("sdFreePill").textContent = `${fmtBytes(freeKib * 1024)} free of ${fmtBytes(totalKib * 1024)}`;
    $("sdFreePill").className = "pill on";
    const parts = card.at === "/" ? [] : card.at.split("/");
    crumbs.replaceChildren(
      el("button", { type: "button", class: "sd-crumb", onclick: () => sdOpen("/") }, "card"),
      ...parts.map((name, i) =>
        el("button", { type: "button", class: "sd-crumb", onclick: () => sdOpen(parts.slice(0, i + 1).join("/")) }, `/ ${name}`),
      ),
    );
    const entries = card.folders.get(card.at) ?? [];
    tree.replaceChildren(
      entries.length
        ? el(
            "ul",
            null,
            entries.map((e) => {
              const path = sdChild(card.at, e.name);
              const box = el("input", { type: "checkbox", checked: card.selected.has(path) || null, disabled: e.nameTruncated || null });
              box.addEventListener("change", () => {
                if (box.checked) card.selected.add(path);
                else card.selected.delete(path);
                render();
              });
              const name = e.directory
                ? el("button", { type: "button", class: "sd-open", onclick: () => sdOpen(path) }, `${e.name}/`)
                : el("span", { class: "sd-file" }, e.name);
              const verified = sdRun?.verified.has(path) ? " ✓ verified" : "";
              const when = e.modifiedMs ? localMinute(e.modifiedMs) : "";
              return el(
                "li",
                { dataset: { path } },
                el("label", null, box, name),
                el("span", { class: "sd-size" }, [e.directory ? "" : fmtBytes(e.size), when, verified].filter(Boolean).join("  ")),
              );
            }),
          )
        : el("div", { class: "muted" }, "This folder is empty."),
    );
  }
  const t = sdTransfer;
  $("sdProgress").hidden = !t;
  if (t) {
    $("sdProgress").max = Math.max(1, t.total);
    $("sdProgress").value = t.done;
    const seconds = (performance.now() - t.startedMs) / 1000;
    const rate = seconds > 0 ? (t.done - t.resumedFrom) / seconds : 0;
    const left = rate > 0 ? ((t.total - t.done) / rate) * 1000 : NaN;
    $("sdProgressText").textContent =
      `file ${t.index + 1} of ${t.count}: ${t.path}, ${fmtBytes(t.done)} of ${fmtBytes(t.total)}` +
      (rate > 0 ? `, ${(rate / 1024).toFixed(1)} KiB/s, ${fmtDuration(left)} left` : "");
  } else {
    const r = sdRun;
    // With the backup layout on, the files written beside the data files stay on the card.
    const left = r?.consensys && r.kinds.length ? `; ${r.left} file(s) written beside them left on the card` : "";
    $("sdProgressText").textContent = r
      ? `last download: ${r.done.size} of ${r.files.length} file(s) done, ${r.verified.size} verified and not yet deleted${left}`
      : "";
  }
}

/** Shows a folder, listing it the first time. */
function sdOpen(path) {
  if (!sdCard) return;
  if (sdCard.folders.has(path)) {
    sdCard.at = path;
    sdCard.selected.clear();
    renderSd();
    render();
    return;
  }
  void step(`listing ${path}`, async (s) => {
    await sdList(s, path);
    if (!sdCard || s !== session) return;
    sdCard.at = path;
    sdCard.selected.clear();
    renderSd();
  });
}

$("btnSdOpen").addEventListener("click", () =>
  step("reading the SD card", async (s) => {
    const free = await s.sdFreeSpace();
    if (!free.complete) throw new Error(free.message);
    sdCard = { free: free.figures, folders: new Map(), at: "/", selected: new Set() };
    log.log(free.message);
    await sdList(s, "/");
    renderSd();
  }),
);

/** The files under the ticked entries, folders walked (listing what has not been listed). */
async function sdFilesSelected(s) {
  const files = [];
  const walk = async (dir) => {
    for (const e of sdCard.folders.get(dir) ?? (await sdList(s, dir))) {
      const path = sdChild(dir, e.name);
      if (e.nameTruncated) log.warn(`${path} is skipped: its name is longer than the card gives`);
      else if (e.directory) await walk(path);
      else files.push({ path, size: e.size });
    }
  };
  for (const e of sdCard.folders.get(sdCard.at) ?? []) {
    const path = sdChild(sdCard.at, e.name);
    if (!sdCard.selected.has(path)) continue;
    if (e.directory) await walk(path);
    else files.push({ path, size: e.size });
  }
  return files;
}

// The folder a download goes to is remembered for the next visit: the handle is kept in IndexedDB,
// and write access asked again from the click, which is the only place a browser grants it.
const DEST_DB = "shimmer-capture";
const DEST_STORE = "sd-destination";
const DEST_KEY = "folder";
/** The folder in use: remembered or chosen; null until there is one. */
let destRoot = null;

function openDestDb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DEST_DB, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(DEST_STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

/** Best-effort: a browser that will not keep a folder handle is a reason to choose again, not to fail. */
async function rememberDest(handle) {
  const db = await openDestDb();
  try {
    await new Promise((resolve, reject) => {
      const tx = db.transaction(DEST_STORE, "readwrite");
      tx.objectStore(DEST_STORE).put(handle, DEST_KEY);
      tx.oncomplete = resolve;
      tx.onerror = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

async function recallDest() {
  try {
    const db = await openDestDb();
    try {
      return await new Promise((resolve, reject) => {
        const r = db.transaction(DEST_STORE, "readonly").objectStore(DEST_STORE).get(DEST_KEY);
        r.onsuccess = () => resolve(r.result ?? null);
        r.onerror = () => reject(r.error);
      });
    } finally {
      db.close();
    }
  } catch {
    return null;
  }
}

/** Write access to a remembered folder, asked again if the browser forgot it: from a click only. */
async function ensureWritable(handle) {
  if (typeof handle.queryPermission !== "function") return true;
  const opts = { mode: "readwrite" };
  if ((await handle.queryPermission(opts)) === "granted") return true;
  return (await handle.requestPermission(opts)) === "granted";
}

function showDestLabel(remembered) {
  const privateStore = params.get("sdFolder") === "private";
  $("sdDestLabel").textContent = privateStore
    ? "Saving into the browser's own storage (?sdFolder=private)"
    : destRoot
      ? `Saving into: ${destRoot.name}${remembered ? " (remembered)" : ""}`
      : typeof globalThis.showDirectoryPicker === "function"
        ? "No folder chosen yet: you choose one at the first download"
        : "This browser cannot choose a folder: each file is saved as a download";
}

/** Asks for a folder, remembers it, and shows it. Throws what the picker throws (AbortError on Cancel). */
async function chooseDest() {
  const handle = await globalThis.showDirectoryPicker({ id: "shimmer-sd", mode: "readwrite", startIn: destRoot ?? undefined });
  destRoot = handle;
  showDestLabel(false);
  log.log(`download folder chosen: ${handle.name}`);
  try {
    await rememberDest(handle);
  } catch (e) {
    log.warn(`this folder cannot be remembered for next time (${e instanceof Error ? e.message : e})`);
  }
  return handle;
}

/** Where a download goes: the remembered folder if it may still be written, else one the user picks; with
 * ?sdFolder=private the browser's own storage (for the page's check, where no picker can be answered);
 * null for neither, when each file is saved as a download instead. Called from a click. */
async function sdDestination() {
  if (params.get("sdFolder") === "private") return navigator.storage.getDirectory();
  if (typeof globalThis.showDirectoryPicker !== "function") return null;
  if (destRoot !== null) {
    if (await ensureWritable(destRoot)) {
      showDestLabel(true);
      return destRoot;
    }
    log.warn(`write access to ${destRoot.name} was not granted: choose a folder`);
  }
  return chooseDest();
}

$("btnSdDest").addEventListener("click", async () => {
  try {
    await chooseDest();
  } catch (e) {
    if (e?.name === "AbortError") log.log("no folder chosen");
    else log.error(`the folder cannot be used: ${e instanceof Error ? e.message : e}`);
  }
});

// Remembered from the last visit, so the first download needs no picker; write access is asked at that click.
showDestLabel(false);
void recallDest().then((handle) => {
  if (handle !== null && destRoot === null) {
    destRoot = handle;
    showDestLabel(true);
  }
});

async function sdFileHandle(root, path) {
  const parts = path.split("/");
  let dir = root;
  for (const p of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(p, { create: true });
  return dir.getFileHandle(parts.at(-1), { create: true });
}

/** A file downloaded whole and read by the library as a logged file: its header parses, its records
 * decode. Why not, or null if it is. */

/** Downloads what is left of the run, file by file: a file already whole is not read again, one
 * part held resumes from its size. Stops at the first that does not finish (aborted, the card lost),
 * which Resume carries on from. */
async function sdDownloadRun(s) {
  const run = sdRun;
  const total = run.files.reduce((n, f) => n + f.size, 0);
  sdTransfer = { index: 0, count: run.files.length, path: "", total, done: 0, resumedFrom: 0, startedMs: performance.now() };
  try {
    for (const [index, f] of run.files.entries()) {
      sdTransfer.index = index;
      sdTransfer.path = f.path;
      if (run.done.has(f.path)) {
        sdTransfer.done += f.size;
        continue;
      }
      // The library's backup path is empty for a card path that would leave the folder: it is asked
      // in both layouts, as the library's word on the path, before anything is made (the browser's
      // file API refuses `..`, a `/` and a `\` in a name as well).
      const accepted = s.protocol.sdBackupPath(f.path, run.stamp);
      if (!accepted) {
        log.warn(`SD card: ${f.path}: not downloaded: it would be written outside the folder`);
        return false;
      }
      const target = run.consensys ? accepted : f.path;
      let handle = null;
      let offset = 0;
      if (run.root) {
        handle = await sdFileHandle(run.root, target);
        const held = (await handle.getFile()).size;
        offset = held <= f.size ? held : 0;
      }
      const base = sdTransfer.done;
      sdTransfer.done += offset;
      sdTransfer.resumedFrom += offset;
      let result;
      let bytes = null;
      if (offset === f.size) {
        result = { complete: true, message: `${f.path}: already whole in the folder` };
      } else {
        const writable = handle ? await handle.createWritable({ keepExistingData: offset > 0 }) : null;
        const chunks = [];
        let writing = Promise.resolve();
        try {
          result = await s.sdDownload(f.path, {
            offset,
            onData: (at, data) => {
              if (writable) writing = writing.then(() => writable.write({ type: "write", position: at, data }));
              else chunks.push(data);
              sdTransfer.done = base + at + data.length;
              if (dropSdAfter !== null && sdTransfer.done >= dropSdAfter) {
                dropSdAfter = null;
                currentLink?.sensor?.drop("the link was dropped by the test");
              }
            },
          });
          await writing;
        } finally {
          await writable?.close();
        }
        if (!writable) bytes = new Uint8Array(await new Blob(chunks).arrayBuffer());
      }
      if (!result.complete) {
        // The library's own message was logged by onEvent once; this names the file and the cause.
        const held = handle ? (await handle.getFile()).size : sdTransfer.done - base;
        log.warn(sdDownloadStoppedText(f.path, held, f.size, result.message, lostSessions.has(s) || s !== session));
        return false;
      }
      log.log(result.message);
      if (handle) bytes = new Uint8Array(await (await handle.getFile()).arrayBuffer());
      else downloadBlob(target.replaceAll("/", "_"), new Blob([bytes]));
      run.done.add(f.path);
      // A data file read by SdDataFile; a file written beside one by its kind's parser.
      const why = f.companion ? sdCompanionUnverified(lib, f.path, bytes, f.size) : sdUnverified(lib, bytes, f.size);
      if (why === null) {
        run.verified.set(f.path, f.size);
        log.log(`${f.path}: verified, ${fmtBytes(f.size)}`);
      } else {
        log.warn(`${f.path}: not verified, so not to be deleted (${why})`);
      }
      sdTransfer.done = base + f.size;
      renderSd();
    }
    log.log(`downloaded ${run.done.size} file(s), ${run.verified.size} verified${run.root ? `, into ${run.root.name || "the folder"}${run.consensys ? `/${run.stamp}` : ""}` : ""}`);
    return true;
  } finally {
    sdTransfer = null;
    renderSd();
  }
}

/** A download in a step, with Abort live while it runs. */
function sdDownloadStep(what) {
  return step(what, async (s) => {
    $("btnSdAbort").disabled = false;
    try {
      await sdDownloadRun(s);
    } finally {
      $("btnSdAbort").disabled = true;
    }
  });
}

$("btnSdDownload").addEventListener("click", async () => {
  const s = session;
  if (!s || !sdCard || busy) return;
  // The picker first, from the click itself: it needs the gesture.
  let root;
  try {
    root = await sdDestination();
  } catch (e) {
    if (e?.name === "AbortError") log.log("nothing downloaded: no folder chosen");
    else log.error(`the folder cannot be written: ${e instanceof Error ? e.message : e}`);
    return;
  }
  let readyToDownload = false;
  await step("collecting the files ticked", async (s) => {
    const ticked = await sdFilesSelected(s);
    if (!ticked.length) throw new Error("nothing ticked to download");
    // The folders of the files written beside the data files, listed before any is downloaded, with
    // the layout on or off: each kept as a folder listed is, to delete from.
    const kinds = sdCompanionKindsOf(lib, s);
    const listings = await sdListCompanions(s, ticked, kinds, sdCard.folders);
    for (const l of listings) {
      if (l.refusal !== null) log.warn(`${l.path}: ${l.refusal}; none of its files go with this download`);
      if (l.entries) sdCard.folders.set(l.path, [...l.entries]);
    }
    const consensys = $("chkSdConsensys").checked;
    const { files, left } = sdDownloadPlan(lib, s.protocol, ticked, listings, consensys);
    if (!files.length) throw new Error("with Consensys backup layout, the files written beside a data file stay on the card");
    sdRun = {
      mac: s.macAddress,
      root,
      stamp: importStamp(),
      consensys,
      files,
      done: new Set(),
      verified: new Map(),
      kinds,
      left,
      roots: sdDeletableRoots(lib, kinds),
    };
    log.log(`downloading ${files.length} file(s), ${fmtBytes(files.reduce((n, f) => n + f.size, 0))}`);
    if (consensys && kinds.length) log.log(`${left} file(s) written beside them left on the card: Consensys imports the data alone`);
    readyToDownload = true;
  });
  if (readyToDownload && sdRun?.files.length && sdRun.done.size === 0) await sdDownloadStep("downloading from the SD card");
});

$("btnSdResume").addEventListener("click", () => sdDownloadStep("resuming the download"));

$("btnSdAbort").addEventListener("click", () => {
  log.log("aborting the download");
  session?.sdAbort();
});

$("btnSdDelete").addEventListener("click", () => {
  const run = sdRun;
  if (!run?.verified.size) return;
  if (!globalThis.confirm(`Delete the ${run.verified.size} verified file(s) from the sensor's card? They are in the folder you chose.`)) return;
  void step("deleting from the SD card", async (s) => {
    if (!sdCard) return;
    // The files in the order they were downloaded, then the folders they leave empty, deepest first,
    // inside data/ and the roots of the files written beside them (the firmware deletes nothing
    // else); a folder not listed here is left alone, and one not empty the card refuses.
    const deleted = await sdDeleteVerified(s, [...run.verified.keys()], sdCard.folders, run.roots, (r) =>
      r.complete ? log.log(r.message) : log.warn(r.message),
    );
    for (const path of deleted) run.verified.delete(path);
    if (!sdCard || s !== session) return;
    while (sdCard.at !== "/" && !sdCard.folders.has(sdCard.at)) sdCard.at = sdParent(sdCard.at);
    sdCard.selected.clear();
    renderSd();
  });
});

// ---------------------------------------------------------------------------
// Names: the name record in the expansion board's EEPROM (bindings/CAPTURE.md)
// ---------------------------------------------------------------------------

const NAME_INPUTS = [
  [NameField.BT_CLASSIC, "BtClassic", "btClassic"],
  [NameField.BLE, "Ble", "ble"],
  [NameField.USB_PRODUCT, "UsbProduct", "usbProduct"],
  [NameField.USB_MANUFACTURER, "UsbManufacturer", "usbManufacturer"],
];
/** The last names result, for the pill and the check. */
let namesResult = null;

/** The names as typed. */
function namesTyped() {
  return Object.fromEntries(NAME_INPUTS.map(([, id, key]) => [key, $(`name${id}`).value]));
}

/** Why each name as typed cannot be written; null for one that can. */
function nameProblems() {
  const p = session?.protocol;
  return NAME_INPUTS.map(([field, id]) => {
    const text = $(`name${id}`).value;
    return p ? p.nameProblem(field, text) : "not connected";
  });
}

/** Each name's preview and problem, as typed. */
function renderNames() {
  const p = session?.protocol;
  const problems = nameProblems();
  NAME_INPUTS.forEach(([field, id], i) => {
    const text = $(`name${id}`).value;
    if (p) $(`name${id}`).maxLength = p.nameLimit(field);
    $(`namePreview${id}`).textContent = p && !problems[i] ? p.namePreview(field, text) : "";
    $(`nameProblem${id}`).textContent = p && text !== "" ? (problems[i] ?? "") : "";
  });
}

/** The record read (or read back) into the fields. */
function takeNames() {
  const r = session?.protocol.names ?? null;
  for (const [field, id, key] of NAME_INPUTS) $(`name${id}`).value = r ? r[key] : "";
  const stock = r && session ? NAME_INPUTS.every(([field, , key]) => r[key] === session.protocol.stockName(field)) : false;
  $("namesPill").textContent = !r ? "not read" : !r.valid ? "not valid: the sensor uses its stock names" : stock ? "the stock names" : "the sensor's own names";
  $("namesPill").className = "pill" + (r ? (r.valid ? " on" : " warn") : "");
  renderNames();
}

function showNamesResult(r) {
  namesResult = r;
  $("namesResult").textContent = r.complete ? (r.command === 0x69 ? "read" : "written and read back") : "not done";
  $("namesResult").className = "pill" + (r.complete ? " on" : " err");
  if (r.complete) log.log(r.message);
  else log.warn(r.message);
}

for (const [, id] of NAME_INPUTS) $(`name${id}`).addEventListener("input", () => (render(), renderNames()));
$("btnNamesRead").addEventListener("click", () =>
  step("reading the names", async (s) => {
    showNamesResult(await s.readNames());
    takeNames();
  }),
);
$("btnNamesWrite").addEventListener("click", () =>
  step("writing the names", async (s) => {
    showNamesResult(await s.writeNames(namesTyped()));
    takeNames();
  }),
);
$("btnNamesStock").addEventListener("click", () =>
  step("restoring the stock names", async (s) => {
    showNamesResult(await s.restoreStockNames());
    takeNames();
  }),
);
$("btnNamesReboot").addEventListener("click", () =>
  step("arming the reboot on disconnect", async (s) => {
    const r = await s.setRebootOnDisconnect(true);
    $("namesResult").textContent = r.complete ? "reboots on disconnect" : "reboot not armed";
    $("namesResult").className = "pill" + (r.complete ? " on" : " err");
    if (r.complete) log.log(r.message);
    else log.warn(r.message);
  }),
);

// ---------------------------------------------------------------------------
// Event markers and audio recording (bindings/CAPTURE.md)
// ---------------------------------------------------------------------------

/** What the probes said, the markers' result and list (live, or an event file's), the file opened
 * last, and the two statuses. */
function renderMarkers() {
  const s = session;
  const v = markers;
  markersDrawn = true;
  const said = (has) => (!s ? "–" : overUsb(s) ? "not over USB" : askedText(has));
  $("idEvents").textContent = $("markersHas").textContent = said(v.eventChannel);
  $("idAudio").textContent = $("audioHas").textContent = said(v.audio);
  $("markersPill").textContent = v.streaming === null ? "–" : v.streaming ? "on" : "off";
  $("markersPill").className = "pill" + (v.streaming ? " on" : "");
  $("markersResult").textContent = v.streamResult ?? "";
  $("eventStatus").textContent = v.eventStatus ?? "not read";
  $("audioStatus").textContent = v.audioStatus ?? "not read";
  const list = v.markers.list;
  const from = v.markers.file ? ` from the file ${v.markers.file.name}` : "";
  $("markersCount").textContent = list.length ? `${list.length} record(s)${from}, the newest first` : "no records";
  $("markersLost").textContent = `${v.markers.lost} lost on the link`;
  $("btnMarkersClear").disabled = list.length === 0;
  $("btnMarkersCsv").disabled = v.markers.records.length === 0;
  const opened = v.opened;
  $("markersFile").hidden = opened === null;
  $("markersFile").replaceChildren(...(opened?.lines ?? []).map((line) => el("div", {}, line)));
  if (opened?.refusal) $("markersFile").firstChild?.append(": not read");
  $("markersList").replaceChildren(
    ...(list.length
      ? list.map((m) =>
          el(
            "div",
            { className: "marker", dataset: { seq: String(m.seq) } },
            el("span", {}, String(m.seq)),
            el("span", {}, `${m.seconds.toFixed(3)} s`),
            el("span", {}, m.text),
          ),
        )
      : [el("div", { className: "muted" }, "Turn the event markers on to list them.")]),
  );
}

/** A status read, shown in the library's words: its summary, or why the library did not send it. */
async function readMarkersStatus(field, read) {
  try {
    await read();
  } catch (e) {
    if (session) markers[field] = e instanceof Error ? e.message : String(e);
    renderMarkers();
    throw e;
  }
}

$("btnMarkersOn").addEventListener("click", () => step("turning the event markers on", (s) => s.setEventStream(true)));
$("btnMarkersOff").addEventListener("click", () => step("turning the event markers off", (s) => s.setEventStream(false)));
$("btnMarkersClear").addEventListener("click", () => {
  markers.markers.clear();
  renderMarkers();
});

/** Opens a file from this computer: an event file, a WAV or a fingerprint file, read whole by the
 * library; an event file's records in place of the list. */
function openMarkersFile(name, bytes) {
  const f = markers.openFile(lib, name, bytes);
  if (f.refusal !== null) log.warn(`${name} not read: ${f.refusal}`);
  else log.log(`opened ${name}: ${f.kind === "event file" ? `an event file, ${f.records.length - 1} record(s)` : `a ${f.kind}`}`);
  renderMarkers();
  return f;
}

$("btnMarkersOpen").addEventListener("click", () => $("markersFileInput").click());
$("markersFileInput").addEventListener("change", async (e) => {
  const file = e.target.files?.[0];
  e.target.value = "";
  if (file && lib) openMarkersFile(file.name, new Uint8Array(await file.arrayBuffer()));
});

/** Save as CSV: every record since the list was cleared, where a recording is saved (a file picked,
 * where the browser has the File System Access API, otherwise a download). */
$("btnMarkersCsv").addEventListener("click", async () => {
  const { name, text } = markers.markers.csv(Date.now());
  if (typeof globalThis.showSaveFilePicker === "function") {
    try {
      const handle = await globalThis.showSaveFilePicker({ suggestedName: name, types: [{ description: "CSV", accept: { "text/csv": [".csv"] } }] });
      const writable = await handle.createWritable();
      await writable.write(text);
      await writable.close();
    } catch (e) {
      if (e?.name === "AbortError") log.log("the event markers were not saved: no file chosen");
      else log.error(`the event markers were not saved: ${e instanceof Error ? e.message : e}`);
      return;
    }
  } else downloadBlob(name, new Blob([text], { type: "text/csv" }));
  log.log(`saved ${markers.markers.records.length} event record(s) to ${name}`);
});
$("btnEventStatus").addEventListener("click", () =>
  step("reading the event status", (s) => readMarkersStatus("eventStatus", () => s.readEventChannelStatus())),
);
$("btnAudioStatus").addEventListener("click", () =>
  step("reading the audio status", (s) => readMarkersStatus("audioStatus", () => s.readAudioStatus())),
);
renderMarkers();

// ---------------------------------------------------------------------------
// Clock drift: the device's clock against this computer's, fitted by least squares
// ---------------------------------------------------------------------------

/** The slope of offset against host time by least squares, as a fraction; NaN under 3 samples. */

function showDrift() {
  const d = drift;
  const fit = d ? d.samples.filter((p) => p.fit === d.fit) : [];
  const slope = driftSlope(fit);
  $("driftPpm").textContent = Number.isFinite(slope)
    ? `${(slope * 1e6).toFixed(2)} ppm, ${(slope * 86400).toFixed(3)} s a day`
    : d
      ? "– (3 samples first)"
      : "–";
  const last = d?.samples.at(-1);
  $("driftOffset").textContent = last ? `${fmtSeconds(last.offsetMs)} (round trip ${last.roundTripMs} ms)` : "–";
  const over = fit.length > 1 ? fit.at(-1).hostMs - fit[0].hostMs : 0;
  $("driftSamples").textContent = d ? `${fit.length} over ${fmtDuration(over)}${d.fit ? `, fit ${d.fit + 1}` : ""}` : "–";
  $("btnDriftStop").disabled = !d?.timer;
  $("btnDriftSave").disabled = !d?.samples.length;
}

/** One sample, unless another command is under way or the device is not READY: then the next. */
async function driftSample() {
  const d = drift;
  const s = session;
  if (!d?.timer || !s || busy || s.state !== State.READY) return;
  await step("a clock-drift sample", async () => {
    // This computer's clock against its own monotonic one: a step means it was set.
    const base = Date.now() - performance.now();
    if (Math.abs(base - d.base) > 1000) {
      log.warn(`this computer's clock stepped by ${fmtSeconds(base - d.base)}: the fit starts again`);
      d.fit++;
    }
    d.base = base;
    const c = await readClock(s);
    if (drift !== d) return;
    d.samples.push({ ...c, fit: d.fit });
    showDrift();
  });
}

function stopDrift(why) {
  if (!drift?.timer) return;
  clearInterval(drift.timer);
  drift.timer = null;
  log.log(`clock drift: stopped (${why}) after ${drift.samples.length} samples`);
  $("driftPill").textContent = `stopped, ${drift.samples.length} samples`;
  $("driftPill").className = "pill";
  showDrift();
}

$("btnDriftStart").addEventListener("click", () => {
  const s = session;
  if (!s) return;
  stopDrift("started again");
  const seconds = Number($("selDriftS").value);
  drift = { device: s.link.name, startedAt: new Date(), samples: [], fit: 0, base: Date.now() - performance.now(), timer: null };
  drift.timer = setInterval(driftSample, seconds * 1000);
  $("driftPill").textContent = `measuring every ${seconds} s`;
  $("driftPill").className = "pill on";
  log.log(`clock drift: measuring every ${seconds} s`);
  showDrift();
  void driftSample();
});
$("btnDriftStop").addEventListener("click", () => stopDrift("stopped"));
$("btnDriftSave").addEventListener("click", () => {
  const d = drift;
  if (!d?.samples.length) return;
  const rows = ["host_ms,device_ms,round_trip_ms,offset_ms,fit"];
  for (const p of d.samples) rows.push([p.hostMs, p.deviceMs, p.roundTripMs, p.offsetMs, p.fit + 1].join(","));
  const stamp = d.startedAt.toISOString().slice(0, 19).replace(/:/g, "-");
  const name = `shimmer-clock-drift-${d.device.replace(/[^\w-]+/g, "_")}-${stamp}.csv`;
  downloadBlob(name, new Blob([rows.join("\n") + "\n"], { type: "text/csv" }));
  log.log(`saved ${d.samples.length} clock-drift samples to ${name}`);
});

// ---------------------------------------------------------------------------
// The configuration: edited as the Java driver edits it, then written
// ---------------------------------------------------------------------------

/** The device's configuration, edited afresh. */
function takeEdit() {
  configRead = null;
  edit?.close();
  edit = session?.identity ? session.editConfiguration() : null;
  editIdentity = null;
  editNotes = [];
  renderConfig();
  takeCalibrations();
}

/** A label of the Java driver's, some of which are HTML. */

/** How many of the configuration's bytes the edit changes. */
function changedBytes() {
  return edit && session ? changedBytesOf(session.configuration, edit.bytes) : 0;
}

/** An edit: refused ones say why, and leave the configuration as it was. */
function change(what, run) {
  try {
    editNotes = run() ?? [];
  } catch (e) {
    editNotes = [];
    const message = e instanceof Error ? e.message : String(e);
    log.warn(`${what}: ${message}`);
    showToast(`${what}: ${message}`, "warn");
  }
  renderConfig();
}

function renderConfig() {
  const c = edit;
  $("cfgEmpty").hidden = c !== null;
  $("cfgBody").hidden = c === null;
  const changed = changedBytes();
  $("cfgChanges").textContent = c ? (changed ? `${changed} bytes changed` : "no changes") : "–";
  $("cfgChanges").className = "pill" + (changed ? " warn" : "");
  renderImage();
  if (!c) return;
  render(); // Write follows the changes as well as the device's state
  // The sensors in groups, each with how many are on; what the library's rules did (a conflicting
  // sensor turned off, defaults applied) and what the bytes break, as banners above the grid.
  const sensors = $("cfgSensors");
  sensors.replaceChildren();
  for (const group of sensorGroups(c.sensors)) {
    let boxes = el("div", { class: "cfg-sensors" });
    let on = 0;
    const exg = group.id === "exg" && c.exgModes.length > 0;
    if (exg) {
      // The ExG card: the mode, its gain and resolution, the rest folded, and the register banks.
      boxes = exgCard(c);
      on = c.exgMode >= 0 ? 1 : 0;
    }
    for (const key of exg ? [] : group.keys) {
      const label = document.createElement("label");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.checked = c.sensorEnabled(key);
      if (box.checked) on++;
      box.dataset.sensor = key;
      box.addEventListener("change", () => change(SENSOR_NAMES[key] ?? key, () => c.setSensorEnabled(key, box.checked)));
      label.append(box, SENSOR_NAMES[key] ?? key);
      boxes.append(label);
    }
    sensors.append(
      el("div", { class: "cfg-group", dataset: { group: group.id } }, el("div", { class: "cfg-group-title" }, `${group.title} `, el("span", { class: "muted" }, exg ? (on ? "on" : "off") : `${on} of ${group.keys.length} on`)), boxes),
    );
  }
  // What the board does not carry, held with the library's reason, in its group.
  for (const group of heldSensors(c.sensors)) {
    // The ExG card names a mode the library holds, with its reason, itself.
    if (group.id === "exg" && c.exgModes.length) continue;
    let host = sensors.querySelector(`[data-group="${group.id}"] .cfg-sensors`);
    if (!host) {
      host = el("div", { class: "cfg-sensors" });
      sensors.append(el("div", { class: "cfg-group", dataset: { group: group.id } }, el("div", { class: "cfg-group-title" }, `${group.title} `, el("span", { class: "muted" }, "none on this board")), host));
    }
    for (const key of group.keys) {
      const box = document.createElement("input");
      box.type = "checkbox";
      box.disabled = true;
      box.dataset.unavailable = key;
      const label = document.createElement("label");
      label.className = "muted";
      label.title = c.sensorUnavailable(key) ?? "";
      label.append(box, SENSOR_NAMES[key] ?? key);
      host.append(label);
    }
  }
  $("cfgNotes").hidden = editNotes.length === 0;
  $("cfgNotes").className = "banner info cfg-notes";
  $("cfgNotes").textContent = editNotes.length ? `Also changed by the sensor rules: ${editNotes.join("; ")}` : "";
  const problems = c.problems;
  $("cfgProblems").hidden = problems.length === 0;
  $("cfgProblems").className = "banner warn cfg-problems";
  $("cfgProblems").textContent = problems.length ? `As it stands: ${problems.join("; ")}` : "";
  renderRateCoverage(c);
  const host = $("cfgSettings");
  host.replaceChildren();
  // On an ExG board the ExG card shows the ExG settings, so the grid leaves them out.
  const onCard = c.exgModes.length ? (key) => key.startsWith("exg_") : () => false;
  for (const st of c.settings) {
    if (onCard(st.key)) continue;
    host.append(...settingRow(c, st));
  }
  // The settings the library holds back, and why: the event channel, audio and the TCXO.
  const offered = new Set(c.settings.map((st) => st.key));
  const held = GATED_SETTINGS.filter((g) => !offered.has(g.key) && c.settingGate(g.key) !== null);
  $("cfgHeld").hidden = held.length === 0;
  $("cfgHeld").replaceChildren(...held.map((g) => el("div", { dataset: { held: g.key } }, `${g.name}: ${c.settingGate(g.key)}`)));
}

/** A setting as a label and its control: a choice of its options, a number, or text; a read-only
 * one shown, not changed, with why. */
function settingRow(c, st) {
  const name = document.createElement("div");
  name.className = "muted";
  name.textContent = plainLabel(st.label);
  let control;
  if (st.options.length) {
    control = document.createElement("select");
    const value = c.get(st.key);
    for (const o of st.options) control.append(new Option(o.label, String(o.value), false, o.value === value));
    if (!st.options.some((o) => o.value === value)) control.append(new Option(`${value} (not an option)`, String(value), false, true));
    control.addEventListener("change", () => change(plainLabel(st.label), () => c.set(st.key, Number(control.value))));
  } else {
    control = document.createElement("input");
    control.type = st.isText ? "text" : "number";
    control.value = st.isText ? c.getText(st.key) : String(c.get(st.key));
    control.addEventListener("change", () =>
      change(plainLabel(st.label), () => (st.isText ? c.setText(st.key, control.value) : c.set(st.key, Number(control.value)))),
    );
  }
  control.dataset.setting = st.key;
  control.disabled = st.readOnly !== null;
  if (st.readOnly) control.title = st.readOnly;
  return [name, control];
}

/** The ExG modes a unit holds but the card does not offer to pick: they show only while held. */
const EXG_HELD_ONLY = new Set(["exg_three_unipolar", "exg_custom"]);
/** The ExG settings the card shows up front; the rest are folded under Advanced. */
const EXG_FRONT = ["exg_gain", "exg_resolution"];

/** Chip `chip`'s 10 register bytes in the configuration (bytes 10-19, then 20-29), as hex. */
function exgBankHex(bytes, chip) {
  return [...bytes.subarray(10 + chip * 10, 20 + chip * 10)].map((b) => b.toString(16).padStart(2, "0")).join(" ");
}

/** The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the chips
 * hold, the gain and resolution, the rest of the library's ExG settings folded, and the two chips'
 * register banks. Every value is the edit's, so the card, the sensors and the banks agree. */
function exgCard(c) {
  const card = el("div", { class: "exg-card", dataset: { exgCard: "" } });
  const modes = c.exgModes;
  const current = c.exgMode;
  const rows = el("div", { class: "exg-modes" });
  const choices = [{ key: "", label: "Off", at: -1 }, ...modes.map((m, at) => ({ key: m.sensor, label: m.label, at }))];
  for (const m of choices) {
    if (EXG_HELD_ONLY.has(m.key) && m.at !== current) continue;
    const label = document.createElement("label");
    const radio = document.createElement("input");
    radio.type = "radio";
    radio.name = "exgMode";
    radio.value = m.key;
    radio.checked = m.at === current;
    radio.dataset.exgMode = m.key;
    radio.addEventListener("change", () => change(`ExG ${m.label}`, () => c.setExgMode(m.at)));
    label.append(radio, m.label);
    rows.append(label);
  }
  card.append(rows);
  // A mode the library holds (respiration on a board without its circuit) is shown, not offered.
  const held = c.sensors.filter((k) => (k === "ecg" || k === "emg" || k.startsWith("exg_")) && !modes.some((m) => m.sensor === k) && c.sensorUnavailable(k));
  const holds = current >= 0 ? modes[current].label : "Off";
  card.append(
    el(
      "div",
      { class: "muted exg-held", dataset: { exgHolds: current >= 0 ? modes[current].sensor : "" } },
      `The chips hold: ${holds}.` + held.map((k) => ` ${SENSOR_NAMES[k] ?? k}: ${c.sensorUnavailable(k)}`).join(""),
    ),
  );
  const exgSettings = c.settings.filter((st) => st.key.startsWith("exg_"));
  const front = el("div", { class: "kv cfg-settings" });
  for (const key of EXG_FRONT) {
    const st = exgSettings.find((s) => s.key === key);
    if (st) front.append(...settingRow(c, st));
  }
  card.append(front);
  const advanced = el("details", { dataset: { exgAdvanced: "" } }, el("summary", {}, "Advanced"));
  const rest = el("div", { class: "kv cfg-settings" });
  for (const st of exgSettings) if (!EXG_FRONT.includes(st.key)) rest.append(...settingRow(c, st));
  advanced.append(rest);
  const banks = el("div", { class: "exg-banks" });
  for (const chip of [0, 1]) {
    const input = document.createElement("input");
    input.type = "text";
    input.spellcheck = false;
    input.value = exgBankHex(c.bytes, chip);
    input.dataset.exgBank = String(chip + 1);
    input.addEventListener("change", () => change(`ExG chip ${chip + 1}'s registers`, () => editExgBank(chip, input.value)));
    banks.append(el("div", { class: "muted" }, `Chip ${chip + 1} registers`), input);
  }
  advanced.append(banks);
  card.append(advanced);
  return card;
}

/** Chip `chip`'s 10 register bytes set from hex, into the edit: the edit is taken again from its own
 * bytes with those replaced, so the card and the sensors show what the banks now hold. */
function editExgBank(chip, text) {
  const hex = text.replace(/0x/gi, "").replace(/[^0-9a-f]/gi, " ").trim().split(/\s+/).filter(Boolean);
  if (hex.length !== 10 || hex.some((h) => h.length > 2)) throw new Error("10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03");
  const id = editIdentity ?? identityOf(session);
  if (!edit || !id) throw new Error("no configuration to edit");
  const bytes = Uint8Array.from(edit.bytes);
  hex.forEach((h, i) => (bytes[10 + chip * 10 + i] = parseInt(h, 16)));
  const next = lib.configuration(bytes, id);
  if (session?.eventChannel === true) next.setEventChannel(true);
  if (session?.audio === true) next.setAudio(true);
  edit.close();
  edit = next;
  return [];
}

// ---------------------------------------------------------------------------
// The configuration image: its bytes, saved and loaded, and read back after a write
// ---------------------------------------------------------------------------

/** The working image as a hex view, the bytes that differ from the sensor's marked. */
function renderImage() {
  const host = $("hexview");
  const read = configRead?.session === session ? configRead.bytes : null;
  const image = edit?.bytes ?? null;
  $("btnImSave").disabled = $("btnImLoad").disabled = image === null;
  if (!image) {
    host.replaceChildren(el("div", { class: "muted" }, "No configuration image yet."));
    $("imPill").textContent = "–";
    return;
  }
  const changed = changedBytes();
  $("imPill").textContent = `${image.length} bytes, ${changed ? `${changed} changed` : "none changed"}${read ? `, ${configRead.differ} differ from what the page held` : ""}`;
  $("imPill").className = "pill" + (changed ? " warn" : "");
  host.replaceChildren(
    ...hexRows(image, session?.configuration ?? null, read).map((row) =>
      el("div", { class: "hexview-row" }, [
        el("span", { class: "hexview-addr" }, row.address),
        ...row.bytes.map((b) =>
          el(
            "span",
            { class: "hexview-byte" + (b.changed ? " changed" : b.blank ? " zero" : "") + (b.differs ? " differs" : ""), title: `byte ${b.at} (0x${b.at.toString(16).toUpperCase()})` },
            b.hex,
          ),
        ),
      ]),
    ),
  );
}

function showImageBanner(verdict) {
  $("imBanner").hidden = verdict === null;
  $("imBanner").className = verdict ? `banner ${verdict.tone}` : "banner";
  $("imBanner").textContent = verdict?.text ?? "";
}

$("btnImSave").addEventListener("click", () => {
  const s = session;
  if (!s || !edit) return;
  const name = configurationImageName(s.identity, s.macAddress, Date.now());
  downloadBlob(name, new Blob([edit.bytes], { type: "application/octet-stream" }));
  log.log(`the working configuration image saved as ${name} (${edit.bytes.length} bytes, as edited, not as the sensor holds it)`);
});

$("btnImLoad").addEventListener("click", () => $("fileImLoad").click());
$("fileImLoad").addEventListener("change", async (e) => {
  const file = e.target.files?.[0];
  e.target.value = "";
  if (file) loadImage(file.name, new Uint8Array(await file.arrayBuffer()));
});

/** A file's bytes as the working image, in the edit's place: it is edited and written like any
 * other, and nothing reaches the sensor until Write, which asks. */
function loadImage(name, bytes) {
  const s = session;
  const id = identityOf(s);
  if (!s || !edit || !id) return;
  const why = configurationImageProblem(bytes.length, edit.bytes.length);
  if (why !== null) {
    log.error(`${name}: ${why}`);
    showToast(`${name}: ${why}`, "err");
    return;
  }
  let next;
  try {
    next = lib.configuration(bytes, id);
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    log.error(`${name}: ${message}`);
    showToast(`${name}: ${message}`, "err");
    return;
  }
  if (s.eventChannel === true) next.setEventChannel(true);
  if (s.audio === true) next.setAudio(true);
  edit.close();
  edit = next;
  editNotes = [];
  $("cfgStopped").hidden = true;
  showImageBanner(null);
  renderConfig();
  log.log(`${name}: ${bytes.length} bytes loaded as the working image; ${changedBytes()} differ from the sensor's. Nothing is written until Write`);
}

/** Each enabled sensor's own rate against the sampling rate, as the library gives them. Only the
 * figures: whether a slower one is a fault is the library's too, and shows in the problems banner. */
function renderRateCoverage(c) {
  const rows = c.rateRows;
  const hz = c.samplingRate;
  $("cfgRates").hidden = rows.length === 0;
  $("cfgRates").replaceChildren(
    ...rows.map((r) => {
      const name = SENSOR_NAMES[r.sensor] ?? r.sensor;
      return el("div", { class: r.covers ? "muted" : "cfg-slow", dataset: { rate: name } }, `${name}: ${r.hz} Hz, ${r.covers ? "keeps up with" : "slower than"} the ${hz} Hz stream`);
    }),
  );
}

/** What Write is about to change: each sensor and setting that differs from the sensor's own. */
function changeList(s) {
  const was = s.editConfiguration();
  const out = [];
  try {
    for (const key of edit.sensors) {
      const now = edit.sensorEnabled(key);
      let before = null;
      try {
        before = was ? was.sensorEnabled(key) : null;
      } catch {
        // a sensor the sensor's own configuration does not have
      }
      if (before !== now) out.push(`${SENSOR_NAMES[key] ?? key}: ${now ? "on" : "off"}`);
    }
    for (const st of edit.settings) {
      const read = (c) => {
        try {
          const v = st.isText ? c.getText(st.key) : c.get(st.key);
          const option = st.options.find((o) => o.value === v);
          return option ? plainLabel(option.label) : String(v);
        } catch {
          return null;
        }
      };
      const before = was ? read(was) : null;
      const after = read(edit);
      if (before !== after) out.push(`${plainLabel(st.label)}: ${before ?? "not present"} -> ${after ?? "not present"}`);
    }
  } finally {
    was?.close();
  }
  return out;
}

/** Apply stopped part-way: the stored and the running configuration may disagree. */
function applyStopped(step, total, why) {
  const text = applyStoppedText(step, total, why);
  $("cfgStopped").hidden = false;
  $("cfgStopped").textContent = text;
  log.warn(text);
  showToast(text, "err");
}

// Read from device: the library reads the whole configuration memory again and replaces the copy it
// holds (C ABI 34; over USB the dock's own read does the same). The bytes that differ from what this
// page held are marked, and the edit is taken again from the new copy, so unsaved edits go: asked first.
$("btnCfgRead").addEventListener("click", () =>
  step("reading the configuration from the device", async (s) => {
    const unsaved = edit ? changedBytes() : 0;
    if (unsaved > 0 && !globalThis.confirm(`Read from the device replaces your ${unsaved} unsaved configuration edit(s) with what the sensor holds now. Read it?`)) {
      log.log("reading the configuration from the device was cancelled; the edits are kept");
      return;
    }
    const before = Uint8Array.from(s.configuration);
    if (overUsb(s)) await s.readConfiguration();
    else {
      const r = await s.readConfiguration();
      if (!r.complete) throw new Error(r.message);
    }
    const verdict = configurationReadVerdict(before, s.configuration);
    // takeEdit() clears the marks with the old edit; the read's own are put back after it.
    takeEdit();
    configRead = { session: s, bytes: before, differ: verdict.differ.length };
    $("selRate").value = String(s.samplingRate);
    $("cfgStopped").hidden = true;
    showSensor();
    showImageBanner(verdict);
    log.log(verdict.text);
    if (verdict.tone !== "ok") showToast(verdict.text, verdict.tone === "err" ? "err" : "warn");
    renderImage();
  }),
);

// Read from sensor: the calibration dump asked for again, which replaces the one the library holds
// (C ABI 34); the table shows what the sensor holds now. Not Bluetooth's calibration write: nothing
// is written, and over USB, where there is no dump, the button is held.
$("btnCalRead").addEventListener("click", () =>
  step("reading the calibration from the sensor", async (s) => {
    if (overUsb(s)) return;
    const shown = chosenCalibration();
    const typed = shown ? calibrationInputs() : null;
    const edited = typed !== null && shown.inForce && ["offset", "sensitivity", "alignment"].some((k) => typed[k].some((v, i) => v !== shown.inForce[k][i]));
    const unsaved = loadedCal.size > 0 || loadedDump !== null || edited;
    if (unsaved && !globalThis.confirm("Read from sensor replaces the calibration you have edited or loaded, and not written, with what the sensor holds now. Read it?")) {
      log.log("reading the calibration from the sensor was cancelled; the edits are kept");
      return;
    }
    const dump = await s.readCalibrationDump();
    loadedCal.clear();
    loadedDump = null;
    renderDump();
    takeCalibrations();
    $("calResult").textContent = "read from the sensor";
    $("calResult").className = "pill on";
    log.log(`calibration dump read: ${dump.length} byte(s) read`);
  }),
);

$("btnCfgRevert").addEventListener("click", () => {
  $("cfgStopped").hidden = true;
  takeEdit();
  log.log("the configuration taken afresh from the sensor");
});
$("btnCfgWrite").addEventListener("click", () =>
  step("writing the configuration", async (s) => {
    if (!edit) return;
    $("cfgStopped").hidden = true;
    // What goes out, for the person to confirm: one question for the whole write, not one per step.
    const changes = changeList(s);
    const bytes = changedBytes();
    const held = s.configuration;
    const exgChanged = !overUsb(s) && edit.bytes.length >= 30 && held.length >= 30 && edit.bytes.subarray(10, 30).some((b, i) => b !== held[10 + i]);
    const total = overUsb(s) ? 1 : exgChanged ? 3 : 2;
    const list = changes.length ? changes.map((c) => `- ${c}`).join("\n") : `${bytes} byte(s) differ`;
    const question =
      `Write these changes to the sensor?\n\n${list}\n\n${bytes} configuration byte(s) change, in ${total} step(s)` +
      `${overUsb(s) ? "" : ": the firmware's checks" + (exgChanged ? ", the ExG registers" : "") + ", the configuration"}. ` +
      "The firmware's own checks may correct some before it goes out.";
    if (!globalThis.confirm(question)) {
      log.log("the configuration was not written: the changes were declined");
      return;
    }
    $("cfgResult").textContent = "writing…";
    $("cfgResult").className = "pill";
    let r;
    let stepsDone = 0;
    if (overUsb(s)) {
      // The dock protocol has no command for the ExG registers, which go as configuration bytes, and
      // none of the firmware's checks: the edit goes as it is.
      r = await s.writeConfiguration(edit.bytes);
    } else {
      // The firmware's own checks first; the question, where the edit's Audio Recording keeps raw
      // audio and the sensor's does not already; the ExG chips' registers by their own command,
      // before the configuration.
      let w;
      try {
        w = await writeChecked(
          lib,
          s,
          edit,
          (q) => globalThis.confirm(q),
          (corrected) => {
            stepsDone = 1;
            firmwareChecks = corrected;
            $("cfgChecks").textContent = `the firmware's checks changed ${corrected} byte(s)`;
            log.log(`the firmware's checks changed ${corrected} byte(s) of the edit`);
          },
          () => {
            stepsDone = 2;
          },
        );
      } catch (e) {
        // The checks, or the ExG registers' own write, ended it: nothing of the configuration went.
        $("cfgResult").textContent = "stopped";
        $("cfgResult").className = "pill warn";
        applyStopped(Math.min(stepsDone + 1, total), total, e instanceof Error ? e.message : String(e));
        takeEdit();
        return;
      }
      if (w.exg) log.log(w.exg.message);
      if (w.result === null) {
        $("cfgResult").textContent = "not written";
        $("cfgResult").className = "pill warn";
        log.log("the configuration was not written: its Audio Recording keeps raw audio, and the answer was no");
        renderConfig();
        return;
      }
      r = w.result;
    }
    // The configuration as the sensor now holds it, read back, against what was written.
    if (r.complete) {
      const verdict = readBackVerdict(edit.bytes, s.configuration, s.configRewrittenRanges);
      showImageBanner(verdict);
      log.log(verdict.text);
      if (verdict.tone !== "ok") showToast(verdict.text, "err");
    } else showImageBanner(null);
    $("cfgResult").textContent = r.complete ? "written" : "not all written";
    $("cfgResult").className = "pill" + (r.complete ? " on" : " warn");
    log.log(r.message);
    if (!r.complete) applyStopped(total, total, r.message);
    showSensor();
    $("selRate").value = String(s.samplingRate);
    takeEdit();
  }),
);

// ---------------------------------------------------------------------------
// Calibration: each inertial sensor's at each range, as the library reads them
// ---------------------------------------------------------------------------

/** The configuration's range setting for each calibrated sensor, to mark the range in use. */
const RANGE_SETTINGS = {
  accel_ln: "accel_ln_range",
  gyro: "gyro_range",
  accel_wr: "wr_accel_range",
  mag: "mag_range",
  alt_accel: "alt_accel_range",
  alt_mag: "alt_mag_range",
};
const CALIBRATION_SOURCES = { 1: "an SD file's header", 3: "the configuration", 4: "the calibration dump" };

/** The calibrations as last read, and which one is shown. */
let calibrations = [];
/** Calibrations loaded from a file and not written, by "sensorId:range": the card shows these in
 * place of the sensor's, and Write (which asks) is the only way they reach it. */
const loadedCal = new Map();
let loadedCalFile = "";
/** A calibration dump loaded from a `.bin` and not written: its name and bytes. */
let loadedDump = null;
const calKey = (c) => `${c.sensorId}:${c.range}`;

function rangeInUse(sensor) {
  try {
    return edit ? edit.get(RANGE_SETTINGS[sensor]) : null;
  } catch {
    return null; // a sensor with one range has no such setting
  }
}

/** The calibration the selects choose. */
function chosenCalibration() {
  const id = Number($("selCalSensor").value);
  const range = Number($("selCalRange").value);
  return calibrations.find((c) => c.sensorId === id && c.range === range) ?? null;
}

/** Over USB: the range the configuration the device holds has for `sensor` (not the edit, which the
 * Configure tab owns), the one its calibration block is for; null for a sensor with one range. */
function heldRangeInUse(s, sensor) {
  const held = s.editConfiguration();
  if (!held) return null;
  try {
    return held.get(RANGE_SETTINGS[sensor]);
  } catch {
    return null; // a sensor with one range has no such setting
  } finally {
    held.close();
  }
}

/** Reads the calibrations afresh and shows them, keeping the choice where it can. */
function takeCalibrations() {
  // Over USB, the configuration image's blocks over the defaults (the dock reads no calibration dump).
  calibrations = !session?.identity ? [] : session.calibrations;
  const sensors = $("selCalSensor");
  const before = sensors.value;
  sensors.replaceChildren();
  for (const c of calibrations) {
    if ([...sensors.options].some((o) => o.value === String(c.sensorId))) continue;
    sensors.append(new Option(SENSOR_NAMES[c.sensor] ?? c.sensor, String(c.sensorId)));
  }
  if ([...sensors.options].some((o) => o.value === before)) sensors.value = before;
  fillRanges(true);
}

function fillRanges(keep) {
  const id = Number($("selCalSensor").value);
  const ranges = $("selCalRange");
  const before = ranges.value;
  ranges.replaceChildren();
  const of = calibrations.filter((c) => c.sensorId === id);
  const inUse = !of.length ? null : overUsb(session) ? heldRangeInUse(session, of[0].sensor) : rangeInUse(of[0].sensor);
  for (const c of of) ranges.append(new Option(c.rangeLabel + (c.range === inUse ? " (in use)" : ""), String(c.range)));
  if (keep && [...ranges.options].some((o) => o.value === before)) ranges.value = before;
  else if (inUse !== null && of.some((c) => c.range === inUse)) ranges.value = String(inUse);
  renderCalibration();
}

/** The inputs, filled with `values` (offset, sensitivity, alignment). */
function fillCalibration(values) {
  const put = (host, list) => {
    host.replaceChildren();
    for (const v of list) {
      const input = document.createElement("input");
      input.type = "number";
      input.step = "any";
      input.value = String(v);
      host.append(input);
    }
  };
  put($("calOffset"), values.offset);
  put($("calSensitivity"), values.sensitivity);
  put($("calAlignment"), values.alignment);
}

function renderCalibration() {
  const c = session ? chosenCalibration() : null;
  // Over USB the calibration is the configuration image's, shown read-only, and says so.
  const image = overUsb(session);
  $("calInfoMem").hidden = !image;
  $("calInfoMem").textContent = image ? INFOMEM_CALIBRATION_NOTE : "";
  $("calStore").hidden = !image;
  $("calEmpty").hidden = c !== null;
  $("calBody").hidden = c === null;
  if (!c) {
    $("calState").textContent = "–";
    $("calState").className = "pill";
    $("calStale").hidden = true;
    return;
  }
  const when = c.calibratedAtMs > 0 ? `, calibrated ${new Date(c.calibratedAtMs).toLocaleString()}` : "";
  const stale = c.sensor === "accel_ln" && c.own ? staleWarning(session) : null;
  if (image) {
    $("calState").textContent = c.own ? "the configuration image's: no calibration date" : "not in the configuration image: the sensor's defaults";
    $("calState").className = "pill" + (c.own ? " on" : " warn");
    if (stale) {
      $("calState").textContent = "pre-2025 default";
      $("calState").className = "pill warn";
    }
    $("calStale").hidden = !stale;
    $("calStale").textContent = stale ? stale.message : "";
    fillCalibration(c.inForce);
    for (const input of $("calBody").querySelectorAll("input")) input.readOnly = true;
    return;
  }
  $("calState").textContent = c.own
    ? `the sensor's own, from ${CALIBRATION_SOURCES[c.source] ?? "the sensor"}${when}`
    : "the defaults: not calibrated at this range";
  $("calState").className = "pill" + (c.own ? " on" : "");
  // A Shimmer3's low-noise accelerometer still on the pre-2025 default (DEV-1528): shown and used as
  // stored, and said once per connection in the log.
  if (stale) {
    $("calState").textContent = "pre-2025 default";
    $("calState").className = "pill warn";
  }
  $("calStale").hidden = !stale;
  $("calStale").textContent = stale ? stale.message : "";
  const loaded = loadedCal.get(calKey(c));
  if (loaded) {
    $("calState").textContent = `loaded from ${loadedCalFile}: not written`;
    $("calState").className = "pill warn";
  }
  fillCalibration(loaded ?? c.inForce);
}

/** The inputs' values, as writeCalibration takes them. */
function calibrationInputs() {
  const read = (id) => [...$(id).querySelectorAll("input")].map((i) => Number(i.value));
  return { offset: read("calOffset"), sensitivity: read("calSensitivity"), alignment: read("calAlignment") };
}

$("selCalSensor").addEventListener("change", () => fillRanges(false));
$("selCalRange").addEventListener("change", renderCalibration);
$("btnCalRevert").addEventListener("click", () => {
  loadedCal.clear();
  loadedDump = null;
  renderDump();
  renderCalibration();
});

function renderDump() {
  $("calDumpState").textContent = loadedDump ? `${loadedDump.name}: ${loadedDump.bytes.length} bytes loaded, not written` : "no dump loaded";
  $("calDumpState").className = "pill" + (loadedDump ? " warn" : "");
  $("btnCalDumpWrite").disabled = loadedDump === null;
}

// Save: every calibration as the card shows it (the one on screen with its edits). Load: a file's
// calibrations replace the sensor's on the card, and nothing is written until Write.
$("btnCalSave").addEventListener("click", () => {
  const s = session;
  if (!s || !calibrations.length) return;
  const shown = chosenCalibration();
  const entries = calibrations.map((c) => {
    const v = c === shown ? calibrationInputs() : (loadedCal.get(calKey(c)) ?? c.inForce);
    return { sensorId: c.sensorId, range: c.range, sensor: c.sensor, offset: [...v.offset], sensitivity: [...v.sensitivity], alignment: [...v.alignment] };
  });
  const name = calibrationFileName(s.identity, s.macAddress, Date.now());
  downloadBlob(name, new Blob([calibrationFileText(entries, s.identity, Date.now())], { type: "application/json" }));
  log.log(`${entries.length} calibrations saved as ${name}, as the card shows them`);
});
$("btnCalLoad").addEventListener("click", () => $("fileCalLoad").click());
$("fileCalLoad").addEventListener("change", async (e) => {
  const file = e.target.files?.[0];
  e.target.value = "";
  if (!file) return;
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (calibrationFileKind(file.name, bytes) === "dump") loadCalibrationDump(file.name, bytes);
  else loadCalibrationFile(file.name, new TextDecoder().decode(bytes));
});

// The sensor's calibration dump, raw, as the library hands it out (C ABI 34): saved as a .bin, and a
// .bin loaded is only held; Write the dump, which asks, is the only way it reaches the sensor.
$("btnCalDumpSave").addEventListener("click", () => {
  const s = session;
  if (!s) return;
  const dump = s.calibrationDump;
  if (!dump || !dump.length) {
    log.warn("the calibration dump was not saved: the sensor's dump has not been read");
    showToast("the sensor's calibration dump has not been read", "warn");
    return;
  }
  const name = calibrationDumpName(s.identity, s.macAddress, Date.now());
  downloadBlob(name, new Blob([dump], { type: "application/octet-stream" }));
  log.log(`the calibration dump saved as ${name} (${dump.length} bytes, as the sensor holds it)`);
});

function loadCalibrationDump(name, bytes) {
  if (!session) return;
  const why = calibrationDumpProblem(bytes);
  if (why !== null) {
    log.error(`${name}: ${why}`);
    showToast(`${name}: ${why}`, "err");
    return;
  }
  loadedDump = { name, bytes };
  renderDump();
  log.log(`${name}: a calibration dump of ${bytes.length} bytes loaded. Nothing is written until Write the dump`);
}
$("btnCalDumpWrite").addEventListener("click", () =>
  step("writing the calibration dump", async (s) => {
    if (!loadedDump) return;
    const { name, bytes } = loadedDump;
    // Bytes from a file reach the sensor only through this question, as a calibration's do.
    const q = `Write the calibration dump loaded from ${name} to the sensor (${bytes.length} bytes: every calibration it holds)?`;
    if (!globalThis.confirm(q)) {
      log.log("the calibration dump was not written: the question was declined");
      return;
    }
    $("calResult").textContent = "writing…";
    $("calResult").className = "pill";
    const r = await s.writeCalibrationDump(bytes);
    $("calResult").textContent = r.complete ? "written" : "not written";
    $("calResult").className = "pill" + (r.complete ? " on" : " warn");
    if (r.complete) {
      log.log(r.message);
      loadedDump = null;
      loadedCal.clear();
      renderDump();
    } else log.warn(r.message);
    takeEdit();
  }),
);

function loadCalibrationFile(name, text) {
  if (!session || !calibrations.length) return;
  const { entries, problem } = parseCalibrationFile(text);
  if (problem !== null) {
    log.error(`${name}: ${problem}`);
    showToast(`${name}: ${problem}`, "err");
    return;
  }
  const next = new Map();
  let skipped = 0;
  for (const e of entries) {
    const c = calibrations.find((x) => x.sensorId === e.sensorId && x.range === e.range);
    if (c) next.set(calKey(c), { offset: e.offset, sensitivity: e.sensitivity, alignment: e.alignment });
    else skipped++;
  }
  if (next.size === 0) {
    log.warn(`${name}: none of its calibrations is for this sensor`);
    showToast(`${name}: none of its calibrations is for this sensor`, "warn");
    return;
  }
  loadedCal.clear();
  for (const [k, v] of next) loadedCal.set(k, v);
  loadedCalFile = name;
  renderCalibration();
  log.log(`${name}: ${next.size} calibration(s) loaded onto the card${skipped ? `, ${skipped} for a sensor or range this sensor does not have left out` : ""}. Nothing is written until Write`);
}
$("btnCalDefaults").addEventListener("click", () => {
  const c = chosenCalibration();
  if (c) fillCalibration(c.defaults);
});
$("btnCalWrite").addEventListener("click", () =>
  step("writing the calibration", async (s) => {
    const c = chosenCalibration();
    if (!c) return;
    const v = calibrationInputs();
    // Values from a file reach the sensor only through this question.
    if (loadedCal.has(calKey(c))) {
      const q = `Write the calibration loaded from ${loadedCalFile} to the sensor, for ${SENSOR_NAMES[c.sensor] ?? c.sensor} at ${c.rangeLabel}?`;
      if (!globalThis.confirm(q)) {
        log.log("the calibration was not written: the question was declined");
        return;
      }
    }
    $("calResult").textContent = "writing…";
    $("calResult").className = "pill";
    const r = await s.writeCalibration(c.sensorId, c.range, v.offset, v.sensitivity, v.alignment);
    $("calResult").textContent = r.complete ? "written" : "not written";
    $("calResult").className = "pill" + (r.complete ? " on" : " warn");
    if (r.complete) {
      log.log(r.message);
      loadedCal.delete(calKey(c));
    } else log.warn(r.message);
    takeEdit();
  }),
);

$("selWindow").addEventListener("change", (e) => plot.setWindow(Number(e.target.value)));
$("selKind").addEventListener("change", (e) => plot.setKind(e.target.value));
// Clear empties the event markers with the samples.
$("btnClearPlots").addEventListener("click", () => {
  plot.clear({ keepOrigin: true });
  markers.plot.clear();
  plot.setMarkers(markers.plot.list);
});

// For a test driving the page (a headless browser, the HIL): what the page shows, as values.
globalThis.capture = {
  /** The page's check: a folder handle kept in IndexedDB and recalled is the same folder, and what the SD tab
   * says about where a download goes. */
  async destinationRoundTrip() {
    const handle = await navigator.storage.getDirectory();
    await rememberDest(handle);
    const back = await recallDest();
    return {
      remembered: back !== null,
      same: back !== null && (await back.isSameEntry(handle)),
      permission: back !== null && back.queryPermission ? await back.queryPermission({ mode: "readwrite" }) : "n/a",
      label: $("sdDestLabel").textContent,
    };
  },
  /** The base: what it said of itself, its slots, the one routed, whether the page's sensor is the
   * docked device it made, and the slot changes' steps in order; null with none. */
  get base() {
    const b = base;
    return b
      ? {
          state: nameOf(State, b.session.state),
          identity: b.session.identity,
          slotCount: b.session.slotCount,
          occupancy: b.session.occupancy,
          active: b.session.activeSlot,
          docked: session !== null && session === b.docked,
          busy: baseBusy,
          steps: [...b.steps],
        }
      : null;
  },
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
  /** The samples after the `since`-th of this stream, as [device timestamp ms, page time ms, accel
   * magnitude or null], from the last 4096 kept; `count` is how many the stream has had, and
   * `lost` how many after `since` were no longer kept. Read as the stream goes, by the HIL. */
  recentSamples(since = 0) {
    const r = stream?.recent;
    if (!r) return { count: 0, lost: 0, samples: [] };
    const from = Math.max(since, r.count - RECENT);
    const samples = [];
    for (let i = from; i < r.count; i++) samples.push(r.ring[i % RECENT]);
    return { count: r.count, lost: from - since, samples };
  },
  get samplingRate() {
    return session?.identity ? session.samplingRate : null;
  },
  get recording() {
    return recorder?.rows ?? null;
  },
  /** How many Shimmer serial ports Chrome allows this page, with no chooser. */
  get allowedClassicPorts() {
    return allowedPorts.length;
  },
  /** What the page holds back and says (DEV-1542): why the clock and the SD log are held, whether
   * a stop is finishing, the stale calibrations found, and the platform advice. */
  get held() {
    return {
      clock: clockHeld(),
      sdLog: sdLogBlocked(),
      sdTransfer: sdTransferBlocked(),
      strip: {
        link: $("stripLink").textContent,
        name: $("stripName").textContent,
        battery: $("stripBatt").textContent,
        activity: $("stripActivity").hidden ? "" : $("stripActivity").textContent,
        reconnect: $("stripReconnect").hidden ? "" : $("stripReconnect").textContent,
        shown: $("connStrip").classList.contains("show"),
      },
      stopping: stopping !== null,
      stale: staleWarning(session) ? 1 : 0,
      staleWarned: staleWarnedFor !== null && staleWarnedFor === session,
      sr: srUnavailableReason(),
      advice,
    };
  },
  /** For a test: a stop this page sent, as the stop buttons begin and acknowledge one. */
  stopForTest() {
    if (!session) return false;
    beginStopping(session);
    stopSent(null);
    return true;
  },
  /** For a test with the recorded sensor: the edit taken as a Shimmer3R with an ECG/EMG/Resp board (SR47),
   * which the recording lacks, so that the ExG picker has something to pick. Nothing is written. */
  useExgBoardForTest() {
    const id = identityOf(session);
    if (!session || !edit || !id) return false;
    editIdentity = { ...id, expansionBoardId: 47, expansionBoardRevision: 8, expansionBoardSpecial: 1 };
    const next = lib.configuration(session.configuration, editIdentity);
    edit.close();
    edit = next;
    editNotes = [];
    renderConfig();
    return true;
  },
  /** For a test: judge SD transfer by this identity (null: the sensor's own), as if another unit. */
  setSdIdentityForTest(identity) {
    identityOverride = identity;
    render();
  },
  /** For a test: the status the sensor last gave, with `overrides`, as if it had said so. */
  setStatusForTest(overrides) {
    if (!session?.status) return false;
    session.status = { ...session.status, ...overrides };
    render();
    return true;
  },
  get busy() {
    return busy;
  },
  /** The automatic reconnect: whether it runs, and the checkbox. For a test with the recorded sensor,
   * `dropLink()` ends the link as a device going out of range would, and `refuseTries(n)` makes the
   * next n tries fail to open. */
  get reconnecting() {
    return reconnect !== null;
  },
  get reconnectBanner() {
    return $("reconnectBanner").hidden ? null : $("reconnectText").textContent;
  },
  dropLink() {
    return currentLink?.sensor?.drop("the link was dropped by the test") ?? false;
  },
  refuseTries(n) {
    mockRefusals = n;
  },
  /** For a test with the recorded sensor: the next USB connects open a port that never answers. */
  silentUsb(on) {
    mockSilentUsb = on;
  },
  dropSdDownloadAfter(bytes) {
    dropSdAfter = bytes;
  },
  get dataRate() {
    return lastDataRate;
  },
  /** The last factory test's result: complete, outcome, suite, verdict, failureMask, report. */
  get factoryTest() {
    return lastFactoryTest;
  },
  get macAddress() {
    return session?.macAddress ?? null;
  },
  /** The device name shown over USB, the unit's own Shimmer name from its configuration. */
  get usbName() {
    return usbName;
  },
  /** The configuration bytes the page holds (the copy taken at connect), and what the last Read from
   * device found: how many bytes differ, null before one. For a test. */
  get heldConfiguration() {
    return session ? Array.from(session.configuration) : null;
  },
  /** The calibration dump the library holds (C ABI 34's Read from sensor replaces it): for a test. */
  get heldCalibrationDump() {
    return session && !overUsb(session) ? Array.from(session.calibrationDump ?? []) : null;
  },
  get configurationRead() {
    return configRead && configRead.session === session ? { differ: configRead.differ } : null;
  },
  /** For a test with the recorded sensor: its next answer to a write that starts with `match` is `reply`. */
  failNextForTest(match, reply) {
    currentLink?.sensor?.failNext(match, reply);
  },
  get bluetoothModule() {
    return btVersion;
  },
  /** The configuration under edit: its sensors on, the bytes it changes, and its problems. */
  get configuration() {
    return edit ? { sensors: edit.sensors.filter((k) => edit.sensorEnabled(k)), changed: changedBytes(), problems: edit.problems } : null;
  },
  /** How many bytes of the edit the firmware's checks changed, at the last Write; null before one. */
  get firmwareChecks() {
    return firmwareChecks;
  },
  /** The event markers and audio view: what each probe said (true, false, or null, not asked yet),
   * whether the markers are on and the last result, the records listed (the newest first), where
   * they are from and how many Save as CSV writes, those the link lost, the markers on the plot, the
   * file opened last (its lines, or why it was not read), and the two statuses as last read. */
  get markers() {
    const v = markers;
    return {
      eventChannel: v.eventChannel,
      audio: v.audio,
      streaming: v.streaming,
      streamResult: v.streamResult,
      list: v.markers.list.map((m) => ({ ...m })),
      source: v.markers.source,
      file: v.markers.file?.name ?? null,
      records: v.markers.records.length,
      lost: v.markers.lost,
      plotted: v.plot.list.map((m) => ({ ...m })),
      opened: v.opened ? { name: v.opened.name, kind: v.opened.kind, refusal: v.opened.refusal, lines: [...v.opened.lines] } : null,
      eventStatus: v.eventStatus,
      audioStatus: v.audioStatus,
    };
  },
  /** A file opened in the event markers and audio view, as if picked: no file dialog can be
   * answered here. */
  openMarkersFile(bytes, name) {
    return openMarkersFile(name, Uint8Array.from(bytes)).refusal;
  },
  /** The calibration shown: its sensor, range, whether it is the sensor's own, and the inputs. */
  get calibration() {
    const c = chosenCalibration();
    return c ? { count: calibrations.length, sensorId: c.sensorId, range: c.range, own: c.own, inputs: calibrationInputs() } : null;
  },
  /** The raw calibration dump: how many bytes the sensor's is, and the file held to write, if any. */
  get calibrationDump() {
    return { sensorBytes: session ? (session.calibrationDump?.length ?? 0) : 0, loaded: loadedDump ? { name: loadedDump.name, bytes: loadedDump.bytes.length } : null, state: $("calDumpState").textContent };
  },
  /** The names: the record read (null before), the fields as typed, each one's preview and problem,
   * and the last result. */
  /** The module's update: the image picked, the result, what it says. */
  get module() {
    return { image: moduleImage?.name ?? null, result: moduleResult, status: $("moduleStatus").textContent, pill: $("modulePill").textContent };
  },
  /** An image to update the module with, as if picked: no file dialog can be answered here. */
  chooseModuleImage(bytes, name = "if820.bin") {
    return takeModuleImage(name, Uint8Array.from(bytes));
  },
  get names() {
    return {
      record: session?.protocol.names ?? null,
      typed: namesTyped(),
      previews: NAME_INPUTS.map(([, id]) => $(`namePreview${id}`).textContent),
      problems: NAME_INPUTS.map(([, id]) => $(`nameProblem${id}`).textContent),
      result: namesResult,
    };
  },
  /** The SD card as read: its free and total KiB, the folder shown and its entries, the ticked; and
   * the last download's files (with the files written beside each data file, where they go with
   * it), those done and those verified, and how many written beside them it left on the card. */
  get sd() {
    const c = sdCard;
    return {
      free: c?.free ?? null,
      at: c?.at ?? null,
      entries: c ? (c.folders.get(c.at) ?? []).map((e) => e.name) : [],
      selected: c ? [...c.selected] : [],
      downloading: sdTransfer !== null,
      run: sdRun
        ? {
            stamp: sdRun.stamp,
            consensys: sdRun.consensys,
            files: sdRun.files.map((f) => f.path),
            done: [...sdRun.done],
            verified: [...sdRun.verified.keys()],
            left: sdRun.left,
          }
        : null,
    };
  },
  /** The clock drift's samples and fitted slope (a fraction; NaN under 3 samples). */
  get drift() {
    const d = drift;
    return d ? { samples: d.samples.length, running: !!d.timer, slope: driftSlope(d.samples.filter((p) => p.fit === d.fit)) } : null;
  },
};

// ---------------------------------------------------------------------------
// A multi-slot dock (Base6, Base15)
// ---------------------------------------------------------------------------

const accessText = (access) => (access === SlotAccess.WITH_SD_CARD ? "with its SD card" : "without its SD card");

function renderBase() {
  const b = base;
  const ready = b !== null && b.session.state === State.READY;
  // The docked device a slot select makes takes the page's one sensor session: none other may hold it.
  const free = session === null || session === b?.docked;
  $("btnBase").disabled = lib === null || b !== null || baseBusy || !globalThis.navigator?.serial;
  $("btnMockBase").disabled = lib === null || b !== null || baseBusy;
  $("btnBaseRelease").disabled = !ready || baseBusy || busy || !free;
  $("btnBaseDisconnect").disabled = b === null || baseBusy;
  $("basePill").textContent = b ? nameOf(State, b.session.state).toLowerCase() : "no base";
  $("basePill").className = "pill" + (ready ? " on" : b?.session.state === State.FAILED ? " err" : "");
  $("baseId").textContent = b?.session.identity ?? "–";
  const active = b?.session.activeSlot ?? null;
  $("baseActive").textContent = !b ? "–" : active ? `slot ${active.slot}, ${accessText(active.access)}` : "none";
  const slots = $("baseSlots");
  const occupancy = b?.session.occupancy ?? [];
  if (slots.childElementCount !== occupancy.length) {
    slots.replaceChildren(
      ...occupancy.map((_, i) => {
        const slot = i + 1;
        const select = (access, label) => {
          const button = el("button", { type: "button", dataset: { slot: String(slot), access: String(access) } }, label);
          button.addEventListener("click", () => selectSlot(slot, Number(button.dataset.access)));
          return button;
        };
        return el(
          "div",
          { className: "base-slot", dataset: { slot: String(slot) } },
          el("b", {}, `Slot ${slot}`),
          el("span", { className: "base-slot-state" }),
          el("div", { className: "row" }, select(SlotAccess.WITHOUT_SD_CARD, "Select"), select(SlotAccess.WITH_SD_CARD, "With SD card")),
        );
      }),
    );
  }
  occupancy.forEach((held, i) => {
    const box = slots.children[i];
    const isActive = active?.slot === i + 1;
    box.classList.toggle("active", isActive);
    box.classList.toggle("empty", !held);
    box.querySelector(".base-slot-state").textContent =
      (held ? "holds a Shimmer" : "empty") + (isActive ? `; routed, ${accessText(active.access)}` : "");
    for (const button of box.querySelectorAll("button")) {
      button.disabled = !ready || !held || baseBusy || busy || !free;
      button.title = held ? "" : "no Shimmer in this slot";
    }
  });
}

function onBaseEvent(e, b) {
  if (b !== base) return;
  if (e.type === EventType.BASE_RESTARTED) log.warn("the base restarted: it routes no slot now");
  else if (e.type === EventType.OCCUPANCY && !baseBusy) log.log(`the base's slots changed: ${slotsHeld(e.occupancy)}`);
  render();
}

function onBaseEnded(reason, b) {
  if (b !== base) return;
  log.error(`the base's session ended: ${reason}`);
  showToast(`The base disconnected: ${reason}`, "err");
  void endBase();
}

const slotsHeld = (occupancy) => {
  const held = occupancy.flatMap((h, i) => (h ? [i + 1] : []));
  return held.length ? `slot(s) ${held.join(", ")} hold a Shimmer` : "no slot holds a Shimmer";
};

/** A base, through the ports Web Serial gives: here its command port; the Shimmer's UART at the
 * first slot select, from that click. */
async function openBase() {
  const port = await requestBasePort();
  log.log("the port chosen as the base's command port (channel B)");
  return {
    link: new UsbSerialLink(port, { name: "base command port", dataTerminalReady: false }),
    pickUart: async () => {
      const uart = await requestBasePort();
      if (uart === port) throw new Error("that is the command port: pick the Shimmer's UART, the base's fourth port (channel D)");
      log.log("the port chosen as the Shimmer's UART (channel D)");
      return (slot) => new UsbSerialLink(uart, { name: `base slot ${slot}, the Shimmer's UART`, dataTerminalReady: false });
    },
  };
}

async function fetchTraces(names) {
  return Promise.all(
    names.map(async (name) => {
      const res = await fetch(`./traces/${name}.trace`);
      if (!res.ok) throw new Error(`traces/${name}.trace: HTTP ${res.status}`);
      return res.text();
    }),
  );
}

/** The recorded base, and the recorded sensor in whichever slot is selected. */
async function openRecordedBase() {
  const [command, uart] = await Promise.all([fetchTraces(MOCK_BASE_TRACES), fetchTraces(MOCK_USB_TRACES)]);
  return {
    link: new TraceSensor(lib, command, { name: "Base6 (recorded)" }),
    pickUart: async () => (slot) => new TraceSensor(lib, uart, { name: `base slot ${slot} (recorded)` }),
  };
}

async function connectBase(open, how) {
  if (base || baseBusy || !lib) return;
  baseBusy = true;
  render();
  let ports;
  try {
    ports = await open();
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    if (/cancel/i.test(message)) log.log("the chooser was cancelled");
    else showToast(`Could not open the base's port: ${message}`, "err");
    baseBusy = false;
    render();
    return;
  }
  const b = { session: null, pickUart: ports.pickUart, uart: null, docked: null, steps: [] };
  b.session = new SmartDockSession(lib, ports.link, { onEvent: onBaseEvent, onEnded: onBaseEnded });
  base = b;
  log.log(`${how}: ${ports.link.name}; identifying the base`);
  try {
    await b.session.start();
    log.log(`base: ${b.session.identity}; ${slotsHeld(b.session.occupancy)}`);
    const r = await b.session.readActiveSlot();
    log.log(`base: ${r.message}`);
  } catch (e) {
    if (b === base) {
      const message = e instanceof Error ? e.message : String(e);
      log.error(`could not connect the base: ${message}`);
      showToast(`Could not connect the base: ${message}. Is it the command port (channel B)?`, "err");
      await endBase();
    }
  } finally {
    baseBusy = false;
    render();
  }
}

/** Selects a slot: the docked device on the Shimmer's UART ends first, since its Shimmer leaves
 * the port; once the slot has settled, its Shimmer is connected as a docked device. */
async function selectSlot(slot, access) {
  const b = base;
  if (!b || baseBusy || busy) return;
  baseBusy = true;
  render();
  try {
    // Picked from this click, before anything is awaited that would end the click's grace.
    b.uart ??= await b.pickUart();
    if (b !== base) return;
    if (session !== null && session === b.docked) await finish();
    if (b !== base) return;
    b.steps.push(`select ${slot} ${accessText(access)}`);
    log.log(`base: selecting slot ${slot} ${accessText(access)}; it settles before its Shimmer is spoken to`);
    const r = await b.session.selectSlot(slot, access);
    if (b !== base) return;
    if (!r.complete) {
      log.error(`base: ${r.message}`);
      showToast(`Slot ${slot} was not selected: ${r.message}`, "err");
      return;
    }
    log.log(`base: ${r.message}`);
    baseBusy = false;
    await connect(() => Promise.resolve(b.uart(slot)), `base slot ${slot}`, true);
    // Nothing else connects meanwhile (connect holds the page busy): a session now is the slot's.
    if (b === base && session !== null) b.docked = session;
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    if (/cancel/i.test(message)) log.log("the chooser was cancelled");
    else {
      log.error(`selecting slot ${slot} failed: ${message}`);
      showToast(`Selecting slot ${slot} failed: ${message}`, "err");
    }
  } finally {
    baseBusy = false;
    render();
  }
}

/** Routes no slot: the docked device ends first. */
async function releaseSlots() {
  const b = base;
  if (!b || baseBusy || busy) return;
  baseBusy = true;
  render();
  try {
    if (session !== null && session === b.docked) await finish();
    b.steps.push("release all");
    const r = await b.session.disconnectAllSlots();
    if (r.complete) log.log(`base: ${r.message}`);
    else showToast(`The slots were not released: ${r.message}`, "err");
  } catch (e) {
    log.error(`releasing the slots failed: ${e instanceof Error ? e.message : e}`);
  } finally {
    baseBusy = false;
    render();
  }
}

/** The base is done with: its docked device ends, then its command port. */
async function endBase() {
  const b = base;
  if (!b) return;
  base = null;
  if (session !== null && session === b.docked) await finish();
  render();
  await b.session.close();
  render();
}

$("btnBase").addEventListener("click", () => connectBase(openBase, "base"));
$("btnMockBase").addEventListener("click", () => connectBase(openRecordedBase, "recorded base"));
$("btnBaseRelease").addEventListener("click", () => releaseSlots());
$("btnBaseDisconnect").addEventListener("click", async () => {
  log.log("the base disconnected");
  await endBase();
});

// ---------------------------------------------------------------------------
// The SR number: the board's identity, programmed at the factory (DEV-1493, DEV-1542)
// ---------------------------------------------------------------------------

/** Offered only on `?factory=1`: a wrong number changes how the firmware drives the board. */
const factoryMode = params.get("factory") === "1";
$("srCard").hidden = !factoryMode;

const srText = (id) => (id ? `SR${id.expansionBoardId}-${id.expansionBoardRevision}-${id.expansionBoardSpecial}` : "–");

/** Why the number cannot be programmed now: the firmware refuses the write while the sensor senses. */
function srUnavailableReason() {
  const s = session;
  if (!factoryMode || !s?.identity || overUsb(s)) return null;
  if (s.state === State.STREAMING || s.status?.sdLogging === true) {
    return "The sensor is sensing, and the firmware refuses the write while it is. Stop the stream or the log first.";
  }
  return null;
}

/** The boards the library offers for this hardware, and what the sensor holds now. */
function renderSr() {
  const s = session;
  const select = $("selSrBoard");
  select.replaceChildren();
  if (s?.identity) for (const b of s.srBoards()) select.append(new Option(b.label, String(b.id)));
  $("srCurrent").textContent = s?.identity ? srText(identityOf(s)) : "–";
  srFromSensor();
}

/** Fills the form with the sensor's own number. */
function srFromSensor() {
  const id = session?.identity ? identityOf(session) : null;
  if (!id) return;
  const select = $("selSrBoard");
  if (![...select.options].some((o) => o.value === String(id.expansionBoardId))) {
    select.append(new Option(`SR${id.expansionBoardId}`, String(id.expansionBoardId)));
  }
  select.value = String(id.expansionBoardId);
  $("inSrId").value = String(id.expansionBoardId);
  $("inSrRev").value = String(id.expansionBoardRevision);
  $("inSrSpecial").value = String(id.expansionBoardSpecial);
}

$("selSrBoard").addEventListener("change", () => ($("inSrId").value = $("selSrBoard").value));
$("inSrId").addEventListener("change", () => {
  const select = $("selSrBoard");
  if ([...select.options].some((o) => o.value === $("inSrId").value)) select.value = $("inSrId").value;
});
$("btnSrFromSensor").addEventListener("click", srFromSensor);
$("btnSrWrite").addEventListener("click", () =>
  step("programming the SR number", async (s) => {
    const [id, rev, special] = [$("inSrId"), $("inSrRev"), $("inSrSpecial")].map((i) => Number(i.value));
    const was = srText(identityOf(s));
    const next = `SR${id}-${rev}-${special}`;
    if (
      !globalThis.confirm(
        `Program ${next} on this sensor, which has ${was}?\n\nA wrong number changes how the firmware drives the board. ` +
          "It writes the board's whole identity page and reads it back; restart the sensor afterwards.",
      )
    ) {
      log.log("the SR number was not programmed: declined");
      return;
    }
    $("srResult").textContent = "writing…";
    $("srResult").className = "pill";
    const r = await s.writeExpansionBoard(id, rev, special);
    $("srResult").textContent = r.complete ? "written, read back" : "not written";
    $("srResult").className = "pill" + (r.complete ? " on" : " warn");
    if (r.complete) log.log(`${r.message}: the sensor now has ${srText(identityOf(s))}; restart it, as it chooses its sensors at start`);
    else log.warn(r.message);
    $("srCurrent").textContent = srText(identityOf(s));
  }),
);

// ---------------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------------

try {
  $("chkAutoReconnect").checked = localStorage.getItem(AUTO_RECONNECT_KEY) !== "off";
} catch {
  // The default, on.
}
$("chkAutoReconnect").addEventListener("change", (e) => {
  try {
    localStorage.setItem(AUTO_RECONNECT_KEY, e.target.checked ? "on" : "off");
  } catch {
    // Kept for this page only.
  }
});
$("btnReconnectCancel").addEventListener("click", () => cancelReconnect());
try {
  $("selCsvLayout").value = parseCsvLayout(localStorage.getItem(CSV_LAYOUT_KEY));
} catch {
  // The default, as shimmer-capture-web.
}
$("selCsvLayout").addEventListener("change", () => {
  try {
    localStorage.setItem(CSV_LAYOUT_KEY, csvLayout());
  } catch {
    // Kept for this page only.
  }
});

if (params.get("mock") === "1") $("btnMock").hidden = $("btnMockUsb").hidden = $("btnMockBase").hidden = false;
await refreshAllowedPorts();
// What the browser cannot reach, or reaches only after a step easy to miss (iOS, Android's pairing).
$("btnBle").title = advice.ble ?? "";
$("btnClassic").title = advice.classic ?? "";
$("btnUsb").title = advice.usb ?? "";
const adviceText = [...new Set([advice.ble, advice.classic, advice.usb].filter(Boolean))].join(" ");
const mockNote = params.get("mock") === "1" ? " The recorded sensor still works." : " Add ?mock=1 for a recorded sensor.";
if (!support.webBluetooth && !support.webSerial) {
  $("banner").className = "banner warn";
  $("banner").textContent =
    `This browser has neither Web Bluetooth nor Web Serial, so it cannot reach a sensor. ${adviceText}${mockNote}`;
} else if (adviceText) {
  $("banner").className = "banner";
  $("banner").textContent = adviceText;
}
render();
try {
  lib = await loadWasm(fetch(WASM_URL));
  $("libPill").textContent = `shimmer-host-core ${lib.version}`;
  $("libPill").className = "pill on";
  log.log(`library loaded: shimmer-host-core ${lib.version}, C ABI ${lib.abiVersion}`);
} catch (e) {
  $("libPill").textContent = "library not loaded";
  $("libPill").className = "pill err";
  $("banner").className = "banner err";
  $("banner").textContent = `The library did not load (${e instanceof Error ? e.message : e}). Build it first; see README.md.`;
}
render();
