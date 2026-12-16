/**
 * The NeuroLynQ Span through SpanProtocol, with bytes captured from a Span and its nodes: the typed
 * fields of its events (the traces check them line by line; here each is checked by name), its
 * queries, a call refused unsent, and a closed handle; and each of the Span's codes as the header
 * defines it, which the traces cannot see.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { EventType, State, type Event, type Output } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  NodeData,
  NodeStatus,
  RadioFrame,
  SPAN_BROADCAST,
  SPAN_DEFAULT_HIGHEST_ADDRESS,
  SPAN_DEFAULT_WINDOW_TICKS,
  SpanOutcome,
  SpanProtocol,
  SpanRequest,
  SpanResult,
  SpanSettings,
  SpanTest,
} from "../src/neurolynq.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));

const unhex = (text: string) => Uint8Array.from(text.split(" "), (b) => parseInt(b, 16));
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(" ");

// Captured from a Span (firmware 2.1.0) and two nodes.
const RX_VER = unhex("24 02 09 01 03 07 0B 00 02 00 01 00 33 FD");
const RX_SETTINGS_TRIAL = unhex("24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8");
const RX_ACK = unhex("24 FF D9 B2");
const RX_SETTINGS_CHANNEL_20 = unhex("24 02 09 09 00 14 9B C8 00 00 03 34 AC F1");
const RX_STATUS_NODE_1 = unhex("24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C");
const RX_DATA_NODE_1 = unhex("24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E");

const T = 1_790_960_000_000;

function only<K extends Event["type"]>(out: Output, type: K): Extract<Event, { type: K }> {
  const found = out.events.filter((e): e is Extract<Event, { type: K }> => e.type === type);
  assert.equal(found.length, 1, `one event of type ${type}`);
  return found[0]!;
}

function ready(): SpanProtocol {
  const span = new SpanProtocol(lib);
  assert.equal(hex(span.connect(1000, T).writes[0]!), "24 03 02 01 03 ca dc");
  span.receive(RX_VER, 1005, T + 5);
  const out = span.receive(RX_SETTINGS_TRIAL, 1010, T + 10);
  assert.deepEqual(SpanSettings.of(only(out, EventType.SPAN_SETTINGS)), {
    channel: 19,
    group: 0x9bc8,
    address: 0,
    windowTicks: 820,
  });
  const initialised = out.events.find((e) => e.type === EventType.INITIALISED);
  assert.ok(initialised?.type === EventType.INITIALISED);
  assert.match(initialised.message, /^Span, firmware 2\.1\.0, channel 19/);
  assert.equal(span.state, State.READY);
  return span;
}

test("connect identifies the Span and reads its settings", () => {
  const span = ready();
  assert.deepEqual(span.spanVersion, { hardware: 7, firmwareIdentifier: 11, major: 2, minor: 1, internal: 0 });
  assert.deepEqual(span.settings, { channel: 19, group: 0x9bc8, address: 0, windowTicks: 820 });
  assert.equal(span.nextDeadline, null);
  span.close();
});

test("a settings write ends with the settings read back, and its result", () => {
  const span = ready();
  span.writeSettings({ channel: 20, group: 0x9bc8, address: 0, windowTicks: 820 }, 1100, T + 100);
  span.receive(RX_ACK, 1110, T + 110);
  const out = span.receive(RX_SETTINGS_CHANNEL_20, 1120, T + 120);
  assert.equal(SpanSettings.of(only(out, EventType.SPAN_SETTINGS)).channel, 20);
  const result = SpanResult.of(only(out, EventType.SPAN_RESULT));
  assert.equal(result.request, SpanRequest.WRITE_SETTINGS);
  assert.equal(result.outcome, SpanOutcome.COMPLETE);
  assert.ok(result.complete);
  assert.equal(span.settings?.channel, 20);
  span.close();
});

test("a node's status and reading arrive as typed events, each with its frame", () => {
  const span = ready();
  span.setSweep(SPAN_DEFAULT_WINDOW_TICKS, 1);
  const sent = span.requestStatus(SPAN_BROADCAST, 1100, T + 100);
  assert.equal(hex(sent.writes[0]!), "24 01 06 09 05 ff ff 9c 00 15 cd");
  const status = only(span.receive(RX_STATUS_NODE_1, 1105, T + 105), EventType.NODE_STATUS);
  assert.deepEqual(NodeStatus.of(status), { status: 0, batteryAdc: 0x09fb, charger: 0xc0, usedKib: 2240 });
  assert.equal(RadioFrame.of(status).source, 1);
  assert.equal(RadioFrame.of(status).destination, 0);
  assert.equal(RadioFrame.of(status).am, 0x9d);
  assert.equal(RadioFrame.of(status).rssiRaw, -23);
  assert.equal(RadioFrame.of(status).rssiDbm, -68);
  assert.equal(RadioFrame.of(status).monotonicMs, 1105);
  assert.equal(RadioFrame.of(status).wallMs, T + 105);
  assert.equal(hex(RadioFrame.of(status).payload), "00 fb 09 c0 c0 08 00 00");
  // The highest node 0x0001: one slot of 131 ticks, a 4 ms sweep.
  const swept = SpanResult.of(only(span.tick(1104, T + 104), EventType.SPAN_RESULT));
  assert.equal(swept.request, SpanRequest.REQUEST_STATUS);
  assert.equal(swept.message, "GET_STATUS: to every node; 1 node(s) answered within the 4 ms sweep");

  span.requestData(1, 1200, T + 200);
  const out = span.receive(RX_DATA_NODE_1, 1205, T + 205);
  assert.deepEqual(NodeData.of(only(out, EventType.NODE_DATA)), { gsrRange: 0, gsrAdc: 0x02a8, heartRate: null });
  const answered = SpanResult.of(only(out, EventType.SPAN_RESULT));
  assert.equal(answered.request, SpanRequest.REQUEST_DATA);
  assert.equal(answered.message, "GET_DATA: node 0x0001 answered RSP_DATA");
  span.close();
});

test("a call the nodes do not take ends at once, sends nothing, and the session goes on", () => {
  const span = ready();
  const out = span.testCommand(SPAN_BROADCAST, 6 as SpanTest, 0, 1100, T + 100);
  assert.deepEqual(out.writes, []);
  const result = SpanResult.of(only(out, EventType.SPAN_RESULT));
  assert.equal(result.outcome, SpanOutcome.NOT_SENT);
  assert.ok(!result.complete);
  assert.equal(span.state, State.READY);
  assert.equal(span.testCommand(SPAN_BROADCAST, SpanTest.SET_LED, 3, 1101, T + 101).writes.length, 1);
  span.close();
});

test("a value that does not fit its field throws, and a closed Span throws", () => {
  const span = ready();
  assert.throws(() => span.requestData(0x10000, 1100, T + 100));
  assert.throws(() => span.setSweep(0x10000, SPAN_DEFAULT_HIGHEST_ADDRESS));
  span.close();
  span.close();
  assert.throws(() => span.state, /closed/);
});

test("the Span's codes are the header's", async () => {
  const header = await readFile(new URL("include/shimmer_host_core.h", root), "utf8");
  const defined = (name: string) => Number(header.match(new RegExp(`^#define ${name} (\\d+)`, "m"))?.[1]);
  const codes: [string, number][] = [
    ["SHIMMER_EVENT_NEUROLYNQ_SPAN_SETTINGS", EventType.SPAN_SETTINGS],
    ["SHIMMER_EVENT_NEUROLYNQ_SPECTRUM", EventType.SPECTRUM],
    ["SHIMMER_EVENT_NEUROLYNQ_NODE_DATA", EventType.NODE_DATA],
    ["SHIMMER_EVENT_NEUROLYNQ_NODE_STATUS", EventType.NODE_STATUS],
    ["SHIMMER_EVENT_NEUROLYNQ_RADIO_FRAME", EventType.RADIO_FRAME],
    ["SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET", EventType.POWER_ON_RESET],
    ["SHIMMER_EVENT_NEUROLYNQ_SPAN_RESULT", EventType.SPAN_RESULT],
    ...Object.entries(SpanRequest).map(([k, v]): [string, number] => [`SHIMMER_NEUROLYNQ_SPAN_REQUEST_${k}`, v]),
    ...Object.entries(SpanOutcome).map(([k, v]): [string, number] => [`SHIMMER_NEUROLYNQ_SPAN_${k}`, v]),
  ];
  for (const [name, code] of codes) assert.equal(defined(name), code, name);
});
