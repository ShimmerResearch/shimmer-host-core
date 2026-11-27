/**
 * Shimmer Capture's USB identity, the calibration read from the configuration image and the
 * Configure tab's read from the device (DEV-1542, src/capture.ts), against the recorded sensor.
 * The configuration image's calibration blocks are checked against what the library itself reads
 * from the same bytes over Bluetooth, so no offset here is a guess.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  configurationReadVerdict,
  hexRows,
  infoMemCalibrations,
  INFOMEM_CALIBRATION_NOTE,
  readUsbIdentity,
} from "../src/capture.ts";
import { DockSession, ShimmerSession, State, TraceSensor } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(new URL(`conformance/traces/${name}.trace`, root), "utf8");

async function usb() {
  const s = new DockSession(lib, new TraceSensor(lib, [await trace("dock_capture_view")]));
  await s.start();
  return s;
}
async function bluetooth() {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  await s.start();
  return s;
}

test("over USB the unit's name, module version and battery are read, each on its own", async () => {
  const s = await usb();
  try {
    const id = await readUsbIdentity(s);
    assert.equal(id.name, "Shimmer_2F31");
    assert.match(id.bluetooth ?? "", /^CYW20820 /);
    assert.match(id.battery ?? "", /^3\.73 V, 33 %, fully charged$/);
    assert.deepEqual(id.problems, []);
  } finally {
    await s.close();
  }
});

test("a read that fails is a problem named, not a failed identity", async () => {
  const s = await usb();
  try {
    s.readBattery = () => Promise.reject(new Error("no answer"));
    const id = await readUsbIdentity(s);
    assert.equal(id.battery, null);
    assert.equal(id.name, "Shimmer_2F31");
    assert.match(id.bluetooth ?? "", /^CYW20820 /);
    assert.deepEqual(id.problems, ["battery: no answer"]);
  } finally {
    await s.close();
  }
});

test("the configuration image's calibration blocks are what the library reads from the same bytes", async () => {
  const bt = await bluetooth();
  const dock = await usb();
  try {
    const btCfg = bt.editConfiguration()!;
    const fromImage = infoMemCalibrations(bt.configuration, btCfg);
    // Each block at the range configured now; the library's calibration for that range is the same numbers.
    assert.deepEqual(fromImage.map((c) => c.sensor), ["accel_ln", "gyro", "mag", "accel_wr"]);
    for (const c of fromImage) {
      const lib = bt.calibrations.find((x) => x.sensor === c.sensor && x.range === c.range)!;
      assert.ok(lib, c.sensor);
      assert.equal(c.rangeLabel, lib.rangeLabel);
      assert.deepEqual(c.inForce, lib.inForce, c.sensor);
      assert.equal(c.calibratedAtMs, 0, "no calibration date");
      assert.equal(c.own, true);
    }
    assert.equal(fromImage.find((c) => c.sensor === "gyro")!.rangeLabel, "+/- 250dps");
    assert.deepEqual(fromImage.find((c) => c.sensor === "gyro")!.inForce!.sensitivity, [114, 114, 114], "gyro sensitivities are stored x100");
    // Over USB: the same image, so the same numbers.
    const dockCfg = dock.editConfiguration()!;
    assert.deepEqual(infoMemCalibrations(dock.configuration, dockCfg), fromImage);
    btCfg.close();
    dockCfg.close();
  } finally {
    await bt.close();
    await dock.close();
  }
});

test("a blank block is not a calibration; offsets and sensitivities are signed 16-bit, big-endian", async () => {
  const s = await usb();
  try {
    const cfg = s.editConfiguration()!;
    const bytes = Uint8Array.from(s.configuration);
    bytes.fill(0xff, 55, 76); // the gyro's block erased
    bytes.set([0xff, 0xf6, 0, 5, 0, 0, 0x06, 0x88, 0x06, 0x88, 0x06, 0x88, 0x9c, 0, 0, 0, 0x64, 0, 0, 0, 0x9c], 34);
    const calibrations = infoMemCalibrations(bytes, cfg);
    const gyro = calibrations.find((c) => c.sensor === "gyro")!;
    assert.equal(gyro.own, false);
    assert.equal(gyro.inForce, null, "no values to show for a blank block");
    const ln = calibrations.find((c) => c.sensor === "accel_ln")!;
    assert.deepEqual(ln.inForce!.offset, [-10, 5, 0]);
    assert.deepEqual(ln.inForce!.sensitivity, [1672, 1672, 1672]);
    assert.deepEqual(ln.inForce!.alignment, [-1, 0, 0, 0, 1, 0, 0, 0, -1]);
    assert.deepEqual(infoMemCalibrations(new Uint8Array(10), cfg), [], "an image too short for the blocks holds none");
    cfg.close();
  } finally {
    await s.close();
  }
  assert.match(INFOMEM_CALIBRATION_NOTE, /CONFIGURATION IMAGE/);
  assert.match(INFOMEM_CALIBRATION_NOTE, /Connect over Bluetooth to change calibration/);
});

test("the Bluetooth session reads its configuration memory again and leaves the held copy alone", async () => {
  const s = await bluetooth();
  try {
    const held = Uint8Array.from(s.configuration);
    const read = await s.readConfigurationMemory(0, held.length);
    assert.equal(read.length, held.length);
    assert.deepEqual(read, held, "the recorded sensor answers as it did at connect");
    assert.deepEqual(s.configuration, held);
    assert.equal(s.state, State.READY);
    await assert.rejects(s.readConfigurationMemory(0, held.length + 1), /configuration|outside|range|fail/i);
  } finally {
    await s.close();
  }
});

test("what the read says: how many bytes differ from the page's copy, and that the page now holds the device's", () => {
  const held = new Uint8Array(384).fill(7);
  assert.deepEqual(configurationReadVerdict(held, held), { tone: "ok", differ: [], text: "Read from the device: all 384 bytes are what this page held." });
  const read = Uint8Array.from(held);
  read[10] = read[10]! ^ 1;
  read[200] = 0;
  const v = configurationReadVerdict(held, read);
  assert.equal(v.tone, "warn");
  assert.deepEqual(v.differ, [10, 200]);
  assert.equal(v.text, "Read from the device: 2 bytes differ from what this page held (at 10, 200); the page now holds the device's.");
  assert.match(configurationReadVerdict(held, read.slice(0, 100)).text, /read 100 bytes, this page held 384/);
  const many = Uint8Array.from(held).fill(1);
  assert.match(configurationReadVerdict(held, many).text, /384 bytes differ.*\(at 0, 1, 2, 3, 4, 5, 6, 7 and 376 more\)/);
  assert.equal(configurationReadVerdict(held, held.slice(0, 1)).tone, "err");
});

test("the hex view marks the bytes the device read differently from the page's copy", () => {
  const image = Uint8Array.from([1, 2, 3, 4]);
  const held = Uint8Array.from([1, 2, 3, 4]);
  const read = Uint8Array.from([1, 9, 3, 4]);
  const row = hexRows(image, held, read)[0]!;
  assert.deepEqual(row.bytes.map((b) => b.differs ?? false), [false, true, false, false]);
  assert.deepEqual(row.bytes.map((b) => b.changed), [false, false, false, false]);
  assert.ok(hexRows(image, held)[0]!.bytes.every((b) => !b.differs));
});

test("a Shimmer3's image reads the same way: its blocks against the library's, as the unit gave them", async () => {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3_session")]));
  await s.start();
  try {
    const cfg = s.editConfiguration()!;
    const blocks = infoMemCalibrations(s.configuration, cfg);
    assert.ok(blocks.length >= 4, `blocks: ${blocks.map((b) => b.sensor)}`);
    let compared = 0;
    for (const c of blocks) {
      const lib = s.calibrations.find((x) => x.sensor === c.sensor && x.range === c.range);
      if (!lib || !c.inForce) continue;
      assert.equal(lib.rangeLabel, c.rangeLabel, c.sensor);
      assert.deepEqual(c.inForce, lib.inForce, c.sensor);
      compared++;
    }
    assert.ok(compared >= 3, `${compared} blocks compared`);
    cfg.close();
  } finally {
    await s.close();
  }
});

test("Read from device and Read from sensor: the library's re-read, over Bluetooth and over the dock", async () => {
  const s = await bluetooth();
  try {
    const held = Uint8Array.from(s.configuration);
    const dump = Uint8Array.from(s.calibrationDump);
    const c = await s.readConfiguration();
    assert.equal(c.complete, true);
    assert.match(c.message, /^configuration read: \d+ byte\(s\) read; /);
    assert.equal(s.configuration.length, held.length, "the held copy is whole again");
    const d = await s.readCalibrationDump();
    assert.equal(d.complete, true);
    assert.match(d.message, /^calibration dump read: \d+ byte\(s\) read$/);
    assert.deepEqual(Array.from(s.calibrationDump), Array.from(dump), "the same dump, read again");
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
  const dock = await usb();
  try {
    const bytes = await dock.readConfiguration();
    assert.equal(bytes.length, dock.configuration.length);
    assert.ok(bytes.length > 0);
  } finally {
    await dock.close();
  }
});
