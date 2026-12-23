/**
 * What Shimmer Capture's cards say of the Bluetooth module's label, the platform that wrote a name
 * record, a module image chosen and a module that may not be updated (bindings/CAPTURE.md;
 * src/capture.ts), with the library's own answers from the recorded sensor.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  bluetoothModuleLogLine,
  bluetoothModuleShown,
  moduleImageLine,
  moduleRefusalLine,
  namePlatformName,
} from "../src/capture.ts";
import { If820Unsupported, if820Crc32 } from "../src/if820.ts";
import { TraceSensor } from "../src/index.ts";
import { DockSession, NamePlatform, ShimmerSession } from "../src/logandstream.ts";
import { loadWasm } from "../src/wasm.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");

test("the module is shown by the library's label, and logged with its own text after it", async () => {
  const s = new DockSession(lib, new TraceSensor(lib, [await trace("dock_capture_view")]));
  await s.start();
  try {
    const text = await s.readBluetoothModuleVersion();
    const label = s.protocol.bluetoothModuleLabel(text);
    assert.equal(bluetoothModuleShown(label), "IF820 v1.4.18.18");
    assert.equal(
      bluetoothModuleLogLine(label, text),
      "Bluetooth module: IF820 v1.4.18.18 (CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50)",
    );
  } finally {
    await s.close();
  }
});

test("a module that gave no text is not reported, and a text no rule knows is logged once", () => {
  assert.equal(bluetoothModuleShown(null), "not reported");
  assert.equal(bluetoothModuleLogLine(null, ""), "Bluetooth module: not reported");
  assert.equal(bluetoothModuleLogLine(null, "\0\0"), "Bluetooth module: not reported");
  assert.equal(bluetoothModuleLogLine("Some module 2", " Some module 2 "), "Bluetooth module: Some module 2");
});

test("the platform that wrote a name record, in the card's words", async () => {
  assert.equal(namePlatformName(null), null);
  assert.equal(namePlatformName(NamePlatform.UNKNOWN), "unknown");
  assert.equal(namePlatformName(NamePlatform.SHIMMER3), "Shimmer3");
  assert.equal(namePlatformName(NamePlatform.SHIMMER3R), "Shimmer3R");
  assert.equal(namePlatformName(NamePlatform.SHIMMER4_SDK), "Shimmer4 SDK");
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("names_view")]));
  await s.start();
  try {
    assert.equal(namePlatformName(s.protocol.namesPlatform), null, "before a record is read");
    await s.readNames();
    assert.equal(namePlatformName(s.protocol.namesPlatform), "Shimmer3R");
  } finally {
    await s.close();
  }
});

test("a module image chosen is named with its size and its CRC-32 in eight hex digits", () => {
  const image = Uint8Array.from({ length: 1300 }, (_, i) => (i * 7 + 3) & 255);
  assert.equal(moduleImageLine("if820.bin", image.length, if820Crc32(lib, image)), "if820.bin, 1.3 KB, CRC-32 5d8caf24");
  assert.equal(moduleImageLine("empty.bin", 0, if820Crc32(lib, new Uint8Array(0))), "empty.bin, 0 B, CRC-32 00000000");
  assert.equal(moduleImageLine("x", 9, 0xcbf43926), "x, 9 B, CRC-32 cbf43926");
});

test("a refusal a firmware update would mend says so; the others stand as the library gives them", async () => {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  await s.start();
  try {
    const why = s.protocol.if820Unsupported();
    assert.equal(s.protocol.if820UnsupportedReason(), If820Unsupported.FIRMWARE_TOO_OLD);
    assert.equal(
      moduleRefusalLine(why ?? "", s.protocol.if820UnsupportedReason()),
      "the module update needs LogAndStream v1.01.022 or later on the sensor: update the firmware first",
    );
  } finally {
    await s.close();
  }
  assert.equal(moduleRefusalLine("some firmware", If820Unsupported.NOT_LOGANDSTREAM), "some firmware: update the firmware first");
  assert.equal(moduleRefusalLine("the module update is for a Shimmer3R only", If820Unsupported.NOT_SHIMMER3R), "the module update is for a Shimmer3R only");
  assert.equal(moduleRefusalLine("not known yet", If820Unsupported.UNKNOWN), "not known yet");
});
