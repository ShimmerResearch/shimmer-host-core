/** What the traces do not cover: loading the module and the package's entry points here, and the rest
 * in conformance/api.ts, which the React Native example app runs on the native core too. */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { ABI_VERSION } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { apiTests } from "./conformance/api.ts";

const path =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("../../../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", import.meta.url);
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

test("the package's entry points: what every platform shares, the WebAssembly engine, the web's links", async () => {
  const pkg = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8")) as {
    exports: Record<string, { types: string; default: string }>;
  };
  assert.deepEqual(Object.keys(pkg.exports), [".", "./wasm", "./web", "./capture"]);
  for (const [entry, file] of [[".", "index"], ["./wasm", "wasm"], ["./web", "web"], ["./capture", "capture"]] as const) {
    assert.deepEqual(pkg.exports[entry], { types: `./dist/${file}.d.ts`, default: `./dist/${file}.js` });
  }
  const shared: Record<string, unknown> = await import("../src/index.ts");
  const wasm: Record<string, unknown> = await import("../src/wasm.ts");
  const web: Record<string, unknown> = await import("../src/web.ts");
  for (const name of ["LogAndStream", "ShimmerSession", "TraceSensor", "UpdateChannelError", "SHIMMER3R_GATT"]) {
    assert.ok(name in shared, `${name} is shared`);
  }
  for (const name of ["WasmCore", "loadWasm"]) assert.ok(name in wasm && !(name in shared), `${name} is /wasm's`);
  for (const name of ["BleLink", "requestShimmer", "whenModuleUpdateIdle", "SerialLink", "requestSerialPort"]) {
    assert.ok(name in web && !(name in shared), `${name} is /web's`);
  }
  const lib = await loadWasm(bytes);
  assert.equal(lib.constructor, shared.LogAndStream, "/wasm's library is the shared LogAndStream");
});

test("nothing the shared or the capture entry point imports reaches WebAssembly or a browser's API", async () => {
  // React Native's engine has neither; an app there imports the shared entry point and its own engine.
  const src = new URL("../src/", import.meta.url);
  const reached = new Set<string>();
  const todo = ["index.ts", "capture.ts"];
  while (todo.length > 0) {
    const file = todo.pop()!;
    if (reached.has(file)) continue;
    reached.add(file);
    const text = await readFile(new URL(file, src), "utf8");
    for (const m of text.matchAll(/from "\.\/([^"]+\.ts)"/g)) todo.push(m[1]!);
  }
  for (const file of ["wasm.ts", "web.ts", "ble.ts", "serial.ts"]) {
    assert.ok(!reached.has(file), `index.ts reaches ${file}`);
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
    ].map(async (name) => [
      name,
      await readFile(new URL(`../../../conformance/traces/${name}`, import.meta.url), "utf8"),
    ]),
  ),
);
for (const [name, run] of apiTests(await loadWasm(bytes), traces, assert)) test(name, run);
