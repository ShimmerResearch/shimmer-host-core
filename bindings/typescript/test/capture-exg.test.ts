/**
 * Shimmer Capture's ExG card (bindings/CAPTURE.md, "The ExG card"; src/capture.ts): the modes it
 * offers, what the chips hold, the settings up front and under Advanced, and the two chips' register
 * banks as hex and an edit of them. On the recorded Shimmer3R's configuration, taken for an SR47-8-1
 * ExG board as the Capture page's test hook takes it; every rule is the library's.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  EXG_FRONT,
  editExgBank,
  exgBankHex,
  exgChoices,
  exgHeldModes,
  exgHolds,
  exgSettings,
  parseExgBank,
} from "../src/capture.ts";
import { TraceSensor } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import { Configuration, ShimmerSession } from "../src/logandstream.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");

/** The recorded Shimmer3R's configuration on an SR47-8-1 (ExG), and that identity. */
async function exgBoard() {
  const s = new ShimmerSession(lib, new TraceSensor(lib, [await trace("shimmer3r_session")]));
  await s.start();
  const id = { ...s.deviceIdentity!, expansionBoardId: 47, expansionBoardRevision: 8, expansionBoardSpecial: 1 };
  const c = Configuration.fromBytes(lib, s.configuration!, id);
  return { s, c, id };
}

const pick = (c: Configuration, sensor: string) => {
  const at = c.exgModes.findIndex((m) => m.sensor === sensor);
  assert.ok(sensor === "" || at >= 0, sensor);
  return c.setExgMode(at);
};
const gainLabel = (c: Configuration) => {
  const st = c.settings.find((s) => s.key === "exg_gain")!;
  return st.options.find((o) => o.value === c.get("exg_gain"))?.label;
};

test("the card offers Off and the board's modes, three unipolar inputs included; custom only while held", async () => {
  const { s, c } = await exgBoard();
  try {
    assert.deepEqual(
      exgChoices(c).map((m) => m.key + (m.chosen ? "*" : "")),
      ["*", "ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar"],
    );
    assert.deepEqual(exgHolds(c), { sensor: "", label: "Off" });
    pick(c, "emg");
    assert.deepEqual(exgHolds(c), { sensor: "emg", label: "EMG" });
    assert.deepEqual(
      exgChoices(c).filter((m) => m.chosen).map((m) => m.key),
      ["emg"],
    );
    pick(c, "exg_three_unipolar");
    assert.deepEqual(exgHolds(c), { sensor: "exg_three_unipolar", label: "Three unipolar inputs" });
    assert.ok(exgChoices(c).some((m) => m.key === "exg_three_unipolar" && m.chosen));
    assert.ok(!exgChoices(c).some((m) => m.key === "exg_custom"), "custom still not offered");
    // Its reference starts at Fixed Potential, of the mode's two, and lead-off is there.
    const { advanced } = exgSettings(c);
    const ref = advanced.find((st) => st.key === "exg_reference_electrode")!;
    assert.deepEqual(ref.options.map((o) => o.label), ["Fixed Potential", "Inverse of Ch1+Ch2"]);
    assert.equal(c.get("exg_reference_electrode"), 0);
    assert.ok(advanced.some((st) => st.key === "exg_lead_off_detection"));
    pick(c, "exg_custom");
    assert.ok(exgChoices(c).some((m) => m.key === "exg_custom" && m.chosen), "custom shown while held");
  } finally {
    c.close();
    await s.close();
  }
});

test("a mode the board cannot hold is named with the library's reason, and a GSR+ board has no card", async () => {
  const { s, c } = await exgBoard();
  try {
    for (const h of exgHeldModes(c)) {
      assert.equal(h.why, c.sensorUnavailable(h.sensor));
      assert.ok(!c.exgModes.some((m) => m.sensor === h.sensor));
    }
    const own = s.editConfiguration()!;
    assert.equal(own.exgModes.length, 0, "the recording's own GSR+ board");
    assert.deepEqual(exgChoices(own).map((m) => m.key), [""]);
    own.close();
  } finally {
    c.close();
    await s.close();
  }
});

test("the gain and resolution up front, every other ExG setting under Advanced", async () => {
  const { s, c } = await exgBoard();
  try {
    const { front, advanced } = exgSettings(c);
    assert.deepEqual(front.map((st) => st.key), [...EXG_FRONT]);
    const all = c.settings.filter((st) => st.key.startsWith("exg_")).map((st) => st.key);
    assert.deepEqual([...front, ...advanced].map((st) => st.key).sort(), [...all].sort());
    for (const key of ["exg_rate", "exg_reference_electrode", "exg_respiration_detect_freq"]) {
      assert.ok(advanced.some((st) => st.key === key), key);
    }
  } finally {
    c.close();
    await s.close();
  }
});

test("the banks as hex: the test signal at the Java driver's gain 1, an edit to gain 6, bad hex refused", async () => {
  const { s, c, id } = await exgBoard();
  let edited: Configuration | null = null;
  try {
    pick(c, "exg_test");
    const banks = [0, 1].map((chip) => exgBankHex(c.bytes, chip));
    for (const b of banks) {
      const v = b.split(" ");
      assert.equal(v.length, 10, b);
      assert.deepEqual([v[3], v[4]], ["15", "15"], b);
    }
    assert.equal(gainLabel(c), "1");
    assert.equal(banks[0], [...c.bytes.subarray(10, 20)].map((x) => x.toString(16).padStart(2, "0")).join(" "));
    assert.equal(banks[1], [...c.bytes.subarray(20, 30)].map((x) => x.toString(16).padStart(2, "0")).join(" "));

    const v = banks[0].split(" ");
    v[3] = "05";
    v[4] = "05";
    edited = editExgBank(lib, c, id, 0, v.join(" "));
    assert.equal(exgBankHex(edited.bytes, 0).split(" ")[3], "05");
    assert.equal(exgBankHex(edited.bytes, 1), banks[1], "the other chip unchanged");
    assert.equal(gainLabel(edited), "6");
    assert.equal(exgBankHex(c.bytes, 0), banks[0], "the edit it came from unchanged");

    for (const bad of ["zz", "", "02 a0 10 40 40 2d 00 00 02", "02 a0 10 40 40 2d 00 00 02 03 04", "102 a0 10 40 40 2d 00 00 02 03"]) {
      assert.throws(() => editExgBank(lib, c, id, 1, bad), /10 bytes of hex/, JSON.stringify(bad));
    }
    assert.throws(() => editExgBank(lib, c, id, 2, banks[0]!), /no ExG chip 3/);
  } finally {
    edited?.close();
    c.close();
    await s.close();
  }
});

test("hex is read with spaces, commas or 0x between the bytes", () => {
  const want = [0x02, 0xa0, 0x10, 0x40, 0x40, 0x2d, 0x00, 0x00, 0x02, 0x03];
  assert.deepEqual(parseExgBank("02 a0 10 40 40 2d 00 00 02 03"), want);
  assert.deepEqual(parseExgBank("0x02,0xA0, 0x10;0x40 40 2d 0 0 2 3"), want);
  assert.deepEqual(parseExgBank("  02\ta0\n10 40 40 2D 00 00 02 03  "), want);
});
