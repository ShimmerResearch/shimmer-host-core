/**
 * The clock drift (C ABI 50) as an app on React Native imports it: the `ClockDriftMonitor` from the
 * shared package, on the WebAssembly core. The fit, this host's clock being set and the device's
 * clock stepping, a new baseline and a reset, the readings, and their CSV rows. And the native
 * core's generated functions (cpp/NativeCoreFunctions.cpp): one for each of the monitor's calls,
 * and its handle freed by its own call. Touches no hardware.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test, type TestContext } from "node:test";

import { ABI_VERSION, ClockDriftEventKind, ClockDriftMonitor } from "@shimmerresearch/host-core";
import { loadWasm } from "@shimmerresearch/host-core/wasm";

const root = new URL("../../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ?? new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const header = await readFile(new URL("include/shimmer_host_core.h", root), "utf8");
const generated = await readFile(new URL("../cpp/NativeCoreFunctions.cpp", import.meta.url), "utf8");

const T0 = 1_750_000_000; // 2025-06-15T15:06:40Z
const NAMES = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s";

/** A monitor, closed when its test ends. */
function monitor(t: TestContext, thresholds?: { deviceStepS?: number; hostStepS?: number }): ClockDriftMonitor {
  const drift = new ClockDriftMonitor(lib, thresholds);
  t.after(() => drift.close());
  return drift;
}

/** `n` readings every `everyS` seconds from T0, of a device whose clock runs `ppm` fast. */
function feed(drift: ClockDriftMonitor, n: number, ppm: number, everyS = 300): void {
  for (let i = 0; i < n; i++) {
    const since = i * everyS;
    drift.add(T0 + since, T0 + since + (ppm / 1e6) * since, 40, since * 1000);
  }
}

/** `actual` is `expected` to within `tolerance`: a millionth of it unless given. */
function near(actual: number | null, expected: number, tolerance = Math.abs(expected) * 1e-6): void {
  assert.ok(actual !== null && Math.abs(actual - expected) <= tolerance, `${actual} is not ${expected} to within ${tolerance}`);
}

/** `Core`'s name for a C function: its name without shimmer_host_core_, in camel case. */
const coreName = (cName: string): string =>
  cName.slice("shimmer_host_core_".length).replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

test("the binding is at the library's ABI and its codes are the header's", () => {
  assert.equal(ABI_VERSION, 53);
  assert.equal(lib.abiVersion, 53);
  const defined = new Map<string, number>();
  for (const line of header.split("\n")) {
    const fields = line.trim().split(/\s+/);
    if (fields.length >= 3 && fields[0] === "#define" && /^\d+$/.test(fields[2]!)) defined.set(fields[1]!, Number(fields[2]));
  }
  assert.equal(defined.get("SHIMMER_HOST_CORE_ABI_VERSION"), 53);
  const codes = Object.fromEntries([...defined].filter(([name]) => name.startsWith("SHIMMER_CLOCK_DRIFT_")));
  assert.deepEqual(
    codes,
    Object.fromEntries(Object.entries(ClockDriftEventKind).map(([name, code]) => [`SHIMMER_CLOCK_DRIFT_${name}`, code])),
  );
  // Every call the header declares for the monitor is one of the native core's functions, by the
  // name the shared classes call, and no other; and the monitor's handle is freed by its own call.
  const declared = [...new Set([...header.matchAll(/\bshimmer_host_core_clock_drift_\w+/g)].map((m) => m[0]))];
  const native = [...generated.matchAll(/^ {4}\{"(clockDrift\w*)", \d+, \w+\},$/gm)].map((m) => m[1]!);
  assert.deepEqual(native.sort(), declared.map(coreName).sort());
  assert.equal(declared.length, 15);
  assert.match(generated, /case Kind::ClockDrift:\n {6}shimmer_host_core_clock_drift_free\(/);
});

test("the fit recovers the rate a device drifts at", (t) => {
  const drift = monitor(t);
  assert.equal(drift.ppm, null);
  assert.equal(drift.elapsedMinutes, 0);
  feed(drift, 1, 100);
  assert.equal(drift.ppm, null);
  drift.reset();
  feed(drift, 12, 49.4);
  near(drift.ppm, 49.4, 0.0005);
  assert.deepEqual([drift.deviceSteps, drift.hostSteps], [0, 0]);
  near(drift.elapsedMinutes, 55);
});

test("a wall clock jump is this host's and starts the series again", (t) => {
  const drift = monitor(t);
  feed(drift, 5, 1000);
  const last = drift.readings.at(-1)!;
  // This host's clock is set back 1.4 s while its monotonic clock runs the usual 300 s.
  const event = drift.add(last.hostS + 300 - 1.4, last.deviceS + 300, 40, last.monotonicMs + 300_000);
  assert.equal(event.kind, ClockDriftEventKind.HOST_STEP);
  near(event.stepS, -1.4, 1e-6);
  assert.deepEqual([drift.hostSteps, drift.deviceSteps], [1, 0]);
  assert.equal(drift.readings.length, 1);
  assert.equal(drift.ppm, null);
});

test("a device clock step is counted and stays in the series", (t) => {
  const drift = monitor(t);
  feed(drift, 3, 0);
  let last = drift.readings.at(-1)!;
  let event = drift.add(last.hostS + 300, last.deviceS + 300 + 2.5, 40, last.monotonicMs + 300_000);
  assert.equal(event.kind, ClockDriftEventKind.DEVICE_STEP);
  near(event.stepS, 2.5, 1e-6);
  assert.deepEqual([drift.deviceSteps, drift.hostSteps], [1, 0]);
  assert.equal(drift.readings.length, 4);
  // A plain reading after it: no step.
  last = drift.readings.at(-1)!;
  event = drift.add(last.hostS + 300, last.deviceS + 300, 40, last.monotonicMs + 300_000);
  assert.deepEqual(event, { kind: ClockDriftEventKind.READING, stepS: 0 });
});

test("a new baseline keeps the step counts and a reset clears them", (t) => {
  const drift = monitor(t);
  feed(drift, 3, 0);
  const last = drift.readings.at(-1)!;
  drift.add(last.hostS + 300, last.deviceS + 302.5, 40, last.monotonicMs + 300_000);
  drift.rebaseline();
  assert.deepEqual(drift.readings, []);
  assert.equal(drift.deviceSteps, 1);
  // The first reading after it is never a step, though the offset has moved.
  assert.equal(drift.add(T0 + 5000, T0 + 9000, 40, 5_000_000).kind, ClockDriftEventKind.READING);
  drift.reset();
  assert.deepEqual(drift.readings, []);
  assert.deepEqual([drift.deviceSteps, drift.hostSteps], [0, 0]);
});

test("a host's own thresholds", (t) => {
  const own = monitor(t, { deviceStepS: 0.25, hostStepS: 0.125 });
  own.add(1024, 1024, 40, 0);
  // Half a second on the device's clock, which the library's own threshold lets through.
  assert.equal(own.add(1088, 1088.5, 40, 64_000).kind, ClockDriftEventKind.DEVICE_STEP);
  assert.equal(own.add(1152.25, 1152.5, 40, 128_000).kind, ClockDriftEventKind.HOST_STEP);
  const usual = monitor(t);
  usual.add(1024, 1024, 40, 0);
  assert.equal(usual.add(1088, 1088.5, 40, 64_000).kind, ClockDriftEventKind.READING);
  assert.throws(() => new ClockDriftMonitor(lib, { deviceStepS: 0.25 }), RangeError);
  assert.throws(() => new ClockDriftMonitor(lib, { hostStepS: 0.125 }), RangeError);
});

test("the readings and their CSV rows", (t) => {
  const drift = monitor(t);
  assert.deepEqual(drift.csvRows(), [NAMES]);
  feed(drift, 2, 100);
  assert.deepEqual(drift.readings[0], { hostS: T0, deviceS: T0, roundTripMs: 40, monotonicMs: 0, offsetS: 0 });
  const second = drift.readings[1]!;
  assert.deepEqual([second.hostS, second.roundTripMs, second.monotonicMs], [T0 + 300, 40, 300_000]);
  near(second.offsetS, 0.03, 1e-6);
  assert.deepEqual(drift.csvRows(), [
    NAMES,
    "2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000",
    "2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000",
  ]);
  const rows = drift.csvRows({ device: "Shimmer3R 95BC", transport: "ble", ppm_fit: 42.1, note: "  line1\r\nline2  " });
  assert.deepEqual(rows.slice(0, 5), ["# device: Shimmer3R 95BC", "# transport: ble", "# ppm_fit: 42.1", "# note: line1 line2", NAMES]);
  assert.equal(rows.length, 7);
});

test("a closed monitor throws", () => {
  const drift = new ClockDriftMonitor(lib);
  drift.close();
  drift.close();
  assert.throws(() => drift.add(T0, T0, 40, 0), /this ClockDriftMonitor is closed/);
  assert.throws(() => drift.ppm, /this ClockDriftMonitor is closed/);
});
