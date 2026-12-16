/**
 * The example app's ExG card and the configuration editor's held rows (example/src/capture/exgCard.ts,
 * bindings/CAPTURE.md "The ExG card"), on the WebAssembly core: the configuration the
 * config_bytes_unchanged trace's handshake leaves (a Shimmer3R), taken as an ECG/EMG/Resp board's
 * (SR47-8-1), as the web app's check takes it. Touches no hardware.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { registerHooks } from "node:module";
import { test } from "node:test";

import { loadWasm } from "@shimmerresearch/host-core/wasm";
import {
  Configuration,
  type DeviceIdentity,
  LogAndStreamProtocol,
} from "@shimmerresearch/host-core/logandstream";

import { handshakeUntilWrite } from "../../test/conformance/common.ts";

const root = new URL("../../../../", import.meta.url);
const example = new URL("../example/src/", import.meta.url).href;
const capture = new URL("../../src/capture.ts", import.meta.url);
// The app's own imports, as Metro resolves them: its modules by name without their extension, and
// the binding's capture module from its source.
registerHooks({
  resolve(specifier, context, next) {
    if (specifier === "@shimmerresearch/host-core/capture") return next(capture.href, context);
    if (/^\.\.?\//.test(specifier) && !/\.\w+$/.test(specifier) && context.parentURL?.startsWith(example)) {
      return next(`${specifier}.ts`, context);
    }
    return next(specifier, context);
  },
});

const card = await import("../example/src/capture/exgCard.ts");

const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ?? new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = await readFile(new URL("conformance/traces/logandstream/config_bytes_unchanged.trace", root), "utf8");

/** The trace's configuration and identity, and the same bytes taken as an SR47-8-1 board's. */
function boards(): { own: Configuration; exg: Configuration; sr47: DeviceIdentity } {
  const p = new LogAndStreamProtocol(lib);
  try {
    const held = handshakeUntilWrite(p, trace);
    const id = p.deviceIdentity!;
    const sr47 = { ...id, expansionBoardId: 47, expansionBoardRevision: 8, expansionBoardSpecial: 1 };
    return { own: Configuration.fromBytes(lib, held, id), exg: Configuration.fromBytes(lib, held, sr47), sr47 };
  } finally {
    p.close();
  }
}

/** The label of the option the gain is at, as the card shows it. */
const gainLabel = (c: Configuration): string | undefined => {
  const st = c.settings.find((s) => s.key === "exg_gain")!;
  const at = c.get("exg_gain");
  return st.options.find((o) => o.value === at)?.label;
};
const exgOn = (c: Configuration): string[] => c.sensors.filter((k) => (k === "ecg" || k === "emg" || k.startsWith("exg_")) && c.sensorEnabled(k));

test("a board without ExG: no card, its ExG sensors held with the boards that carry them named", () => {
  const { own, exg } = boards();
  try {
    assert.equal(card.hasExgCard(own), false);
    assert.deepEqual(card.exgChoices(own), [{ key: "", label: "Off", at: -1, chosen: true }]);
    const ecg = card.heldSensorRows(own).find((r) => r.sensor === "ecg");
    assert.ok(ecg && /GSR\+ \(SR48\)/.test(ecg.why) && /ECG\/EMG\/Resp \(SR47\)/.test(ecg.why), ecg?.why);
    assert.equal(card.listedSettings(own).length, own.settings.length, "every setting listed");
    assert.deepEqual(card.listedSensors(own), own.sensors);
  } finally {
    own.close();
    exg.close();
  }
});

test("the SR47 card: Off, ECG, EMG, the test signal, respiration and three unipolar inputs; gain and resolution up front, the rest under Advanced, none in the list", () => {
  const { own, exg: c } = boards();
  own.close();
  try {
    assert.equal(card.hasExgCard(c), true);
    const choices = card.exgChoices(c);
    assert.deepEqual(
      choices.map((m) => m.key + (m.chosen ? "*" : "")),
      ["*", "ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar"],
      "custom only while held",
    );
    assert.equal(choices[0]!.label, "Off");
    assert.deepEqual(card.exgHolds(c), { sensor: "", label: "Off" });
    const { front, advanced } = card.exgSettings(c);
    assert.deepEqual(front.map((s) => s.key), ["exg_gain", "exg_resolution"]);
    const rest = advanced.map((s) => s.key);
    assert.ok(rest.includes("exg_rate") && rest.includes("exg_reference_electrode") && rest.includes("exg_respiration_detect_freq"), rest.join());
    assert.ok(advanced.every((s) => s.key.startsWith("exg_")));
    assert.equal(card.listedSettings(c).filter((s) => s.key.startsWith("exg_")).length, 0, "the list leaves the ExG settings to the card");
    assert.ok(card.listedSettings(c).length > 0);
    assert.ok(!card.listedSensors(c).some((k) => k === "ecg" || k === "emg" || k.startsWith("exg_")), "the card stands for the ExG sensors");
    assert.ok(!card.heldSensorRows(c).some((r) => r.sensor === "ecg" || r.sensor.startsWith("exg_")), "the card names its own held modes");
  } finally {
    c.close();
  }
});

test("a mode picked is the library's: ECG, then EMG turns ECG off, and the card says what the chips hold", () => {
  const { own, exg: c } = boards();
  own.close();
  try {
    const at = (key: string) => card.exgChoices(c).find((m) => m.key === key)!.at;
    c.setExgMode(at("ecg"));
    assert.deepEqual(exgOn(c), ["ecg"]);
    c.setExgMode(at("emg"));
    assert.deepEqual(exgOn(c), ["emg"]);
    assert.equal(card.exgChoices(c).find((m) => m.chosen)!.key, "emg");
    assert.equal(card.exgHolds(c).sensor, "emg");
    c.setExgMode(-1);
    assert.deepEqual(exgOn(c), []);
    assert.equal(card.exgHolds(c).label, "Off");
  } finally {
    c.close();
  }
});

test("the test signal's banks hold 0x15 in CH1SET and CH2SET at gain 1; bank 1 edited to 0x05 is gain 6; bad hex refused, changing nothing", () => {
  const { own, exg: c, sr47 } = boards();
  own.close();
  let edit = c;
  try {
    edit.setExgMode(card.exgChoices(edit).find((m) => m.key === "exg_test")!.at);
    const banks = [0, 1].map((chip) => card.exgBankHex(edit.bytes, chip));
    for (const b of banks) {
      const v = b.split(" ");
      assert.equal(v.length, 10);
      assert.deepEqual([v[3], v[4]], ["15", "15"], b);
    }
    assert.equal(gainLabel(edit), "1");
    // Chip 1's CH1SET and CH2SET to 0x05 by hand: the edit's gain follows.
    const v = banks[0]!.split(" ");
    v[3] = "05";
    v[4] = "0x05";
    const next = card.editExgBank(lib, edit, sr47, 0, v.join(", "));
    edit.close();
    edit = next;
    assert.equal(card.exgBankHex(edit.bytes, 0).split(" ")[3], "05");
    assert.equal(card.exgBankHex(edit.bytes, 1), banks[1], "chip 2 as it was");
    assert.equal(gainLabel(edit), "6");
    assert.equal(card.hasExgCard(edit), true, "taken again as the SR47 board's");
    // Not 10 bytes of hex: refused, the edit as it was.
    const before = Uint8Array.from(edit.bytes);
    for (const bad of ["zz", "", "00 a0 10 40 40 2d 00 00 02", "00 a0 10 40 40 2d 00 00 02 03 04", "100 a0 10 40 40 2d 00 00 02 03", "0g a0 10 40 40 2d 00 00 02 03"]) {
      assert.throws(() => card.editExgBank(lib, edit, sr47, 1, bad), /10 bytes of hex/, bad);
    }
    assert.throws(() => card.editExgBank(lib, edit, sr47, 2, banks[1]!), /no ExG chip 3/);
    assert.deepEqual(edit.bytes, before);
  } finally {
    edit.close();
  }
});

test("hex in, hex out", () => {
  assert.deepEqual(card.parseExgBank("02 A0 10 40 40 2d 00 00 02 03"), [2, 0xa0, 0x10, 0x40, 0x40, 0x2d, 0, 0, 2, 3]);
  assert.deepEqual(card.parseExgBank("0x2,0xa0,10,40,40,2d,0,0,2,3"), [2, 0xa0, 0x10, 0x40, 0x40, 0x2d, 0, 0, 2, 3]);
  const bytes = new Uint8Array(40);
  bytes.set([1, 2, 3, 4, 5, 6, 7, 8, 9, 0xff], 20);
  assert.equal(card.exgBankHex(bytes, 1), "01 02 03 04 05 06 07 08 09 ff");
  assert.equal(card.exgBankHex(bytes, 0), "00 00 00 00 00 00 00 00 00 00");
});

test("the settings the library holds, with why; the rate rows as the library gives them", () => {
  const { own: c, exg } = boards();
  exg.close();
  try {
    const held = card.heldSettings(c);
    const keys = held.map((h) => h.key);
    assert.ok(keys.includes("button_mode") && keys.includes("audio_mode") && keys.includes("tcxo"), keys.join());
    assert.match(held.find((h) => h.key === "button_mode")!.why, /no event channel/);
    c.setEventChannel(true);
    assert.ok(!card.heldSettings(c).some((h) => h.key === "button_mode"), "offered once the firmware has the event channel");
    const gyro = card.rateLines(c).find((r) => r.sensor === "gyro")!;
    assert.deepEqual([gyro.covers, gyro.text], [true, "Gyroscope: 60 Hz, keeps up with the 51.2 Hz stream"]);
    c.setSamplingRate(102.4);
    c.set("imu_rate", 5);
    const slow = card.rateLines(c).find((r) => r.sensor === "gyro")!;
    assert.equal(slow.covers, false);
    assert.match(slow.text, /slower than the 102\.4 Hz stream$/);
  } finally {
    c.close();
  }
});
