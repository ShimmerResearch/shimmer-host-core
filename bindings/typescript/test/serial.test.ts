/**
 * SerialLink, the Bluetooth Classic link, over a stand-in for a Web Serial port: the handshake and a
 * stream against the recorded Shimmer3R (TraceSensor behind the port), bytes both ways, a port that
 * ends, fails, will not open or opens too slowly, and the chooser's options.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { State, TraceSensor } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  SHIMMER_SERIAL_REQUEST_OPTIONS,
  SerialLink,
  allowedSerialPorts,
  requestSerialPort,
  type SerialPortLike,
} from "../src/web.ts";
import { ShimmerSession } from "../src/logandstream.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** A serial port in front of `device`: what is written goes to it, and what it sends comes out. */
function fakePort(device?: TraceSensor, options: { openMs?: number; failOpen?: boolean } = {}) {
  let push!: ReadableStreamDefaultController<Uint8Array>;
  const readable = new ReadableStream<Uint8Array>({ start: (c) => void (push = c) });
  const written: number[][] = [];
  const writable = new WritableStream<Uint8Array>({
    write: async (chunk) => {
      written.push([...chunk]);
      await device?.write(chunk.slice());
    },
  });
  let open = false;
  let closes = 0;
  const port: SerialPortLike = {
    get readable() {
      return open ? readable : null;
    },
    get writable() {
      return open ? writable : null;
    },
    async open() {
      if (options.failOpen) throw new Error("Failed to open serial port.");
      await sleep(options.openMs ?? 0);
      open = true;
    },
    async close() {
      closes++;
      open = false;
    },
  };
  if (device) void device.open((bytes) => push.enqueue(bytes), () => {});
  return {
    port,
    written,
    send: (bytes: number[]) => push.enqueue(new Uint8Array(bytes)),
    end: () => push.close(),
    fail: (e: Error) => push.error(e),
    closes: () => closes,
  };
}

test("the handshake and a stream over a serial port, against the recorded Shimmer3R", async () => {
  const sensor = new TraceSensor(lib, [await trace("shimmer3r_session")]);
  const fake = fakePort(sensor);
  let samples = 0;
  const s = new ShimmerSession(lib, new SerialLink(fake.port), { onSample: () => samples++ });
  try {
    await s.start();
    assert.equal(s.state, State.READY);
    assert.match(s.identity ?? "", /^Shimmer3R /);
    await s.startStreaming();
    await sleep(1000);
    assert.ok(samples > 20, `${samples} samples in 1 s at ${s.samplingRate} Hz`);
    await s.stopStreaming();
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
  assert.equal(fake.closes(), 1, "the port closed once");
});

test("SerialLink carries bytes both ways, and a port that ends closes the link", async () => {
  const fake = fakePort();
  const link = new SerialLink(fake.port, { name: "Shimmer3-3E36" });
  assert.equal(link.name, "Shimmer3-3E36");
  assert.equal(link.description, "Classic");
  const got: number[][] = [];
  let closedWith: string | null = null;
  await link.open((b) => got.push([...b]), (why) => (closedWith = why));
  await link.write(new Uint8Array([0x3f]));
  fake.send([0x25, 0x0a]);
  await sleep(10);
  assert.deepEqual(fake.written, [[0x3f]]);
  assert.deepEqual(got, [[0x25, 0x0a]]);
  fake.end();
  await sleep(10);
  assert.equal(closedWith, "the serial port closed");
});

test("a port that fails closes the link, saying why", async () => {
  const fake = fakePort();
  const link = new SerialLink(fake.port);
  let closedWith: string | null = null;
  await link.open(() => {}, (why) => (closedWith = why));
  fake.fail(new Error("The device has been lost."));
  await sleep(10);
  assert.equal(closedWith, "the serial port failed: The device has been lost.");
});

test("close() closes the port and does not report a lost link", async () => {
  const fake = fakePort();
  const link = new SerialLink(fake.port);
  let closedWith: string | null = null;
  await link.open(() => {}, (why) => (closedWith = why));
  await link.close();
  await link.close();
  await sleep(10);
  assert.equal(closedWith, null);
  assert.equal(fake.closes(), 1);
});

test("a port that will not open, or opens too slowly, is refused and closed", async () => {
  const refused = fakePort(undefined, { failOpen: true });
  await assert.rejects(new SerialLink(refused.port).open(() => {}, () => {}), /Failed to open serial port/);
  assert.equal(refused.closes(), 1);
  const slow = fakePort(undefined, { openMs: 200 });
  await assert.rejects(new SerialLink(slow.port, { timeoutMs: 50 }).open(() => {}, () => {}), /did not open within 0.05 s/);
});

test("a link closed while its port opens closes the port, and open() says so", async () => {
  const fake = fakePort(undefined, { openMs: 50 });
  const link = new SerialLink(fake.port);
  const opening = link.open(() => {}, () => {});
  await link.close();
  await assert.rejects(opening, /closed while it opened/);
  assert.equal(fake.closes(), 1);
});

/** A port as Chrome has it: it opens only when closed, and does not close while it opens. */
function strictPort(times: { openMs?: number; closeMs?: number; signalsMs?: number } = {}) {
  let state: "closed" | "opening" | "open" | "closing" = "closed";
  const calls: string[] = [];
  let push: ReadableStreamDefaultController<Uint8Array> | undefined;
  let streams: { readable: ReadableStream<Uint8Array>; writable: WritableStream<Uint8Array> } | null = null;
  const port: SerialPortLike = {
    get readable() {
      return streams?.readable ?? null;
    },
    get writable() {
      return streams?.writable ?? null;
    },
    async open() {
      if (state !== "closed") throw new Error(`The port is already ${state}.`);
      state = "opening";
      await sleep(times.openMs ?? 0);
      state = "open";
      calls.push("open");
      streams = {
        readable: new ReadableStream({ start: (c) => void (push = c) }),
        writable: new WritableStream(),
      };
    },
    async setSignals() {
      calls.push("signals");
      await sleep(times.signalsMs ?? 0);
    },
    async close() {
      if (state !== "open") throw new Error("The port is not open.");
      state = "closing";
      streams = null;
      await sleep(times.closeMs ?? 0);
      state = "closed";
      calls.push("close");
    },
  };
  return { port, calls, state: () => state, unplug: () => push?.error(new Error("The device has been lost.")) };
}
const nothing = (): void => {};

test("a link to a port that another is still closing waits for that", async () => {
  const fake = strictPort({ closeMs: 60 });
  const first = new SerialLink(fake.port);
  await first.open(nothing, nothing);
  void first.close();
  const next = new SerialLink(fake.port);
  await next.open(nothing, nothing);
  assert.equal(fake.state(), "open");
  await next.write(new Uint8Array([1]));
  await next.close();
  assert.equal(fake.state(), "closed");
});

test("so does one to a port whose link was lost", async () => {
  const fake = strictPort({ closeMs: 60 });
  await new SerialLink(fake.port).open(nothing, nothing);
  fake.unplug();
  await sleep(10);
  assert.equal(fake.state(), "closing");
  await new SerialLink(fake.port).open(nothing, nothing);
  assert.equal(fake.state(), "open");
});

test("and one to a port whose link was closed as it opened", async () => {
  const fake = strictPort({ openMs: 50, closeMs: 30 });
  const first = new SerialLink(fake.port);
  const opening = assert.rejects(first.open(nothing, nothing), /closed while it opened/);
  await sleep(10);
  await first.close();
  await new SerialLink(fake.port).open(nothing, nothing);
  await opening;
  assert.equal(fake.state(), "open");
  assert.deepEqual(fake.calls, ["open", "close", "open", "signals"], "no control lines for the first");
});

test("a link closed as it waits for its port never opens it, and the next one does", async () => {
  const fake = strictPort({ closeMs: 60 });
  const first = new SerialLink(fake.port);
  await first.open(nothing, nothing);
  void first.close();
  const second = new SerialLink(fake.port);
  const waiting = assert.rejects(second.open(nothing, nothing), /closed while it opened/);
  await second.close();
  await new SerialLink(fake.port).open(nothing, nothing);
  await waiting;
  assert.deepEqual(fake.calls, ["open", "signals", "close", "open", "signals"]);
});

test("a link closed as it sets the control lines closes its port", async () => {
  const fake = strictPort({ signalsMs: 40 });
  const link = new SerialLink(fake.port);
  const opening = assert.rejects(link.open(nothing, nothing), /closed while it opened/);
  await sleep(20);
  await link.close();
  await opening;
  assert.equal(fake.state(), "closed");
});

test("a port that opens too late is closed then, and the next link has it", async () => {
  const fake = strictPort({ openMs: 80 });
  await assert.rejects(new SerialLink(fake.port, { timeoutMs: 20 }).open(nothing, nothing), /did not open within/);
  await new SerialLink(fake.port).open(nothing, nothing);
  assert.equal(fake.state(), "open");
  assert.deepEqual(fake.calls, ["open", "close", "open", "signals"]);
});

test("a port that never says it has closed holds up neither close() nor the next link for ever", async () => {
  const fake = strictPort();
  const first = new SerialLink(fake.port);
  await first.open(nothing, nothing);
  const { close } = fake.port;
  fake.port.close = async () => {
    await close();
    await new Promise(nothing);
  };
  const t0 = performance.now();
  const closing = first.close();
  await new SerialLink(fake.port).open(nothing, nothing);
  await closing;
  const waited = performance.now() - t0;
  assert.ok(waited > 2900 && waited < 4500, `waited ${Math.round(waited)} ms`);
});

test("a link that hangs as it opens does not hold up the next one for ever", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const pass = async (ms: number): Promise<void> => {
    for (let at = 0; at < ms; at += 100) {
      t.mock.timers.tick(100);
      await new Promise((done) => setImmediate(done));
    }
  };
  const fake = strictPort();
  const { setSignals } = fake.port;
  fake.port.setSignals = () => new Promise(() => {});
  const first = new SerialLink(fake.port);
  void first.open(nothing, nothing);
  await pass(200);
  await first.close();
  fake.port.setSignals = setSignals!;
  let outcome = "waits";
  const next = new SerialLink(fake.port).open(nothing, nothing);
  next.catch((e: Error) => void (outcome = e.message));
  await pass(19_000);
  assert.equal(outcome, "waits");
  await pass(2000);
  assert.match(outcome, /already open/);
  // That has closed the port, and the one after has it without that wait.
  const third = new SerialLink(fake.port).open(nothing, nothing);
  await pass(500);
  await third;
  assert.equal(fake.state(), "open");
});

test("requestSerialPort lists every port, and allows the serial port profile", async () => {
  await assert.rejects(requestSerialPort(undefined), /no Web Serial/);
  let asked: { filters?: unknown; allowedBluetoothServiceClassIds?: readonly string[] } | undefined;
  const port = fakePort().port;
  const got = await requestSerialPort({ requestPort: async (o) => ((asked = o), port) });
  assert.equal(got, port);
  // Chrome on Windows gives a paired device's Bluetooth serial port no service class, so a filter
  // on the serial port profile would match none of them, and the chooser would be empty.
  assert.equal(asked?.filters, undefined, "no filter");
  assert.deepEqual(asked?.allowedBluetoothServiceClassIds, ["00001101-0000-1000-8000-00805f9b34fb"]);
  assert.deepEqual(asked, SHIMMER_SERIAL_REQUEST_OPTIONS);
});

test("allowedSerialPorts gives the allowed ports that offer the serial port profile, or say nothing", async () => {
  assert.deepEqual(await allowedSerialPorts(undefined), []);
  type Info = { bluetoothServiceClassId?: string | number; usbVendorId?: number; usbProductId?: number };
  const port = (info: Info) => ({ ...fakePort().port, getInfo: () => info });
  const spp = port({ bluetoothServiceClassId: "00001101-0000-1000-8000-00805F9B34FB" });
  const short = port({ bluetoothServiceClassId: 0x1101 });
  // A paired device's Bluetooth serial port, as Chrome on Windows gives it: no service, no USB ids.
  const windows = port({});
  const usb = port({ usbVendorId: 0x0403, usbProductId: 0x6010 });
  const other = port({ bluetoothServiceClassId: 0x1112 });
  const serial = { requestPort: async () => spp, getPorts: async () => [spp, usb, windows, short, other] };
  assert.deepEqual(await allowedSerialPorts(serial), [spp, windows, short]);
  assert.deepEqual(await allowedSerialPorts({ requestPort: async () => spp }), [], "no getPorts: none");
});
