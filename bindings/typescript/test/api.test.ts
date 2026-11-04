/** What the traces do not cover: loading the module, and misuse of a protocol or a reader. */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { ABI_VERSION, Format, State } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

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
  assert.deepEqual(Object.keys(pkg.exports), [".", "./wasm", "./web"]);
  for (const [entry, file] of [[".", "index"], ["./wasm", "wasm"], ["./web", "web"]] as const) {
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

test("nothing the shared entry point imports reaches WebAssembly or a browser's API", async () => {
  // React Native's engine has neither; an app there imports the shared entry point and its own engine.
  const src = new URL("../src/", import.meta.url);
  const reached = new Set<string>();
  const todo = ["index.ts"];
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

test("a protocol starts DISCONNECTED, with no channels and nothing due", async () => {
  const lib = await loadWasm(bytes);
  const p = lib.protocol();
  assert.equal(p.state, State.DISCONNECTED);
  assert.equal(p.nextDeadline, null);
  assert.ok(Number.isNaN(p.samplingRate));
  assert.deepEqual(p.channels, []);
  assert.throws(() => p.channelIndex("Timestamp", Format.RAW), /Timestamp \(raw\) is not a channel/);
  p.close();
});

test("connect asks for nothing until the link has been quiet, then the first tick starts the handshake", async () => {
  const lib = await loadWasm(bytes);
  const p = lib.protocol();
  const out = p.connect(1000, 1_700_000_000_000);
  assert.deepEqual(out.writes, []);
  assert.equal(p.state, State.CONNECTING);
  const due = p.nextDeadline;
  assert.ok(due !== null && due > 1000);
  assert.ok(p.tick(due, 1_700_000_000_000 + due - 1000).writes.length > 0);
  p.close();
});

test("a closed protocol or reader refuses every call, and closes twice", async () => {
  const lib = await loadWasm(bytes);
  const p = lib.protocol();
  p.close();
  p.close();
  assert.throws(() => p.tick(), /closed/);
  assert.throws(() => p.state, /closed/);
  const f = lib.sdDataFile();
  f.close();
  f.close();
  assert.throws(() => f.receive(new Uint8Array(4)), /closed/);
});

test("protocols made from one module are independent", async () => {
  const lib = await loadWasm(bytes);
  const a = lib.protocol();
  const b = lib.protocol();
  a.connect(0, 0);
  assert.equal(a.state, State.CONNECTING);
  assert.equal(b.state, State.DISCONNECTED);
  a.close();
  b.close();
});

test("a host reads the configuration and the device it came from", async () => {
  // In this trace the device's configuration, as the handshake read it, is written back unchanged.
  const trace = await readFile(new URL("../../../conformance/traces/config_bytes_unchanged.trace", import.meta.url), "utf8");
  const lib = await loadWasm(bytes);
  const p = lib.protocol();
  assert.equal(p.configuration.length, 0);
  assert.equal(p.deviceIdentity, null);
  const unhex = (h: string) => Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16));
  let written = new Uint8Array(0);
  for (const line of trace.split("\n").filter((l) => l.startsWith("call\t"))) {
    const [, op, m, w, arg] = line.split("\t");
    const [mono, wall] = [Number(m), Number(w)];
    if (op === "writeconfig") {
      written = unhex(arg!);
      break;
    }
    if (op === "connect") p.connect(mono, wall);
    else if (op === "receive") p.receive(unhex(arg!), mono, wall);
    else if (op === "tick") p.tick(mono, wall);
  }
  assert.equal(p.configuration.length, 384);
  assert.deepEqual(p.configuration, written);
  assert.deepEqual(p.deviceIdentity, {
    hardwareVersion: 10,
    firmwareIdentifier: 3,
    firmwareMajor: 1,
    firmwareMinor: 1,
    firmwareInternal: 16,
    expansionBoardId: 48,
    expansionBoardRevision: 8,
    expansionBoardSpecial: 1,
  });
  p.close();
});
