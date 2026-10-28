/** What the traces do not cover: loading the module, and misuse of a protocol or a reader. */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { ABI_VERSION, Format, LogAndStream, State } from "../src/index.ts";

const path =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("../../../target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", import.meta.url);
const bytes = await readFile(path);

test("loads from bytes, a compiled module or a fetch's response", async () => {
  for (const source of [bytes, await WebAssembly.compile(bytes), new Response(bytes)]) {
    const lib = await LogAndStream.load(source);
    assert.equal(lib.abiVersion, ABI_VERSION);
    assert.match(lib.version, /^\d+\.\d+\.\d+/);
  }
});

test("refuses a response that is not the module", async () => {
  await assert.rejects(LogAndStream.load(new Response("not found", { status: 404 })), /could not be fetched: 404/);
});

test("a protocol starts DISCONNECTED, with no channels and nothing due", async () => {
  const lib = await LogAndStream.load(bytes);
  const p = lib.protocol();
  assert.equal(p.state, State.DISCONNECTED);
  assert.equal(p.nextDeadline, null);
  assert.ok(Number.isNaN(p.samplingRate));
  assert.deepEqual(p.channels, []);
  assert.throws(() => p.channelIndex("Timestamp", Format.RAW), /Timestamp \(raw\) is not a channel/);
  p.close();
});

test("connect asks for nothing until the link has been quiet, then the first tick starts the handshake", async () => {
  const lib = await LogAndStream.load(bytes);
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
  const lib = await LogAndStream.load(bytes);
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
  const lib = await LogAndStream.load(bytes);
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
  const lib = await LogAndStream.load(bytes);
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
