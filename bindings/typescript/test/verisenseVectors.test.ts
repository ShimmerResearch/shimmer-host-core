/**
 * Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through
 * the TypeScript binding on the WebAssembly core: conformance/verisense.ts, which the React Native
 * example app runs on the native core too.
 */

import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { test } from "node:test";

import { loadWasm } from "../src/wasm.ts";
import type { Equal } from "./conformance/common.ts";
import { replayVerisenseVectors } from "./conformance/verisense.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const VECTORS = new URL("conformance/verisense/", root);

const equal: Equal = (got, expected, where) => assert.deepEqual(got, expected, where);

const lib = await loadWasm(await readFile(wasm));
const names = (await readdir(VECTORS)).filter((n) => n.endsWith(".vectors")).sort();

test("there are Verisense vectors", () => {
  assert.equal(names.length, 6);
});

for (const name of names) {
  test(`${name} replays identically`, async () => {
    replayVerisenseVectors(lib, await readFile(new URL(name, VECTORS), "utf8"), equal);
  });
}
