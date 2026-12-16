/**
 * A serial port's probe through probePort (C ABI 42), over a link that answers as each device does:
 * the test that exists for safety rather than correctness, that no `$` reaches a Verisense before
 * READ STATUS (`11 00 00`) has gone unanswered; a Span, a ShimmerGQ and a Verisense NeuroLynQ node
 * found by READ VER, behind an FTDI bridge and on Nordic's vendor ID; a power-on reset and a relayed
 * frame passed over; a bootloader sent nothing; a silent port; the link opened and closed; and each
 * code as the header defines it.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { type Link } from "../src/index.ts";
import { UsbSerialLink, type SerialPortLike } from "../src/serial.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  PROBE_TIMEOUT_MS,
  PortProbeRole,
  UsbPortKind,
  isNordicVid,
  isShimmerBridge,
  isVerisenseDfu,
  probePort,
  usbHintOf,
  usbPortKind,
  type UsbHint,
} from "../src/neurolynq.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const header = await readFile(new URL("include/shimmer_host_core.h", root), "utf8");

const unhex = (text: string) => Uint8Array.from(text.split(" "), (b) => parseInt(b, 16));
const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).toUpperCase().padStart(2, "0")).join(" ");

const READ_STATUS = "11 00 00";
const READ_VER = "24 03 02 01 03 CA DC";
// Captured: a Span's (SR9, firmware 2.1.0) READ VER reply, and a Span relaying a node's status.
const SPAN_VER = "24 02 09 01 03 07 0B 00 02 00 01 00 33 FD";
const RX_DATA = "24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C";
// Built as the firmware builds them: a ShimmerGQ's reply (hardware 57, firmware 9), a Verisense
// NeuroLynQ node's (hardware 61, firmware 9), one naming hardware 99, and a power-on reset.
const GQ_VER = "24 02 09 01 03 39 09 00 01 00 00 00 9B B5";
const NODE_VER = "24 02 09 01 03 3D 09 00 01 00 00 00 5D 74";
const UNKNOWN_VER = "24 02 09 01 03 63 09 00 01 00 00 00 42 AC";
const POR = "24 02 03 01 08 00 D5 DC";
// A Verisense's answer to READ STATUS: a response, eight bytes of status.
const NATIVE_STATUS = "31 08 00 00 00 00 00 00 00 00 00";

const FTDI: UsbHint = { vendorId: 0x0403, productId: 0x6010 };
const VERISENSE: UsbHint = { vendorId: 0x1915, productId: 0x520f };
const SPAN_NRF52840: UsbHint = { vendorId: 0x1915, productId: 0x5210 };
const DFU: UsbHint = { vendorId: 0x1915, productId: 0x521f };

/** A port with a device behind it: each write answered, in chunks, by `answer` (nothing for an
 * empty list), and everything written kept. */
class FakePort implements Link {
  readonly name = "fake";
  readonly description = "USB";
  readonly written: string[] = [];
  opened = 0;
  closed = 0;
  private onBytes: ((bytes: Uint8Array) => void) | null = null;
  private readonly answer: (written: string) => string[];
  private readonly failOpen: boolean;

  constructor(answer: (written: string) => string[], failOpen = false) {
    this.answer = answer;
    this.failOpen = failOpen;
  }

  open(onBytes: (bytes: Uint8Array) => void): Promise<void> {
    this.opened++;
    if (this.failOpen) return Promise.reject(new Error("the port is in use"));
    this.onBytes = onBytes;
    return Promise.resolve();
  }

  write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    const w = hex(bytes);
    this.written.push(w);
    for (const chunk of this.answer(w)) setTimeout(() => this.onBytes?.(unhex(chunk)), 2);
    return Promise.resolve();
  }

  close(): Promise<void> {
    this.closed++;
    this.onBytes = null;
    return Promise.resolve();
  }

  get dollars(): boolean {
    return this.written.some((w) => unhex(w).includes(0x24));
  }
}

const answering = (to: string, ...chunks: string[]) => (w: string) => (w === to ? chunks : []);

test("USB ids alone say a bridge, a bootloader or Nordic's vendor, and nothing more", () => {
  assert.equal(usbPortKind(lib, FTDI), UsbPortKind.SHIMMER_BRIDGE);
  assert.equal(usbPortKind(lib, { vendorId: 0x0403, productId: 0x6011 }), UsbPortKind.SHIMMER_BRIDGE);
  assert.equal(usbPortKind(lib, { vendorId: 0x0403, productId: 0x6001 }), UsbPortKind.UNKNOWN);
  assert.equal(usbPortKind(lib, DFU), UsbPortKind.VERISENSE_DFU);
  assert.equal(usbPortKind(lib, VERISENSE), UsbPortKind.NORDIC);
  assert.equal(usbPortKind(lib, SPAN_NRF52840), UsbPortKind.NORDIC);
  assert.equal(usbPortKind(lib, undefined), UsbPortKind.UNKNOWN);
  assert.equal(isVerisenseDfu(lib, DFU), true);
  assert.equal(isVerisenseDfu(lib, VERISENSE), false);
  assert.equal(isNordicVid(lib, DFU), true);
  assert.equal(isNordicVid(lib, { vendorId: 0x1915 }), true);
  assert.equal(isNordicVid(lib, FTDI), false);
  assert.equal(isShimmerBridge(lib, FTDI), true);
  assert.equal(isShimmerBridge(lib, SPAN_NRF52840), false);
  const port: SerialPortLike = { readable: null, writable: null, open: async () => {}, close: async () => {} };
  assert.deepEqual(usbHintOf({ ...port, getInfo: () => ({ usbVendorId: 0x0403, usbProductId: 0x6010 }) }), FTDI);
  assert.deepEqual(usbHintOf(port), { vendorId: undefined, productId: undefined });
});

test("a Span behind a bridge is asked READ VER first, and found by its reply", async () => {
  const port = new FakePort(answering(READ_VER, SPAN_VER.slice(0, 11), SPAN_VER.slice(12)));
  const result = await probePort(lib, port, { usb: FTDI });
  assert.equal(result.role, "span");
  assert.equal(result.deviceVer, 7);
  assert.deepEqual(result.version, { hardware: 7, firmwareIdentifier: 11, major: 2, minor: 1, internal: 0 });
  assert.deepEqual(port.written, [READ_VER]);
  assert.deepEqual(result.steps, [{ sent: READ_VER, received: SPAN_VER, note: "DEVICE_VER 7 (Span), FW id 11" }]);
  assert.deepEqual(result.usb, FTDI);
  assert.deepEqual([port.opened, port.closed], [1, 1]);
});

test("a ShimmerGQ in its dock is found by its reply", async () => {
  const result = await probePort(lib, new FakePort(answering(READ_VER, GQ_VER)), { usb: FTDI });
  assert.equal(result.role, "gq");
  assert.equal(result.deviceVer, 57);
});

test("a Verisense that answers READ STATUS is never sent a $", async () => {
  const port = new FakePort(answering(READ_STATUS, NATIVE_STATUS));
  const result = await probePort(lib, port, { usb: VERISENSE, timeoutMs: 50 });
  assert.equal(result.role, "verisense-native");
  assert.deepEqual(port.written, [READ_STATUS]);
  assert.equal(port.dollars, false);
  assert.equal(result.version, null);
});

test("on Nordic's vendor ID READ STATUS goes first whatever nativeFirst says, and $ only once it goes unanswered", async () => {
  const port = new FakePort(answering(READ_VER, NODE_VER));
  const result = await probePort(lib, port, { usb: VERISENSE, timeoutMs: 30, nativeFirst: false });
  assert.deepEqual(port.written, [READ_STATUS, READ_VER]);
  assert.equal(result.role, "verisense-neurolynq");
  assert.equal(result.steps[0]!.received, "");
  assert.equal(result.steps[0]!.note, "no native reply: safe to try the $ protocol");
});

test("a port with no ids is asked READ STATUS first, as it may be a Verisense", async () => {
  const port = new FakePort(() => []);
  const result = await probePort(lib, port, { timeoutMs: 20 });
  assert.deepEqual(port.written, [READ_STATUS, READ_VER]);
  assert.equal(result.role, "silent");
  assert.equal(result.steps.length, 2);
});

test("the nRF52840 Span: READ STATUS unanswered, then a relayed frame and a power-on reset before its reply", async () => {
  const port = new FakePort(answering(READ_VER, RX_DATA.slice(0, 20), RX_DATA.slice(21), POR, SPAN_VER));
  const result = await probePort(lib, port, { usb: SPAN_NRF52840, timeoutMs: 30 });
  assert.equal(result.role, "span");
  assert.deepEqual(port.written, [READ_STATUS, READ_VER]);
});

test("a bridge port that answers only frames it was not asked for is silent", async () => {
  const port = new FakePort(answering(READ_VER, POR, RX_DATA));
  const result = await probePort(lib, port, { usb: FTDI, timeoutMs: 30 });
  assert.equal(result.role, "silent");
  assert.deepEqual(port.written, [READ_VER]);
});

test("a reply that names no NeuroLynQ device is unknown, with the evidence", async () => {
  const result = await probePort(lib, new FakePort(answering(READ_VER, UNKNOWN_VER)), { usb: FTDI });
  assert.equal(result.role, "unknown");
  assert.equal(result.deviceVer, 99);
  assert.equal(result.steps[0]!.received, UNKNOWN_VER);
  assert.match(result.steps[0]!.note, /^DEVICE_VER 99 \(unrecognised\)/);
});

test("a bootloader is sent nothing at all", async () => {
  const port = new FakePort(() => [NATIVE_STATUS]);
  const result = await probePort(lib, port, { usb: DFU, nativeFirst: true });
  assert.equal(result.role, "verisense-dfu");
  assert.deepEqual(port.written, []);
  assert.equal(result.steps.length, 1);
  assert.equal(result.steps[0]!.sent, "");
});

test("probePort reads a serial link's port ids when it is not given them: a bootloader is sent nothing", async () => {
  const written: Uint8Array[] = [];
  let closed = false;
  const port: SerialPortLike = {
    readable: new ReadableStream<Uint8Array>(),
    writable: new WritableStream<Uint8Array>({ write: (chunk) => void written.push(chunk) }),
    getInfo: () => ({ usbVendorId: 0x1915, usbProductId: 0x521f }),
    open: async () => {},
    close: async () => void (closed = true),
  };
  const result = await probePort(lib, new UsbSerialLink(port));
  assert.equal(result.role, "verisense-dfu");
  assert.deepEqual(result.usb, DFU);
  assert.deepEqual(written, []);
  assert.ok(closed);
});

test("a write the port never takes fails the probe in time, and the link is closed", async () => {
  const port = new FakePort(() => []);
  port.write = () => new Promise<void>(() => {});
  const outcome = await Promise.race([
    probePort(lib, port, { usb: FTDI }).then(
      () => "resolved",
      (e: Error) => e.message,
    ),
    new Promise<string>((r) => setTimeout(() => r("still waiting"), 4000)),
  ]);
  assert.match(outcome, /did not take/);
  assert.equal(port.closed, 1);
});

test("a link that fails to open rejects, and is closed", async () => {
  const port = new FakePort(() => [], true);
  await assert.rejects(probePort(lib, port, { usb: FTDI }), /the port is in use/);
  assert.equal(port.closed, 1);
});

test("each code is the header's", () => {
  const defined = (name: string) => {
    const m = header.match(new RegExp(`^#define ${name} (\\d+)`, "m"));
    assert.ok(m, `the header defines ${name}`);
    return Number(m[1]);
  };
  for (const [name, code] of Object.entries(PortProbeRole)) assert.equal(defined(`SHIMMER_NEUROLYNQ_PROBE_${name}`), code);
  for (const [name, code] of Object.entries(UsbPortKind)) assert.equal(defined(`SHIMMER_NEUROLYNQ_USB_PORT_${name}`), code);
  assert.equal(defined("SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS"), PROBE_TIMEOUT_MS);
  assert.equal(defined("SHIMMER_NEUROLYNQ_PROBE_STEP_SENT"), 0);
  assert.equal(defined("SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED"), 1);
  assert.equal(defined("SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE"), 2);
});
