/** What the traces do not cover: loading the module and the package's entry points here, and the rest
 * in conformance/api.ts, which the React Native example app runs on the native core too. */

import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { test } from "node:test";

import { ABI_VERSION } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { apiTests } from "./conformance/api.ts";
import { traceUrl } from "./traceFiles.ts";

const path =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("../../../target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", import.meta.url);
const bytes = await readFile(path);

test("loads from bytes, a compiled module or a fetch's response", async () => {
  for (const source of [bytes, await WebAssembly.compile(bytes), new Response(bytes)]) {
    const lib = await loadWasm(source);
    assert.equal(lib.abiVersion, ABI_VERSION);
    assert.match(lib.version, /^\d+\.\d+\.\d+/);
  }
});

test("refuses a response that is not the module", async () => {
  await assert.rejects(loadWasm(new Response("not found", { status: 404 })), /could not be fetched: 404/);
});

/** The package's entry points beside the root: a module per product family, then the transports' and
 * the platforms'. */
const FAMILIES = ["logandstream", "smartdock", "neurolynq", "verisense", "if820"] as const;
const PLATFORMS = ["gatt", "wasm", "web", "capture"] as const;

test("the package's entry points: what every family shares, a module per family, the BLE link, the WebAssembly engine, the web's links", async () => {
  const pkg = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8")) as {
    types: string;
    exports: Record<string, { types: string; default: string }>;
    typesVersions: Record<string, Record<string, string[]>>;
  };
  const subpaths = [...FAMILIES, ...PLATFORMS];
  assert.deepEqual(Object.keys(pkg.exports), [".", ...subpaths.map((s) => `./${s}`), "./shimmer_host_core.wasm"]);
  // The core itself, which the published package carries (tools/prepack.mjs).
  assert.equal(pkg.exports["./shimmer_host_core.wasm"], "./dist/shimmer_host_core.wasm");
  for (const [entry, file] of [[".", "index"], ...subpaths.map((s) => [`./${s}`, s])] as const) {
    assert.deepEqual(pkg.exports[entry], { types: `./dist/${file}.d.ts`, default: `./dist/${file}.js` });
  }
  // For a consumer on moduleResolution node, which reads no exports.
  assert.equal(pkg.types, "./dist/index.d.ts");
  assert.deepEqual(pkg.typesVersions, { "*": Object.fromEntries(subpaths.map((s) => [s, [`./dist/${s}.d.ts`]])) });

  const shared: Record<string, unknown> = await import("../src/index.ts");
  const wasm: Record<string, unknown> = await import("../src/wasm.ts");
  const web: Record<string, unknown> = await import("../src/web.ts");
  const gatt: Record<string, unknown> = await import("../src/gatt.ts");
  const family: Record<string, Record<string, unknown>> = {
    logandstream: await import("../src/logandstream.ts"),
    smartdock: await import("../src/smartdock.ts"),
    neurolynq: await import("../src/neurolynq.ts"),
    verisense: await import("../src/verisense.ts"),
    if820: await import("../src/if820.ts"),
  };
  for (const name of ["HostCore", "Reconnector", "ClockDriftMonitor", "TraceSensor", "UpdateChannelError", "State", "FactoryTestReport", "FileRecords"]) {
    assert.ok(name in shared, `${name} is shared`);
  }
  const owns: Record<string, string[]> = {
    logandstream: [
      "LogAndStreamProtocol",
      "ShimmerSession",
      "Configuration",
      "SdDataFile",
      "DockProtocol",
      "planStreamResume",
      "SHIMMER3R_GATT",
      "isShimmer",
      "DeviceStatus",
      "SdResult",
    ],
    smartdock: ["SmartDockProtocol", "SmartDockSession", "ActiveSlot", "SmartDockResult"],
    neurolynq: ["SpanProtocol", "NodeProtocol", "NeuroLynqPlanner", "probePort", "checkGqFile", "RadioFrame", "SpanResult"],
    verisense: ["VerisenseSession", "VerisenseMessages", "VerisenseDfu", "parseVerisenseCalibration"],
    if820: ["If820Update", "if820UpdateAvailable", "IF820_UPDATE_GATT"],
  };
  for (const [name, names] of Object.entries(owns)) {
    for (const n of names) {
      assert.ok(n in family[name]!, `${n} is /${name}'s`);
      assert.ok(!(n in shared), `${n} is not shared`);
      for (const other of FAMILIES) if (other !== name) assert.ok(!(n in family[other]!), `${n} is not /${other}'s`);
    }
  }
  // No entry exports what another does, and none a name the same as its module's.
  const seen = new Map<string, string>();
  for (const [entry, names] of [["index", shared], ...Object.entries(family)] as const) {
    assert.ok(!Object.keys(names).some((n) => n.toLowerCase() === entry), `/${entry} exports a name like its own`);
    for (const n of Object.keys(names)) {
      assert.ok(!seen.has(n), `${n} is both /${seen.get(n)}'s and /${entry}'s`);
      seen.set(n, entry);
    }
  }
  for (const name of ["WasmCore", "loadWasm"]) assert.ok(name in wasm && !(name in shared), `${name} is /wasm's`);
  for (const name of ["GattLink", "whenGattIdle"]) assert.ok(name in gatt && !(name in shared), `${name} is /gatt's`);
  for (const name of ["BleLink", "requestShimmer", "whenModuleUpdateIdle", "SerialLink", "requestSerialPort"]) {
    assert.ok(name in web && !(name in shared), `${name} is /web's`);
  }
  const lib = await loadWasm(bytes);
  assert.equal(lib.constructor, shared.HostCore, "/wasm's library is the shared HostCore");
});

/** The files an entry point reaches through its imports, type-only ones included. */
async function reachedFrom(entries: readonly string[]): Promise<Set<string>> {
  const src = new URL("../src/", import.meta.url);
  const reached = new Set<string>();
  const todo = entries.map((e) => new URL(e, src).href);
  while (todo.length > 0) {
    const file = todo.pop()!;
    if (reached.has(file)) continue;
    reached.add(file);
    const text = await readFile(new URL(file), "utf8");
    for (const m of text.matchAll(/from "(\.\.?\/[^"]+\.ts)"/g)) todo.push(new URL(m[1]!, file).href);
  }
  return new Set([...reached].map((f) => f.slice(src.href.length)));
}

test("nothing the shared, a family's or the capture entry point imports reaches WebAssembly or a browser's API", async () => {
  // React Native's engine has neither; an app there imports these entry points and its own engine.
  const src = new URL("../src/", import.meta.url);
  const reached = await reachedFrom(["index.ts", ...FAMILIES.map((f) => `${f}.ts`), "capture.ts"]);
  for (const file of ["wasm.ts", "web.ts", "ble.ts", "serial.ts", "gatt.ts"]) {
    assert.ok(!reached.has(file), `an entry point reaches ${file}`);
  }
  for (const file of reached) {
    const code = (await readFile(new URL(file, src), "utf8"))
      .split("\n")
      .filter((line) => !/^\s*(\*|\/\/|\/\*)/.test(line))
      .join("\n");
    for (const api of [/\bWebAssembly\b/, /\bnavigator\b/, /\bdocument\./, /\bfetch\(/]) {
      assert.doesNotMatch(code, api, `${file} uses ${api.source}`);
    }
  }
});

/** Each import of a src file, type-only ones included, as a path under src/. */
async function importsOf(file: string): Promise<string[]> {
  const src = new URL("../src/", import.meta.url);
  const text = await readFile(new URL(file, src), "utf8");
  return [...text.matchAll(/^(?:import|export)[^;]*? from "(\.\.?\/[^"]+\.ts)";/gms)].map((m) =>
    new URL(m[1]!, new URL(file, src)).href.slice(src.href.length),
  );
}

/** A family's files: its entry point, and those in its folder. */
const familyOf = (file: string): string | undefined => FAMILIES.find((f) => file === `${f}.ts` || file.startsWith(`${f}/`));

test("what every family shares names no family's type and runs without any family's code", async () => {
  // The two the placement rule allows: the recorded sensor is a layer over every family, and the
  // link's update channel returns the IF820's update service (bindings/HOST.md).
  const allowed = (file: string, target: string): boolean =>
    file === "traceSensor.ts" || (file === "link.ts" && target === "if820/gatt.ts");
  const todo = ["index.ts"];
  const reached = new Set<string>();
  while (todo.length > 0) {
    const file = todo.pop()!;
    if (reached.has(file)) continue;
    reached.add(file);
    for (const target of await importsOf(file)) {
      if (familyOf(target) === undefined) todo.push(target);
      else assert.ok(allowed(file, target), `${file} imports ${target}`);
    }
  }
});

test("a family names only what every family shares, and the families the placement rule lets it", async () => {
  // neurolynq may name verisense, as the crate's does. The crate's if820 names logandstream; here
  // logandstream's session names if820 instead, to update the Shimmer3R's Bluetooth module, so
  // if820 names no logandstream and the two make no cycle. None names a transport.
  const lets: Record<string, string[]> = { neurolynq: ["verisense"], logandstream: ["if820"] };
  const outside = ["gatt.ts", "ble.ts", "serial.ts", "web.ts", "wasm.ts", "capture.ts"];
  const src = new URL("../src/", import.meta.url);
  for (const family of FAMILIES) {
    const files = [`${family}.ts`];
    const folder = new URL(`${family}/`, src);
    for (const name of await readdir(folder)) if (name.endsWith(".ts")) files.push(`${family}/${name}`);
    for (const file of files) {
      for (const target of await importsOf(file)) {
        assert.ok(!outside.includes(target), `${file} imports ${target}`);
        const other = familyOf(target);
        if (other === undefined || other === family) continue;
        assert.ok((lets[family] ?? []).includes(other), `${file} imports ${target}`);
        assert.ok(target !== `${other}.ts`, `${file} imports /${other}'s entry point`);
      }
    }
  }
});

const traces = Object.fromEntries(
  await Promise.all(
    [
      "config_bytes_unchanged.trace",
      "sd_a_record_reordered_after_a_wrap.trace",
      "dock_connect_shimmer3r.trace",
      "sd_session_a_file_refused.trace",
      "factory_test_everything_fail.trace",
      "event_channel_probe_answered.trace",
      "audio_probe_answered.trace",
      "sd_shimmer3r_imu_gsr_bmp390.trace",
      "calibration_warning_stale_ln_accel_default.trace",
      "calibration_warning_none.trace",
      "sd_calibration_warning_stale_ln_accel_default.trace",
      "if820_shimmer3r_v1_01_022.trace",
      "verisense_session_clock_read_and_set.trace",
      "if820_refused_on_shimmer3.trace",
      "if820_refused_before_v1_01_022.trace",
      "dock_connect_shimmer3.trace",
      "dock_range_change_with_the_cards_calibration_file.trace",
    ].map(async (name) => [
      name,
      await readFile(traceUrl(name), "utf8"),
    ]),
  ),
);
for (const [name, run] of apiTests(await loadWasm(bytes), traces, assert)) test(name, run);
