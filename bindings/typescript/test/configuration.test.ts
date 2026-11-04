/**
 * The configuration editor, on the configuration the config_bytes_unchanged trace's handshake leaves
 * (a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off): each edit as the core makes
 * it.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { type Configuration, type LogAndStreamProtocol, type Setting } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = await readFile(new URL("conformance/traces/config_bytes_unchanged.trace", root), "utf8");
const unhex = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16));

/** Replays the trace's handshake into `p`; the configuration it then writes back unchanged. */
function handshake(p: LogAndStreamProtocol): Uint8Array {
  for (const line of trace.split("\n").filter((l) => l.startsWith("call\t"))) {
    const [, op, m, w, arg = ""] = line.split("\t");
    const [mono, wall] = [Number(m), Number(w)];
    if (op === "writeconfig") return unhex(arg);
    if (op === "connect") p.connect(mono, wall);
    else if (op === "receive") p.receive(unhex(arg), mono, wall);
    else if (op === "tick") p.tick(mono, wall);
  }
  throw new Error("the trace writes no configuration");
}

/** A configuration of the device after the handshake, for `f`; everything closed after. */
function edited(f: (c: Configuration) => void): void {
  const p = lib.protocol();
  try {
    handshake(p);
    const c = p.editConfiguration()!;
    try {
      f(c);
    } finally {
      c.close();
    }
  } finally {
    p.close();
  }
}

const setting = (c: Configuration, key: string): Setting => c.settings.find((s) => s.key === key)!;

test("a connected device's configuration is the bytes it holds", () => {
  const p = lib.protocol();
  assert.equal(p.editConfiguration(), null, "nothing before the handshake");
  const held = handshake(p);
  const c = p.editConfiguration()!;
  assert.equal(c.bytes.length, 384);
  assert.deepEqual(c.bytes, Uint8Array.from(held));
  assert.equal(c.samplingRate, 51.2);
  assert.deepEqual(c.problems, []);
  c.close();
  p.close();
});

test("a range set reads back", () =>
  edited((c) => {
    const gsrRange = setting(c, "gsr_range");
    assert.deepEqual([gsrRange.label, gsrRange.isText, gsrRange.readOnly], ["GSR Range", false, null]);
    // The Java driver's labels, with the ohm sign (U+2126).
    assert.deepEqual(gsrRange.options, [
      { value: 0, label: "8kΩ to 63kΩ" },
      { value: 1, label: "63kΩ to 220kΩ" },
      { value: 2, label: "220kΩ to 680kΩ" },
      { value: 3, label: "680kΩ to 4.7MΩ" },
      { value: 4, label: "Auto Range" },
    ]);
    assert.equal(c.get("gsr_range"), 4);
    const before = c.bytes;
    c.set("gsr_range", 1);
    assert.equal(c.get("gsr_range"), 1);
    assert.notDeepEqual(c.bytes, before);
    assert.equal(c.bytes.length, 384);
  }));

test("a sensor turned on says what else it changed", () =>
  edited((c) => {
    assert.ok(c.sensors.includes("gsr"));
    assert.equal(c.sensorEnabled("gsr"), false);
    assert.equal(c.get("internal_exp_power"), 0);
    assert.deepEqual(c.setSensorEnabled("gsr", true), ["internal_exp_power turned on: gsr needs it"]);
    assert.equal(c.sensorEnabled("gsr"), true);
    assert.equal(c.get("internal_exp_power"), 1);
    assert.deepEqual(c.setSensorEnabled("gsr", true), [], "nothing else to change");
  }));

test("a refused change throws why and changes nothing", () =>
  edited((c) => {
    const before = c.bytes;
    const refused = (why: string, change: () => unknown) =>
      assert.throws(change, (e: unknown) => e instanceof RangeError && e.message === why);
    refused("gyro_range does not take 9", () => c.set("gyro_range", 9));
    assert.equal(setting(c, "mag_range").readOnly, "the part has one range");
    refused("mag_range cannot be set: the part has one range", () => c.set("mag_range", 0));
    refused("device_name is text; set it with set_text", () => c.set("device_name", 1));
    refused("no number setting no_such_setting", () => c.get("no_such_setting"));
    refused("this device has no sensor ecg", () => c.setSensorEnabled("ecg", true));
    refused("this device has no sensor ecg", () => c.sensorEnabled("ecg"));
    assert.deepEqual(c.bytes, before);
  }));

test("bytes read some other way are edited the same", () => {
  const p = lib.protocol();
  const held = handshake(p);
  const device = p.deviceIdentity!;
  p.close();
  const c = lib.configuration(held, device);
  assert.equal(setting(c, "device_name").isText, true);
  assert.equal(c.getText("device_name"), "Shimmer_2F31");
  c.setText("device_name", "Bench_2F31");
  assert.equal(c.getText("device_name"), "Bench_2F31");
  assert.throws(() => c.getText("gyro_range"), /^RangeError: no text setting gyro_range$/);
  c.setSamplingRate(102.4);
  assert.equal(c.samplingRate, 102.4);
  assert.equal(c.bytes.length, 384);
  c.close();
  c.close(); // a second close does nothing
  assert.throws(() => c.bytes, /closed/);
  assert.throws(() => lib.configuration(held, { ...device, hardwareVersion: 2 }), /does not support/);
});
