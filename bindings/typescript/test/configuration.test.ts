/**
 * The configuration editor on the WebAssembly core: conformance/configuration.ts, which the React
 * Native example app runs on the native core too.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { loadWasm } from "../src/wasm.ts";
import { configurationTests } from "./conformance/configuration.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const name = "config_bytes_unchanged.trace";
const traces = { [name]: await readFile(traceUrl(name), "utf8") };

for (const [testName, run] of configurationTests(lib, traces, assert)) test(testName, run);
