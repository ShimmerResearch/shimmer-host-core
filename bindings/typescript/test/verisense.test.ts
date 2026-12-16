/**
 * What the Verisense vectors do not show of the TypeScript API: the refusals it adds, and a host's
 * use of the classes together (verisenseVectors.test.ts replays every call's behaviour).
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { loadWasm } from "../src/wasm.ts";
import {
  VerisenseDataStream,
  VerisenseMessages,
  VerisenseOperationalConfig,
  VerisensePayloadKind,
  VerisenseRequest,
  readVerisenseFile,
  recoverVerisenseRtc,
} from "../src/verisense.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const unhex = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16));

/** The Java driver's default operational configuration, with Bluetooth, USB, the device and
 * recording on. */
const DEFAULTS = unhex(
  "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00" +
    "183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001",
);

test("a host reads the production configuration and edits the operational one on its board", () => {
  const m = new VerisenseMessages(lib);
  try {
    assert.deepEqual(m.request(VerisenseRequest.READ_PRODUCTION_CONFIG), Uint8Array.from([0x13, 0, 0]));
    const received = m.receive(unhex("330d005a985801260918400101025b00"));
    assert.equal(received.length, 1);
    const r = received[0]!;
    assert.ok(r.type === "message" && r.header === 0x33);
    const p = m.parsePayload(VerisensePayloadKind.PRODUCTION_CONFIG, r.payload);
    assert.equal(p.fields["verisense_id"], "180926015898");
    assert.deepEqual(p.entries, []);
    assert.ok(!("charger_chip" in p.fields));
    const n = (key: string) => p.fields[key] as number;
    const c = VerisenseOperationalConfig.fromBytes(lib, DEFAULTS, {
      hardwareMajor: n("hardware_major"),
      hardwareMinor: n("hardware_minor"),
      firmwareMajor: n("firmware_major"),
      firmwareMinor: n("firmware_minor"),
      firmwareInternal: n("firmware_internal"),
    });
    try {
      assert.equal(c.bytes.length, 92);
      assert.ok(c.settings.every((s) => !s.isText && s.readOnly === null));
      assert.deepEqual(c.setSensorEnabled("accel1", true), ["accel1_rate set to 4"]);
      const write = m.writeOperationalConfig(c.bytes);
      assert.equal(write[0], 0x24);
      assert.equal(write.length, 95);
      // Firmware v1.02.091 has no BLE link reads.
      assert.throws(() => m.readBleLinkParameters(unhex("5a985801260918400101025b00")), /1\.4\.23/);
    } finally {
      c.close();
    }
  } finally {
    m.close();
  }
});

test("a request that takes something is built by its own method", () => {
  const m = new VerisenseMessages(lib);
  try {
    for (const r of [
      VerisenseRequest.WRITE_TIME,
      VerisenseRequest.WRITE_OPERATIONAL_CONFIG,
      VerisenseRequest.READ_BLE_LINK_PARAMETERS,
    ]) {
      assert.throws(() => m.request(r), RangeError);
    }
    assert.equal(m.writeTime(0).length, 10);
  } finally {
    m.close();
  }
});

test("a closed object refuses every call", () => {
  const m = new VerisenseMessages(lib);
  m.close();
  m.close();
  assert.throws(() => m.reset(), /closed/);
  const c = VerisenseOperationalConfig.fromBytes(lib, DEFAULTS, {
    hardwareMajor: 61,
    hardwareMinor: 1,
    firmwareMajor: 2,
    firmwareMinor: 1,
    firmwareInternal: 3,
  });
  c.close();
  assert.throws(() => c.bytes, /closed/);
  assert.throws(
    () =>
      VerisenseOperationalConfig.fromBytes(lib, DEFAULTS, {
        hardwareMajor: 65,
        hardwareMinor: 1,
        firmwareMajor: 2,
        firmwareMinor: 1,
        firmwareInternal: 3,
      }),
    RangeError,
  );
});

/** A stream payload of the LIS2DW12's whole FIFO, 32 samples of zeros, its last at these ticks. */
function accel1Payload(ticks: number): Uint8Array {
  const p = new Uint8Array(4 + 192 + 2);
  p.set([0x02, ticks & 0xff, (ticks >> 8) & 0xff, (ticks >> 16) & 0xff]);
  return p;
}

test("a host decodes a stream with the configuration it was made with", () => {
  const c = VerisenseOperationalConfig.fromBytes(lib, DEFAULTS, {
    hardwareMajor: 61,
    hardwareMinor: 4,
    firmwareMajor: 1,
    firmwareMinor: 2,
    firmwareInternal: 110,
  });
  try {
    c.setSensorEnabled("accel1", true);
    const s = new VerisenseDataStream(lib, c);
    try {
      // The stream holds a copy: turning the sensor off afterwards does not reach it.
      c.setSensorEnabled("accel1", false);
      const first = s.decode(accel1Payload(32768));
      assert.equal(first.fields["sensor_id"], 2);
      assert.equal(first.fields["end_time_ms"], 1000);
      assert.ok(!("continuous" in first.fields));
      assert.equal(first.times.length, 32);
      assert.equal(first.times[31], 1000);
      assert.deepEqual(
        first.channels.map((ch) => ch.name),
        ["Accel1_X", "Accel1_Y", "Accel1_Z"],
      );
      assert.equal(first.channels[0]!.units, "m/(s^2)");
      assert.ok(first.channels[0]!.hasRaw);
      assert.deepEqual(Array.from(first.raw[2]!), new Array(32).fill(0));
      assert.ok("continuous" in s.decode(accel1Payload(32768 + 1311)).fields);
      assert.throws(() => s.decode(new Uint8Array(5)), (e: unknown) => e instanceof RangeError && /at least 6 bytes/.test(e.message));
    } finally {
      s.close();
    }
    assert.throws(() => s.decode(accel1Payload(0)), /closed/);
  } finally {
    c.close();
  }
});

test("a file is always read, with what it cannot read as its problems", () => {
  const none = readVerisenseFile(lib, new Uint8Array(0));
  assert.deepEqual(none, { payloads: [], problems: [] });
  const cut = readVerisenseFile(lib, Uint8Array.from([0, 0, 10, 0]));
  assert.deepEqual(cut.payloads, []);
  assert.deepEqual(
    cut.problems.map((p) => p["kind"]),
    ["CUT_SHORT"],
  );
  assert.equal(cut.problems[0]!["available"], 4);
  assert.deepEqual(recoverVerisenseRtc(lib, []), []);
  assert.equal(recoverVerisenseRtc(lib, [new Uint8Array(0), new Uint8Array(0)]).length, 2);
});
