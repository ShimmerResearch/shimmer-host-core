/**
 * NodeSession over a scripted ShimmerGQ in its dock, answering with bytes captured from one: the
 * node identified, the battery and InfoMem read, a LED write answered CA B0, a radio settings write
 * stored but not applied, a device that is not a node, and the port lost. A Verisense node's storage
 * downloaded, answered from the C ABI's own trace of one, and a GQ's storage calls not sent. And
 * NodeSerialLink: how it opens a dock's port, and a stock Verisense's refused after its native status
 * read is answered.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import {
  EventType,
  NodeKind,
  NodeLed,
  NodeOutcome,
  NodeRequest,
  NodeSession,
  State,
  type Link,
} from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  DOCK_SERIAL_OPTIONS,
  NODE_NATIVE_PROBE_MS,
  NODE_SERIAL_REQUEST_OPTIONS,
  NodeSerialLink,
  type SerialPortLike,
} from "../src/web.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));

const unhex = (text: string) => Uint8Array.from(text.split(" "), (b) => parseInt(b, 16));
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(" ");

// Captured from a docked ShimmerGQ (SR56, firmware 1.1.1).
const ANSWERS: Record<string, string[]> = {
  "24 03 02 01 03 ca dc": ["24 02 09 01 03 39 09 00 01 00 01 01 8B 96"],
  "24 03 02 01 02 fb ef": ["24 02 08 01 02 AA BB CC DD 01 A4 C9 10"],
  "24 03 04 03 02 10 00 f9 d4": ["24 02 12 03 02 39 02 00 FF FF AA BB CC DD 01 A4 FF FF FF FF FF E3 BF"],
  "24 03 02 02 02 ab b6": ["24 02 05 02 02 EE 0A 80 79 05"],
  "24 01 03 01 07 03 5a 12": ["CA B0"],
  "24 03 02 01 07 0e 10": ["24 02 03 01 07 03 88 FC"],
  "24 01 09 09 00 14 9b c8 00 02 00 83 59 65": ["24 FF D9 B2"],
};
const TX_STORED = "24 03 05 01 06 07 00 01 f9 c9";
const RX_STORED_19 = "24 02 09 01 06 13 9B C8 00 02 00 83 D3 AD";
const RX_STORED_20 = "24 02 09 01 06 14 9B C8 00 02 00 83 97 B4";

/** A node on a link: each write answered at once with what `answer` gives, or not at all. */
class ScriptedNode implements Link {
  readonly name = "node (scripted)";
  readonly description = "Scripted";
  readonly written: string[] = [];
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

  async write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    const w = hex(bytes);
    this.written.push(w);
    for (const reply of this.answer(w) ?? []) setTimeout(() => this.onBytes?.(unhex(reply)), 1);
  }

  async close(): Promise<void> {
    this.closed = true;
  }

  lose(reason: string): void {
    this.onLost?.(reason);
  }
}

/** The GQ as captured; InfoMem's radio settings follow a channel 20 write. */
function capturedGq(): ScriptedNode {
  let stored = RX_STORED_19;
  return new ScriptedNode((w) => {
    if (w === "24 01 09 09 00 14 9b c8 00 02 00 83 59 65") stored = RX_STORED_20;
    if (w === TX_STORED) return [stored];
    if (w.startsWith("24 03 05 01 06 80 00 00")) return [`24 02 82 01 06 ${Array(128).fill("5A").join(" ")} 00 00`];
    return ANSWERS[w];
  });
}

/** A Verisense node answering as in `node_storage_download.trace`: each write the core made there,
 * answered with the frames the trace received after it, up to the end of its first download. */
async function tracedVerisense(): Promise<ScriptedNode> {
  const trace = await readFile(new URL("conformance/staged-traces/node/node_storage_download.trace", root), "utf8");
  const spaced = (compact: string) => compact.match(/../g)!.join(" ");
  const answers = new Map<string, string[]>();
  let last: string | null = null;
  for (const line of trace.split("\n")) {
    const f = line.replace(/\r$/, "").split("\t");
    if (f[0] === "event" && f[1] === "noderesult") break;
    if (f[0] === "write") {
      last = spaced(f[1]!);
      answers.set(last, []);
    } else if (f[0] === "call" && f[1] === "receive" && last !== null) {
      answers.get(last)!.push(spaced(f[4]!));
    }
  }
  return new ScriptedNode((w) => answers.get(w));
}

test("a docked ShimmerGQ is identified, read and written", async () => {
  const link = capturedGq();
  const node = new NodeSession(lib, link);
  await node.start();
  assert.equal(node.state, State.READY);
  assert.equal(node.kind, NodeKind.SHIMMER_GQ);
  assert.equal(node.mac, "AABBCCDD01A4");
  assert.deepEqual(node.board, { id: 57, revision: 2, specialRevision: 0 });
  assert.deepEqual(node.storedSettings, { channel: 19, group: 0x9bc8, address: 2, windowTicks: 131 });
  assert.match(node.identity!, /^ShimmerGQ, hardware 57, firmware 1\.1\.1, MAC AABBCCDD01A4/);

  const battery = await node.readBattery();
  assert.equal(battery.result.outcome, NodeOutcome.COMPLETE);
  assert.equal(battery.battery!.chargerStatus, 0x80);

  const led = await node.setLed(NodeLed.HOLD_ON);
  assert.equal(led.result.request, NodeRequest.SET_LED);
  assert.equal(led.result.outcome, NodeOutcome.COMPLETE);
  assert.equal(led.result.message, "LED: held on");

  const written = await node.writeRadioSettings({ channel: 20, group: 0x9bc8, address: 2, windowTicks: 131 });
  assert.equal(written.result.outcome, NodeOutcome.COMPLETE);
  assert.equal(written.stored, true);
  assert.equal(written.settings!.channel, 20);
  assert.match(written.result.message, /a ShimmerGQ runs on its old settings until it next starts/);

  // A frame with a bad CRC to the InfoMem read: the reply is damaged.
  const image = await node.readInfoMem(0, 128);
  assert.equal(image.result.outcome, NodeOutcome.DAMAGED_REPLY);
  await node.close();
  assert.equal(link.closed, true);
});

test("a Verisense node's sessions are downloaded into the Backup tree", async () => {
  const progress: number[] = [];
  const node = new NodeSession(lib, await tracedVerisense(), {
    onEvent: (e) => {
      if (e.type === EventType.NODE_STORAGE_PROGRESS) progress.push(e.progress.bytes);
    },
  });
  await node.start();
  assert.equal(node.kind, NodeKind.VERISENSE);

  const download = await node.downloadStorage("2026-12-10_14.05.00");
  assert.equal(download.result.request, NodeRequest.DOWNLOAD_STORAGE);
  assert.equal(download.result.outcome, NodeOutcome.COMPLETE, download.result.message);
  assert.equal(download.storage!.state, 2);
  // Three sessions, the second empty: three files.
  assert.deepEqual(
    download.sessions.map((s) => [s.session.handle, s.files.length]),
    [[3, 2], [4, 0], [5, 1]],
  );
  assert.deepEqual(download.plan, { files: 3, bytes: 3804, root: "2026-12-10_14.05.00/c17e24100102" });
  const root = "2026-12-10_14.05.00/c17e24100102/data/trial1_1727000000";
  assert.deepEqual(
    download.downloaded.map((f) => [f.index, f.handle, f.file, f.path]),
    [
      [0, 3, 0, `${root}/Shimmer_ABCD-003/000`],
      [1, 3, 1, `${root}/Shimmer_ABCD-003/001`],
      [2, 5, 0, `${root}/Shimmer_ABCD-005/000`],
    ],
  );
  // Each file whole: its size as listed, and a GQ file's header first (the node's MAC at 24).
  const listed = new Map(download.sessions.flatMap((s) => s.files.map((f) => [`${s.session.handle}/${f.file}`, f.size])));
  for (const f of download.downloaded) {
    assert.equal(f.bytes.length, listed.get(`${f.handle}/${f.file}`));
    assert.equal(hex(f.bytes.subarray(24, 30)), "c1 7e 24 10 01 02");
  }
  assert.equal(download.downloaded.reduce((n, f) => n + f.bytes.length, 0), 3804);
  assert.equal(progress.at(-1), 3804);
  await node.close();
});

test("a ShimmerGQ's storage calls are not sent: its sessions are on its SD card", async () => {
  const link = capturedGq();
  const node = new NodeSession(lib, link);
  await node.start();
  const before = link.written.length;
  const info = await node.readStorageInfo();
  assert.equal(info.result.request, NodeRequest.READ_STORAGE_INFO);
  assert.equal(info.result.outcome, NodeOutcome.NOT_SENT);
  assert.match(info.result.message, /SD card/);
  const download = await node.downloadStorage("2026-12-10_14.05.00");
  assert.equal(download.result.outcome, NodeOutcome.NOT_SENT);
  assert.deepEqual(download.downloaded, []);
  assert.equal(link.written.length, before);
  await node.close();
});

test("a radio settings write NOT_SENT resolves at once without writing", async () => {
  const link = capturedGq();
  const node = new NodeSession(lib, link);
  await node.start();
  const before = link.written.length;
  const reply = await node.writeRadioSettings({ channel: 10, group: 1, address: 2, windowTicks: 131 });
  assert.equal(reply.result.outcome, NodeOutcome.NOT_SENT);
  assert.equal(link.written.length, before);
  await node.close();
});

test("a Span is not a node", async () => {
  const link = new ScriptedNode(() => ["24 02 09 01 03 07 0B 00 02 00 01 00 33 FD"]);
  const ended: string[] = [];
  const node = new NodeSession(lib, link, { onEnded: (r) => ended.push(r) });
  await assert.rejects(node.start(), /a Span: connect with a SpanProtocol/);
  assert.equal(ended.length, 1);
});

test("the port lost ends the request under way UNFINISHED", async () => {
  const link = capturedGq();
  const node = new NodeSession(lib, link);
  await node.start();
  const pending = node.readLiveRadioSettings();
  link.lose("unplugged");
  const reply = await pending.catch((e: Error) => e);
  assert.ok(!(reply instanceof Error) && reply.result.outcome === NodeOutcome.UNFINISHED);
  await assert.rejects(node.readBattery(), /unplugged/);
});

/** A port as Web Serial gives one, recording how it was opened and what was written. */
function fakePort(info: { usbVendorId?: number; usbProductId?: number }, reply?: Uint8Array): SerialPortLike & {
  opened: unknown;
  signals: unknown;
  written: Uint8Array[];
  isClosed: boolean;
} {
  let push: ((chunk: Uint8Array) => void) | null = null;
  const port = {
    opened: null as unknown,
    signals: null as unknown,
    written: [] as Uint8Array[],
    isClosed: false,
    readable: new ReadableStream<Uint8Array>({
      start(controller) {
        push = (chunk) => controller.enqueue(chunk);
      },
    }),
    writable: new WritableStream<Uint8Array>({
      write(chunk) {
        port.written.push(chunk);
        if (reply) push?.(reply);
      },
    }),
    getInfo: () => info,
    async open(options: unknown) {
      port.opened = options;
    },
    async setSignals(s: unknown) {
      port.signals = s;
    },
    async close() {
      port.isClosed = true;
    },
  };
  return port as unknown as ReturnType<typeof fakePort>;
}

test("NodeSerialLink opens a dock's port at 115200 with DTR and RTS, sending nothing first", async () => {
  const port = fakePort({ usbVendorId: 0x0403, usbProductId: 0x6010 });
  const link = new NodeSerialLink(port);
  await link.open(() => {}, () => {});
  assert.deepEqual(port.opened, DOCK_SERIAL_OPTIONS);
  assert.deepEqual(port.signals, { dataTerminalReady: true, requestToSend: true });
  assert.equal(port.written.length, 0);
  assert.deepEqual(NODE_SERIAL_REQUEST_OPTIONS.filters, [
    { usbVendorId: 0x0403, usbProductId: 0x6010 },
    { usbVendorId: 0x1915, usbProductId: 0x520f },
  ]);
  await link.close();
});

test("NodeSerialLink refuses a stock Verisense, which answers its own status read", async () => {
  const port = fakePort({ usbVendorId: 0x1915, usbProductId: 0x520f }, new Uint8Array([0x31, 0x0a, 0x00]));
  const link = new NodeSerialLink(port);
  await assert.rejects(link.open(() => {}, () => {}), /runs the Verisense firmware, not NeuroLynQ's node firmware/);
  assert.deepEqual(Array.from(port.written[0]!), [0x11, 0x00, 0x00]);
  assert.equal(port.written.length, 1);
});

test("NodeSerialLink opens a Verisense that stays silent: a node", async () => {
  const port = fakePort({ usbVendorId: 0x1915, usbProductId: 0x520f });
  const link = new NodeSerialLink(port);
  const started = Date.now();
  await link.open(() => {}, () => {});
  assert.ok(Date.now() - started >= NODE_NATIVE_PROBE_MS - 5);
  assert.deepEqual(Array.from(port.written[0]!), [0x11, 0x00, 0x00]);
  await link.close();
});
