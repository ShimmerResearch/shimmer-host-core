/**
 * What Shimmer Capture computes for its event markers and audio view, and what its Write does before
 * a configuration goes out (src/capture.ts; bindings/CAPTURE.md), against the recorded sensor as the
 * apps make it: events_and_audio_view first in its traces, which makes it a Shimmer3R on LogAndStream
 * v1.01.026.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  EventMarkers,
  MarkersView,
  SEQUENCE_NUMBERS,
  SPEECH_QUESTION,
  askedText,
  keepsRawAudio,
  probeMarkersAndAudio,
  writeChecked,
} from "../src/capture.ts";
import { EventType, ShimmerSession, State, TraceSensor, type EventRecord } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_LOGANDSTREAM_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_logandstream.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(new URL(`conformance/traces/${name}.trace`, root), "utf8");
const view = await trace("events_and_audio_view");
/** The recorded sensor, the view's trace first, then the unit as it was recorded. */
const recorded = async () => new TraceSensor([view, await trace("shimmer3r_session"), await trace("status_read_on_demand_while_ready")]);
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
      const c = lib.configuration(ownBytes, s.deviceIdentity!);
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
  const values = new Float64Array(0);
  // A probe that could not finish leaves audio not asked.
  assert.equal(v.onEvent({ type: EventType.AUDIO_SUPPORT, values, audioSupport: { supported: null, message: "the link was lost" }, message: "the link was lost" }, session), true);
  assert.equal(askedText(v.audio), "not asked yet");
  // A result the device did not acknowledge says what happened, and leaves the markers as they were.
  const refused = { complete: false, enabled: true, message: "event stream on: refused" };
  assert.equal(v.onEvent({ type: EventType.EVENT_STREAM_RESULT, values, eventStream: refused, message: refused.message }, { eventChannel: false }), true);
  assert.deepEqual([askedText(v.eventChannel), v.streaming, v.streamResult], ["no", null, "event stream on: refused"]);
  assert.equal(v.eventsBlocked, "this firmware has no event markers");
  assert.equal(v.onEvent({ type: EventType.EVENT_RECORD, values, record: record(7, 65536, "TTL high"), message: "TTL high" }, session), true);
  assert.deepEqual(v.markers.list, [{ seq: 7, seconds: 2, text: "TTL high" }]);
  assert.deepEqual([askedText(true), askedText(false), askedText(null)], ["yes", "no", "not asked yet"]);
});
