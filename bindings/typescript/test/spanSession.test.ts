/**
 * SpanSession over a scripted Span, answering with bytes captured from a Span and its nodes: the
 * Span identified, a broadcast resolved after its sweep with the node's answer and the time it was
 * sent, a command to one node with its answer, a spectrum scan, a call refused while another is
 * under way resolved in its turn, a device that is not a Span, the port lost, and a port that stops
 * taking writes. And SpanSerialLink:
 * how it opens the port, the chooser's filters, and a Verisense's port refused unopened.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { EventType, State, type Event, type Link } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  SPAN_SERIAL_OPTIONS,
  SPAN_SERIAL_REQUEST_OPTIONS,
  SpanSerialLink,
  allowedSpanPorts,
  notASpanPort,
  type SerialPortLike,
} from "../src/web.ts";
import {
  NodeData,
  NodeStatus,
  RadioFrame,
  SPAN_BROADCAST,
  SpanOutcome,
  SpanRequest,
  SpanSession,
  type SpanReply,
} from "../src/neurolynq.ts";
import { reportedErrors } from "./reportedErrors.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));

const unhex = (text: string) => Uint8Array.from(text.split(" "), (b) => parseInt(b, 16));
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(" ");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

// Captured from a Span (firmware 2.1.0) and two nodes.
const TX_GET_VER = "24 03 02 01 03 ca dc";
const TX_GET_SETTINGS = "24 03 02 09 00 38 20";
const TX_GET_SPECTRUM = "24 03 02 09 07 af b9";
const TX_GET_STATUS_BROADCAST = "24 01 06 09 05 ff ff 9c 00 15 cd";
const RX_VER = "24 02 09 01 03 07 0B 00 02 00 01 00 33 FD";
const RX_VER_NOT_A_SPAN = "24 02 09 01 03 38 09 00 00 00 09 00 d6 c1";
const RX_SETTINGS_TRIAL = "24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8";
const RX_STATUS_NODE_1 = "24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C";
const RX_DATA_NODE_1 = "24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E";

/** A Span on a link: each write answered after `delayMs` with what `answer` gives, or not at all. */
class ScriptedSpan implements Link {
  readonly name = "Span (scripted)";
  readonly description = "Scripted";
  readonly written: string[] = [];
  delayMs = 1;
  private onBytes: ((bytes: Uint8Array) => void) | null = null;
  private onLost: ((reason: string) => void) | null = null;
  closed = false;

  private readonly answer: (written: string) => string[] | undefined;

  constructor(answer: (written: string) => string[] | undefined) {
    this.answer = answer;
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    this.onBytes = onBytes;
    this.onLost = onLost;
  }

  /** The port stops taking writes, as a Span whose firmware has stopped reading it. */
  stalled = false;

  async write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.stalled) return new Promise(() => {});
    const w = hex(bytes);
    this.written.push(w);
    for (const reply of this.answer(w) ?? []) {
      setTimeout(() => this.onBytes?.(unhex(reply)), this.delayMs);
    }
  }

  async close(): Promise<void> {
    this.closed = true;
  }

  /** The port goes. */
  lose(reason: string): void {
    this.onLost?.(reason);
  }
}

/** The Span as captured: its version and settings, a spectrum, node 1's status to a broadcast, and
 * its reading to a GET_DATA addressed to it. */
async function capturedSpan(): Promise<ScriptedSpan> {
  const trace = await readFile(new URL("conformance/traces/neurolynq/span_spectrum_scan.trace", root), "utf8");
  const spectrum = trace.split("\n").find((l) => l.startsWith("call\treceive\t1500\t"))!.split("\t")[4]!;
  const rxSpectrum = spectrum.match(/../g)!.join(" ");
  return new ScriptedSpan((w) => {
    if (w === TX_GET_VER) return [RX_VER];
    if (w === TX_GET_SETTINGS) return [RX_SETTINGS_TRIAL];
    if (w === TX_GET_SPECTRUM) return [rxSpectrum];
    if (w === TX_GET_STATUS_BROADCAST) return [RX_STATUS_NODE_1];
    // SEND_RAW_CMD to node 0x0001, GET_DATA.
    if (w.startsWith("24 01") && w.slice(9, 23) === "09 05 00 01 9a") return [RX_DATA_NODE_1];
    return undefined;
  });
}

test("start identifies the Span and reads its settings", async () => {
  const link = await capturedSpan();
  const events: Event[] = [];
  const span = new SpanSession(lib, link, { onEvent: (e) => events.push(e) });
  try {
    await span.start();
    assert.equal(span.state, State.READY);
    assert.match(span.identity!, /^Span, firmware 2\.1\.0, channel 19/);
    assert.deepEqual(span.version, { hardware: 7, firmwareIdentifier: 11, major: 2, minor: 1, internal: 0 });
    assert.deepEqual(span.settings, { channel: 19, group: 0x9bc8, address: 0, windowTicks: 820 });
    assert.deepEqual(link.written, [TX_GET_VER, TX_GET_SETTINGS]);
    assert.ok(events.some((e) => e.type === EventType.SPAN_SETTINGS));
  } finally {
    await span.close();
  }
  assert.ok(link.closed);
});

test("a broadcast resolves after its sweep, with the node's answer and when it was sent", async () => {
  const link = await capturedSpan();
  const span = new SpanSession(lib, link);
  try {
    await span.start();
    span.setSweep(131, 2); // two slots: an 8 ms sweep
    const asked = performance.now();
    const reply = await span.requestStatus(SPAN_BROADCAST);
    assert.ok(performance.now() - asked >= 7, "not before the sweep is over");
    assert.equal(reply.result.request, SpanRequest.REQUEST_STATUS);
    assert.equal(reply.result.outcome, SpanOutcome.COMPLETE);
    assert.equal(reply.result.message, "GET_STATUS: to every node; 1 node(s) answered within the 8 ms sweep");
    assert.equal(reply.frames.length, 1);
    const [status] = reply.frames;
    assert.ok(status?.type === EventType.NODE_STATUS);
    assert.equal(RadioFrame.of(status).source, 1);
    assert.deepEqual(NodeStatus.of(status), { status: 0, batteryAdc: 0x09fb, charger: 0xc0, usedKib: 2240 });
    assert.ok(reply.sentMs !== null && RadioFrame.of(status).monotonicMs >= reply.sentMs, "the slot is measured from the send");
  } finally {
    await span.close();
  }
});

test("a command to one node resolves with its answer; a spectrum scan fills the spectrum", async () => {
  const link = await capturedSpan();
  const span = new SpanSession(lib, link);
  try {
    await span.start();
    const reply = await span.requestData(1);
    assert.equal(reply.result.outcome, SpanOutcome.COMPLETE);
    assert.equal(reply.result.message, "GET_DATA: node 0x0001 answered RSP_DATA");
    const [data] = reply.frames;
    assert.ok(data?.type === EventType.NODE_DATA);
    assert.deepEqual(NodeData.of(data), { gsrRange: 0, gsrAdc: 0x02a8, heartRate: null });

    const before = span.spectrum;
    assert.equal(before, null);
    const scan = await span.spectrumScan();
    assert.equal(scan.result.outcome, SpanOutcome.COMPLETE);
    assert.equal(scan.frames.length, 0);
    assert.equal(span.spectrum?.length, 86);
  } finally {
    await span.close();
  }
});

test("calls made meanwhile resolve in the order made, a refused one in its turn", async () => {
  const link = await capturedSpan();
  const span = new SpanSession(lib, link);
  try {
    await span.start();
    span.setSweep(131, 1);
    const order: string[] = [];
    const polled = span.requestStatus(SPAN_BROADCAST).then((r) => (order.push("poll"), r));
    const refused = span.testCommand(SPAN_BROADCAST, 6 as never).then((r) => (order.push("refused"), r));
    const read = span.readSettings().then((r) => (order.push("read"), r));
    const [p, r, s] = await Promise.all([polled, refused, read]);
    assert.deepEqual(order, ["poll", "refused", "read"]);
    assert.equal(p.result.outcome, SpanOutcome.COMPLETE);
    assert.deepEqual([r.result.request, r.result.outcome, r.sentMs, r.frames.length], [SpanRequest.TEST_COMMAND, SpanOutcome.NOT_SENT, null, 0]);
    assert.equal(s.result.request, SpanRequest.READ_SETTINGS);
    assert.ok(s.sentMs !== null);
    assert.deepEqual(link.written.slice(2), [TX_GET_STATUS_BROADCAST, TX_GET_SETTINGS]);
  } finally {
    await span.close();
  }
});

test("a Span call that throws leaves later results with their own calls", async () => {
  const link = await capturedSpan();
  const span = new SpanSession(lib, link);
  try {
    await span.start();
    await assert.rejects(async () => span.requestStatus(0x10000), /refused the call/);
    const read = await Promise.race([span.readSettings(), sleep(3000).then(() => null)]);
    assert.ok(read !== null, "the settings read resolved");
    assert.equal(read.result.request, SpanRequest.READ_SETTINGS);
  } finally {
    await span.close();
  }
});

test("a Span session that fails to start frees its protocol and closes its port", async () => {
  const link = new ScriptedSpan((w) => (w === TX_GET_VER ? [RX_VER_NOT_A_SPAN] : undefined));
  const span = new SpanSession(lib, link);
  await assert.rejects(span.start());
  await sleep(5);
  assert.ok(link.closed);
  assert.throws(() => span.protocol.readSettings(), /closed/);

  const unopened = new ScriptedSpan(() => undefined);
  unopened.open = () => Promise.reject(new Error("in use"));
  const refused = new SpanSession(lib, unopened);
  await assert.rejects(refused.start(), /in use/);
  assert.throws(() => refused.protocol.readSettings(), /closed/);
});

test("a Span handler that throws at every event is reported, and every command still ends", async () => {
  const reported = reportedErrors();
  const link = await capturedSpan();
  let heard = 0;
  const span = new SpanSession(lib, link, {
    onEvent: () => {
      heard++;
      throw new Error("a Span handler's own");
    },
    onEnded: (reason) => {
      throw new Error(`a Span's onEnded: ${reason}`);
    },
  });
  await span.start();
  for (let n = 0; n < 2; n++) {
    const read = await Promise.race([span.readSettings(), sleep(3000).then(() => null)]);
    assert.equal(read?.result.outcome, SpanOutcome.COMPLETE);
  }
  assert.equal((await span.requestData(1)).frames.length, 1);
  assert.ok(heard > 0);
  assert.equal(reported("a Span handler's own").length, heard);
  link.lose("unplugged");
  await sleep(5);
  assert.ok(link.closed);
  assert.deepEqual(reported("a Span's onEnded"), ["a Span's onEnded: unplugged"]);
});

test("a Span command made as another's result is heard has its own time of sending", async () => {
  let next: Promise<SpanReply> | null = null;
  const span = new SpanSession(lib, await capturedSpan(), {
    onEvent: (e, on) => {
      if (e.type === EventType.SPAN_RESULT && e.message.startsWith("GET_DATA")) next ??= on.readSettings();
    },
  });
  try {
    await span.start();
    const first = await span.requestData(1);
    assert.ok(next, "made from the handler");
    const second = await (next as Promise<SpanReply>);
    assert.equal(second.result.request, SpanRequest.READ_SETTINGS);
    assert.ok(second.sentMs !== null && first.sentMs !== null && second.sentMs > first.sentMs);
  } finally {
    await span.close();
  }
});

test("a Span session's close() delivers no events", async () => {
  const events: Event[] = [];
  const span = new SpanSession(lib, await capturedSpan(), { onEvent: (e) => events.push(e) });
  await span.start();
  const seen = events.length;
  await span.close();
  assert.equal(events.length, seen);
});

test("a device that is not a Span fails start, and the session is over", async () => {
  const link = new ScriptedSpan((w) => (w === TX_GET_VER ? [RX_VER_NOT_A_SPAN] : undefined));
  let ended: string | null = null;
  const span = new SpanSession(lib, link, { onEnded: (reason) => (ended = reason) });
  await assert.rejects(span.start(), /hardware 56 with firmware id 9 .* is not a Span/);
  assert.match(ended!, /is not a Span/);
  await assert.rejects(span.readSettings(), /is not a Span/);
  await sleep(5);
  assert.ok(link.closed);
});

test("the port lost ends what is awaited UNFINISHED, and the session", async () => {
  const link = await capturedSpan();
  let ended: string | null = null;
  const span = new SpanSession(lib, link, { onEnded: (reason) => (ended = reason) });
  await span.start();
  link.delayMs = 1000; // the poll's answer will not come in time
  span.setSweep(131, 50);
  const polled = span.requestStatus(SPAN_BROADCAST);
  link.lose("unplugged");
  const r = await polled;
  assert.equal(r.result.outcome, SpanOutcome.UNFINISHED);
  assert.equal(r.result.message, "GET_STATUS: not finished; the link was lost");
  assert.equal(ended, "unplugged");
  await assert.rejects(span.requestStatus(SPAN_BROADCAST), /unplugged/);
});

test("a port that stops taking writes ends the session, and close() does not wait on it", async () => {
  const link = await capturedSpan();
  let ended: string | null = null;
  const span = new SpanSession(lib, link, { onEnded: (reason) => (ended = reason) });
  await span.start();
  link.stalled = true;
  const asked = performance.now();
  await assert.rejects(span.readSettings(), /did not take it within 2 s: the Span is not reading its port/);
  const waited = performance.now() - asked;
  assert.ok(waited >= 1900 && waited < 4000, `ended after ${waited.toFixed(0)} ms`);
  assert.match(ended!, /^a write failed: the port did not take it within 2 s/);
  await sleep(10);
  assert.ok(link.closed, "the link closed, its write still pending");
  await assert.rejects(span.readSettings(), /did not take it within 2 s/);
});

/** A Web Serial port as far as the link uses it, recording how it was opened. */
function fakePort(info: { usbVendorId?: number; usbProductId?: number; bluetoothServiceClassId?: string } = {}) {
  const opened: { options?: unknown; signals?: unknown } = {};
  let open = false;
  const port: SerialPortLike = {
    get readable() {
      return open ? new ReadableStream<Uint8Array>() : null;
    },
    get writable() {
      return open ? new WritableStream<Uint8Array>() : null;
    },
    async open(options) {
      opened.options = options;
      open = true;
    },
    async close() {
      open = false;
    },
    async setSignals(signals) {
      opened.signals = signals;
    },
    getInfo: () => info,
  };
  return { port, opened };
}

test("SpanSerialLink opens at 230400 8N1, RTS on and DTR off", async () => {
  const { port, opened } = fakePort({ usbVendorId: 0x0403, usbProductId: 0x6010 });
  const link = new SpanSerialLink(port);
  await link.open(() => {}, () => {});
  assert.deepEqual(opened.options, SPAN_SERIAL_OPTIONS);
  assert.deepEqual(SPAN_SERIAL_OPTIONS, { baudRate: 230400, dataBits: 8, stopBits: 1, parity: "none", flowControl: "none" });
  assert.deepEqual(opened.signals, { dataTerminalReady: false, requestToSend: true });
  assert.equal(link.description, "USB");
  await link.close();
});

test("a Span's ports are asked for by their USB ids, and a Verisense's port is refused unopened", async () => {
  assert.deepEqual(SPAN_SERIAL_REQUEST_OPTIONS.filters, [
    { usbVendorId: 0x0403, usbProductId: 0x6010 },
    { usbVendorId: 0x1915, usbProductId: 0x5210 },
  ]);
  assert.equal(notASpanPort(fakePort({ usbVendorId: 0x0403, usbProductId: 0x6010 }).port), null);
  assert.equal(notASpanPort(fakePort({ usbVendorId: 0x1915, usbProductId: 0x5210 }).port), null);
  // A Span is always on USB, so a port that gives no ids is not one: it may be a Verisense's.
  assert.match(notASpanPort(fakePort().port)!, /no USB ids/);
  {
    const { port, opened } = fakePort();
    await assert.rejects(new SpanSerialLink(port).open(() => {}, () => {}), /not opened: .*no USB ids/);
    assert.equal(opened.options, undefined, "never opened");
  }
  for (const product of [0x520f, 0x521f]) {
    const { port, opened } = fakePort({ usbVendorId: 0x1915, usbProductId: product });
    await assert.rejects(new SpanSerialLink(port).open(() => {}, () => {}), /not a Span/);
    assert.equal(opened.options, undefined, "never opened");
  }
  assert.match(notASpanPort(fakePort({ bluetoothServiceClassId: "00001101-0000-1000-8000-00805f9b34fb" }).port)!, /Bluetooth/);

  const ports = [
    fakePort({ usbVendorId: 0x0403, usbProductId: 0x6010 }).port,
    fakePort({ usbVendorId: 0x1915, usbProductId: 0x520f }).port,
    fakePort({ usbVendorId: 0x1915, usbProductId: 0x5210 }).port,
  ];
  const allowed = await allowedSpanPorts({ requestPort: async () => ports[0]!, getPorts: async () => ports });
  assert.deepEqual(allowed, [ports[0], ports[2]]);
});
