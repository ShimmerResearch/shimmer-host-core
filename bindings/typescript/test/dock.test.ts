/**
 * The USB link (UsbSerialLink, over a stand-in for a Web Serial port) and DockSession, against the
 * recorded sensor answering from dock_capture_view (bindings/CAPTURE.md): the port opened as
 * bindings/HOST.md says, each command a Capture app makes over USB, and the port's loss; and each of
 * the dock's codes as the header defines it.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";

import { ABI_VERSION, EventType, FactoryTestVerdict, State, TraceSensor } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  DOCK_SERIAL_OPTIONS,
  FTDI_USB_VENDOR_ID,
  UsbSerialLink,
  dockDataTerminalReady,
  type SerialOpenSettings,
  type SerialPortLike,
} from "../src/web.ts";
import {
  CALIBRATION_RAM_NEWER,
  CALIBRATION_RAM_SIZE,
  DockOutcome,
  DockRequest,
  DockSession,
  EXPANSION_BOARD_MEMORY_SIZE,
  NameField,
  srBoards,
} from "../src/logandstream.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");

/** A serial port in front of `device`, keeping how it was opened and its control lines; with
 * `usbVendorId`, it gives that as Web Serial's getInfo() does for a USB port. */
function fakePort(device: TraceSensor, usbVendorId?: number) {
  let push!: ReadableStreamDefaultController<Uint8Array>;
  const readable = new ReadableStream<Uint8Array>({ start: (c) => void (push = c) });
  const writable = new WritableStream<Uint8Array>({ write: (chunk) => device.write(chunk.slice()) });
  let open = false;
  const seen: { options?: SerialOpenSettings; signals?: object } = {};
  const port: SerialPortLike = {
    get readable() {
      return open ? readable : null;
    },
    get writable() {
      return open ? writable : null;
    },
    async open(options) {
      seen.options = options;
      open = true;
    },
    async close() {
      open = false;
    },
    async setSignals(signals) {
      seen.signals = signals;
    },
    ...(usbVendorId === undefined ? {} : { getInfo: () => ({ usbVendorId, usbProductId: 0 }) }),
  };
  void device.open((bytes) => push.enqueue(bytes), () => {});
  return { port, seen, end: () => push.close() };
}

async function recordedUsb() {
  return new TraceSensor(lib, [await trace("dock_capture_view")], { name: "Shimmer3R (recorded, USB)" });
}

test("the USB link opens the port at 115200 8N1 with no flow control, DTR and RTS asserted", async () => {
  const fake = fakePort(await recordedUsb());
  const s = new DockSession(lib, new UsbSerialLink(fake.port));
  try {
    await s.start();
    assert.deepEqual(fake.seen.options, DOCK_SERIAL_OPTIONS);
    assert.deepEqual(fake.seen.signals, { dataTerminalReady: true, requestToSend: true });
    assert.equal(s.link.description, "USB");
  } finally {
    await s.close();
  }
  // As Consensys opens a Shimmer3's dock: DTR left deasserted.
  const dock = fakePort(await recordedUsb());
  const link = new UsbSerialLink(dock.port, { dataTerminalReady: false });
  await link.open(() => {}, () => {});
  assert.deepEqual(dock.seen.signals, { dataTerminalReady: false, requestToSend: true });
  await link.close();
});

test("by default DTR follows the port's USB vendor, as Consensys opens each port", async () => {
  const signals = async (usbVendorId: number | undefined, options?: { dataTerminalReady?: boolean }) => {
    const fake = fakePort(await recordedUsb(), usbVendorId);
    const link = new UsbSerialLink(fake.port, options);
    await link.open(() => {}, () => {});
    await link.close();
    return fake.seen.signals;
  };
  // A Shimmer3's dock (an FT2232, 0403:6010) and a base's ports (an FT4232H, 0403:6011): DTR off.
  assert.equal(dockDataTerminalReady(fakePort(await recordedUsb(), FTDI_USB_VENDOR_ID).port), false);
  assert.deepEqual(await signals(0x0403), { dataTerminalReady: false, requestToSend: true });
  // A Shimmer3R's USB-C port (0483:5710): DTR on.
  assert.deepEqual(await signals(0x0483), { dataTerminalReady: true, requestToSend: true });
  // A port that gives no USB vendor is taken for a Shimmer3R's.
  assert.deepEqual(await signals(undefined), { dataTerminalReady: true, requestToSend: true });
  // The option still wins either way.
  assert.deepEqual(await signals(0x0403, { dataTerminalReady: true }), { dataTerminalReady: true, requestToSend: true });
  assert.deepEqual(await signals(0x0483, { dataTerminalReady: false }), { dataTerminalReady: false, requestToSend: true });
});

test("every command a Capture app makes over USB, against the recorded sensor", async () => {
  const fake = fakePort(await recordedUsb());
  const s = new DockSession(lib, new UsbSerialLink(fake.port));
  try {
    await s.start();
    assert.equal(s.state, State.READY);
    assert.match(s.identity ?? "", /^Shimmer3R GSR\+ \(SR48-8-1\), LogAndStream v1\.01\.016, MAC E747AA7D2F31$/);
    assert.equal(s.macAddress, "E747AA7D2F31");
    assert.equal(s.samplingRate, 51.2);
    assert.match((await s.readBattery()).volts.toFixed(2), /^3\.73$/);
    assert.equal(await s.readRealTimeClock(), 1790960000000);
    await s.setRealTimeClock();
    assert.equal(await s.readRealTimeClock(), 1790960000000);
    assert.match(await s.readBluetoothModuleVersion(), /^CYW20820 /);
    const edit = s.editConfiguration()!;
    edit.setSensorEnabled("pressure", true);
    edit.set("gyro_range", 2);
    const written = await s.writeConfiguration(edit.bytes);
    edit.close();
    assert.ok(written.complete, written.message);
    const read = await s.readNames();
    assert.ok(read.complete && read.valid, read.message);
    assert.equal(s.protocol.names?.btClassic, "Shimmer3R");
    const acme = { btClassic: "Acme", ble: "AcmeBLE", usbProduct: "Acme", usbManufacturer: "Acme Health Ltd." };
    assert.equal(s.protocol.namePreview(NameField.BT_CLASSIC, "Acme"), "Acme-2F31-BT");
    const w = await s.writeNames(acme);
    assert.ok(w.complete, w.message);
    assert.equal(s.protocol.names?.btClassic, "Acme");
    const stock = await s.restoreStockNames();
    assert.ok(stock.complete, stock.message);
    assert.equal(s.protocol.names?.btClassic, "Shimmer3R");
    const r = await s.factoryTest(2);
    assert.ok(r.complete && r.verdict === FactoryTestVerdict.PASS, r.report);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
});

/** A started session on the recorded sensor answering from one trace, closed after `run`. */
async function onTrace(name: string, run: (s: DockSession) => Promise<void>) {
  const fake = fakePort(new TraceSensor(lib, [await trace(name)], { name: "Shimmer3R (recorded, USB)" }));
  const s = new DockSession(lib, new UsbSerialLink(fake.port));
  try {
    await s.start();
    await run(s);
    assert.equal(s.state, State.READY);
  } finally {
    await s.close();
  }
}

test("the expansion board's memory, its SR number and the configuration read again, as over Bluetooth", async () => {
  // The same calls, with the same results, as ShimmerSession's.
  await onTrace("dock_expansion_board_memory", async (s) => {
    const memory = await s.readExpansionBoardMemory(0, 300);
    assert.equal(memory.length, 300);
    assert.deepEqual(Array.from(memory.subarray(0, 4)), [0x00, 0x07, 0x0e, 0x15]);
    const written = await s.writeExpansionBoardMemory(
      1800,
      Uint8Array.from({ length: 128 }, (_, i) => 0xff - i),
    );
    assert.ok(written.complete, written.message);
    assert.deepEqual(Array.from(await s.readExpansionBoardMemory(2031, 1)), [0x89]);
  });

  await onTrace("dock_expansion_board_written", async (s) => {
    const board = await s.writeExpansionBoard(47, 8, 1);
    assert.ok(board.complete, board.message);
    assert.match(board.message, /reads back as SR47-8\.1/);
    const other = await s.writeExpansionBoard(48, 8, 3);
    assert.equal(other.complete, false);
    assert.match(other.message, /did not read back/);
    // A value that is not a byte throws and sends nothing, so the next call gets its own result.
    await assert.rejects(() => s.writeExpansionBoard(256, 8, 1), /is a byte, not 256/);
    const none = await s.writeExpansionBoard(0, 0, 0);
    assert.equal(none.complete, false);
    assert.match(none.message, /not sent/);
  });

  await onTrace("dock_configuration_written", async (s) => {
    const configuration = await s.readConfigurationMemory(0, 384);
    assert.deepEqual(configuration, s.configuration);
    await assert.rejects(() => s.readConfigurationMemory(380, 8), /outside offsets 0 to 383/);
  });
});

test("the clock set to a given time, and the factory test's report and stop, as over Bluetooth", async () => {
  const sensor = new TraceSensor(
    lib,
    [await trace("dock_factory_test"), await trace("dock_battery_and_clock")],
    { name: "Shimmer3R (recorded, USB)" },
  );
  const fake = fakePort(sensor);
  const s = new DockSession(lib, new UsbSerialLink(fake.port));
  try {
    await s.start();
    await s.setRealTimeClock(1790960000000);
    await assert.rejects(() => s.setRealTimeClock(-1), /not -1/);
    await assert.rejects(() => s.setRealTimeClock(1.5), /not 1\.5/);

    // The report, to onText once: the dock gives it whole.
    const texts: string[] = [];
    const r = await s.factoryTest(2, { onText: (t) => texts.push(t) });
    assert.ok(r.complete && r.verdict === FactoryTestVerdict.PASS, r.report);
    assert.deepEqual(texts, [r.report]);

    // Stopped waiting: rejects at once, the device finishes, and the next call works.
    const stop = new AbortController();
    const stopped = s.factoryTest(2, { onText: (t) => texts.push(t), signal: stop.signal });
    stop.abort(new Error("cancelled"));
    await assert.rejects(stopped, /cancelled/);
    await s.whenFactoryTestIdle();
    assert.equal(s.state, State.READY);
    assert.equal(texts.length, 1);
    assert.ok((await s.readBattery()).volts > 3);
    await assert.rejects(() => s.factoryTest(2, { signal: AbortSignal.abort(new Error("before")) }), /before/);
  } finally {
    await s.close();
  }
});

test("a configuration write sets the clock first unless told not to, and the setting is as it was after", async () => {
  const device = await recordedUsb();
  const fake = fakePort(device);
  const s = new DockSession(lib, new UsbSerialLink(fake.port));
  // WRITE MAIN_PROCESSOR RTC_CFG_TIME: the frame's start, WRITE, 10 bytes, then the component and
  // the property.
  const clockWrites = () => device.writes.filter((w) => [0x24, 0x01, 0x0a, 0x01, 0x04].every((b, i) => w[i] === b)).length;
  /** The clock writes and the result's message of one configuration write. */
  const write = async (bytes: Uint8Array, options?: { setClock?: boolean }) => {
    const before = clockWrites();
    const r = await s.writeConfiguration(bytes, options);
    assert.ok(r.complete, r.message);
    return { clock: clockWrites() - before, message: r.message };
  };
  try {
    await s.start();
    const edit = s.editConfiguration()!;
    edit.set("gyro_range", 2);
    const bytes = edit.bytes;
    edit.close();

    // On by default, as Consensys writes a docked device's configuration: the clock, then the chunk.
    assert.equal(s.clockWithConfiguration, true);
    const first = await write(bytes);
    assert.equal(first.clock, 1);
    assert.match(first.message, /^the clock set to the wall clock, then /);

    // This write alone leaves the clock alone; the setting is still on afterwards.
    const alone = await write(bytes, { setClock: false });
    assert.equal(alone.clock, 0);
    assert.doesNotMatch(alone.message, /clock/);
    assert.equal(s.clockWithConfiguration, true);
    assert.equal((await write(bytes)).clock, 1);

    // Off for every write; this write alone sets it, and it is off again afterwards.
    s.setClockWithConfiguration(false);
    assert.equal(s.clockWithConfiguration, false);
    assert.equal(s.protocol.clockWithConfiguration, false);
    const once = await write(bytes, { setClock: true });
    assert.equal(once.clock, 1);
    assert.match(once.message, /^the clock set to the wall clock, then /);
    assert.equal(s.clockWithConfiguration, false);
    const off = await write(bytes);
    assert.equal(off.clock, 0);
    assert.doesNotMatch(off.message, /clock/);
  } finally {
    await s.close();
  }
});

test("a port that goes ends the session, and a request then fails", async () => {
  const fake = fakePort(await recordedUsb());
  let ended = "";
  const s = new DockSession(lib, new UsbSerialLink(fake.port), { onEnded: (why) => (ended = why) });
  await s.start();
  fake.end();
  await new Promise((r) => setTimeout(r, 50));
  assert.match(ended, /the serial port closed/);
  await assert.rejects(() => s.readBattery(), /the serial port closed/);
  assert.equal(DockOutcome.UNFINISHED, 7);
});

test("the SR number over USB: the boards offered, one written and read back, a non-byte refused unsent", async () => {
  const device = new TraceSensor(lib, [await trace("dock_capture_view"), await trace("dock_expansion_board_written")]);
  const fake = fakePort(device);
  const s = new DockSession(lib, new UsbSerialLink(fake.port));
  try {
    await s.start();
    const boards = s.srBoards();
    assert.deepEqual(boards, srBoards(lib, s.protocol.deviceIdentity!.hardwareVersion));
    assert.ok(boards.length > 0);
    const r = await s.writeExpansionBoard(48, 8, 1);
    assert.ok(r.complete, r.message);
    await assert.rejects(s.writeExpansionBoard(48, 256, 0), RangeError);
  } finally {
    await s.close();
  }
});

test("closing a DockSession while its link opens rejects start cleanly without opening the protocol", async () => {
  let resolveOpen!: () => void;
  let closed = false;
  const hangingLink = {
    name: "USB hanging",
    description: "test",
    open: () => new Promise<void>((resolve) => (resolveOpen = resolve)),
    write: async () => {},
    close: async () => {
      closed = true;
    },
  };
  const s = new DockSession(lib, hangingLink);
  const starting = s.start();
  await new Promise((r) => setTimeout(r, 10));
  await s.close();
  assert.equal(closed, true);
  resolveOpen();
  await assert.rejects(starting, /the session is closed/);
});

test("the docked device's calibrations, their warnings and the bytes its firmware rewrites (C ABI 36)", async () => {
  // As a connection gives them: none before the configuration is read, then its blocks over the
  // defaults, since the dock reads no calibration dump.
  const fake = fakePort(await recordedUsb());
  const s = new DockSession(lib, new UsbSerialLink(fake.port));
  try {
    assert.equal(s.calibrations.length, 0);
    assert.equal(s.calibrationWarnings.length, 0);
    assert.equal(s.configRewrittenRanges.length, 0);
    await s.start();
    const calibrations = s.calibrations;
    assert.ok(calibrations.length > 0);
    assert.deepEqual(calibrations, s.protocol.calibrations);
    const gyro = calibrations.find((c) => c.sensor === "gyro" && c.rangeLabel === "+/- 250dps");
    assert.ok(gyro, "a gyro at +/- 250dps");
    assert.equal(gyro.inForce.alignment.length, 9);
    assert.deepEqual(s.calibrationWarnings, []);
    assert.deepEqual(s.configRewrittenRanges, [
      { start: 224, length: 6, mask: 0xff },
      { start: 230, length: 1, mask: 0x01 },
    ]);
  } finally {
    await s.close();
  }
  // The recorded Shimmer3's configuration holds the pre-2025 low-noise accel default.
  await onTrace("dock_calibration_warning_stale_ln_accel_default", async (s) => {
    assert.deepEqual(
      s.calibrationWarnings.map((w) => w.key),
      ["stale_ln_accel_default"],
    );
    assert.ok(s.calibrations.some((c) => c.sensor === "accel_ln" && c.own));
  });
});

test("each of the dock's codes is the header's, C ABI 48's docked calibration among them", async () => {
  // A code read into a name is written straight back, so the traces cannot see a wrong one.
  const header = await readFile(new URL("include/shimmer_host_core.h", root), "utf8");
  const defined = (name: string) => Number(header.match(new RegExp(`^#define ${name} (\\d+)`, "m"))?.[1]);
  const codes: [string, number][] = [
    ["SHIMMER_HOST_CORE_ABI_VERSION", ABI_VERSION],
    ["SHIMMER_EVENT_LOGANDSTREAM_EXPANSION_BOARD_MEMORY", EventType.EXPANSION_BOARD_MEMORY],
    ["SHIMMER_EVENT_LOGANDSTREAM_DOCK_RESULT", EventType.DOCK_RESULT],
    ["SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP", EventType.CALIBRATION_DUMP],
    ...Object.entries(DockRequest).map(([k, v]): [string, number] => [`SHIMMER_LOGANDSTREAM_DOCK_REQUEST_${k}`, v]),
    ...Object.entries(DockOutcome).map(([k, v]): [string, number] => [`SHIMMER_LOGANDSTREAM_DOCK_${k}`, v]),
    ["SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER", CALIBRATION_RAM_NEWER],
    ["SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE", CALIBRATION_RAM_SIZE],
    ["SHIMMER_LOGANDSTREAM_DOCK_EXPANSION_BOARD_MEMORY_SIZE", EXPANSION_BOARD_MEMORY_SIZE],
  ];
  for (const [name, code] of codes) assert.equal(defined(name), code, name);
  assert.equal(ABI_VERSION, 48);
});
