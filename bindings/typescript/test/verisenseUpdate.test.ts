/**
 * A Verisense's firmware update run over its links (src/verisense/update.ts), against a bootloader
 * played here behind a stand-in for Web Bluetooth and one for a serial port: the image taken whole over
 * each, an attempt lost resumed on a new link, what is worth another attempt and what is not, a package
 * that is not an application alone refused with no link made, and an update stopped at any point. What
 * an attempt decides is the library's, and tests/verisense/dfu.rs holds it to its rules.
 *
 * The attempts are 2 s apart, so the tests with more than one take that long: they run side by side.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, test } from "node:test";

import { loadWasm } from "../src/wasm.ts";
import {
  VERISENSE_BOOTLOADER_REQUEST_OPTIONS,
  VERISENSE_BOOTLOADER_SERIAL_REQUEST_OPTIONS,
  VerisenseBootloaderBleLink,
  VerisenseBootloaderUsbLink,
  VerisenseButtonlessBleLink,
  allowedVerisenseBootloaderPorts,
  requestVerisenseBootloader,
  requestVerisenseBootloaderPort,
  type BleDevice,
  type SerialPortLike,
} from "../src/web.ts";
import {
  VERISENSE_BOOTLOADER_GATT,
  VERISENSE_BUTTONLESS_GATT,
  VERISENSE_DFU_SERVICE,
  enterVerisenseBootloader,
  updateVerisenseFirmware,
  verisensePackageRefusal,
  type VerisenseBootloaderLink,
} from "../src/verisense.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));

const unhex = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** The packages the recorded updates send: an init packet and its image. */
async function recorded(name: string): Promise<{ init: Uint8Array; image: Uint8Array }> {
  const lines = (await readFile(traceUrl(name), "utf8")).split(/\r?\n/).map((line) => line.split("\t"));
  const made = lines.find(([kind, call]) => kind === "call" && call === "secure")!;
  return { init: unhex(made[8]!), image: unhex(made[9]!) };
}
const PACKAGE = await recorded("verisense_dfu_whole");
const REFUSED = await recorded("verisense_dfu_package_refused");

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const b of bytes) {
    crc ^= b;
    for (let k = 0; k < 8; k++) crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
  }
  return (crc ^ 0xffffffff) >>> 0;
}
const u32s = (...values: number[]) => [...new Uint8Array(Uint32Array.from(values).buffer)];

const MAX_OBJECT = 4096;

/** A bootloader's side of the protocol: what it holds stays with it from one link to the next. */
class Bootloader {
  init: number[] = [];
  firmware: number[] = [];
  readonly packets: number[] = [];
  readonly requests: number[] = [];
  /** Answers this request with a refusal. */
  refuses: { op: number; result: number } | null = null;
  /** Drops the link once it holds this much of the image. */
  dropsAt = Infinity;
  drop: () => void = () => {};
  private executed = 0;
  private selected: "init" | "firmware" = "init";

  private readonly size: number;

  /** `size`: the whole image's, after which it restarts. */
  constructor(size: number) {
    this.size = size;
  }

  bytes(data: Uint8Array): void {
    this.packets.push(data.length);
    this[this.selected].push(...data);
    if (this.firmware.length < this.dropsAt) return;
    this.dropsAt = Infinity;
    this.drop();
  }

  request(frame: Uint8Array): Uint8Array | null {
    const op = frame[0]!;
    this.requests.push(op);
    if (op === 0x08) return this.bytes(frame.subarray(1)), null;
    if (this.refuses?.op === op) return Uint8Array.of(0x60, op, this.refuses.result);
    const answer = (...payload: number[]) => Uint8Array.of(0x60, op, 1, ...payload);
    const held = () => Uint8Array.from(this[this.selected]);
    switch (op) {
      case 0x09:
        return answer(frame[1]!);
      case 0x07:
        return answer(0x03, 0x08);
      case 0x06:
        this.selected = frame[1] === 1 ? "init" : "firmware";
        return answer(...u32s(this.selected === "init" ? 512 : MAX_OBJECT, held().length, crc32(held())));
      case 0x01:
        this.selected = frame[1] === 1 ? "init" : "firmware";
        if (this.selected === "init") this.init = [];
        else this.firmware.length = this.executed;
        return answer();
      case 0x03:
        return answer(...u32s(held().length, crc32(held())));
      case 0x04:
        if (this.selected === "firmware") {
          this.executed = this.firmware.length;
          // The whole image: it restarts, and the link goes.
          if (this.executed === this.size) setTimeout(() => this.drop(), 5);
        }
        return answer();
      default:
        return answer();
    }
  }

  assertHolds({ init, image }: { init: Uint8Array; image: Uint8Array }): void {
    assert.deepEqual(Uint8Array.from(this.init), init);
    assert.deepEqual(Uint8Array.from(this.firmware), image);
  }
}

const NOT_FOUND = () => Object.assign(new Error("No Services matching UUID found in Device."), { name: "NotFoundError" });

/** A device under Web Bluetooth offering the DFU service, its control point the bootloader's or its
 * buttonless characteristic what `buttonless` answers. */
function bleDevice(
  bootloader: Bootloader | null,
  buttonless: ((bytes: Uint8Array) => Uint8Array | null) | null = null,
) {
  const lost = new Set<() => void>();
  const seen = { connects: 0, disconnects: 0, withResponse: [] as string[] };
  let connected = false;
  const gone = () => {
    if (!connected) return;
    connected = false;
    for (const l of [...lost]) l();
  };
  const characteristic = (uuid: string, answer: (bytes: Uint8Array) => Uint8Array | null) => {
    const listeners = new Set<() => void>();
    const c = {
      value: null as DataView | null,
      async startNotifications() {},
      addEventListener: (_t: string, l: () => void) => void listeners.add(l),
      removeEventListener: (_t: string, l: () => void) => void listeners.delete(l),
      async writeValueWithResponse(v: Uint8Array) {
        if (!connected) throw new Error("GATT Server is disconnected.");
        seen.withResponse.push(uuid);
        const reply = answer(v);
        if (!reply) return;
        setTimeout(() => {
          c.value = new DataView(Uint8Array.from(reply).buffer);
          for (const l of [...listeners]) l();
        });
      },
      async writeValueWithoutResponse(v: Uint8Array) {
        if (!connected) throw new Error("GATT Server is disconnected.");
        answer(v);
      },
    };
    return c;
  };
  const offered = new Map<string, ReturnType<typeof characteristic>>();
  const offer = (uuid: string, answer: (bytes: Uint8Array) => Uint8Array | null) =>
    offered.set(uuid, characteristic(uuid, answer));
  if (bootloader) {
    bootloader.drop = gone;
    offer(VERISENSE_BOOTLOADER_GATT.write, (b) => bootloader.request(b));
    offer(VERISENSE_BOOTLOADER_GATT.packet!, (b) => (bootloader.bytes(b), null));
  }
  if (buttonless) offer(VERISENSE_BUTTONLESS_GATT.write, buttonless);
  const server = {
    get connected() {
      return connected;
    },
    async connect() {
      seen.connects++;
      connected = true;
      return server;
    },
    disconnect() {
      seen.disconnects++;
      gone();
    },
    async getPrimaryService(uuid: string) {
      if (uuid !== VERISENSE_DFU_SERVICE || offered.size === 0) throw NOT_FOUND();
      return {
        async getCharacteristic(c: string) {
          const found = offered.get(c);
          if (!found) throw NOT_FOUND();
          return found;
        },
      };
    },
  };
  const device: BleDevice = {
    id: "fake",
    name: "Verisense-DFU-2F31",
    gatt: server,
    addEventListener: (_t: string, l: () => void) => void lost.add(l),
    removeEventListener: (_t: string, l: () => void) => void lost.delete(l),
  };
  return { device, seen, gone };
}

/** The bootloader's USB port: SLIP frames each way, a reply in two pieces. It can be opened again. */
function usbPort(bootloader: Bootloader, usbProductId = 0x521f) {
  const seen = { opens: 0, closes: 0 };
  let readable: ReadableStream<Uint8Array> | null = null;
  let writable: WritableStream<Uint8Array> | null = null;
  const port: SerialPortLike = {
    get readable() {
      return readable;
    },
    get writable() {
      return writable;
    },
    async open() {
      seen.opens++;
      let to!: ReadableStreamDefaultController<Uint8Array>;
      readable = new ReadableStream<Uint8Array>({ start: (c) => void (to = c) });
      bootloader.drop = () => to.error(new Error("The device has been lost."));
      let frame: number[] = [];
      let escaped = false;
      writable = new WritableStream<Uint8Array>({
        write(chunk) {
          for (const b of chunk) {
            if (b === 0xdb) escaped = true;
            else if (b === 0xc0) {
              const reply = bootloader.request(Uint8Array.from(frame));
              frame = [];
              if (!reply) continue;
              const out = [...reply].flatMap((r) => (r === 0xc0 ? [0xdb, 0xdc] : r === 0xdb ? [0xdb, 0xdd] : [r]));
              to.enqueue(Uint8Array.from(out.slice(0, 2)));
              to.enqueue(Uint8Array.from([...out.slice(2), 0xc0]));
            } else {
              frame.push(escaped ? (b === 0xdc ? 0xc0 : 0xdb) : b);
              escaped = false;
            }
          }
        },
      });
    },
    async close() {
      seen.closes++;
    },
    getInfo: () => ({ usbVendorId: 0x1915, usbProductId }),
  };
  return { port, seen };
}

/** What an update said as it went. */
function heard() {
  const said: string[] = [];
  const logged: string[] = [];
  const progress: [string, number, number][] = [];
  return {
    said,
    logged,
    progress,
    options: {
      onStatus: (text: string) => void said.push(text),
      onLog: (text: string) => void logged.push(text),
      onProgress: (object: string, sent: number, total: number) => void progress.push([object, sent, total]),
    },
  };
}

describe("a Verisense's firmware update", { concurrency: true }, () => {
  test("over USB: the image taken whole, the port closed after", async () => {
    const bootloader = new Bootloader(PACKAGE.image.length);
    const { port, seen } = usbPort(bootloader);
    const { options, said, progress } = heard();
    const outcome = await updateVerisenseFirmware(lib, () => new VerisenseBootloaderUsbLink(port), PACKAGE, options);
    assert.ok(outcome.complete, outcome.message);
    assert.equal(outcome.firmwareBytes, PACKAGE.image.length);
    bootloader.assertHolds(PACKAGE);
    assert.equal(bootloader.requests[0], 0x09, "a PING first");
    assert.deepEqual(progress.at(-1), ["firmware", PACKAGE.image.length, PACKAGE.image.length]);
    assert.ok(said.includes("Transferring init packet..."));
    assert.equal(seen.opens, 1);
    assert.ok(seen.closes >= 1);
  });

  test("over BLE: requests with response, the image in 20-byte packets where the browser gives no size", async () => {
    const bootloader = new Bootloader(PACKAGE.image.length);
    const { device, seen } = bleDevice(bootloader);
    const link = () => new VerisenseBootloaderBleLink(device);
    const outcome = await updateVerisenseFirmware(lib, link, PACKAGE, { packetGapMs: 0 });
    assert.ok(outcome.complete, outcome.message);
    bootloader.assertHolds(PACKAGE);
    assert.equal(Math.max(...bootloader.packets), 20);
    assert.deepEqual([...new Set(seen.withResponse)], [VERISENSE_BOOTLOADER_GATT.write]);
    assert.equal(seen.connects, 1);
  });

  test("over BLE: packets the size asked for, or what the link carries, up to 244 bytes", async () => {
    for (const [packetSize, link, most] of [
      [100, null, 100],
      [undefined, 185, 185],
      [undefined, 514, 244],
    ] as const) {
      const bootloader = new Bootloader(PACKAGE.image.length);
      const { device } = bleDevice(bootloader);
      const make = () => {
        const over = new VerisenseBootloaderBleLink(device);
        if (link !== null) Object.defineProperty(over, "packetSize", { value: link });
        return over;
      };
      const options = packetSize === undefined ? { packetGapMs: 0 } : { packetSize, packetGapMs: 0 };
      const outcome = await updateVerisenseFirmware(lib, make, PACKAGE, options);
      assert.ok(outcome.complete, outcome.message);
      assert.equal(Math.max(...bootloader.packets), most);
    }
  });

  for (const over of ["USB", "BLE"] as const) {
    test(`over ${over}: a link lost part way is made again, and the image goes on from where it was`, async () => {
      const bootloader = new Bootloader(PACKAGE.image.length);
      bootloader.dropsAt = MAX_OBJECT + 100;
      const { port } = usbPort(bootloader);
      const { device } = over === "BLE" ? bleDevice(bootloader) : { device: null };
      const links: VerisenseBootloaderLink[] = [];
      const make = () => {
        links.push(device ? new VerisenseBootloaderBleLink(device) : new VerisenseBootloaderUsbLink(port));
        return links.at(-1)!;
      };
      const { options, said, logged } = heard();
      const outcome = await updateVerisenseFirmware(lib, make, PACKAGE, { ...options, packetSize: 244, packetGapMs: 0 });
      assert.ok(outcome.complete, outcome.message);
      bootloader.assertHolds(PACKAGE);
      assert.equal(links.length, 2);
      assert.ok(said.includes("Reconnecting to bootloader (attempt 2 of 3)..."), said.join("\n"));
      assert.ok(logged.some((l) => l.startsWith("attempt 1 ended: the link to the bootloader was lost")), logged.join("\n"));
      const sent = bootloader.packets.reduce((a, b) => a + b, 0);
      assert.ok(sent < PACKAGE.init.length * 2 + PACKAGE.image.length + MAX_OBJECT, `the first object once: ${sent}`);
    });
  }

  test("a bootloader's refusal is not tried again", async () => {
    const bootloader = new Bootloader(PACKAGE.image.length);
    bootloader.refuses = { op: 0x04, result: 0x05 };
    const { port, seen } = usbPort(bootloader);
    const outcome = await updateVerisenseFirmware(lib, () => new VerisenseBootloaderUsbLink(port), PACKAGE);
    assert.equal(outcome.complete, false);
    assert.equal(outcome.result, 5);
    assert.equal(outcome.transient, false);
    assert.equal(seen.opens, 1);
  });

  test("a link that does not open is tried again, as many times as asked, and says why", async () => {
    let made = 0;
    const link = () => {
      made++;
      return new VerisenseBootloaderBleLink(bleDevice(null).device);
    };
    const outcome = await updateVerisenseFirmware(lib, link, PACKAGE, { attempts: 2 });
    assert.equal(made, 2);
    assert.equal(outcome.complete, false);
    assert.match(outcome.message, /does not offer the service 0000fe59-/);
    const none = await updateVerisenseFirmware(lib, () => Promise.reject(new Error("no such port")), PACKAGE, { attempts: 1 });
    assert.equal(none.message, "no such port");
  });

  test("a package that is not an application alone is refused, with no link made", async () => {
    const why = verisensePackageRefusal(lib, REFUSED);
    assert.ok(why);
    assert.equal(verisensePackageRefusal(lib, PACKAGE), null);
    const link = () => assert.fail("no link is made");
    const outcome = await updateVerisenseFirmware(lib, link, REFUSED);
    assert.deepEqual([outcome.complete, outcome.transient, outcome.message], [false, false, why]);
  });

  test("a package whose manifest names more than an application is refused, whatever the two files are", async () => {
    const files = { bin_file: "a.bin", dat_file: "a.dat" };
    const refusal = (parts: unknown) => verisensePackageRefusal(lib, { ...PACKAGE, manifest: { manifest: parts } });
    assert.equal(refusal({ application: files }), null);
    assert.equal(refusal({ application: files, dfu_version: 0.5 }), null);
    assert.match(refusal({ application: files, softdevice_bootloader: files }) ?? "", /more than an application \(softdevice_bootloader\)/);
    assert.match(refusal({ application: files, bootloader: files, softdevice: files }) ?? "", /\(bootloader, softdevice\)/);
    assert.match(refusal({ dfu_version: 0.5 }) ?? "", /holds no application/);
    for (const manifest of [null, "text", {}, { manifest: null }]) {
      assert.match(verisensePackageRefusal(lib, { ...PACKAGE, manifest }) ?? "", /not a DFU package's/);
    }
    const combined = { ...PACKAGE, manifest: { manifest: { application: files, bootloader: files } } };
    const outcome = await updateVerisenseFirmware(lib, () => assert.fail("no link is made"), combined);
    assert.deepEqual([outcome.complete, outcome.transient], [false, false]);
    assert.match(outcome.message, /more than an application/);
  });

  test("an application's USB port is refused, unopened", async () => {
    const { port, seen } = usbPort(new Bootloader(PACKAGE.image.length), 0x520f);
    const link = () => new VerisenseBootloaderUsbLink(port);
    const outcome = await updateVerisenseFirmware(lib, link, PACKAGE, { attempts: 1 });
    assert.match(outcome.message, /not a Verisense's in its bootloader/);
    assert.equal(seen.opens, 0);
  });

  test("stopped before, as the link opens, part way, and between attempts: cancelled, and the link let go", async () => {
    const already = await updateVerisenseFirmware(lib, () => assert.fail("no link is made"), PACKAGE, {
      signal: AbortSignal.abort(),
    });
    assert.ok(already.cancelled);

    const opening = bleDevice(new Bootloader(PACKAGE.image.length));
    opening.device.gatt!.connect = () => new Promise<never>(() => {});
    let stop = new AbortController();
    const slow = () => new VerisenseBootloaderBleLink(opening.device, { openTimeoutMs: 500 });
    let update = updateVerisenseFirmware(lib, slow, PACKAGE, { signal: stop.signal });
    await sleep(20);
    stop.abort();
    assert.ok((await update).cancelled);
    assert.equal(opening.seen.disconnects, 1);

    const bootloader = new Bootloader(PACKAGE.image.length);
    const { device, seen } = bleDevice(bootloader);
    stop = new AbortController();
    const onProgress = (object: string, sent: number) => {
      if (object === "firmware" && sent >= MAX_OBJECT) stop.abort();
    };
    const options = { signal: stop.signal, onProgress, packetSize: 244, packetGapMs: 0 };
    const partWay = await updateVerisenseFirmware(lib, () => new VerisenseBootloaderBleLink(device), PACKAGE, options);
    assert.ok(partWay.cancelled);
    assert.equal(seen.disconnects, 1);
    const held = bootloader.firmware.length;
    await sleep(50);
    assert.equal(bootloader.firmware.length, held, "nothing more is sent");

    stop = new AbortController();
    const from = performance.now();
    update = updateVerisenseFirmware(lib, () => Promise.reject(new Error("no such port")), PACKAGE, { signal: stop.signal });
    await sleep(20);
    stop.abort();
    assert.ok((await update).cancelled);
    assert.ok(performance.now() - from < 1000, "the wait between attempts is cut short");
  });
});

describe("restarting a Verisense in its bootloader over BLE", { concurrency: true }, () => {
  test("complete on its answer, or once it has gone", async () => {
    const written: number[][] = [];
    const answers = bleDevice(null, (b) => {
      written.push([...b]);
      setTimeout(() => answers.gone(), 20);
      return Uint8Array.of(0x20, 0x01, 0x01);
    });
    const goes = bleDevice(null, () => {
      setTimeout(() => goes.gone(), 5);
      return null;
    });
    for (const { device, seen } of [answers, goes]) {
      const outcome = await enterVerisenseBootloader(lib, () => new VerisenseButtonlessBleLink(device));
      assert.ok(outcome.complete, outcome.message);
      assert.deepEqual(seen.withResponse, [VERISENSE_BUTTONLESS_GATT.write]);
    }
    assert.deepEqual(written, [[1]]);
  });

  test("a unit not asked for DFU mode is tried again, then said to offer no such service", async () => {
    const { device } = bleDevice(null);
    const { options, said } = heard();
    const link = () => new VerisenseButtonlessBleLink(device);
    const outcome = await enterVerisenseBootloader(lib, link, { ...options, attempts: 2 });
    assert.equal(outcome.complete, false);
    assert.match(outcome.message, /does not offer the service 0000fe59-/);
    assert.deepEqual(said, ["Connection hiccup - retrying (attempt 2 of 2)..."]);
  });

  test("a refusal is not tried again, and one stopped is cancelled", async () => {
    const refuses = bleDevice(null, () => Uint8Array.of(0x20, 0x01, 0x04));
    const refused = await enterVerisenseBootloader(lib, () => new VerisenseButtonlessBleLink(refuses.device));
    assert.match(refused.message, /refused to enter DFU mode: Operation failed/);
    assert.equal(refuses.seen.connects, 1);

    const silent = bleDevice(null, () => null);
    const stop = new AbortController();
    const entry = enterVerisenseBootloader(lib, () => new VerisenseButtonlessBleLink(silent.device), { signal: stop.signal });
    await sleep(20);
    stop.abort();
    assert.ok((await entry).cancelled);
    assert.equal(silent.seen.disconnects, 1);
  });
});

test("the choosers list a Verisense in its bootloader alone", async () => {
  const asked: unknown[] = [];
  const { device } = bleDevice(null);
  const bluetooth = { requestDevice: async (o: unknown) => (asked.push(o), device) };
  assert.equal(await requestVerisenseBootloader(bluetooth), device);
  const boot = usbPort(new Bootloader(0)).port;
  const app = usbPort(new Bootloader(0), 0x520f).port;
  const serial = { requestPort: async (o?: unknown) => (asked.push(o), boot), getPorts: async () => [app, boot] };
  assert.equal(await requestVerisenseBootloaderPort(serial), boot);
  assert.deepEqual(asked, [VERISENSE_BOOTLOADER_REQUEST_OPTIONS, VERISENSE_BOOTLOADER_SERIAL_REQUEST_OPTIONS]);
  assert.deepEqual(VERISENSE_BOOTLOADER_REQUEST_OPTIONS.filters, [
    { namePrefix: "Verisense-DFU" },
    { namePrefix: "Verisense-BL" },
  ]);
  assert.deepEqual(await allowedVerisenseBootloaderPorts(serial), [boot]);
});
