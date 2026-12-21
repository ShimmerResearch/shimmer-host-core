/**
 * What Shimmer Capture computes for its event markers and audio view (the list, the markers on the
 * plot, the CSV and the files opened), what its Write does before a configuration goes out, and the
 * files written beside a data file in its SD card view (src/capture.ts; bindings/CAPTURE.md), against
 * the recorded sensor as the apps make it: events_and_audio_view first in its traces, which makes it
 * a Shimmer3R on LogAndStream v1.01.026, and sd_card_companions after sd_card_browsed. And, over a
 * stand-in card, the SD walk a download makes, and the error a listing that fails gives.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  EVENTS_CSV_COLUMNS,
  EventMarkers,
  MARKER_LABEL_GAP_PX,
  MarkersView,
  PlotMarkers,
  SEQUENCE_NUMBERS,
  SPEECH_QUESTION,
  askedText,
  eventUnixMs,
  eventsCsvName,
  eventsCsvRow,
  keepsRawAudio,
  markerLabels,
  markerX,
  openedKind,
  probeMarkersAndAudio,
  readOpenedFile,
  sdChild,
  sdCompanionKindsOf,
  sdCompanionUnverified,
  sdDeleteVerified,
  sdDeletableRoots,
  sdDownloadPlan,
  sdListCompanions,
  sdUnverified,
  sdWalk,
  SD_NOT_FOUND,
  writeChecked,
  type SdFile,
} from "../src/capture.ts";
import { EventType, State, TraceSensor } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  Configuration,
  SdListingError,
  ShimmerSession,
  sdCompanionKinds,
  type EventRecord,
  type SdEntry,
  type SdResult,
} from "../src/logandstream.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");
const view = await trace("events_and_audio_view");
/** The recorded sensor, the view's trace first, then the unit as it was recorded. */
const recorded = async () => new TraceSensor(lib, [view, await trace("shimmer3r_session"), await trace("status_read_on_demand_while_ready")]);
const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString("hex");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** A session on the recorded sensor, its events heard by a view, as an app wires them. */
async function connected(): Promise<{ link: TraceSensor; s: ShimmerSession; v: MarkersView }> {
  const link = await recorded();
  const v = new MarkersView();
  const s: ShimmerSession = new ShimmerSession(lib, link, { onEvent: (e, session) => void v.onEvent(e, session) });
  await s.start();
  return { link, s, v };
}

const record = (seq: number, ticks = 0, message = "Button pressed"): EventRecord => ({
  kind: 1,
  flags: 0,
  seq,
  ticks,
  channel: 0,
  state: 1,
  dropped: 0,
  message,
});

/** EVENT_RECORD as a protocol gives it: the record's seven values, in the C ABI's order, and its text. */
const recordEvent = (r: EventRecord) =>
  ({
    type: EventType.EVENT_RECORD,
    values: Float64Array.of(r.kind, r.flags, r.seq, r.ticks, r.channel, r.state, r.dropped),
    message: r.message,
  }) as const;

test("the view after the recorded run: both probes yes, the three settings written as recorded, three markers and none lost, both statuses", async () => {
  const { link, s, v } = await connected();
  try {
    assert.equal(s.identity, "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23");
    assert.deepEqual([askedText(v.eventChannel), askedText(v.audio)], ["not asked yet", "not asked yet"]);
    const before = link.writes.length;
    await probeMarkersAndAudio(s);
    assert.deepEqual([askedText(v.eventChannel), askedText(v.audio)], ["yes", "yes"]);
    // The audio probe sends nothing on this version; the event channel's is one SET_FEATURE.
    assert.deepEqual(link.writes.slice(before).map(hex), ["b70300"]);
    assert.equal(v.streaming, false, "the probe leaves the markers off");

    // The configuration taken after the probes, with the recording's edits, checked and written.
    const edit = s.editConfiguration()!;
    edit.set("button_mode", 5);
    edit.set("ttl_input", 1);
    edit.set("audio_mode", 1);
    const checks: number[] = [];
    const sent = link.writes.length;
    const w = await writeChecked(lib, s, edit, () => assert.fail("a fingerprint keeps no raw audio: not asked"), (n) => checks.push(n));
    edit.close();
    assert.deepEqual([w.corrected, w.asked, w.exg, w.result?.complete], [0, false, null, true], w.result?.message);
    assert.deepEqual(checks, [0]);
    const recordedWrite = view.split("\n").find((line) => line.startsWith("write\t8c"))!.split("\t")[1];
    assert.deepEqual(link.writes.slice(sent).map(hex).filter((x) => x.startsWith("8c")), [recordedWrite], "one configuration write, the recording's");
    const back = s.editConfiguration()!;
    assert.deepEqual([back.get("button_mode"), back.get("ttl_input"), back.get("audio_mode")], [5, 1, 1]);
    back.close();

    // The markers on: the inputs' state, then the recorded press and its release.
    const on = await s.setEventStream(true);
    assert.deepEqual([on.complete, v.streaming], [true, true]);
    assert.match(v.streamResult ?? "", /^event stream on: acknowledged/);
    for (let i = 0; i < 50 && v.markers.list.length < 3; i++) await sleep(100);
    assert.deepEqual(v.markers.list.map((m) => `${m.seq} ${m.text}`), ["2 Button released", "1 Button pressed", "0 Initial state"], "the newest first");
    assert.equal(v.markers.lost, 0);
    const [released, pressed] = v.markers.list;
    assert.ok(Math.abs(released!.seconds - pressed!.seconds - 0.25) < 0.001, "the release 250 ms after the press, by the device's clock");

    await s.readEventChannelStatus();
    assert.match(v.eventStatus ?? "", /^inputs 0x03, streaming, TTL armed/);
    await s.readAudioStatus();
    assert.match(v.audioStatus ?? "", /^mode 1, Off/);
    await s.setEventStream(false);
    assert.equal(v.streaming, false);
    assert.match(v.streamResult ?? "", /^event stream off: acknowledged/);
    v.markers.clear();
    assert.deepEqual(v.markers.list, []);
    assert.deepEqual([v.eventsBlocked, v.audioBlocked], [null, null]);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("a status read where the probe has not said yes leaves the view as it was, and says why", async () => {
  const { s, v } = await connected();
  try {
    await assert.rejects(s.readEventChannelStatus(), /not sent; the device has not said whether it has the event channel/);
    await assert.rejects(s.readAudioStatus(), /not sent; the device has not said whether it records audio/);
    assert.deepEqual([v.eventStatus, v.audioStatus, v.eventChannel, v.audio], [null, null, null, null]);
    // An app offers neither until its probe has said yes.
    assert.match(v.eventsBlocked ?? "", /has not been asked/);
    assert.match(v.audioBlocked ?? "", /has not been asked/);
  } finally {
    await s.close();
  }
});

test("Write asks before a mode that keeps raw audio, and a no writes nothing", async () => {
  const { link, s } = await connected();
  try {
    await probeMarkersAndAudio(s);
    const edit = s.editConfiguration()!;
    for (const mode of [2, 3]) {
      edit.set("audio_mode", mode);
      assert.equal(keepsRawAudio(lib, edit), true);
      const questions: string[] = [];
      const sent = link.writes.length;
      const w = await writeChecked(lib, s, edit, (question) => (questions.push(question), false));
      assert.deepEqual([w.asked, w.result, w.exg], [true, null, null]);
      assert.deepEqual(questions, [SPEECH_QUESTION]);
      assert.equal(link.writes.length, sent, "nothing went to the device");
    }
    // The fingerprint alone, and off, keep no raw audio.
    for (const mode of [0, 1]) {
      edit.set("audio_mode", mode);
      assert.equal(keepsRawAudio(lib, edit), false);
    }
    edit.close();
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("Write does not ask where the device's own configuration keeps raw audio already, nor where it has no such setting", async () => {
  const { s } = await connected();
  try {
    // Before the probes the configuration has no Audio Recording: nothing to ask about.
    const plain = s.editConfiguration()!;
    assert.equal(keepsRawAudio(lib, plain), false);
    plain.close();
    await probeMarkersAndAudio(s);
    // The question goes by the setting's value, not the byte: the recorded unit's byte 233 is 0xFF,
    // and its Audio Recording reads as off.
    const recordedOwn = s.editConfiguration()!;
    assert.deepEqual([s.configuration[233], recordedOwn.get("audio_mode"), keepsRawAudio(lib, recordedOwn)], [0xff, 0, false]);
    recordedOwn.close();
    // A device whose own configuration keeps raw audio (mode 3), and an edit to mode 2: its session
    // here is the recorded one's protocol and bytes, with the write taken as done.
    const own = s.editConfiguration()!;
    own.set("audio_mode", 3);
    const ownBytes = own.bytes;
    own.close();
    const device = (): ReturnType<ShimmerSession["editConfiguration"]> => {
      const c = Configuration.fromBytes(lib, ownBytes, s.deviceIdentity!);
      c.setEventChannel(true);
      c.setAudio(true);
      return c;
    };
    const written: Uint8Array[] = [];
    const held = {
      protocol: s.protocol,
      configuration: ownBytes,
      editConfiguration: device,
      writeExgRegisters: () => assert.fail("the registers did not change"),
      writeConfiguration: async (bytes: Uint8Array) => (written.push(bytes), { complete: true, samplingRate: 51.2, message: "written" }),
    } as unknown as ShimmerSession;
    const edit = device()!;
    edit.set("audio_mode", 2);
    const w = await writeChecked(lib, held, edit, () => assert.fail("it keeps raw audio already: not asked"));
    assert.deepEqual([w.asked, w.result?.complete, written.length], [false, true, 1]);
    assert.deepEqual(written[0], edit.bytes);
    edit.close();
  } finally {
    await s.close();
  }
});

test("the markers listed: the newest first, the last 200, and the records the link lost counted from the gaps", () => {
  const m = new EventMarkers();
  m.opened();
  for (const seq of [0, 1, 4]) m.add(record(seq, seq * 32768, `record ${seq}`));
  assert.equal(m.lost, 2, "2 and 3 never came");
  assert.deepEqual(m.list, [
    { seq: 4, seconds: 4, text: "record 4" },
    { seq: 1, seconds: 1, text: "record 1" },
    { seq: 0, seconds: 0, text: "record 0" },
  ]);
  m.add(record(5));
  assert.equal(m.lost, 2, "no gap, none more lost");
  m.clear();
  assert.deepEqual([m.list.length, m.lost], [0, 0], "Clear empties the list and the count");
  m.add(record(6));
  assert.equal(m.lost, 0, "the numbering goes on where it was");
  // Turned on again, the link numbers from 0: a first record of 3 is three lost.
  m.opened();
  assert.equal(m.lost, 0);
  m.add(record(3));
  assert.equal(m.lost, 3);
  m.opened();
  for (let seq = 0; seq < 250; seq++) m.add(record(seq));
  assert.deepEqual([m.list.length, m.list[0]!.seq, m.list.at(-1)!.seq, m.lost], [EventMarkers.KEPT, 249, 50, 0]);
});

test("the sequence numbers are 16 bits: 0 follows 65535 with nothing lost, and a gap across the wrap is counted", () => {
  assert.equal(SEQUENCE_NUMBERS, 65536);
  const m = new EventMarkers();
  m.opened();
  for (let seq = 0; seq <= 65535; seq++) m.add(record(seq));
  for (const seq of [0, 1]) m.add(record(seq));
  assert.equal(m.lost, 0, "no loss across the wrap");
  assert.deepEqual(m.list.slice(0, 3).map((r) => r.seq), [1, 0, 65535]);
  // Records lost across the wrap: 65535, then 2, is 0 and 1 lost; then 65535 again, after 3, is
  // 65531 lost (4 to 65534).
  const w = new EventMarkers();
  w.add(record(65534));
  w.add(record(65535));
  assert.equal(w.lost, 0, "the first record seen starts the count");
  w.add(record(2));
  assert.equal(w.lost, 2, "0 and 1 lost across the wrap");
  w.add(record(3));
  assert.equal(w.lost, 2, "and none after");
  w.add(record(65535));
  assert.equal(w.lost, 2 + 65531, "the gap counted modulo 65536");
  w.add(record(1));
  assert.equal(w.lost, 2 + 65531 + 1, "0 lost, across the wrap again");
});

test("the view hears its own events and no others, and says what a probe said", () => {
  const v = new MarkersView();
  const session = { eventChannel: true };
  assert.equal(v.onEvent({ type: EventType.DISCARDED, message: "a byte" }, session), false);
  // A probe that could not finish leaves audio not asked.
  assert.equal(v.onEvent({ type: EventType.AUDIO_SUPPORT, values: Float64Array.of(-1), message: "the link was lost" }, session), true);
  assert.equal(askedText(v.audio), "not asked yet");
  // A result the device did not acknowledge says what happened, and leaves the markers as they were.
  // Not complete, asked to enable.
  const refused = { type: EventType.EVENT_STREAM_RESULT, values: Float64Array.of(0, 1), message: "event stream on: refused" } as const;
  assert.equal(v.onEvent(refused, { eventChannel: false }), true);
  assert.deepEqual([askedText(v.eventChannel), v.streaming, v.streamResult], ["no", null, "event stream on: refused"]);
  assert.equal(v.eventsBlocked, "this firmware has no event markers");
  assert.equal(v.onEvent(recordEvent(record(7, 65536, "TTL high")), session), true);
  assert.deepEqual(v.markers.list, [{ seq: 7, seconds: 2, text: "TTL high" }]);
  assert.deepEqual([askedText(true), askedText(false), askedText(null)], ["yes", "no", "not asked yet"]);
});

// --- The event markers on the plot ---------------------------------------------------------------

test("a marker is drawn by its distance from the latest sample: the signed 24-bit difference of the ticks, at 32768 a second (the spec's table)", () => {
  // bindings/CAPTURE.md, Checked with no hardware: that sample at 12.5 s.
  const cases: [number, number, number][] = [
    [1000000, 967232, 13.5],
    [83616, 100000, 12.0],
    [16777472, 16776960, 12.515625], // the timestamp wrapped since
    [16776960, 256, 12.484375], // before the wrap
    [0x0123456789ab, 6782174, 12.600006103515625],
    [8388608, 0, -243.5], // half the 24 bits away
  ];
  for (const [ticks, timestamp, x] of cases) assert.equal(markerX(ticks, timestamp, 12.5), x, `ticks ${ticks}, Timestamp ${timestamp}`);
});

test("the plot draws edges and losses while streaming, coloured by input, in time order, the last 500; Clear empties them", () => {
  const v = new MarkersView();
  const session = { eventChannel: true };
  const hear = (r: EventRecord): boolean => v.onEvent(recordEvent(r), session);
  const state = (s: State): boolean => v.onEvent({ type: EventType.STATE_CHANGED, state: s }, session);
  // Before the stream's first sample: listed, not drawn.
  hear(record(0, 1000));
  assert.deepEqual([v.markers.list.length, v.plot.list.length], [1, 0]);
  state(State.STREAMING);
  v.plot.sample(32768, 100);
  hear({ ...record(1, 65536, "Button pressed"), channel: 0 });
  hear({ ...record(2, 49152, "TTL high"), channel: 1 }); // sampled before the one above
  hear({ ...record(3, 32768, "Edges lost"), kind: 4, channel: 255 });
  hear({ ...record(4, 32768, "Initial state"), kind: 2 }); // the inputs' state: listed only
  hear({ ...record(5, 32768, "Heartbeat"), kind: 3 }); // a heartbeat: listed only
  assert.deepEqual(v.plot.list, [
    { x: 100, label: "Edges lost", input: "none" },
    { x: 100.5, label: "TTL high", input: "ttl" },
    { x: 101, label: "Button pressed", input: "button" },
  ]);
  assert.equal(v.markers.list.length, 6, "every record listed");
  for (let i = 0; i < 600; i++) hear(record(6 + i, 32768 + i));
  assert.equal(v.plot.list.length, PlotMarkers.KEPT);
  // 603 drawn: the 103 earliest along the axis dropped (the loss at 100 s, then 100 s + 0 to 101
  // ticks), the latest kept.
  assert.equal(v.plot.list.at(-1)!.x, 101);
  assert.equal(v.plot.list[0]!.x, 100 + 102 / 32768);
  v.plot.clear();
  assert.equal(v.plot.list.length, 0, "Clear empties them");
  hear(record(700, 32768));
  assert.equal(v.plot.list.length, 1, "and the stream goes on");
  // Not streaming: listed, not drawn. A new stream starts them afresh.
  state(State.READY);
  hear(record(701, 32768));
  assert.equal(v.plot.list.length, 1);
  state(State.STREAMING);
  assert.equal(v.plot.list.length, 0);
  hear(record(702, 32768));
  assert.equal(v.plot.list.length, 0, "nothing drawn before the new stream's first sample");
});

test("a label closer than 40 pixels to the one drawn before it is left out", () => {
  assert.equal(MARKER_LABEL_GAP_PX, 40);
  assert.deepEqual(markerLabels([0, 39, 40, 79, 81, 200]), [true, false, true, false, true, true]);
  assert.deepEqual(markerLabels([]), []);
});

// --- Save as CSV -----------------------------------------------------------------------------------

test("a record's unix_ms and time_utc (the spec's table)", () => {
  const cases: [EventRecord, number, string, string][] = [
    [record(0, 58812707639296), 0, "1794821400125.000", "2026-11-16T09:30:00.125Z"],
    [record(0, 58812707639297), 0, "1794821400125.031", "2026-11-16T09:30:00.125Z"],
    [record(0, 58812707639296), -117964800, "1794817800125.000", "2026-11-16T08:30:00.125Z"],
  ];
  for (const [r, offset, unixMs, utc] of cases) {
    assert.equal(eventUnixMs(r.ticks, offset).toFixed(3), unixMs);
    const cells = eventsCsvRow(offset ? "file" : "live", r, offset).trimEnd().split(",");
    assert.deepEqual([cells[9], cells[10]], [unixMs, utc], `ticks ${r.ticks}, offset ${offset}`);
  }
});

test("Save as CSV: its name, its row of names, a row per record, live or from a file, CRLF", () => {
  assert.equal(eventsCsvName("live", Date.UTC(2026, 10, 16, 9, 30, 0, 125)), "events_live_2026-11-16T09-30-00-125Z.csv");
  assert.equal(eventsCsvName("file", Date.UTC(2026, 10, 16, 9, 30, 0, 5)), "events_file_2026-11-16T09-30-00-005Z.csv");
  assert.equal(EVENTS_CSV_COLUMNS.join(), "source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped");
  const high: EventRecord = { kind: 1, flags: 0x81, seq: 7, ticks: 58812707639296, channel: 1, state: 2, dropped: 3, message: "TTL high" };
  assert.equal(eventsCsvRow("live", high), "live,7,1,TTL high,1,0,1,0x81,58812707639296,1794821400125.000,2026-11-16T09:30:00.125Z,3\r\n");
  const lost: EventRecord = { kind: 4, flags: 4, seq: 8, ticks: 58812707639297, channel: 255, state: 1, dropped: 0, message: "Edges lost" };
  assert.equal(eventsCsvRow("file", lost, -117964800), "file,8,4,Edges lost,,1,0,0x04,58812707639297,1794817800125.031,2026-11-16T08:30:00.125Z,0\r\n");

  // The list: every record since it was cleared, the oldest first, not just the 200 shown.
  const m = new EventMarkers();
  m.opened();
  for (let seq = 0; seq < 250; seq++) m.add(record(seq, 58812707639296 + seq));
  const saved = m.csv(Date.UTC(2026, 10, 16, 9, 30, 0, 125));
  assert.equal(saved.name, "events_live_2026-11-16T09-30-00-125Z.csv");
  assert.ok(saved.text.endsWith("\r\n") && !/[^\r]\n/.test(saved.text), "lines end CRLF");
  const lines = saved.text.trimEnd().split("\r\n");
  assert.equal(lines.length, 1 + 250);
  assert.equal(lines[0], EVENTS_CSV_COLUMNS.join());
  assert.equal(lines[1], "live,0,1,Button pressed,0,1,0,0x00,58812707639296,1794821400125.000,2026-11-16T09:30:00.125Z,0");
  assert.equal(lines.at(-1)!.split(",")[1], "249");
  m.clear();
  assert.equal(m.csv(0).text, EVENTS_CSV_COLUMNS.join() + "\r\n", "Clear empties what is saved");
});

// --- Opening a file -----------------------------------------------------------------------------------

/** The first file a file records trace reads, as its replay decodes the hex. */
async function firstFile(name: string): Promise<Uint8Array> {
  const call = (await trace(name)).split("\n").find((line) => line.startsWith("call\t"))!;
  return Uint8Array.from(Buffer.from(call.trimEnd().split("\t").at(-1)!, "hex"));
}

test("a file opened is what its extension says, in any case: .WAV, .AFP, and anything else an event file", () => {
  assert.deepEqual(
    ["000", "001.WAV", "001.wav", "001.Afp", "data.bin", "000.AFP.txt"].map(openedKind),
    ["event file", "WAV", "WAV", "fingerprint file", "event file", "event file"],
  );
});

test("each kind of file opened, read by the library and shown: its name, its header's fields, a fingerprint file's CHUNK and LANDMARK counts", async () => {
  const event = readOpenedFile(lib, "000", await firstFile("file_records_event_files"));
  assert.deepEqual([event.kind, event.refusal, event.records.length], ["event file", null, 18]);
  assert.deepEqual(event.lines.slice(0, 6), ["000", "version: 1", "header_length: 64", "record_length: 16", "hardware_version: 10", "file_open_ticks: 58764666478592"]);
  assert.equal(event.lines.at(-1), "complete: 1");
  assert.equal(event.lines.length, 1 + Object.keys(event.records[0]!).length, "the header's fields only");

  const wav = readOpenedFile(lib, "000.WAV", await firstFile("file_records_audio_wav_headers"));
  assert.deepEqual([wav.kind, wav.refusal, wav.records.length], ["WAV", null, 1]);
  assert.deepEqual(wav.lines.slice(0, 4), ["000.WAV", "format_version: 1", "hardware_version: 10", "mode: 3"]);
  assert.ok(wav.lines.includes("mac: CF9B9E3615BC"), "text as it is");
  assert.ok(wav.lines.includes("gain: -8"), "a number as the recording writes one");

  const afp = readOpenedFile(lib, "000.afp", await firstFile("file_records_audio_fingerprint_files"));
  assert.deepEqual([afp.kind, afp.refusal, afp.records.length], ["fingerprint file", null, 6]);
  assert.deepEqual(afp.lines.slice(-4), ["last_chunk_truncated: 0", "trailing_bytes: 0", "CHUNK records: 2", "LANDMARK records: 3"]);
});

test("an event file opened replaces the list, a file the library refuses leaves it as it was, and a live record clears it", async () => {
  const v = new MarkersView();
  const session = { eventChannel: true };
  v.onEvent(recordEvent(record(0, 32768)), session);
  assert.equal(v.markers.source, "live");

  // Refused: shown, and the list unchanged.
  const refused = v.openFile(lib, "not-an-event-file", Uint8Array.from([0, 1, 2, 3, 4, 5, 6, 7]));
  assert.match(refused.refusal ?? "", /^not an event file/);
  assert.deepEqual(refused.lines, ["not-an-event-file", refused.refusal]);
  assert.equal(v.opened, refused);
  assert.deepEqual([v.markers.source, v.markers.list.length, v.markers.records.length], ["live", 1, 1]);
  // A WAV or a fingerprint file is shown, and the list is left as it is.
  v.openFile(lib, "000.WAV", await firstFile("file_records_audio_wav_headers"));
  assert.deepEqual([v.opened!.kind, v.markers.source, v.markers.list.length], ["WAV", "live", 1]);

  // An event file: its 17 records in place of the list, the newest first, from the file.
  const bytes = await firstFile("file_records_event_files");
  assert.equal(bytes.length, 336);
  v.openFile(lib, "000", bytes);
  assert.deepEqual([v.markers.source, v.markers.file, v.markers.list.length, v.markers.records.length], ["file", { name: "000", offsetTicks: 0 }, 17, 17]);
  assert.deepEqual(v.markers.list.at(-1), { seq: 0, seconds: 58764666458276 / 32768, text: "Button pressed" });
  assert.deepEqual(v.plot.list, [], "a file's records are not drawn");
  const saved = v.markers.csv(Date.UTC(2026, 10, 16, 9, 30, 0, 125));
  assert.equal(saved.name, "events_file_2026-11-16T09-30-00-125Z.csv");
  assert.equal(saved.text.split("\r\n")[1], "file,0,1,Button pressed,0,1,0,0x00,58764666458276,1793355299630.005,2026-10-30T10:14:59.630Z,0");

  // A live record after it clears the list and starts it afresh.
  v.onEvent(recordEvent(record(9, 65536, "TTL high")), session);
  assert.deepEqual([v.markers.source, v.markers.file, v.markers.list, v.markers.records.length], ["live", null, [{ seq: 9, seconds: 2, text: "TTL high" }], 1]);
});

// --- The files written beside a data file, in the SD card view ------------------------------------

/** A download's files, each read whole from the recorded sensor. */
async function download(s: ShimmerSession, files: readonly SdFile[]): Promise<Uint8Array[]> {
  const out: Uint8Array[] = [];
  for (const f of files) {
    const parts: Uint8Array[] = [];
    const r = await s.sdDownload(f.path, { onData: (_, bytes) => parts.push(bytes) });
    assert.ok(r.complete, r.message);
    out.push(new Uint8Array(Buffer.concat(parts)));
  }
  return out;
}

test("the SD card's companion files against the recorded sensor: left on the card with the backup layout on; downloaded, verified and deleted with their session with it off", async () => {
  const link = new TraceSensor(lib, [view, await trace("shimmer3r_session"), await trace("sd_card_browsed"), await trace("sd_card_companions")]);
  const s = new ShimmerSession(lib, link);
  const folders = new Map<string, SdEntry[]>();
  const list = async (path: string): Promise<SdEntry[]> => {
    const entries = await s.sdListAll(path);
    folders.set(path, entries);
    return entries;
  };
  const filesIn = (dir: string): SdFile[] => folders.get(dir)!.map((e) => ({ path: sdChild(dir, e.name), size: e.size }));
  const results: string[] = [];
  try {
    await s.start();
    await probeMarkersAndAudio(s);
    const kinds = sdCompanionKindsOf(lib, s);
    assert.deepEqual(kinds.map((k) => sdCompanionKinds(lib)[k]!.name), ["events", "audio"], "both probes said yes");
    assert.deepEqual(sdCompanionKindsOf(lib, { eventChannel: true, audio: null }), [0], "not asked, none");
    const roots = sdDeletableRoots(lib, kinds);
    assert.deepEqual(roots, ["data", "events", "audio"]);

    // Pass 1, the backup layout on: down to sd_card_browsed's session, both files ticked.
    assert.ok((await s.sdFreeSpace()).complete);
    await list("/");
    await list("data");
    const trial = "data/DefaultTrial_1790927000";
    const first = `${trial}/Shimmer_2F31-000`;
    await list(trial);
    await list(first);
    const ticked = filesIn(first);
    const listings = await sdListCompanions(s, ticked, kinds);
    assert.deepEqual(
      listings.map((l) => [l.path, l.entries?.map((e) => `${e.name} ${e.size}`) ?? null, l.refusal]),
      [
        ["events/DefaultTrial_1790927000/Shimmer_2F31-000", ["000 336", "001 336"], null],
        ["audio/DefaultTrial_1790927000/Shimmer_2F31-000", null, null], // not found: none, not a failure
      ],
    );
    const on = sdDownloadPlan(lib, s.protocol, ticked, listings, true);
    assert.deepEqual(on.files, ticked, "with the layout on, the data files alone");
    assert.equal(on.left, 2, "the session's two event files stay on the card");
    for (const l of listings) if (l.entries) folders.set(l.path, [...l.entries]);
    const firstBytes = await download(s, on.files);
    assert.deepEqual(firstBytes.map((b, i) => sdUnverified(lib, b, on.files[i]!.size)), [null, null]);
    const firstDeleted = await sdDeleteVerified(s, on.files.map((f) => f.path), folders, roots, (r) => results.push(r.message));
    assert.deepEqual(firstDeleted, [`${first}/000`, `${first}/001`, first, trial]);
    assert.equal(folders.get("data")!.length, 18);
    assert.deepEqual(folders.get("events/DefaultTrial_1790927000/Shimmer_2F31-000")!.map((e) => e.name), ["000", "001"], "the event files left");

    // Pass 2, the backup layout off: Trial_00's session, both files ticked.
    const second = "data/Trial_00/Shimmer_2F31-000";
    assert.deepEqual((await list("data/Trial_00")).map((e) => e.name), ["Shimmer_2F31-000"]);
    await list(second);
    const ticked2 = filesIn(second);
    const listings2 = await sdListCompanions(s, ticked2, kinds);
    assert.deepEqual(
      listings2.map((l) => [l.path, l.entries?.map((e) => e.name) ?? null]),
      [
        ["events/Trial_00/Shimmer_2F31-000", ["000", "001"]],
        ["audio/Trial_00/Shimmer_2F31-000", ["000.AFP", "000.WAV", "001.AFP", "001.WAV"]], // the card's order
      ],
    );
    const off = sdDownloadPlan(lib, s.protocol, ticked2, listings2, false);
    assert.equal(off.left, 0);
    assert.deepEqual(
      off.files.map((f) => [f.path, f.companion ?? null]),
      [
        [`${second}/000`, null],
        ["events/Trial_00/Shimmer_2F31-000/000", "events"],
        ["audio/Trial_00/Shimmer_2F31-000/000.WAV", "audio"],
        ["audio/Trial_00/Shimmer_2F31-000/000.AFP", "audio"],
        [`${second}/001`, null],
        ["events/Trial_00/Shimmer_2F31-000/001", "events"],
        ["audio/Trial_00/Shimmer_2F31-000/001.WAV", "audio"],
        ["audio/Trial_00/Shimmer_2F31-000/001.AFP", "audio"],
      ],
      "each data file, then its event file, its WAV and its fingerprint file",
    );
    // A companion ticked itself goes as one, and no file twice; with the layout on, it stays.
    const eventFile = { path: "events/Trial_00/Shimmer_2F31-000/000", size: off.files[1]!.size };
    assert.deepEqual(
      sdDownloadPlan(lib, s.protocol, [eventFile, ...ticked2], listings2, false).files.map((f) => [f.path, f.companion ?? null]),
      [[eventFile.path, "events"], ...off.files.filter((f) => f.path !== eventFile.path).map((f) => [f.path, f.companion ?? null])],
      "ticked with its data file: once, as a companion",
    );
    assert.deepEqual(sdDownloadPlan(lib, s.protocol, [eventFile], listings2, false).files, [{ ...eventFile, companion: "events" }]);
    assert.deepEqual(sdDownloadPlan(lib, s.protocol, [eventFile, ...ticked2], listings2, true), { files: ticked2, left: 6 });
    for (const l of listings2) if (l.entries) folders.set(l.path, [...l.entries]);
    const bytes = await download(s, off.files);
    assert.deepEqual(
      bytes.map((b) => b.length).filter((_, i) => off.files[i]!.companion),
      [336, 712, 556, 336, 812, 556],
    );
    // Each verified: the data files by SdDataFile, the rest by their kind's parser.
    assert.deepEqual(
      off.files.map((f, i) => (f.companion ? sdCompanionUnverified(lib, f.path, bytes[i]!, f.size) : sdUnverified(lib, bytes[i]!, f.size))),
      Array(8).fill(null),
    );
    assert.equal(sdCompanionUnverified(lib, off.files[1]!.path, bytes[1]!.subarray(1), off.files[1]!.size), "335 bytes where the card has 336");
    assert.equal(readOpenedFile(lib, off.files[1]!.path, bytes[1]!).records.length, 1 + 17, "the header and 17 records");
    assert.deepEqual([2, 6].map((i) => readOpenedFile(lib, off.files[i]!.path, bytes[i]!).records[0]!["samples"]), [100, 150]);
    for (const i of [3, 7]) {
      assert.deepEqual(readOpenedFile(lib, off.files[i]!.path, bytes[i]!).lines.slice(-2), ["CHUNK records: 2", "LANDMARK records: 3"]);
    }
    const deleted = await sdDeleteVerified(s, off.files.map((f) => f.path), folders, roots, (r) => results.push(r.message));
    assert.deepEqual(deleted, [
      ...off.files.map((f) => f.path),
      second,
      "events/Trial_00/Shimmer_2F31-000",
      "audio/Trial_00/Shimmer_2F31-000",
      "data/Trial_00",
    ]);
    assert.equal(folders.get("data")!.length, 17);
    assert.ok(folders.has("events/DefaultTrial_1790927000/Shimmer_2F31-000"), "pass 1's event files left alone");
    assert.equal(results.length, 4 + 12, "a result for each delete asked, none more");
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

test("a companion folder the view already holds is not listed again before a download; one it does not hold is", async () => {
  const asked: string[] = [];
  const session = {
    protocol: { sdCompanionPath: (folder: string, kind: number) => folder.replace(/^data/, kind === 0 ? "events" : "audio") },
    sdListDirectory: async (path: string) => {
      asked.push(path);
      return { complete: true, status: 0, figures: [1, 0], entries: [], message: "" } as never;
    },
  };
  const held = new Map([["events/T/S-000", [{ name: "000", size: 336, directory: false } as never]]]);
  const listings = await sdListCompanions(session, [{ path: "data/T/S-000/000", size: 3000 }], [0, 1], held);
  assert.deepEqual(asked, ["audio/T/S-000"]);
  assert.deepEqual(
    listings.map((l) => [l.path, l.entries?.length ?? null]),
    [
      ["events/T/S-000", 1],
      ["audio/T/S-000", 0],
    ],
  );
});

// --- The SD walk, and a listing that fails, over a stand-in card ----------------------------------

const entry = (name: string, size = 0, directory = false, nameTruncated = false): SdEntry => ({
  name,
  directory,
  nameTruncated,
  size,
  modifiedMs: 1_700_000_000_000 + size,
});
const sdResult = (complete: boolean, status: number | null, entries: SdEntry[], more: boolean, message = ""): SdResult => ({
  command: 1 as SdResult["command"],
  complete,
  status,
  figures: [entries.length, more ? 1 : 0],
  entries,
  message,
});

test("sdWalk lists a folder's tree depth-first, skips names it cannot address, and lists no folder it holds", async () => {
  const card = new Map<string, SdEntry[]>([
    ["data", [entry("T1", 0, true), entry("notes.txt", 10)]],
    ["data/T1", [entry("S-000", 0, true), entry("A_VERY_LONG_NAME", 0, true, true), entry("S-001", 0, true)]],
    ["data/T1/S-000", [entry("000", 100), entry("001", 50)]],
    ["data/T1/S-001", [entry("000", 7)]],
  ]);
  const asked: string[] = [];
  const session = {
    sdListAll: async (path: string) => {
      asked.push(path);
      const e = card.get(path);
      if (!e) throw new SdListingError(path, sdResult(false, 5, [], false, `no ${path}`), 0);
      return e;
    },
  };
  const listed: string[] = [];
  const tree = await sdWalk(session, "data", { held: new Map([["data/T1/S-001", card.get("data/T1/S-001")!]]), onListed: (p) => listed.push(p) });
  assert.deepEqual(tree.dirs, ["data/T1", "data/T1/S-000", "data/T1/S-001"]);
  assert.deepEqual(
    tree.files.map((f) => `${f.path} ${f.size}`),
    ["data/T1/S-000/000 100", "data/T1/S-000/001 50", "data/T1/S-001/000 7", "data/notes.txt 10"],
  );
  assert.equal(tree.files[0]!.modifiedMs, 1_700_000_000_100);
  assert.deepEqual(tree.skipped, ["data/T1/A_VERY_LONG_NAME"]);
  assert.deepEqual(tree.tooDeep, []);
  assert.equal(tree.totalBytes, 167);
  assert.deepEqual(asked, ["data", "data/T1", "data/T1/S-000"], "the held folder is not asked for");
  assert.deepEqual(listed, asked);

  // A depth limit: the root is depth 0, so at 1 the sessions under the trial are named, not walked.
  const shallow = await sdWalk(session, "data", { maxDepth: 1 });
  assert.deepEqual(shallow.tooDeep, ["data/T1/S-000", "data/T1/S-001"]);
  assert.deepEqual(shallow.files.map((f) => f.path), ["data/notes.txt"]);

  // A root the card does not have rejects with the listing's error, whose status says so.
  const missing = await sdWalk(session, "events").then(
    () => null,
    (e: unknown) => e,
  );
  assert.ok(missing instanceof SdListingError);
  assert.equal(missing.status, 5);
  assert.ok(SD_NOT_FOUND.includes(missing.status!));
  assert.equal(missing.path, "events");
  assert.equal(missing.message, "no events");
});

test("sdListAll rejects a listing that is not complete with its result, the firmware's status and how many it had listed", async () => {
  const page = Array.from({ length: 16 }, (_, k) => entry(`F${k}`, k));
  const pages = (path: string, start: number): SdResult => {
    if (path === "events") return sdResult(false, 5, [], false, "SD listing of events: refused; no such folder");
    if (start === 0) return sdResult(true, 0, page, true);
    return sdResult(false, 1, [], false, "SD listing of data: refused; the card failed");
  };
  const session = { sdListDirectory: async (path: string, start = 0) => pages(path, start) };
  const listAll = (path: string) => ShimmerSession.prototype.sdListAll.call(session as unknown as ShimmerSession, path);

  const notFound = await listAll("events").then(
    () => null,
    (e: unknown) => e,
  );
  assert.ok(notFound instanceof SdListingError);
  assert.ok(notFound instanceof Error, "still an Error, with the listing's message");
  assert.equal(notFound.message, "SD listing of events: refused; no such folder");
  assert.equal(notFound.name, "SdListingError");
  assert.equal(notFound.status, 5);
  assert.equal(notFound.listed, 0);
  assert.equal(notFound.result.complete, false);

  const failed = await listAll("data").then(
    () => null,
    (e: unknown) => e,
  );
  assert.ok(failed instanceof SdListingError);
  assert.equal(failed.status, 1);
  assert.equal(failed.listed, 16, "the second page failed");
  assert.ok(!SD_NOT_FOUND.includes(failed.status!));
});
