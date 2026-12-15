/**
 * The example app's Shimmer Capture model offline (example/src/capture), the same Device and SdCard
 * the screen and the check drive, on the recorded sensor (TraceSensor) with its files in memory
 * (test/stubs): the event markers on the plot, saved as CSV and opened from a file, and the SD card's
 * files written beside a data file, left on the card with Consensys backup layout on and downloaded,
 * verified and deleted with their session with it off (bindings/CAPTURE.md). Then the app's check
 * (example/src/capture/check.ts), which its test mode runs on the native core, here on the
 * WebAssembly one. Touches no hardware.
 */

import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { registerHooks } from "node:module";
import { test } from "node:test";

import { EventType } from "@shimmerresearch/host-core";
import { loadWasm } from "@shimmerresearch/host-core/wasm";
import { Configuration } from "@shimmerresearch/host-core/logandstream";

const root = new URL("../../../../", import.meta.url);
const example = new URL("../example/src/", import.meta.url).href;
const modules: Record<string, URL> = {
  "@dr.pogodin/react-native-fs": new URL("stubs/react-native-fs.ts", import.meta.url),
  "react-native": new URL("stubs/react-native.ts", import.meta.url),
  "@shimmerresearch/host-core/capture": new URL("../../src/capture.ts", import.meta.url),
  "@shimmerresearch/host-core-react-native": new URL("stubs/host-core-react-native.ts", import.meta.url),
};
/** The conformance bundle the app's check imports (scripts/bundle-conformance.mjs writes it for the
 * app): every trace, by its file name. */
const BUNDLE = "conformance:bundle";
const traceFolder = new URL("conformance/traces/", root);
const allTraces: Record<string, string> = {};
for (const name of (await readdir(traceFolder)).filter((n) => n.endsWith(".trace")).sort()) {
  allTraces[name] = await readFile(new URL(name, traceFolder), "utf8");
}
// The app's own imports, as Metro resolves them: its modules by name without their extension, the
// platform's modules by the stubs, and the conformance bundle from the traces.
registerHooks({
  resolve(specifier, context, next) {
    const stub = modules[specifier];
    if (stub) return next(stub.href, context);
    if (specifier.endsWith("/conformance.generated.json")) return { url: BUNDLE, shortCircuit: true };
    if (/^\.\.?\//.test(specifier) && !/\.\w+$/.test(specifier) && context.parentURL?.startsWith(example)) {
      return next(`${specifier}.ts`, context);
    }
    return next(specifier, context);
  },
  load(url, context, next) {
    if (url !== BUNDLE) return next(url, context);
    return { format: "module", source: `export default ${JSON.stringify({ traces: allTraces })};`, shortCircuit: true };
  },
});

const { Device } = await import("../example/src/capture/device.ts");
const { SdCard } = await import("../example/src/capture/sdCard.ts");
const { recordedSensor } = await import("../example/src/capture/recorded.ts");
const capture = await import("../../src/capture.ts");
const fs = await import("./stubs/react-native-fs.ts");

const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ?? new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(new URL(`conformance/traces/${name}.trace`, root), "utf8");
const FOLDER = "/documents/Shimmer Capture/check";
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** The traces the app bundles, by file name, as its conformance bundle has them. */
async function bundled(): Promise<Record<string, string>> {
  const { RECORDED_TRACES } = await import("../example/src/capture/recorded.ts");
  const names: string[] = [...RECORDED_TRACES, "file_records_event_files", "file_records_audio_wav_headers", "file_records_audio_fingerprint_files"];
  return Object.fromEntries(await Promise.all(names.map(async (n) => [`${n}.trace`, await trace(n)] as const)));
}

/** A device connected to the recorded sensor, as the app connects one, and what it logged. */
async function connected() {
  const traces = await bundled();
  const log: string[] = [];
  const d = new Device(
    lib,
    { id: "recorded", name: "Shimmer3R (recorded)", transport: "Recorded", makeLink: () => recordedSensor(lib, traces) },
    { onChange: () => undefined, onLog: (e: { text: string }) => log.push(e.text), folder: () => FOLDER },
  );
  await d.connect();
  return { d, log, traces };
}

/** The first file a file records trace reads, as the conformance replay decodes it. */
const firstFile = (text: string): Uint8Array =>
  Uint8Array.from(Buffer.from((text.split("\n").find((l) => l.startsWith("call\t")) ?? "").trimEnd().split("\t").at(-1)!, "hex"));

test("the recorded sensor's traces: sd_card_companions right after sd_card_browsed", async () => {
  const { RECORDED_TRACES } = await import("../example/src/capture/recorded.ts");
  const at = RECORDED_TRACES.indexOf("sd_card_browsed");
  assert.ok(at > 0);
  assert.equal(RECORDED_TRACES[at + 1], "sd_card_companions");
  assert.equal(RECORDED_TRACES[at + 2], "names_view");
});

test("a record is drawn by its distance from the latest sample the device streamed, on the plot's time axis", async () => {
  const { d } = await connected();
  try {
    assert.deepEqual([d.markers.eventChannel, d.markers.audio], [true, true], "both probes asked as it connected");
    await d.startStreaming();
    for (let i = 0; i < 100 && d.ring.length < 20; i++) await sleep(50);
    const [last] = d.ring.recent(0, 1);
    assert.ok(last, "samples on the plot");
    const raw = last.values[capture.rawTimestampAt(d.channels)]!;
    const hear = (ticks: number, channel: number, kind = 1) =>
      d.markers.onEvent(
        // As a protocol gives it: kind, flags, seq, ticks, channel, state and dropped, then its text.
        { type: EventType.EVENT_RECORD, values: Float64Array.of(kind, 0, 0, ticks, channel, 1, 0), message: "Button pressed" },
        { eventChannel: true },
      );
    // A second after the latest sample, across the 24-bit wrap of its raw Timestamp.
    hear(2 ** 24 * 3 + raw + 32768, 0);
    hear(raw - 16384, 1); // half a second before it
    hear(raw, 255, 2); // the inputs' state: listed, not drawn
    assert.deepEqual(
      d.markers.plot.list.map((m: { x: number; input: string }) => [m.x, m.input]),
      [
        [last.time - 0.5, "ttl"],
        [last.time + 1, "button"],
      ],
    );
    d.clearPlot();
    assert.deepEqual([d.ring.length, d.markers.plot.list.length], [0, 0], "Clear empties the samples and the markers");
    await d.stopStreaming();
    hear(raw, 0);
    assert.equal(d.markers.plot.list.length, 0, "not streaming: not drawn");
  } finally {
    await d.disconnect();
  }
});

test("the list saved as CSV in the app's folder; an event file opened in its place, a refusal leaving it as it was", async () => {
  const { d, traces } = await connected();
  try {
    await assert.rejects(d.saveMarkersCsv(), /no event records/);
    await d.setEventStream(true);
    for (let i = 0; i < 100 && d.markers.markers.list.length < 3; i++) await sleep(50);
    await d.setEventStream(false);
    const saved = await d.saveMarkersCsv();
    assert.match(saved, /^\/documents\/Shimmer Capture\/check\/events_live_\d{4}-\d\d-\d\dT\d\d-\d\d-\d\d-\d{3}Z\.csv$/);
    const lines = new TextDecoder().decode(fs.files.get(saved)).split("\r\n");
    assert.equal(lines[0], capture.EVENTS_CSV_COLUMNS.join(","));
    assert.deepEqual(
      lines.slice(1).map((l) => l.split(",").slice(0, 8).join(",")),
      ["live,0,2,Initial state,,0,0,0x00", "live,1,1,Button pressed,0,1,0,0x00", "live,2,1,Button released,0,0,0,0x00", ""],
    );

    const refused = d.openMarkersFile("000", Uint8Array.from([1, 2, 3]));
    assert.notEqual(refused.refusal, null);
    assert.deepEqual([d.markers.markers.source, d.markers.markers.list.length, d.markers.opened], ["live", 3, refused]);
    const afp = d.openMarkersFile("001.afp", firstFile(traces["file_records_audio_fingerprint_files.trace"]!));
    assert.deepEqual(afp.lines.slice(-2), ["CHUNK records: 2", "LANDMARK records: 3"]);
    const events = d.openMarkersFile("000", firstFile(traces["file_records_event_files.trace"]!));
    assert.equal(events.refusal, null);
    assert.deepEqual([d.markers.markers.source, d.markers.markers.list.length], ["file", 17]);
    const fromFile = new TextDecoder().decode(fs.files.get(await d.saveMarkersCsv())).split("\r\n");
    assert.equal(fromFile.length, 1 + 17 + 1);
    assert.match(fromFile[1]!, /^file,0,1,Button pressed,0,1,0,0x00,58764666458276,/);
  } finally {
    await d.disconnect();
  }
});

test("the SD card's files written beside a data file: left on the card with the backup layout on; downloaded after each data file, verified and deleted with their folders with it off", async () => {
  const { d, log } = await connected();
  const card = new SdCard(lib, d, () => FOLDER, () => undefined);
  try {
    assert.equal(await card.open(), null);
    const first = "data/DefaultTrial_1790927000/Shimmer_2F31-000";
    for (const p of ["data", "data/DefaultTrial_1790927000", first]) assert.equal(await card.openFolder(p), null);
    for (const e of card.entries) card.toggle(`${first}/${e.name}`);
    assert.equal(await card.download(), null);
    const run = card.run!;
    assert.deepEqual([run.consensys, run.files.length, run.verified.length, run.left], [true, 2, 2, 2], "two event files left");
    assert.equal(await card.deleteVerified(), null);
    assert.deepEqual([card.at, card.entries.length], ["data", 18]);

    card.consensys = false;
    const second = "data/Trial_00/Shimmer_2F31-000";
    for (const p of ["data/Trial_00", second]) assert.equal(await card.openFolder(p), null);
    for (const e of card.entries) card.toggle(`${second}/${e.name}`);
    assert.equal(await card.download(), null);
    const beside = (n: string) => [`${second}/${n}`, `events/Trial_00/Shimmer_2F31-000/${n}`, `audio/Trial_00/Shimmer_2F31-000/${n}.WAV`, `audio/Trial_00/Shimmer_2F31-000/${n}.AFP`];
    const order = [...beside("000"), ...beside("001")];
    const run2 = card.run!;
    assert.deepEqual(run2.files.map((f: { path: string }) => f.path), order);
    assert.deepEqual(run2.verified, order, "each verified, the data files by SdDataFile, the rest by their kind's parser");
    assert.equal(run2.left, 0);
    assert.deepEqual(
      order.map((p) => fs.files.get(`${FOLDER}/SD card/${p}`)?.length),
      [3000, 336, 712, 556, 2500, 336, 812, 556],
      "each at its path on the card",
    );
    const deletes = log.length;
    assert.equal(await card.deleteVerified(), null);
    const deleted = log.slice(deletes).filter((l) => l.startsWith("SD delete of")).map((l) => l.replace(/^SD delete of (\S+): deleted$/, "$1"));
    assert.deepEqual(deleted, [...order, second, "events/Trial_00/Shimmer_2F31-000", "audio/Trial_00/Shimmer_2F31-000", "data/Trial_00"]);
    assert.deepEqual([card.at, card.entries.length, run2.verified.length], ["data", 17, 0]);
  } finally {
    await d.disconnect();
  }
});

test("a card path that would leave the chosen folder makes nothing (bindings/CAPTURE.md)", async () => {
  // A path from a device that is not what it says, which would leave the folder, is refused and
  // nothing is made: by the library's word on the path, and by the app's own check.
  const { d } = await connected();
  const { inside } = await import("../example/src/capture/files.ts");
  const chosen = `${FOLDER}/hostile`;
  try {
    for (const consensys of [false, true]) {
      for (const hostile of ["../escaped", "data/../../escaped", "..\\escaped", "data//000"]) {
        const card = new SdCard(lib, d, () => FOLDER, () => undefined);
        card.run = { mac: null, folder: chosen, stamp: "stamp", consensys, files: [{ path: hostile, size: 4 }], done: new Set(), verified: [], left: null, roots: ["data"] };
        const problem = await card.resume();
        assert.match(problem ?? "", /outside/, hostile);
      }
    }
    assert.deepEqual([...fs.files.keys(), ...fs.folders].filter((p) => p.includes("escaped") || p.startsWith(chosen)), []);
  } finally {
    await d.disconnect();
  }
  // The app's own check, whatever the library says.
  for (const hostile of ["../escaped", "a/../../escaped", "", "..\\x", "/etc/x", ".."]) assert.equal(inside(chosen, hostile), null, hostile);
  assert.equal(inside(chosen, "data/000"), `${chosen}/data/000`);
  assert.equal(inside(chosen, "data/../000"), `${chosen}/000`);
});

test("the app's check on the recorded sensor, both SD passes among it: every step passes", { timeout: 240000 }, async () => {
  const { captureCheck } = await import("../example/src/capture/check.ts");
  const steps: { name: string; error: string | null }[] = await captureCheck(lib);
  const failed = steps.filter((s) => s.error !== null).map((s) => `${s.name}: ${s.error}`);
  assert.deepEqual(failed, []);
  const names = steps.map((s) => s.name);
  for (const step of [
    /^SD card: 2 file\(s\) written beside them left on the card$/,
    /^SD card, the layout off: each data file with its event file, WAV and fingerprint file, 8 of 8 verified/,
    /^SD card, the layout off: the eight deleted in that order, then their folders under data\/, events\/ and audio\/$/,
    /^event markers saved as CSV: events_live_/,
    /^an event file opened: 17 records in place of the list$/,
  ]) {
    assert.ok(names.some((n) => step.test(n)), `${step} among the steps`);
  }
});

test("the device's identity, its calibration warnings, and an ExG bank edited through it (the recorded sensor taken as an SR47 board's)", async () => {
  const { d } = await connected();
  try {
    const id = d.deviceIdentity;
    assert.ok(id && id.hardwareVersion === 10, `a Shimmer3R: ${JSON.stringify(id)}`);
    assert.deepEqual(d.calibrationWarnings, [], "a Shimmer3R has no pre-2025 accelerometer default");
    const own = d.editConfiguration()!;
    const sr47 = { ...id, expansionBoardId: 47, expansionBoardRevision: 8, expansionBoardSpecial: 1 };
    const edit = Configuration.fromBytes(lib, own.bytes, sr47);
    own.close();
    const bank = [...edit.bytes.subarray(10, 20)];
    bank[3] = 0x05;
    const next = d.editExgBank(edit, 0, bank.map((b) => b.toString(16)).join(" "), sr47);
    assert.equal(next.bytes[13], 0x05);
    assert.ok(next.exgModes.length > 0, "taken again as the SR47 board's");
    assert.throws(() => d.editExgBank(edit, 1, "zz", sr47), /10 bytes of hex/);
    next.close();
    edit.close();
  } finally {
    await d.disconnect();
  }
  assert.equal(d.deviceIdentity, null, "none once it has ended");
});
