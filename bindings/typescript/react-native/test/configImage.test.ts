/**
 * The example app's configuration image (example/src/capture/configImage.ts and device.ts;
 * bindings/CAPTURE.md, "The configuration"), on the WebAssembly core with the recorded sensor, its
 * files in memory (test/stubs). Read from device: the configuration read again, the app's copy
 * replaced, the bytes that differ said, and unsaved edits asked about first; over USB the dock's own
 * read. Save .bin and Load .bin: the edit as it stands saved under the image's name, a file of
 * another length refused, a loaded file in the edit's place and written only by Write; and what a
 * write's read-back says against what was written. Touches no hardware.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { registerHooks } from "node:module";
import { test } from "node:test";

import { RecordedSensor } from "@shimmerresearch/host-core";
import { loadWasm } from "@shimmerresearch/host-core/wasm";
import { traceUrl } from "../../test/traceFiles.ts";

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
const capture = await import("../../src/capture.ts");
const fs = await import("./stubs/react-native-fs.ts");

const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ?? new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const traced = (names: readonly string[]): Promise<string[]> =>
  Promise.all(names.map((n) => readFile(traceUrl(n), "utf8")));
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
    const { changedBytes } = capture;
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

// --- Save .bin, Load .bin and the read-back verdict ---------------------------------------------------

test("what the log says of an image saved and loaded, and which file can be this sensor's image", async () => {
  assert.equal(
    image.imageSavedLine("Shimmer3R_2F31_config_20261103_142501.bin", 384),
    "the working configuration image saved as Shimmer3R_2F31_config_20261103_142501.bin (384 bytes, as edited, not as the sensor holds it)",
  );
  assert.equal(image.imageLoadedLine("a.bin", 384, 2), "a.bin: 384 bytes loaded as the working image; 2 differ from the sensor's. Nothing is written until Write");

  const { d, sensor } = await connected();
  try {
    const own = Uint8Array.from(d.deviceConfiguration);
    const id = d.deviceIdentity!;
    // A file of another length is not a configuration image for this sensor: nothing is made.
    for (const length of [0, 10, own.length - 1, own.length + 1]) {
      const refused = image.loadImage(lib, "short.bin", new Uint8Array(length), own, id);
      assert.equal(refused.edit, null);
      assert.equal(refused.refusal, `this file holds ${length} byte(s), and this sensor's configuration is ${own.length}: it is not a configuration image for this sensor`);
      assert.equal(refused.text, `short.bin: ${refused.refusal}`);
    }
    // The device's own bytes load as themselves, none differing.
    const same = image.loadImage(lib, "own.bin", own, own, id);
    assert.equal(same.refusal, null);
    assert.deepEqual(Array.from(same.edit!.bytes), Array.from(own));
    assert.equal(same.text, image.imageLoadedLine("own.bin", own.length, 0));
    same.edit!.close();
  } finally {
    await d.disconnect();
    sensor.free();
  }
});

test("Save .bin, then Load .bin: the edit as it stands saved under the image's name; a file of another length refused; a loaded file in the edit's place, written only by Write, and the read-back verdict after it", async () => {
  const { d, sensor, log } = await connected();
  try {
    const own = Uint8Array.from(d.deviceConfiguration);
    const edit = d.editConfiguration()!;
    editSomething(edit);
    const edited = Uint8Array.from(edit.bytes);
    const differ = capture.changedBytes(own, edited);
    assert.ok(differ > 0);
    // The image's rows mark the bytes the edit changed, and no others.
    const marked = d.imageRows(edit).flatMap((r: { bytes: { at: number; changed: boolean }[] }) => r.bytes.filter((b) => b.changed).map((b) => b.at));
    assert.deepEqual(marked, [...own.keys()].filter((i) => own[i] !== edited[i]));

    // Save .bin: the edit, not what the sensor holds.
    const writes = sensor.writes.length;
    const path: string = await d.saveConfigurationImage(edit);
    const name = path.slice(path.lastIndexOf("/") + 1);
    assert.equal(path, `${FOLDER}/${name}`);
    assert.match(name, /^Shimmer3R_[0-9A-F]{4}_config_\d{8}_\d{6}\.bin$/);
    assert.equal(name.replace(/\d{8}_\d{6}/, ""), capture.configurationImageName(d.f.hardware, d.f.macAddress, 0).replace(/\d{8}_\d{6}/, ""));
    assert.deepEqual(Array.from(fs.files.get(path)!), Array.from(edited));
    assert.ok(log.includes(image.imageSavedLine(name, edited.length)));
    edit.close();

    // Load .bin: a file of another length is refused, saying why, and nothing is taken.
    assert.equal(d.loadConfigurationImage("other.bin", edited.subarray(0, 100)), null);
    assert.equal(d.f.configurationImage?.tone, "err");
    assert.match(d.f.configurationImage!.text, /^other\.bin: this file holds 100 byte\(s\), and this sensor's configuration is \d+: it is not a configuration image for this sensor$/);
    assert.ok(log.includes(d.f.configurationImage!.text));

    // The saved file loads in the edit's place: its bytes, differing from the sensor's as the edit did.
    const loaded = d.loadConfigurationImage(name, fs.files.get(path)!)!;
    assert.ok(loaded);
    assert.deepEqual(Array.from(loaded.bytes), Array.from(edited));
    assert.equal(d.f.configurationImage, null, "the refusal's banner is gone");
    assert.ok(log.includes(image.imageLoadedLine(name, edited.length, differ)));
    // Nothing reached the sensor: not by Save, not by Load.
    assert.equal(sensor.writes.length, writes);
    assert.deepEqual(Array.from(d.deviceConfiguration), Array.from(own));

    // Only Write writes it; what reads back is compared with what was written.
    const r = (await d.writeConfiguration(loaded)) as { complete: boolean; message: string } | null;
    assert.ok(r?.complete, r?.message ?? log.slice(-3).join("; "));
    assert.ok(sensor.writes.length > writes);
    const v = d.f.configurationImage!;
    assert.equal(v.tone, "ok", v.text);
    assert.equal(v.text, "Verified: the configuration read back matches what was written, apart from the bytes the firmware rewrites (the MAC address and the configuration-file flag).");
    assert.ok(log.includes(v.text));
    assert.equal(capture.readBackVerdict(loaded.bytes, d.deviceConfiguration, (d.session as { configRewrittenRanges: never[] }).configRewrittenRanges).tone, "ok");
    loaded.close();
  } finally {
    await d.disconnect();
    sensor.free();
  }
});

test("the image's rows after a Read from device: the bytes that read found different are marked, until a write", async () => {
  const { d, sensor } = await connected();
  try {
    // The recorded sensor's first reads are answered in turn, as recorded: read until it settles.
    await d.readConfiguration();
    await d.readConfiguration();
    const held = Uint8Array.from(d.deviceConfiguration);
    const reply = [0xff, 0x8d, 0x80, ...held.slice(0, 128)];
    reply[3 + 10]! ^= 0xff;
    sensor.failNext(0x8e, reply);
    assert.deepEqual((await d.readConfiguration())?.differ, [10]);
    const edit = d.editConfiguration()!;
    const differs = (): number[] => d.imageRows(edit).flatMap((r: { bytes: { at: number; differs?: boolean }[] }) => r.bytes.filter((b) => b.differs).map((b) => b.at));
    assert.deepEqual(differs(), [10]);
    assert.equal(d.imageRows(edit).length, Math.ceil(held.length / 16));
    assert.equal(d.imageRows(edit)[0].address, "0000");
    edit.close();
  } finally {
    await d.disconnect();
    sensor.free();
  }
});

test("over USB: a write's read-back is compared too, and an image saves and loads the same way", async () => {
  const { d, sensor, log } = await connected(true);
  try {
    const own = Uint8Array.from(d.deviceConfiguration);
    const edit = d.editConfiguration()!;
    const path: string = await d.saveConfigurationImage(edit);
    assert.deepEqual(Array.from(fs.files.get(path)!), Array.from(own));
    edit.close();
    assert.equal(d.loadConfigurationImage("short.bin", own.subarray(1)), null);
    const loaded = d.loadConfigurationImage("own.bin", own)!;
    assert.deepEqual(Array.from(loaded.bytes), Array.from(own));
    const r = (await d.writeConfiguration(loaded)) as { complete: boolean; message: string } | null;
    assert.ok(r?.complete, r?.message ?? log.slice(-3).join("; "));
    assert.deepEqual(d.f.configurationImage, capture.readBackVerdict(loaded.bytes, d.deviceConfiguration, (d.session as { configRewrittenRanges: never[] }).configRewrittenRanges));
    assert.ok(log.includes(d.f.configurationImage!.text));
    loaded.close();
  } finally {
    await d.disconnect();
    sensor.free();
  }
});

test("a write that does not read back as written says so: the read-back verdict is the comparison, not the write's own word", async () => {
  const { d, sensor, log } = await connected();
  try {
    const edit = d.editConfiguration()!;
    editSomething(edit);
    const written = Uint8Array.from(edit.bytes);
    // The device answers the read-back's first chunk with byte 40 other than was written.
    const reply = [0xff, 0x8d, 0x80, ...written.slice(0, 128)];
    reply[3 + 40]! ^= 0x01;
    sensor.failNext(0x8e, reply);
    const r = (await d.writeConfiguration(edit)) as { complete: boolean; message: string } | null;
    assert.ok(r?.complete, `${r?.message}; ${log.slice(-3).join("; ")}`);
    const v = d.f.configurationImage!;
    assert.equal(v.tone, "err", v.text);
    assert.match(v.text, /^1 byte read back differently from what was written \(first at offset 40, 0x28\)\./);
    assert.ok(log.includes(v.text));
    edit.close();
  } finally {
    await d.disconnect();
    sensor.free();
  }
});
