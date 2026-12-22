/**
 * The rules Shimmer Capture applies to what it tells the person (DEV-1542, src/capture.ts): why the
 * clock is held, why SD logging would not start, the stale KXTC9 calibration, the platform advice,
 * the battery's text and the messages for a failed Apply or recording. Pure functions, no sensor;
 * the stale default is also checked against the calibrations the recorded Shimmer3R reports.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  STALE_LN_ACCEL_DEFAULT,
  STOP_FINISHING_REASON,
  applyStoppedText,
  batteryText,
  calibrationDumpName,
  calibrationDumpProblem,
  calibrationFileKind,
  calibrationFileName,
  calibrationFileText,
  cardCalibrationFileName,
  cardCalibrationFileNameProblem,
  cardCalibrationFileText,
  parseCalibrationFile,
  parseCsvLayout,
  platformOf,
  recordingColumns,
  recordingHeader,
  recordingLayout,
  recordingLayoutCaptureWeb,
  StreamFigures,
  recordingRow,
  calibrationSummary,
  clockSetHeldReason,
  configurationImageName,
  configurationImageProblem,
  hexRows,
  readBackVerdict,
  staleLnAccelWarning,
  platformSupport,
  recordingFailedText,
  GATED_SETTINGS,
  heldSensors,
  sensorGroups,
  streamClockText,
  sdDownloadStoppedText,
  sdLinkLost,
  sdTransferRefusal,
  sdLogBlockedReason,
  transportAdvice,
  SILENT_DOCK_PORT_HINT,
  isSilentDockPort,
} from "../src/capture.ts";
import { TraceSensor } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { Format, TimelineSource, type Channel, type Timeline } from "../src/logandstream/types.ts";
import { Configuration, ShimmerSession, type Calibration, type DeviceStatus } from "../src/logandstream.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");

const status = (over: Partial<DeviceStatus> = {}): DeviceStatus => ({
  docked: false,
  sensing: false,
  rtcSet: true,
  sdLogging: false,
  streaming: false,
  sdPresent: true,
  sdError: false,
  redLedOn: false,
  usbPluggedIn: false,
  audioRecording: null,
  audioFault: null,
  ...over,
});

test("the clock is held while the sensor streams or logs, and while a stop finishes", () => {
  assert.equal(clockSetHeldReason(false, false, false), null);
  assert.equal(clockSetHeldReason(false, false, true), STOP_FINISHING_REASON);
  assert.match(clockSetHeldReason(true, false, false)!, /^Stop the stream first, or set the clock before you start\./);
  // The case DEV-1542 found open: logging on its own, which the streaming gate did not hold.
  assert.match(clockSetHeldReason(false, true, false)!, /^Stop SD logging first, or set the clock before you start\./);
  assert.match(clockSetHeldReason(true, true, false)!, /^Stop the stream and SD logging first/);
  assert.match(clockSetHeldReason(false, true, true)!, /SD logging/, "sensing wins over a stop that is finishing");
});

test("SD logging's blockers, in the order the firmware checks them, and nothing inferred", () => {
  assert.equal(sdLogBlockedReason(null, null), null, "no status read: nothing known");
  assert.equal(sdLogBlockedReason(status(), false), null);
  assert.match(sdLogBlockedReason(status({ docked: true }), false)!, /docked/);
  assert.match(sdLogBlockedReason(status({ usbPluggedIn: true }), false)!, /USB power/);
  assert.equal(sdLogBlockedReason(status({ usbPluggedIn: null }), false), null, "a firmware that does not say is not blamed");
  assert.match(sdLogBlockedReason(status({ sdPresent: false }), false)!, /no SD card/);
  assert.match(sdLogBlockedReason(status({ sdError: true }), false)!, /SD file error/);
  assert.match(sdLogBlockedReason(status(), true)!, /turned off in the sensor's configuration/);
  assert.match(sdLogBlockedReason(status({ docked: true, sdPresent: false }), true)!, /docked/, "the first reason only");
});

const calibration = (over: Partial<Calibration> & { inForce?: Partial<Calibration["inForce"]> }): Calibration => ({
  sensorId: 2,
  range: 0,
  sensor: "accel_ln",
  rangeLabel: "+/- 2g",
  own: true,
  source: 3,
  calibratedAtMs: 0,
  defaults: { offset: [2047, 2047, 2047], sensitivity: [83, 83, 83], alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1] },
  ...over,
  inForce: {
    offset: [2253, 2253, 2253],
    sensitivity: [92, 92, 92],
    alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1],
    ...over.inForce,
  } as Calibration["inForce"],
});

test("the pre-2025 KXTC9 default is the library's warning, found by its key", () => {
  const stale = { key: STALE_LN_ACCEL_DEFAULT, message: "the library's words" };
  assert.equal(staleLnAccelWarning([{ key: "another", message: "" }, stale]), stale);
  assert.equal(staleLnAccelWarning([{ key: "another", message: "" }]), null);
  assert.equal(staleLnAccelWarning([]), null);
  assert.equal(staleLnAccelWarning(undefined), null);
});

test("the calibration summary names each group the stream carries, whose calibration it is, and the stale default", () => {
  const gyro = calibration({ sensor: "gyro", rangeLabel: "+/- 500dps", own: true, source: 3 });
  const ln = calibration({ rangeLabel: "+/- 2g", own: false, source: 0 });
  const wr = calibration({ sensor: "accel_wr", rangeLabel: "+/- 4g", own: false, source: 3 });
  const names = ["Timestamp", "Gyro_X", "Gyro_Y", "Gyro_Z", "Accel_LN_X", "Mag_X"];
  assert.equal(
    calibrationSummary([gyro, ln, wr], names, []),
    "calibration: gyroscope +/- 500dps (the device's own) · low-noise accelerometer +/- 2g (the part's defaults)",
    "only the groups the stream carries; the wide-range one is not in it",
  );
  assert.match(calibrationSummary([wr], [...names, "Accel_WR_X"], [])!, /the device's own for some parts, defaults for the rest/);
  const lnOwn = calibration({ rangeLabel: "+/- 2g", own: true, source: 3 });
  assert.match(calibrationSummary([lnOwn], names, [{ key: STALE_LN_ACCEL_DEFAULT, message: "" }])!, /pre-2025 default, reads about 17 % high/, "the library's warning, on the record it is about");
  assert.doesNotMatch(calibrationSummary([lnOwn], names, [])!, /pre-2025/, "no warning, no mark: the library decides");
  assert.doesNotMatch(calibrationSummary([ln], names, [{ key: STALE_LN_ACCEL_DEFAULT, message: "" }])!, /pre-2025/, "the defaults in force are not the stale record");
  const g250 = calibration({ sensor: "gyro", rangeLabel: "+/- 250dps", range: 1, own: true, source: 3 });
  const g500 = calibration({ sensor: "gyro", rangeLabel: "+/- 500dps", range: 2, own: true, source: 3 });
  assert.equal(
    calibrationSummary([g250, g500], names, [], (sensor) => (sensor === "gyro" ? 2 : null)),
    "calibration: gyroscope +/- 500dps (the device's own)",
    "one entry per group: the range in use",
  );
  assert.equal(calibrationSummary([g250, g500], names, []), "calibration: gyroscope +/- 250dps (the device's own)", "range in use unknown: the first");
  assert.equal(calibrationSummary([gyro], ["Timestamp", "Batt_Percentage"], []), null, "no inertial channel, no line");
  assert.equal(calibrationSummary([calibration({ sensor: "mag", rangeLabel: "+/- 1.3Ga" })], ["Mag_Alt_X"], []), null, "Mag_Alt is the second magnetometer, not this one");
});

test("the library warns of the recorded Shimmer3's stale default, and not of the Shimmer3R's", async () => {
  for (const [name, stale] of [["shimmer3r_session", false], ["shimmer3_session", true]] as const) {
    const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace(name)]));
    try {
      await s.start();
      assert.ok(s.calibrations.length > 0, name);
      assert.equal(staleLnAccelWarning(s.calibrationWarnings) !== null, stale, name);
    } finally {
      await s.close();
    }
  }
});

test("platform advice: iOS, Android's pairing, a browser without the API, and nothing where nothing is needed", () => {
  const chromeDesktop = platformSupport("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/130", 0, true, true);
  for (const need of ["ble", "classic", "usb"] as const) assert.equal(transportAdvice(chromeDesktop, need), null, need);

  const iphone = platformSupport("Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) Safari/605", 5, false, false);
  assert.equal(iphone.isIOS, true);
  assert.match(transportAdvice(iphone, "ble")!, /Bluefy or WebBLE/);
  assert.match(transportAdvice(iphone, "classic")!, /cannot be reached from iOS at all.*only Classic Bluetooth cannot be used/s);
  assert.match(transportAdvice(iphone, "usb")!, /Web Serial is not available on iOS/);
  const ipadOs = platformSupport("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) Safari/605", 5, false, false);
  assert.equal(ipadOs.isIOS, true, "iPadOS says Macintosh, with touch");
  assert.equal(platformSupport("Mozilla/5.0 (Macintosh; Intel Mac OS X) Chrome/130", 0, true, true).isIOS, false);
  // Inside Bluefy, Web Bluetooth is there: no advice to install what is running.
  const bluefy = platformSupport("Mozilla/5.0 (iPhone) Bluefy", 5, true, false);
  assert.doesNotMatch(transportAdvice(bluefy, "classic")!, /with Bluefy or WebBLE/);
  assert.equal(transportAdvice(bluefy, "ble"), null);

  const android = platformSupport("Mozilla/5.0 (Linux; Android 14) Chrome/138", 5, true, true);
  assert.match(transportAdvice(android, "classic")!, /Pair the sensor in Android Settings.*BLE radio/s);
  assert.match(transportAdvice(android, "usb")!, /paired Bluetooth devices only/);
  assert.equal(transportAdvice(android, "ble"), null);

  const firefox = platformSupport("Mozilla/5.0 (Windows NT 10.0) Firefox/130", 0, false, false);
  assert.match(transportAdvice(firefox, "ble")!, /Use Chrome or Edge/);
  assert.match(transportAdvice(firefox, "classic")!, /Chrome 138 or later on Android/);
  assert.match(transportAdvice(firefox, "usb")!, /USB connection cannot be used/);
});

test("the battery as volts and percent, with the charger", () => {
  assert.equal(batteryText({ volts: 3.947, percent: 71.6, chargerStatus: 0 }), "3.95 V, 72 %");
  assert.equal(batteryText({ volts: 4.1, percent: 90, chargerStatus: 0x80 }), "4.10 V, 90 %, charging");
  assert.equal(batteryText({ volts: 4.2, percent: 100, chargerStatus: 0x40 }), "4.20 V, 100 %, fully charged");
  assert.equal(batteryText({ volts: 5.0, percent: -1, chargerStatus: 0 }), "5.00 V, not a battery");
});

test("what a failed Apply and a failed recording say", () => {
  const apply = applyStoppedText(2, 3, "the ExG registers were not written");
  assert.match(apply, /^Apply stopped at step 2 of 3: the ExG registers were not written\./);
  assert.match(apply, /may disagree/);
  assert.match(apply, /Connect again to read the sensor's own/);
  assert.match(recordingFailedText("Shimmer3R_2F31_x.csv", "disk full"), /Shimmer3R_2F31_x\.csv is INCOMPLETE.*disk full.*rows after the failure were lost/);
});

test("an SD download that the link ended names the file and the unit's habit of dropping the link", () => {
  const lost = sdDownloadStoppedText("data/T/S/000", 1536, 3000, "SD download of data/T/S/000: not finished; the link was lost", true);
  assert.match(lost, /^SD download stopped at data\/T\/S\/000 \(1.5 KB of 2.9 KB held\): the link ended while reading it/);
  assert.match(lost, /damaged card or file/);
  assert.match(lost, /Resume carries on/);
  // The message alone says it too, with no session flag.
  assert.match(sdDownloadStoppedText("a", 0, 10, "not finished; the link was lost", false), /the link ended while reading it/);
  assert.equal(sdLinkLost("not finished; the link was lost"), true);
  // An abort is not the unit's doing.
  const aborted = sdDownloadStoppedText("a", 5, 10, "SD download of a: aborted", false);
  assert.doesNotMatch(aborted, /the link ended while reading it/);
  assert.match(aborted, /aborted$/);
});

test("the SD refusal reads as shimmer-capture-web's, one sentence per cause", () => {
  assert.match(sdTransferRefusal(3, { major: 1, minor: 1, internal: 3 })!, /^Wireless transfer of SD-logged files is only supported on Shimmer3R\. Dock this Shimmer3 and import the card with Consensys instead\.$/);
  assert.match(sdTransferRefusal(null, null)!, /did not report its hardware version.*v1\.01\.011 or later\. Reconnect to ask again\.$/);
  assert.equal(sdTransferRefusal(7, null), "This sensor reports hardware version 7, and only a Shimmer3R serves SD file transfer.");
  assert.match(sdTransferRefusal(10, null)!, /did not report its firmware version/);
  assert.equal(sdTransferRefusal(10, { major: 1, minor: 1, internal: 8 }), "LogAndStream v1.01.008 does not serve SD file transfer. It needs LogAndStream v1.01.011 or later.");
  for (const internal of [9, 10]) {
    assert.match(sdTransferRefusal(10, { major: 1, minor: 1, internal })!, /cannot transfer SD files intact.*corrupt every block they send\.$/);
  }
  assert.equal(sdTransferRefusal(10, { major: 1, minor: 1, internal: 11 }), null);
  assert.equal(sdTransferRefusal(10, { major: 1, minor: 2, internal: 0 }), null);
});

test("the SD refusal agrees with the library: a Shimmer3 is refused by both, the recorded Shimmer3R by neither", async () => {
  const three = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3_session")]));
  try {
    await three.start();
    const id = three.deviceIdentity!;
    assert.equal(id.hardwareVersion, 3);
    const r = await three.sdFreeSpace();
    assert.equal(r.complete, false);
    assert.match(r.message, /a Shimmer3 has no SD file transfer/);
    assert.notEqual(sdTransferRefusal(id.hardwareVersion, { major: id.firmwareMajor, minor: id.firmwareMinor, internal: id.firmwareInternal }), null);
  } finally {
    await three.close();
  }
  const r3 = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  try {
    await r3.start();
    const id = r3.deviceIdentity!;
    assert.equal(sdTransferRefusal(id.hardwareVersion, { major: id.firmwareMajor, minor: id.firmwareMinor, internal: id.firmwareInternal }), null);
  } finally {
    await r3.close();
  }
});

test("the configuration image as a hex view: rows of 16, the changed bytes marked, unset bytes dim", () => {
  const image = Uint8Array.from({ length: 35 }, (_, i) => (i === 3 ? 0xab : i === 20 ? 0xff : i === 34 ? 7 : 0));
  const device = image.slice();
  device[3] = 0xaa;
  const rows = hexRows(image, device);
  assert.deepEqual(rows.map((r) => [r.address, r.bytes.length]), [["0000", 16], ["0010", 16], ["0020", 3]]);
  assert.deepEqual(rows[0]!.bytes[3], { at: 3, hex: "ab", changed: true, blank: false });
  assert.equal(rows[1]!.bytes[4]!.blank, true, "0xFF is unset");
  assert.equal(rows[0]!.bytes[0]!.blank, true, "0x00 is unset");
  assert.equal(rows[2]!.bytes[2]!.hex, "07");
  assert.equal(rows.flatMap((r) => r.bytes).filter((b) => b.changed).length, 1);
  assert.equal(hexRows(image).flatMap((r) => r.bytes).filter((b) => b.changed).length, 0, "with no device image, nothing is marked");
  assert.deepEqual(hexRows(new Uint8Array(0)), []);
  assert.equal(hexRows(new Uint8Array(256))[15]!.address, "00F0", "addresses are upper case, four digits");
});

test("a configuration image's file name and the lengths that fit", () => {
  const ms = new Date(2026, 10, 26, 14, 25, 1).getTime();
  assert.equal(configurationImageName("Shimmer3R GSR+, LogAndStream v1.01.026", "E747AA7D2F31", ms), "Shimmer3R_2F31_config_20261126_142501.bin");
  assert.equal(configurationImageName("Shimmer3, x", null, ms), "Shimmer3_0000_config_20261126_142501.bin");
  assert.equal(configurationImageProblem(384, 384), null);
  assert.equal(
    configurationImageProblem(10, 384),
    "this file holds 10 byte(s), and this sensor's configuration is 384: it is not a configuration image for this sensor",
  );
});

// What the library says the firmware rewrites (C ABI 34), as a Shimmer3R and a Shimmer3 give it.
const REWRITTEN = [
  { start: 224, length: 6, mask: 0xff },
  { start: 230, length: 1, mask: 0x01 },
];

test("the read-back is verified apart from the bytes the firmware rewrites, and nothing else", () => {
  const written = new Uint8Array(384).fill(1);
  const back = written.slice();
  assert.equal(readBackVerdict(written, back, REWRITTEN).tone, "ok");
  // The MAC (224 to 229) and the configuration-file flag (230, bit 0) are the firmware's.
  for (const at of [224, 227, 229]) back[at] = 0x55;
  back[230] = 0;
  const ok = readBackVerdict(written, back, REWRITTEN);
  assert.equal(ok.tone, "ok");
  assert.deepEqual(ok.differing, []);
  assert.ok(ok.text.startsWith("Verified: "));
  // Any other byte is a difference, and the first is named; so is another bit of byte 230.
  back[231] = 9;
  back[40] = 2;
  const bad = readBackVerdict(written, back, REWRITTEN);
  assert.equal(bad.tone, "err");
  assert.deepEqual(bad.differing, [40, 231]);
  assert.ok(bad.text.startsWith("2 bytes read back differently from what was written (first at offset 40, 0x28)"));
  const bit = written.slice();
  bit[230] = 0x03;
  assert.deepEqual(readBackVerdict(written, bit, REWRITTEN).differing, [230]);
  // With no ranges given every byte must match.
  assert.deepEqual(readBackVerdict(written, written.map((v, i) => (i === 224 ? 0 : v)), []).differing, [224]);
  assert.equal(readBackVerdict(written, new Uint8Array(383), REWRITTEN).tone, "err");
  assert.ok(readBackVerdict(written, new Uint8Array(383), REWRITTEN).text.includes("383 byte(s)"));
  const one = written.slice();
  one[0] = 0;
  assert.ok(readBackVerdict(written, one, REWRITTEN).text.startsWith("1 byte read back differently"));
});

test("the library lists the bytes the firmware rewrites, and the app's read-back uses them", async () => {
  for (const name of ["shimmer3r_session", "shimmer3_session"]) {
    const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace(name)]));
    try {
      assert.deepEqual(s.configRewrittenRanges, []);
      await s.start();
      assert.deepEqual(s.configRewrittenRanges, REWRITTEN, name);
    } finally {
      await s.close();
    }
  }
});

test("the calibration dump: handed out as the sensor holds it, and a .bin of it is checked before it is held", async () => {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  try {
    assert.equal(s.calibrationDump, null, "none before the handshake");
    await s.start();
    const dump = s.calibrationDump!;
    assert.ok(dump.length > 2);
    assert.equal(dump[0]! | (dump[1]! << 8), dump.length - 2, "its first two bytes give its length");
    assert.equal(calibrationDumpProblem(dump), null);
    assert.equal(calibrationFileKind("x.bin", dump), "dump");
  } finally {
    await s.close();
  }
  assert.equal(calibrationDumpName("Shimmer3R, x", "E747AA7D2F31", new Date(2026, 10, 26, 14, 25, 1).getTime()), "Shimmer3R_2F31_calibration_dump_20261126_142501.bin");
  assert.match(calibrationDumpProblem(new Uint8Array(0))!, /empty/);
  assert.match(calibrationDumpProblem(new Uint8Array([1, 0]))!, /too few/);
  assert.match(calibrationDumpProblem(new Uint8Array([7, 0, 1, 2, 3, 4, 5, 6, 7]))!, /too few/);
  assert.match(calibrationDumpProblem(new Uint8Array(1025))!, /at most 1024/);
  assert.match(calibrationDumpProblem(new Uint8Array([15, 0, 1, 2, 3, 4, 5, 6, 7, 8]))!, /first two bytes say 17 byte\(s\) and it holds 10/);
  const json = new TextEncoder().encode('  {"format":"x"}');
  assert.equal(calibrationFileKind("calibration.json", json), "json");
  assert.equal(calibrationFileKind("noext", json), "json");
  assert.equal(calibrationFileKind("noext", new Uint8Array([0x0a, 0x00, 1])), "dump");
  assert.equal(calibrationFileKind("DUMP.BIN", json), "dump");
});

test("on the recorded Shimmer3R, an edited configuration written and read back verifies", async () => {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  try {
    await s.start();
    const edit = s.editConfiguration()!;
    assert.equal(readBackVerdict(edit.bytes, s.configuration, s.configRewrittenRanges).tone, "ok");
    assert.equal(edit.bytes.length, s.configuration.length);
    // A file of the device's own length loads through the library as an image of its own.
    const again = Configuration.fromBytes(lib, edit.bytes, s.deviceIdentity!);
    assert.deepEqual([...again.bytes], [...edit.bytes]);
    again.close();
    edit.close();
  } finally {
    await s.close();
  }
});

test("a calibration file: written, read back whole, and each way a file is not one refused with why", async () => {
  const entries = [
    { sensorId: 38, range: 2, sensor: "gyro", offset: [1, -2, 3.5], sensitivity: [114, 114.5, 115], alignment: [0, -1, 0, -1, 0, 0, 0, 0, -1] },
    { sensorId: 30, range: 0, sensor: "accel_ln", offset: [2047, 2047, 2047], sensitivity: [83, 83, 83], alignment: [1, 0, 0, 0, 1, 0, 0, 0, 1] },
  ];
  const text = calibrationFileText(entries, "Shimmer3R GSR+", Date.UTC(2026, 10, 26, 14, 25, 1));
  assert.match(text, /"format": "shimmer-capture-calibration"/);
  assert.match(text, /"savedAt": "2026-11-26T14:25:01.000Z"/);
  const back = parseCalibrationFile(text);
  assert.equal(back.problem, null);
  assert.deepEqual(back.entries, entries);
  assert.equal(calibrationFileName("Shimmer3R, x", "E747AA7D2F31", new Date(2026, 10, 26, 14, 25, 1).getTime()), "Shimmer3R_2F31_calibration_20261126_142501.json");
  const refused = (t: string) => parseCalibrationFile(t).problem;
  assert.match(refused("not json")!, /not JSON; a calibration dump .bin is loaded as a dump/);
  assert.match(refused("{}")!, /not a calibration file saved by this page/);
  assert.match(refused('{"format":"shimmer-capture-calibration","version":2,"calibrations":[]}')!, /version 2/);
  assert.match(refused('{"format":"shimmer-capture-calibration","version":1}')!, /no list/);
  const one = (patch: object) => JSON.stringify({ format: "shimmer-capture-calibration", version: 1, calibrations: [{ ...entries[0], ...patch }] });
  assert.match(refused(one({ offset: [1, 2] }))!, /calibration 1 is not/);
  assert.match(refused(one({ alignment: [1, 2, 3, 4, 5, 6, 7, 8, "9"] }))!, /calibration 1 is not/);
  assert.match(refused(one({ sensorId: 1.5 }))!, /calibration 1 is not/);
  assert.match(refused(one({ sensitivity: [1, null, 3] }))!, /calibration 1 is not/);
  // The values are the library's own shape: the recorded Shimmer3R's calibrations go through a file unchanged.
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  try {
    await s.start();
    const own = s.calibrations.map((c) => ({ sensorId: c.sensorId, range: c.range, sensor: c.sensor, ...c.inForce }));
    const parsed = parseCalibrationFile(calibrationFileText(own, s.identity, 0));
    assert.equal(parsed.problem, null);
    assert.equal(parsed.entries.length, s.calibrations.length);
    assert.deepEqual(parsed.entries.map((e) => [e.offset, e.sensitivity, e.alignment]), s.calibrations.map((c) => [[...c.inForce.offset], [...c.inForce.sensitivity], [...c.inForce.alignment]]));
  } finally {
    await s.close();
  }
});

test("the stream clock line says what the library places the axis on", () => {
  const timeline = (source: Timeline["source"], uncertaintyMs = NaN): Timeline => ({ source, firstSampleMs: 0, uncertaintyMs, recoveredWraps: 0, wrapMarginMs: NaN, skewMs: NaN });
  const host = streamClockText(timeline(TimelineSource.HOST), true);
  assert.match(host, /^stream clock: this host's clock, set from the first packet received/);
  assert.match(host, /real-world clock has not been read/);
  const exact = streamClockText(timeline(TimelineSource.EXACT, 0), true);
  assert.match(exact, /^stream clock: the sensor's own real-time clock, read before the stream and aligned to its packet counter \(exact to the tick\)$/);
  const estimated = streamClockText(timeline(TimelineSource.ESTIMATED, 20), true);
  assert.match(estimated, /taken forward \(within ±20 ms\)$/);
  assert.match(streamClockText(null, false), /^stream clock: not anchored on the sensor's clock/);
  assert.match(streamClockText(null, true), /^stream clock: not anchored on the sensor's clock/);
});

test("the recorded Shimmer3R's stream carries the plot time the line describes", async () => {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  try {
    await s.start();
    assert.ok(s.channels.some((c) => c.name === "System_Timestamp_Plot"));
  } finally {
    await s.close();
  }
});

test("held sensors: each the device lacks has the library's reason, and none the device offers is held", async () => {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  try {
    await s.start();
    const c = s.editConfiguration()!;
    const held = heldSensors(c.sensors);
    assert.ok(held.some((g) => g.id === "exg" && g.keys.includes("ecg")), "a GSR+ board has no ExG");
    for (const g of held) {
      for (const key of g.keys) assert.ok(c.sensorUnavailable(key) !== null, `${key} is held for a reason`);
    }
    for (const key of c.sensors) assert.equal(c.sensorUnavailable(key), null, `${key} is offered`);
    assert.equal(heldSensors(["ecg"]).find((g) => g.id === "exg")!.keys.includes("ecg"), false);
    // The settings a form shows held: the TCXO always; the others as the library says.
    for (const g of GATED_SETTINGS) {
      assert.equal(c.settingGate(g.key) === null, g.key !== "tcxo" && c.settings.some((st) => st.key === g.key), g.key);
    }
    c.close();
  } finally {
    await s.close();
  }
});

test("sensors in groups: the device's own, in order, none left out, an empty group not shown", async () => {
  const recorded = "accel_ln,gyro,mag,accel_wr,pressure,battery,ext_exp_adc_a7,ext_exp_adc_a6,ext_exp_adc_a15,int_exp_adc_a12,int_exp_adc_a13,gsr,ppg".split(",");
  const groups = sensorGroups(recorded);
  assert.deepEqual(groups.map((g) => g.id), ["inertial", "environment", "bio", "external", "internal"]);
  assert.deepEqual(groups[0]!.keys, ["accel_ln", "accel_wr", "gyro", "mag"]);
  assert.deepEqual(groups.flatMap((g) => g.keys).sort(), [...recorded].sort(), "every sensor once");
  const odd = sensorGroups(["gyro", "a_sensor_from_a_later_library"]);
  assert.deepEqual(odd.map((g) => [g.id, g.keys.join()]), [["inertial", "gyro"], ["other", "a_sensor_from_a_later_library"]]);
  assert.deepEqual(sensorGroups([]), []);
  // The page's list is the library's: the recorded Shimmer3R's sensors are exactly these.
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  try {
    await s.start();
    const c = s.editConfiguration()!;
    assert.deepEqual([...c.sensors].sort(), [...recorded].sort());
    assert.deepEqual(sensorGroups(c.sensors).flatMap((g) => g.keys).sort(), [...c.sensors].sort());
    c.close();
  } finally {
    await s.close();
  }
});

// --- The recording in shimmer-capture-web's layout (DEV-1542, row 18) -----------------------------

// The header of a real recording of a Shimmer3R's gyroscope, made by shimmer-capture-web (1,026 rows).
const OLD_PAGE_GYRO_HEADER =
  "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,Timestamp_Unix_CAL,GYRO_X_RAW,GYRO_Y_RAW,GYRO_Z_RAW,GYRO_X_CAL,GYRO_Y_CAL,GYRO_Z_CAL\r\n" +
  "ms,ticks,ms,ms,no_units,no_units,no_units,deg/s,deg/s,deg/s\r\n";

const channel = (name: string, format: Format, units: string): Channel => ({ name, format, units });

test("capture-web layout: a gyroscope-only stream's header and units rows are the real recording's", () => {
  const gyro = ["X", "Y", "Z"].flatMap((a) => [channel(`Gyro_${a}`, Format.CALIBRATED, "deg/s"), channel(`Gyro_${a}`, Format.RAW, "no_units")]);
  const channels = [
    channel("Clock 3_LSB", Format.CALIBRATED, "Ticks"),
    channel("Clock 3_LSB", Format.RAW, "Ticks"),
    channel("Timestamp", Format.CALIBRATED, "ms"),
    channel("Timestamp", Format.RAW, "Ticks"),
    ...gyro,
    channel("Batt_Percentage", Format.CALIBRATED, "%"),
    channel("Packet_Reception_Rate_Current", Format.CALIBRATED, "%"),
    channel("Packet_Reception_Rate_Trial", Format.CALIBRATED, "%"),
    channel("System_Timestamp", Format.CALIBRATED, "ms"),
    channel("Event_Marker", Format.CALIBRATED, "no_units"),
    channel("System_Timestamp_Plot", Format.CALIBRATED, "ms"),
    channel("System_Timestamp_Plot_Zeroed", Format.CALIBRATED, "ms"),
  ];
  const layout = recordingLayoutCaptureWeb(channels, "Shimmer3R", true);
  assert.equal(recordingHeader(layout), OLD_PAGE_GYRO_HEADER);
  assert.deepEqual(layout.unmapped, []);
  // The row: the host time, the raw ticks, the calibrated time, the clock's, the raw then the calibrated gyro.
  const values = channels.map((_, i) => 100 + i);
  const row = recordingRow(layout, values, 1795684512257, 1795684512221.5881).trim().split(",");
  assert.equal(row.length, 10);
  assert.deepEqual(row.slice(0, 4), ["1795684512257", String(values[3]), String(values[2]), "1795684512221.5881"]);
  assert.deepEqual(row.slice(4, 7), [values[5], values[7], values[9]].map(String), "raw gyro first");
  assert.deepEqual(row.slice(7), [values[4], values[6], values[8]].map(String), "then calibrated");
  // Without a clock read the column is left out.
  const without = recordingLayoutCaptureWeb(channels, "Shimmer3R", false);
  assert.equal(recordingHeader(without).split("\r\n")[0], OLD_PAGE_GYRO_HEADER.split("\r\n")[0]!.replace("Timestamp_Unix_CAL,", ""));
});

// A Shimmer3 GSR+ recorded by the live page over Classic Bluetooth (low-noise accel, gyro, wide-range accel and
// magnetometer on): its raw columns run low-noise accel, gyro, wide-range accel, magnetometer, and its calibrated
// columns low-noise accel, wide-range accel, gyro, magnetometer.
const OLD_PAGE_SHIMMER3_HEADER =
  "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,Timestamp_Unix_CAL,LN_ACCEL_X_RAW,LN_ACCEL_Y_RAW,LN_ACCEL_Z_RAW,GYRO_X_RAW,GYRO_Y_RAW,GYRO_Z_RAW,WR_ACCEL_X_RAW,WR_ACCEL_Y_RAW,WR_ACCEL_Z_RAW,MAG_X_RAW,MAG_Y_RAW,MAG_Z_RAW,LN_ACCEL_X_CAL,LN_ACCEL_Y_CAL,LN_ACCEL_Z_CAL,WR_ACCEL_X_CAL,WR_ACCEL_Y_CAL,WR_ACCEL_Z_CAL,GYRO_X_CAL,GYRO_Y_CAL,GYRO_Z_CAL,MAG_X_CAL,MAG_Y_CAL,MAG_Z_CAL";

test("capture-web layout: a Shimmer3's four inertial sensors in the live page's raw and calibrated order", () => {
  const group = (lib: string) => ["X", "Y", "Z"].flatMap((a) => [channel(`${lib}_${a}`, Format.CALIBRATED, "x"), channel(`${lib}_${a}`, Format.RAW, "no_units")]);
  const channels = [
    channel("Timestamp", Format.CALIBRATED, "ms"),
    channel("Timestamp", Format.RAW, "Ticks"),
    ...group("Accel_LN"),
    ...group("Accel_WR"),
    ...group("Mag"),
    ...group("Gyro"),
  ];
  const layout = recordingLayoutCaptureWeb(channels, "Shimmer3", true);
  assert.equal(layout.columns.map((c) => c.header).join(","), OLD_PAGE_SHIMMER3_HEADER.replace("HostTime_ms,TIMESTAMP,", ""));
});

const SESSION_WEB_HEADER =
  "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,Timestamp_Unix_CAL,LN_ACCEL_X_RAW,LN_ACCEL_Y_RAW,LN_ACCEL_Z_RAW,BATTERY_RAW,GYRO_X_RAW,GYRO_Y_RAW,GYRO_Z_RAW,MAG_X_RAW,MAG_Y_RAW,MAG_Z_RAW,BATTERY_CAL,LN_ACCEL_X_CAL,LN_ACCEL_Y_CAL,LN_ACCEL_Z_CAL,GYRO_X_CAL,GYRO_Y_CAL,GYRO_Z_CAL,MAG_X_CAL,MAG_Y_CAL,MAG_Z_CAL\r\n" +
  "ms,ticks,ms,ms,no_units,no_units,no_units,no_units,no_units,no_units,no_units,no_units,no_units,no_units,mV,m/(s^2),m/(s^2),m/(s^2),deg/s,deg/s,deg/s,local_flux,local_flux,local_flux\r\n";

test("capture-web layout: the recorded Shimmer3R's and Shimmer3's header and units rows", async () => {
  for (const [name, platform] of [
    ["shimmer3r_session", "Shimmer3R"],
    ["shimmer3_session", "Shimmer3"],
  ] as const) {
    const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace(name)]));
    try {
      await s.start();
      assert.equal(platformOf(s.identity), platform);
      const layout = recordingLayoutCaptureWeb(s.channels, platform, true);
      // The SDK's names and order: raw in the sensor's channel order, then single-value channels, then the inertial groups; none of the library-only columns.
      assert.equal(recordingHeader(layout), SESSION_WEB_HEADER, name);
      assert.deepEqual(layout.unmapped, [], name);
      // In the packet's order, from the session's own inquiry: a Shimmer3's matches the IDs' order,
      // a Shimmer3R's leads with its magnetometer and ends with the battery.
      const inPacket = recordingHeader(recordingLayoutCaptureWeb(s.channels, platform, true, s.protocol.inquiryChannelIds)).split("\r\n")[0];
      assert.equal(
        inPacket,
        platform === "Shimmer3"
          ? SESSION_WEB_HEADER.split("\r\n")[0]
          : "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,Timestamp_Unix_CAL,MAG_X_RAW,MAG_Y_RAW,MAG_Z_RAW,GYRO_X_RAW,GYRO_Y_RAW,GYRO_Z_RAW,LN_ACCEL_X_RAW,LN_ACCEL_Y_RAW,LN_ACCEL_Z_RAW,BATTERY_RAW," +
              "BATTERY_CAL,LN_ACCEL_X_CAL,LN_ACCEL_Y_CAL,LN_ACCEL_Z_CAL,GYRO_X_CAL,GYRO_Y_CAL,GYRO_Z_CAL,MAG_X_CAL,MAG_Y_CAL,MAG_Z_CAL",
        name,
      );
      // The library's layout is as it was.
      const library = recordingHeader(recordingLayout("library", s.channels, platform, true));
      assert.equal(library, recordingHeader(recordingColumns(s.channels)), name);
      assert.ok(library.includes("Clock 3_LSB_CAL,Clock 3_LSB_RAW,Timestamp_CAL,Accel_LN_X_CAL,Accel_LN_X_RAW"), name);
      // Each column carries the value of the channel it names.
      const values = s.channels.map((_, i) => 1000 + i);
      const cells = recordingRow(layout, values, 1, 2).trim().split(",");
      const at = (n: string, f: Format) => String(values[s.channels.findIndex((c) => c.name === n && c.format === f)]);
      const names = SESSION_WEB_HEADER.split("\r\n")[0]!.split(",");
      assert.equal(cells[names.indexOf("GYRO_Y_CAL")], at("Gyro_Y", Format.CALIBRATED));
      assert.equal(cells[names.indexOf("MAG_Z_RAW")], at("Mag_Z", Format.RAW));
      assert.equal(cells[names.indexOf("BATTERY_CAL")], at("Battery", Format.CALIBRATED));
      assert.equal(cells[names.indexOf("TIMESTAMP")], at("Timestamp", Format.RAW));
      assert.equal(cells[names.indexOf("TIMESTAMP_CAL")], at("Timestamp", Format.CALIBRATED));
      assert.equal(cells[names.indexOf("Timestamp_Unix_CAL")], "2");
    } finally {
      await s.close();
    }
  }
});

test("capture-web layout: the platform's ADC names, the GSR trio, pressure and the ExG names", () => {
  const both = (n: string, units: string, raw = "no_units") => [channel(n, Format.CALIBRATED, units), channel(n, Format.RAW, raw)];
  const channels = [
    channel("Timestamp", Format.CALIBRATED, "ms"),
    channel("Timestamp", Format.RAW, "Ticks"),
    ...both("Gyro_X", "deg/s"),
    ...both("Ext_Exp_A0", "mV"),
    ...both("Int_Exp_A3", "mV"),
    ...both("Int_Exp_A1", "mV"),
    ...both("ECG_EMG_Status1", "no_units"),
    ...both("ECG_LL-RA_24BIT", "mV"),
    ...both("ECG_LA-RA_24BIT", "mV"),
    ...both("Pressure_BMP390", "kPa"),
    ...both("Temperature_BMP390", "Degrees Celsius"),
    ...both("GSR_Range", "no_units"),
    ...both("GSR_Skin_Resistance", "kOhms"),
    ...both("GSR_Skin_Conductance", "uS", "uS"),
    channel("ECGtoHR_FW", Format.CALIBRATED, "BPM"),
    ...both("Something_New", "x"),
  ];
  const layout = recordingLayoutCaptureWeb(channels, "Shimmer3R", false);
  assert.equal(
    recordingHeader(layout).split("\r\n")[0],
    "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,GYRO_X_RAW,EXT_ADC_0_RAW,INT_ADC_3_RAW,PPG_RAW,TEMPERATURE_RAW,PRESSURE_RAW,GSR_RAW,Exg1_Status_RAW,Exg1_CH1_24Bit_RAW,Exg1_CH2_24Bit_RAW,Something_New_RAW," +
      "EXT_ADC_0_CAL,INT_ADC_3_CAL,PPG_CAL,Exg1_Status_CAL,Exg1_CH1_24Bit_CAL,Exg1_CH2_24Bit_CAL,GSR_CAL,GSR_RESISTANCE_CAL,GSR_RANGE_CAL,PRESSURE_CAL,TEMPERATURE_CAL,GYRO_X_CAL,Something_New_CAL",
  );
  assert.deepEqual(layout.unmapped, ["Something_New"]);
  // GSR_RAW is the counts: the raw resistance, not the raw conductance.
  const gsrAt = recordingHeader(layout).split("\r\n")[0]!.split(",").indexOf("GSR_RAW") - 2;
  assert.equal(layout.columns[gsrAt]!.i, channels.findIndex((c) => c.name === "GSR_Skin_Resistance" && c.format === Format.RAW));
  assert.equal(layout.columns[gsrAt]!.units, "no_units");
  // On a Shimmer3 the same library name is another line: Int_Exp_A1 is ADC 0x10, and the first ADC is A7's.
  const three = [channel("Timestamp", Format.CALIBRATED, "ms"), channel("Timestamp", Format.RAW, "Ticks"), ...both("Ext_Exp_A7", "mV"), ...both("Int_Exp_A1", "mV")];
  assert.equal(
    recordingHeader(recordingLayoutCaptureWeb(three, "Shimmer3", false)).split("\r\n")[0],
    "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL,EXT_EXP_ADC_A7_RAW,INT_EXP_ADC_A1_RAW,EXT_EXP_ADC_A7_CAL,INT_EXP_ADC_A1_CAL",
  );
});

test("capture-web layout: an ADC line with a derived sensor on it is the column of its ID", () => {
  const both = (n: string, units: string) => [channel(n, Format.CALIBRATED, units), channel(n, Format.RAW, "no_units")];
  const head = [channel("Timestamp", Format.CALIBRATED, "ms"), channel("Timestamp", Format.RAW, "Ticks")];
  const names = (layout: ReturnType<typeof recordingLayoutCaptureWeb>) => recordingHeader(layout).split("\r\n")[0]!.split(",").slice(3).join(",");
  // A Shimmer3R GSR+ with its PPG on: the library names line 0x12 for the PPG, the page for the ID.
  // In the packet's order the column keeps its place, among the ADCs, not after every other.
  const gsrPlus = [...head, ...both("Accel_LN_X", "m/(s^2)"), ...both("Battery", "mV"), ...both("PPG_A1", "mV"), ...both("GSR_Skin_Resistance", "kOhms")];
  const layout = recordingLayoutCaptureWeb(gsrPlus, "Shimmer3R", false, [0x00, 0x12, 0x1c, 0x03]);
  assert.equal(names(layout), "LN_ACCEL_X_RAW,PPG_RAW,GSR_RAW,BATTERY_RAW,PPG_CAL,BATTERY_CAL,GSR_RESISTANCE_CAL,LN_ACCEL_X_CAL");
  assert.deepEqual(layout.unmapped, []);
  // Each derived name, on each platform, is its line's column: a PPG on either of its two lines,
  // the second PPG pair, and the resistance amplifier on ID 0x10's line.
  const columns = (platform: "Shimmer3" | "Shimmer3R", lib: string[]) => {
    const l = recordingLayoutCaptureWeb([...head, ...lib.flatMap((n) => both(n, "mV"))], platform, false);
    assert.deepEqual(l.unmapped, [], `${platform} ${lib.join(" ")}`);
    return names(l);
  };
  assert.equal(columns("Shimmer3R", ["PPG_A0", "PPG_A1"]), "INT_ADC_0_RAW,PPG_RAW,INT_ADC_0_CAL,PPG_CAL");
  assert.equal(columns("Shimmer3R", ["PPG1_A0", "PPG1_A1", "PPG2_A3", "PPG2_A2"]), "INT_ADC_3_RAW,INT_ADC_0_RAW,PPG_RAW,INT_ADC_2_RAW,INT_ADC_3_CAL,INT_ADC_0_CAL,PPG_CAL,INT_ADC_2_CAL");
  assert.equal(columns("Shimmer3R", ["Resistance_Amp"]), "INT_ADC_3_RAW,INT_ADC_3_CAL");
  assert.equal(columns("Shimmer3", ["PPG_A12", "PPG_A13"]), "INT_EXP_ADC_A12_RAW,PPG_RAW,INT_EXP_ADC_A12_CAL,PPG_CAL");
  assert.equal(
    columns("Shimmer3", ["PPG1_A12", "PPG1_A13", "PPG2_A1", "PPG2_A14"]),
    "INT_EXP_ADC_A1_RAW,INT_EXP_ADC_A12_RAW,PPG_RAW,INT_EXP_ADC_A14_RAW,INT_EXP_ADC_A1_CAL,INT_EXP_ADC_A12_CAL,PPG_CAL,INT_EXP_ADC_A14_CAL",
  );
  assert.equal(columns("Shimmer3", ["Resistance_Amp"]), "INT_EXP_ADC_A1_RAW,INT_EXP_ADC_A1_CAL");
  // The skin temperature probe's value is degrees Celsius, not the line's millivolts: the library's name, said as unmapped.
  const skin = recordingLayoutCaptureWeb([...head, ...both("Skin_Temperature", "Degrees Celsius")], "Shimmer3R", false);
  assert.equal(names(skin), "Skin_Temperature_RAW,Skin_Temperature_CAL");
  assert.deepEqual(skin.unmapped, ["Skin_Temperature"]);
});

test("capture-web layout in the packet's order, as the inquiry lists the channels", () => {
  const both = (n: string, units: string, raw = "no_units") => [channel(n, Format.CALIBRATED, units), channel(n, Format.RAW, raw)];
  const head = [channel("Timestamp", Format.CALIBRATED, "ms"), channel("Timestamp", Format.RAW, "Ticks")];
  const xyz = (n: string, units: string) => ["X", "Y", "Z"].flatMap((a) => both(`${n}_${a}`, units));
  // A Shimmer3R's firmware fills the packet I2C first (the magnetometer), then SPI (gyro, low-noise
  // accel, pressure ahead of temperature, ...), then its ADC (internal 0, GSR, external 0).
  const threeR = [
    ...head,
    ...xyz("Accel_LN", "m/(s^2)"),
    ...both("Ext_Exp_A0", "mV"),
    ...xyz("Gyro", "deg/s"),
    ...both("Int_Exp_A0", "mV"),
    ...xyz("Mag", "local_flux"),
    ...both("Pressure_BMP390", "kPa"),
    ...both("Temperature_BMP390", "Degrees Celsius"),
    ...both("GSR_Range", "no_units"),
    ...both("GSR_Skin_Resistance", "kOhms"),
    ...both("GSR_Skin_Conductance", "uS", "uS"),
  ];
  const inquiry = [0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x00, 0x01, 0x02, 0x1b, 0x1a, 0x11, 0x1c, 0x0d];
  assert.equal(
    recordingHeader(recordingLayoutCaptureWeb(threeR, "Shimmer3R", false, inquiry)).split("\r\n")[0],
    "HostTime_ms,TIMESTAMP,TIMESTAMP_CAL," +
      "MAG_X_RAW,MAG_Y_RAW,MAG_Z_RAW,GYRO_X_RAW,GYRO_Y_RAW,GYRO_Z_RAW,LN_ACCEL_X_RAW,LN_ACCEL_Y_RAW,LN_ACCEL_Z_RAW," +
      "PRESSURE_RAW,TEMPERATURE_RAW,INT_ADC_0_RAW,GSR_RAW,EXT_ADC_0_RAW," +
      // The single-value channels in the packet's order too; GSR, pressure and the inertial groups keep their places.
      "INT_ADC_0_CAL,EXT_ADC_0_CAL,GSR_CAL,GSR_RESISTANCE_CAL,GSR_RANGE_CAL,PRESSURE_CAL,TEMPERATURE_CAL," +
      "LN_ACCEL_X_CAL,LN_ACCEL_Y_CAL,LN_ACCEL_Z_CAL,GYRO_X_CAL,GYRO_Y_CAL,GYRO_Z_CAL,MAG_X_CAL,MAG_Y_CAL,MAG_Z_CAL",
  );
  // Without the inquiry, the channel IDs' order, as before.
  assert.equal(
    recordingHeader(recordingLayoutCaptureWeb(threeR, "Shimmer3R", false)).split("\r\n")[0]!.split(",").slice(3, 9).join(","),
    "LN_ACCEL_X_RAW,LN_ACCEL_Y_RAW,LN_ACCEL_Z_RAW,GYRO_X_RAW,GYRO_Y_RAW,GYRO_Z_RAW",
  );
  // A Shimmer3: its MCU's ADC first (low-noise accel, battery, an external ADC), then the gyro, the
  // wide-range accel and an LSM303DLHC's magnetometer, which the firmware sends X, Z, Y.
  const three = [
    ...head,
    ...xyz("Accel_LN", "m/(s^2)"),
    ...xyz("Accel_WR", "m/(s^2)"),
    ...both("Battery", "mV"),
    ...xyz("Gyro", "deg/s"),
    ...xyz("Mag", "local_flux"),
    ...both("Ext_Exp_A7", "mV"),
  ];
  const inquiry3 = [0x00, 0x01, 0x02, 0x03, 0x0d, 0x0a, 0x0b, 0x0c, 0x04, 0x05, 0x06, 0x07, 0x09, 0x08];
  assert.equal(
    recordingHeader(recordingLayoutCaptureWeb(three, "Shimmer3", false, inquiry3)).split("\r\n")[0]!.split(",").slice(3, 20).join(","),
    "LN_ACCEL_X_RAW,LN_ACCEL_Y_RAW,LN_ACCEL_Z_RAW,BATTERY_RAW,EXT_EXP_ADC_A7_RAW,GYRO_X_RAW,GYRO_Y_RAW,GYRO_Z_RAW," +
      "WR_ACCEL_X_RAW,WR_ACCEL_Y_RAW,WR_ACCEL_Z_RAW,MAG_X_RAW,MAG_Z_RAW,MAG_Y_RAW,BATTERY_CAL,EXT_EXP_ADC_A7_CAL,LN_ACCEL_X_CAL",
  );
  // recordingLayout passes the order on; the library's own layout has none.
  assert.equal(
    recordingHeader(recordingLayout("capture-web", three, "Shimmer3", false, inquiry3)),
    recordingHeader(recordingLayoutCaptureWeb(three, "Shimmer3", false, inquiry3)),
  );
});

test("stream figures over a window: the rate on the device's clock, whatever the bursts, and the throughput", () => {
  const channels = [channel("Timestamp", Format.CALIBRATED, "ms")];
  // 100 Hz on the device's clock, delivered ten at a time every 100 ms, each burst arriving at once.
  const f = new StreamFigures(channels, 100, 0, { packetBytes: 10 });
  let n = 0;
  for (let host = 0; host <= 5000; host += 100) for (let k = 0; k < 10; k++) f.sample([n++ * 10], host);
  assert.equal(f.deviceRateHz(5000), 100);
  // The window's 21 bursts, 210 packets, span 2 s. The first burst arrived when the span starts, so
  // the bytes are the 200 packets after it, of 10 bytes each: 1,000 B/s, the stream's own rate.
  assert.equal(f.throughputBps(5000), 1000);
  // A stream that stops: nothing for longer than the window reads 0, as a gap shorter does not.
  assert.equal(f.deviceRateHz(6900), 100);
  assert.equal(f.throughputBps(7001), 0);
  assert.equal(f.deviceRateHz(7001), 0);
  // The rate follows a change within the window: 50 Hz for the last 3 s.
  const g = new StreamFigures(channels, 100, 0);
  let dev = 0;
  for (let host = 0; host < 5000; host += 10) g.sample([(dev += 10)], host);
  for (let host = 5000; host <= 8000; host += 20) g.sample([(dev += 20)], host);
  assert.equal(g.deviceRateHz(8000), 50);
  // No packet size, no throughput; no device clock, no rate.
  assert.equal(g.throughputBps(8000), 0);
  const h = new StreamFigures([channel("Battery", Format.CALIBRATED, "mV")], 100, 0, { packetBytes: 4 });
  for (let host = 0; host <= 1000; host += 10) h.sample([3000], host);
  assert.equal(h.deviceRateHz(1000), 0);
  assert.equal(h.throughputBps(1000), 400);
  // A burst that opens the window counts none of its packets, however large; the packets after it
  // count one by one: 5 at once, then one every 100 ms for 2 s, is 20 packets over 2 s.
  const opened = new StreamFigures(channels, 100, 0, { packetBytes: 10 });
  for (let k = 0; k < 5; k++) opened.sample([k * 10], 0);
  for (let host = 100, k = 5; host <= 2000; host += 100) opened.sample([k++ * 10], host);
  assert.equal(opened.throughputBps(2000), 100);
  // A long stream keeps only its window.
  const long = new StreamFigures(channels, 1000, 0, { packetBytes: 1 });
  for (let i = 0; i <= 600000; i++) long.sample([i], i);
  assert.equal(long.deviceRateHz(600000), 1000);
  assert.ok((long as unknown as { arrivals: unknown[] }).arrivals.length < 6000);
});

test("the CSV layout setting: capture-web unless it says library", () => {
  assert.equal(parseCsvLayout(null), "capture-web");
  assert.equal(parseCsvLayout("nonsense"), "capture-web");
  assert.equal(parseCsvLayout("library"), "library");
  assert.equal(parseCsvLayout("capture-web"), "capture-web");
});


test("a silent USB port: the dock's unanswered first read says to try the other of a dock's two ports", () => {
  assert.equal(isSilentDockPort("connect: no reply to READ MAIN_PROCESSOR MAC within 500 ms"), true);
  assert.equal(isSilentDockPort("the library failed: connect: no reply to READ MAIN_PROCESSOR MAC"), true);
  assert.equal(isSilentDockPort("the USB serial port could not be opened"), false);
  assert.equal(isSilentDockPort("the handshake failed"), false);
  assert.match(SILENT_DOCK_PORT_HINT, /did not answer the dock protocol/);
  assert.match(SILENT_DOCK_PORT_HINT, /two USB serial ports with the same name/);
  assert.match(SILENT_DOCK_PORT_HINT, /try the other\.$/);
});

test("a docked unit's calibration file is named for its MAC, and what it gave is told", () => {
  // C ABI 49: the firmware names it calib_ and the last four hex digits of its MAC.
  assert.equal(cardCalibrationFileName("E747AA7D2F31"), "calib_2F31");
  assert.equal(cardCalibrationFileName("e7:47:aa:7d:2f:31"), "calib_2F31");
  assert.equal(cardCalibrationFileName(null), null);
  assert.equal(cardCalibrationFileName("2F3"), null);
  assert.equal(cardCalibrationFileNameProblem("calib_2F31", "E747AA7D2F31"), null);
  assert.equal(cardCalibrationFileNameProblem("CALIB_2f31", "E747AA7D2F31"), null, "case is not the name");
  assert.equal(cardCalibrationFileNameProblem("calib_3E36", "E747AA7D2F31"), "calib_3E36 is not named for this unit (calib_2F31)");
  assert.equal(cardCalibrationFileNameProblem("calib_3E36", null), null, "no MAC to judge it by");
  assert.equal(cardCalibrationFileText("calib_2F31", 10), "Calibration file calib_2F31: 10 records taken");
  assert.equal(
    cardCalibrationFileText("notes.txt", 0),
    "Calibration file notes.txt is not this device's calibration dump: nothing taken",
  );
});
