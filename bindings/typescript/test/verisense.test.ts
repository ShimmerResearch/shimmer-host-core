/**
 * What the Verisense vectors do not show of the TypeScript API: the refusals it adds, and a host's
 * use of the classes together (verisenseVectors.test.ts replays every call's behaviour).
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { LogAndStream, VerisensePayloadKind, VerisenseRequest } from "../src/index.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const lib = await LogAndStream.load(await readFile(wasm));
const unhex = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16));

/** The Java driver's default operational configuration, with Bluetooth, USB, the device and
 * recording on. */
const DEFAULTS = unhex(
  "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00" +
    "183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001",
);

test("a host reads the production configuration and edits the operational one on its board", () => {
  const m = lib.verisenseMessages();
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
    const c = lib.verisenseOperationalConfig(DEFAULTS, {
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
  const m = lib.verisenseMessages();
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
  const m = lib.verisenseMessages();
  m.close();
  m.close();
  assert.throws(() => m.reset(), /closed/);
  const c = lib.verisenseOperationalConfig(DEFAULTS, {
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
      lib.verisenseOperationalConfig(DEFAULTS, {
        hardwareMajor: 65,
        hardwareMinor: 1,
        firmwareMajor: 2,
        firmwareMinor: 1,
        firmwareInternal: 3,
      }),
    RangeError,
  );
});
