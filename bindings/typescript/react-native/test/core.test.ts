/**
 * The native core's functions (cpp/NativeCoreFunctions.cpp) held to the C header they are generated
 * from and to the `Core` the TypeScript binding's classes call (bindings/typescript/src/core.ts):
 * the file is what the header makes, and it has one function for each of Core's methods, by the
 * same name, taking as many arguments. What each does is checked on a device, by the example app's
 * replay of every conformance trace and Verisense vector file.
 */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

// @ts-expect-error: a plain JavaScript module, with no declarations
import { HEADER_PATH, OUTPUT_PATH, generate, jsName, parseHeader } from "../scripts/generate-core.mjs";

const header: string = await readFile(HEADER_PATH, "utf8");
const generated = await readFile(OUTPUT_PATH, "utf8");
const coreSource = await readFile(new URL("../../src/core.ts", import.meta.url), "utf8");

/** Core's methods and how many arguments each takes, from its declaration. */
function coreMethods(): Map<string, number> {
  const start = coreSource.indexOf("export interface Core {");
  const body = coreSource.slice(start, coreSource.indexOf("\n}\n", start));
  const methods = new Map<string, number>();
  for (const m of body.matchAll(/^ {2}(\w+)\(([^)]*)\)/gm)) {
    const params = m[2]!
      .split(",")
      .map((p) => p.trim())
      .filter((p) => p !== "");
    methods.set(m[1]!, params.length);
  }
  return methods;
}

/** The generated functions and the argument counts they check, from the file's table. */
function generatedFunctions(): Map<string, number> {
  const table = new Map<string, number>();
  for (const m of generated.matchAll(/^ {4}\{"(\w+)", (\d+), \w+\},$/gm)) table.set(m[1]!, Number(m[2]));
  return table;
}

test("the generated functions are what the header makes: run npm run generate after changing it", () => {
  assert.equal(generated, generate(header));
});

test("there is a native function for each of Core's methods, and none that Core does not have", () => {
  const core = coreMethods();
  const native = generatedFunctions();
  assert.ok(core.size >= 190, `Core has ${core.size} methods`);
  assert.deepEqual([...native.keys()].sort(), [...core.keys()].sort());
});

test("each native function takes as many arguments as Core's method", () => {
  const core = coreMethods();
  for (const [name, argc] of generatedFunctions()) assert.equal(argc, core.get(name), name);
});

test("each C function but WebAssembly's buffers is one of them, named as Core names it", () => {
  const names = (parseHeader(header) as { name: string }[])
    .map((f) => f.name)
    .filter((n) => !/_buffer_(alloc|free)$/.test(n))
    .map((n) => jsName(n) as string);
  assert.deepEqual(names.sort(), [...generatedFunctions().keys()].sort());
});

test("the script run from the command line checks the file, on Windows as elsewhere", () => {
  // It once compared its own URL with `file://` and the script's path, which never matches a
  // Windows path, so run there it did nothing and said nothing, and `--check` passed whatever the
  // file held.
  const script = fileURLToPath(new URL("../scripts/generate-core.mjs", import.meta.url));
  const run = spawnSync(process.execPath, [script, "--check"], { encoding: "utf8" });
  assert.match(run.stdout + run.stderr, /cpp\/NativeCoreFunctions\.cpp is (not )?what the header makes/);
});
