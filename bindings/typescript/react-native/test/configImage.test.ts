/**
 * The example app's configuration image (example/src/capture/configImage.ts and device.ts;
 * bindings/CAPTURE.md, "The configuration"), on the WebAssembly core with the recorded sensor, its
 * files in memory (test/stubs). Read from device: the configuration read again, the app's copy
 * replaced, the bytes that differ said, and unsaved edits asked about first; over USB the dock's own
 * read. Touches no hardware.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { registerHooks } from "node:module";
import { test } from "node:test";

import { RecordedSensor } from "@shimmerresearch/host-core";
import { loadWasm } from "@shimmerresearch/host-core/wasm";

const root = new URL("../../../../", import.meta.url);
const example = new URL("../example/src/", import.meta.url).href;
const modules: Record<string, URL> = {
  "@dr.pogodin/react-native-fs": new URL("stubs/react-native-fs.ts", import.meta.url),
  "react-native": new URL("stubs/react-native.ts", import.meta.url),
  "@shimmerresearch/host-core/capture": new URL("../../src/capture.ts", import.meta.url),
  "@shimmerresearch/host-core-react-native": new URL("stubs/host-core-react-native.ts", import.meta.url),
};
// The app's own imports, as Metro resolves them: its modules by name without their extension, and
// the platform's modules by the stubs.
registerHooks({
  resolve(specifier, context, next) {
    const stub = modules[specifier];
    if (stub) return next(stub.href, context);
    if (/^\.\.?\//.test(specifier) && !/\.\w+$/.test(specifier) && context.parentURL?.startsWith(example)) {
      return next(`${specifier}.ts`, context);
    }
    return next(specifier, context);
  },
});

const image = await import("../example/src/capture/configImage.ts");
const { Device } = await import("../example/src/capture/device.ts");
const { RECORDED_TRACES, RECORDED_USB_TRACES } = await import("../example/src/capture/recorded.ts");

const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ?? new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const traced = (names: readonly string[]): Promise<string[]> =>
  Promise.all(names.map((n) => readFile(new URL(`conformance/traces/${n}.trace`, root), "utf8")));
const FOLDER = "/documents/Shimmer Capture/image";

/** A device connected to the recorded sensor (on USB: the dock's), the sensor, and what it logged. */
async function connected(usb = false) {
  const sensor = new RecordedSensor(lib, await traced(usb ? RECORDED_USB_TRACES : RECORDED_TRACES));
  const log: string[] = [];
  const d = new Device(
    lib,
    { id: usb ? "recorded-usb" : "recorded", name: sensor.name, transport: usb ? "USB" : "Recorded", makeLink: () => sensor.link() },
    { onChange: () => undefined, onLog: (e: { text: string }) => log.push(e.text), folder: () => FOLDER },
  );
  await d.connect();
  return { d, sensor, log };
}

/** A setting of `edit` with a choice of options, set to another of them: an unsaved edit. */
function editSomething(edit: { settings: { key: string; options: { value: number }[]; readOnly?: boolean }[]; get(key: string): number; set(key: string, value: number): unknown }): string {
  for (const st of edit.settings) {
    if (st.readOnly || st.options.length < 2) continue;
    const now = edit.get(st.key);
    const other = st.options.find((o) => o.value !== now);
    if (!other) continue;
    try {
      edit.set(st.key, other.value);
      return st.key;
    } catch {
      // A value this configuration does not take: the next setting.
    }
  }
  throw new Error("no setting to change");
}

test("what Read from device asks first: nothing with no unsaved edit, and how many it replaces with some", () => {
  assert.equal(image.readQuestion(0), null);
  assert.equal(image.readQuestion(3), "Read from the device replaces your 3 unsaved configuration edit(s) with what the sensor holds now. Read it?");
  assert.match(image.READ_CANCELLED, /cancelled; the edits are kept$/);
});

test("Read from device: the configuration read again, the app's copy replaced, and the bytes that differ said", async () => {
  const { d, sensor, log } = await connected();
  try {
    assert.equal(d.f.configurationImage, null);
    // The recorded sensor answers its first reads in turn, as the trace recorded them (its second
    // is the read-back of the trace's own write): whatever that read finds is what the device holds.
    const first = Uint8Array.from(d.deviceConfiguration);
    let asked = 0;
    let v = await d.readConfiguration(0, () => (asked++, true));
    assert.equal(asked, 0, "nothing to lose, so nothing asked");
    assert.deepEqual(v?.differ, [...first.keys()].filter((i) => first[i] !== d.deviceConfiguration[i]));
    assert.equal(d.f.configurationReads, 1);

    // Nothing changes on the device from here: every byte is what the app held.
    const held = Uint8Array.from(d.deviceConfiguration);
    assert.ok(held.length > 128);
    v = await d.readConfiguration();
    assert.deepEqual(v, { tone: "ok", differ: [], text: `Read from the device: all ${held.length} bytes are what this page held.` });
    assert.equal(d.f.configurationReads, 2);
    assert.deepEqual(d.f.configurationImage, v);
    assert.ok(log.includes(v!.text));
    assert.ok(d.ready);

    // The device answers the next read of its first chunk with byte 10 changed: the library's read
    // replaces its copy, and the app says which byte.
    const reply = [0xff, 0x8d, 0x80, ...held.slice(0, 128)];
    reply[3 + 10]! ^= 0xff;
    sensor.failNext(0x8e, reply);
    v = await d.readConfiguration();
    assert.equal(v?.tone, "warn");
    assert.deepEqual(v?.differ, [10]);
    assert.equal(v?.text, "Read from the device: 1 byte differs from what this page held (at 10); the page now holds the device's.");
    assert.equal(d.f.configurationReads, 3);
    const now = d.deviceConfiguration;
    assert.equal(now[10], held[10]! ^ 0xff);
    assert.equal(now.filter((b: number, i: number) => b !== held[i]).length, 1, "the held copy is the device's now");
    // An edit taken now is of the new copy: nothing of it differs from the device's.
    const edit = d.editConfiguration()!;
    assert.deepEqual(Array.from(edit.bytes), Array.from(now));
    edit.close();
    assert.equal(d.f.errors, 0);
  } finally {
    await d.disconnect();
    sensor.free();
  }
});

test("Read from device with unsaved edits: asked first; a no reads nothing and keeps them, a yes replaces them", async () => {
  const { d, sensor, log } = await connected();
  try {
    const { changedBytes } = await import("../../src/capture.ts");
    const edit = d.editConfiguration()!;
    editSomething(edit);
    const unsaved = changedBytes(d.deviceConfiguration, edit.bytes);
    assert.ok(unsaved > 0);
    const writes = sensor.writes.length;

    const questions: string[] = [];
    assert.equal(await d.readConfiguration(unsaved, (q: string) => (questions.push(q), false)), null);
    assert.deepEqual(questions, [image.readQuestion(unsaved)]);
    assert.equal(sensor.writes.length, writes, "nothing was asked of the device");
    assert.equal(d.f.configurationReads, 0, "the view keeps its edit");
    assert.equal(d.f.configurationImage, null);
    assert.ok(log.includes(image.READ_CANCELLED));
    // With no answer given, the edits are kept too.
    assert.equal(await d.readConfiguration(unsaved), null);
    assert.equal(d.f.configurationReads, 0);

    const v = await d.readConfiguration(unsaved, async (q: string) => (questions.push(q), true));
    assert.equal(questions.length, 2);
    assert.ok(v !== null && v.tone !== "err", v?.text);
    assert.equal(d.f.configurationReads, 1, "the view takes its edit again, from the device's copy");
    assert.ok(sensor.writes.length > writes);
    edit.close();
  } finally {
    await d.disconnect();
    sensor.free();
  }
});

test("Read from device over USB: the dock's own read", async () => {
  const { d, sensor } = await connected(true);
  try {
    // The recorded dock answers its reads in turn, as recorded: read until it answers the same again.
    await d.readConfiguration();
    await d.readConfiguration();
    const held = Uint8Array.from(d.deviceConfiguration);
    assert.ok(held.length > 0);
    const v = await d.readConfiguration();
    assert.deepEqual(v, { tone: "ok", differ: [], text: `Read from the device: all ${held.length} bytes are what this page held.` });
    assert.equal(d.f.configurationReads, 3);
    assert.ok(d.ready);
  } finally {
    await d.disconnect();
    sensor.free();
  }
});

test("Read from device is one of the device's commands: refused while it is not connected, saying so", async () => {
  const { d, sensor, log } = await connected();
  await d.disconnect();
  assert.equal(await d.readConfiguration(), null);
  assert.ok(log.includes("reading the configuration from the device: not connected"));
  sensor.free();
});
