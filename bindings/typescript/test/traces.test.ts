/**
 * Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
 * TypeScript binding on the WebAssembly core: conformance/traces.ts, which the React Native example
 * app runs on the native core too.
 *
 * The module is target/wasm32-unknown-unknown/release/shimmer_host_core.wasm (cargo build
 * --release --target wasm32-unknown-unknown), or the file SHIMMER_HOST_CORE_WASM names.
 */

import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { test } from "node:test";

import { If820Update, type LogAndStream } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import type { Equal } from "./conformance/common.ts";
import { replayTrace } from "./conformance/traces.ts";

const root = new URL("../../../", import.meta.url);
const TRACES = new URL("conformance/traces/", root);

export async function loadLibrary(): Promise<LogAndStream> {
  const path =
    process.env.SHIMMER_HOST_CORE_WASM ??
    new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
  return loadWasm(await readFile(path));
}

const equal: Equal = (got, expected, where) => assert.deepEqual(got, expected, where);

const lib = await loadLibrary();
const names = (await readdir(TRACES)).filter((n) => n.endsWith(".trace")).sort();

test("there are traces", () => {
  assert.ok(names.length >= 20);
  assert.ok(names.filter((n) => n.startsWith("sd_")).length >= 7);
  assert.ok(names.filter((n) => n.startsWith("if820_")).length >= 10);
  assert.ok(names.filter((n) => n.startsWith("dock_")).length >= 20);
  assert.ok(names.filter((n) => n.startsWith("smart_dock_")).length >= 20);
  assert.ok(names.filter((n) => n.startsWith("sd_session_")).length >= 3);
  assert.ok(names.filter((n) => n.startsWith("factory_report_")).length >= 7);
  assert.ok(names.filter((n) => n.startsWith("streaming_and_logging_")).length >= 2);
  assert.ok(names.filter((n) => n.startsWith("factory_report_verisense_")).length >= 4);
  assert.ok(names.filter((n) => n.startsWith("verisense_session_")).length >= 19);
  assert.ok(names.filter((n) => n.startsWith("verisense_dfu_")).length >= 6);
  assert.ok(names.filter((n) => n.startsWith("event_channel_")).length >= 14);
  assert.ok(names.filter((n) => n.startsWith("audio_")).length >= 10);
  assert.ok(names.filter((n) => n.startsWith("file_records_")).length >= 3);
  assert.ok(names.filter((n) => n.startsWith("timeline_")).length >= 3);
  assert.ok(names.includes("button_mode_parts.trace"));
  assert.ok(names.filter((n) => n.startsWith("reconnect_")).length >= 5);
});

test("a chunk size that is not a whole positive number is refused before anything", () => {
  for (const bad of [-1, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
    assert.throws(() => lib.if820Update(new Uint8Array(4), bad), RangeError);
  }
  assert.ok(lib.if820Update(new Uint8Array(4), 0) instanceof If820Update);
});

for (const name of names) {
  test(name.replace(/\.trace$/, ""), async () => {
    replayTrace(lib, await readFile(new URL(name, TRACES), "utf8"), equal);
  });
}

// The staged traces (conformance/README.md): calls the C ABI carries that not every binding has
// yet, which this binding does.
const STAGED = new URL("conformance/staged-traces/", root);
const staged = (await readdir(STAGED)).filter((n) => n.endsWith(".trace")).sort();

test("there are staged traces", () => {
  assert.ok(staged.filter((n) => n.startsWith("span_")).length >= 8);
});

for (const name of staged) {
  test(`staged ${name.replace(/\.trace$/, "")}`, async () => {
    replayTrace(lib, await readFile(new URL(name, STAGED), "utf8"), equal);
  });
}

// A NeuroLynQ node's, in their own folder.
const NODE_STAGED = new URL("node/", STAGED);
const nodeStaged = (await readdir(NODE_STAGED)).filter((n) => n.endsWith(".trace")).sort();

test("there are node traces", () => {
  assert.ok(nodeStaged.length >= 10);
});

for (const name of nodeStaged) {
  test(`staged node/${name.replace(/\.trace$/, "")}`, async () => {
    replayTrace(lib, await readFile(new URL(name, NODE_STAGED), "utf8"), equal);
  });
}
