/**
 * The BLE link over react-native-ble-plx (src/blePlx.ts), held to bindings/HOST.md's rules against a
 * stand-in for a ble-plx Device of a Shimmer3R or a Shimmer3: the rules the web's BleLink is held to
 * (bindings/typescript/test/session.test.ts and moduleUpdate.test.ts), the same shared link under
 * both, and what is ble-plx's own: base64 each way, the MTU asked for and the writes cut to it, the
 * RX flow subscribed to best effort, and the scan. The update runs through ShimmerSession on the
 * recorded Shimmer3R (v1.01.022), its channel over the stand-in.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { after, test } from "node:test";

import { TraceSensor, UpdateChannelError, type UpdateChannel } from "@shimmerresearch/host-core";
import { IF820_UPDATE_GATT } from "@shimmerresearch/host-core/if820";
import { SHIMMER3R_GATT, SHIMMER3_GATT, ShimmerSession } from "@shimmerresearch/host-core/logandstream";
import { VERISENSE_GATT } from "@shimmerresearch/host-core/verisense";
import { loadWasm } from "@shimmerresearch/host-core/wasm";

import { fromBase64, toBase64 } from "../src/base64.ts";
import { BlePlxLink, scanForShimmers, whenModuleUpdateIdle, type BlePlxDevice, type BlePlxManager } from "../src/blePlx.ts";

const root = new URL("../../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const recorded = await readFile(new URL("conformance/traces/logandstream/if820_shimmer3r_v1_01_022.trace", root), "utf8");
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

const PREPARE = 1;
const DOWNLOAD = 2;
const VERIFY = 3;
const ABORT = 7;

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const b of bytes) {
    crc ^= b;
    for (let k = 0; k < 8; k++) crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
  }
  return (crc ^ 0xffffffff) >>> 0;
}

const image = (n: number) => Uint8Array.from({ length: n }, (_, i) => (i * 7 + 3) & 0xff);

function gate(): { wait: Promise<void>; open: () => void } {
  let open = (): void => {};
  const wait = new Promise<void>((r) => (open = r));
  return { wait, open };
}

type Listener = (error: unknown, c: { value: string | null } | null) => void;
interface Written {
  service: string;
  characteristic: string;
  bytes: number[];
  withResponse: boolean;
}

let nextId = 0;

/** A ble-plx Device of a Shimmer3R (its serial service, and the IF820's update service) or of a
 * Shimmer3, answering as ble-plx and the module do. */
class FakePlxShimmer implements BlePlxDevice {
  readonly id = `AA:BB:CC:00:00:${(nextId++).toString(16).padStart(2, "0")}`;
  readonly name: string | null;
  readonly localName = null;
  mtu = 23;
  /** The MTU it settles on when asked. */
  grantedMtu = 247;
  readonly kind: "3r" | "3";
  /** Which update service it offers. */
  update: "plain" | "secure" | "none" = "plain";
  /** Service discoveries that fail first, as a link still settling does. */
  discoveryFailures = 0;
  /** Its RX flow characteristic refuses notifications: told to the monitor's listener, or thrown. */
  rxFlowFails: "later" | "at once" | null = null;
  /** Data writes over this size are never answered on the first connection: the link stalls. */
  stallsOver: number | null = null;
  /** Each connect after the first waits at its gate, if one is given. */
  readonly connectGates: (Promise<void> | undefined)[] = [];
  /** No answer to these commands. */
  readonly unanswered = new Set<number>();

  connected = false;
  connects = 0;
  readonly requestedMtus: (number | undefined)[] = [];
  readonly written: Written[] = [];
  readonly monitors = new Map<string, Set<Listener>>();
  readonly disconnectListeners = new Set<(e: unknown, d: unknown) => void>();
  readonly stalled = new Set<(e: Error) => void>();
  received: number[] = [];
  size = 0;

  constructor(kind: "3r" | "3" = "3r") {
    this.kind = kind;
    this.name = kind === "3r" ? "Shimmer3R-2F31-BLE" : "Shimmer3-6D1E";
  }

  async connect(options?: { requestMTU?: number }): Promise<BlePlxDevice> {
    this.requestedMtus.push(options?.requestMTU);
    if (this.connected) throw new Error("Device AA is already connected");
    const n = this.connects++;
    await this.connectGates[n];
    this.connected = true;
    this.mtu = options?.requestMTU ? Math.min(options.requestMTU, this.grantedMtu) : 23;
    return this;
  }
  async isConnected(): Promise<boolean> {
    return this.connected;
  }
  async cancelConnection(): Promise<unknown> {
    this.disconnect(null);
    return this;
  }
  async discoverAllServicesAndCharacteristics(): Promise<BlePlxDevice> {
    if (!this.connected) throw new Error("Device is not connected");
    if (this.discoveryFailures > 0) {
      this.discoveryFailures--;
      throw new Error("Services discovery failed");
    }
    return this;
  }
  async services(): Promise<{ uuid: string }[]> {
    if (!this.connected) throw new Error("Device is not connected");
    const serial = this.kind === "3r" ? SHIMMER3R_GATT.service : SHIMMER3_GATT.service;
    const update =
      this.kind !== "3r" || this.update === "none"
        ? []
        : [this.update === "plain" ? IF820_UPDATE_GATT.service : IF820_UPDATE_GATT.secureService];
    // ble-plx gives UUIDs in lower case.
    return ["00001800-0000-1000-8000-00805f9b34fb", serial, ...update].map((uuid) => ({ uuid: uuid.toLowerCase() }));
  }
  async characteristicsForService(service: string): Promise<{ uuid: string }[]> {
    const s = service.toLowerCase();
    const of: Record<string, string[]> = {
      [SHIMMER3R_GATT.service]: [SHIMMER3R_GATT.write, SHIMMER3R_GATT.rxFlow!],
      [SHIMMER3_GATT.service]: [SHIMMER3_GATT.write, SHIMMER3_GATT.notify],
      [IF820_UPDATE_GATT.service]: [IF820_UPDATE_GATT.controlPoint, IF820_UPDATE_GATT.data],
      [IF820_UPDATE_GATT.secureService]: [IF820_UPDATE_GATT.controlPoint, IF820_UPDATE_GATT.data],
    };
    // In upper case, as a platform may give them: the link compares UUIDs as text without case.
    return (of[s] ?? []).map((uuid) => ({ uuid: uuid.toUpperCase() }));
  }
  onDisconnected(listener: (e: unknown, d: unknown) => void): { remove(): void } {
    this.disconnectListeners.add(listener);
    return { remove: () => this.disconnectListeners.delete(listener) };
  }
  monitorCharacteristicForService(service: string, characteristic: string, listener: Listener): { remove(): void } {
    const key = `${service}/${characteristic}`.toLowerCase();
    if (this.rxFlowFails && characteristic === SHIMMER3R_GATT.rxFlow) {
      if (this.rxFlowFails === "at once") throw new Error("Characteristic notify change failed");
      setTimeout(() => listener(new Error("Characteristic notify change failed"), null), 1);
      return { remove: () => {} };
    }
    const set = this.monitors.get(key) ?? new Set<Listener>();
    this.monitors.set(key, set);
    set.add(listener);
    return {
      remove: () => {
        // ble-plx tells the listener its monitor was cancelled.
        if (set.delete(listener)) listener(new Error("Operation was cancelled"), null);
      },
    };
  }
  async writeCharacteristicWithoutResponseForService(service: string, characteristic: string, valueBase64: string): Promise<unknown> {
    if (!this.connected) throw new Error("Device is not connected");
    this.written.push({ service, characteristic, bytes: [...fromBase64(valueBase64)], withResponse: false });
    await sleep(1);
    return null;
  }
  async writeCharacteristicWithResponseForService(service: string, characteristic: string, valueBase64: string): Promise<unknown> {
    if (!this.connected) throw new Error("Device is not connected");
    const bytes = fromBase64(valueBase64);
    this.written.push({ service, characteristic, bytes: [...bytes], withResponse: true });
    if (characteristic === IF820_UPDATE_GATT.data) {
      if (this.connects === 1 && this.stallsOver !== null && bytes.length > this.stallsOver) {
        return new Promise((_, reject) => this.stalled.add(reject));
      }
      this.received.push(...bytes);
      await sleep(2);
      return null;
    }
    // The control point: answered with a status a moment later.
    const command = bytes[0]!;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (command === DOWNLOAD) {
      this.size = view.getUint32(1, true);
      this.received = [];
    }
    if (command !== ABORT && !this.unanswered.has(command)) {
      const ok = command !== VERIFY || (this.received.length === this.size && crc32(Uint8Array.from(this.received)) === view.getUint32(1, true));
      setTimeout(() => this.notify(service, IF820_UPDATE_GATT.controlPoint, [ok ? 0 : 3]), 5);
    }
    return null;
  }

  /** A notification, as ble-plx gives it: base64. */
  notify(service: string, characteristic: string, bytes: number[]): void {
    for (const l of [...(this.monitors.get(`${service}/${characteristic}`.toLowerCase()) ?? [])]) {
      l(null, { value: toBase64(Uint8Array.from(bytes)) });
    }
  }
  /** The link lost: out of range. */
  disconnect(error: unknown = new Error("Device was disconnected")): void {
    if (!this.connected) return;
    this.connected = false;
    for (const fail of this.stalled) fail(new Error("Device was disconnected"));
    this.stalled.clear();
    for (const [, set] of this.monitors) for (const l of [...set]) l(new Error("Device was disconnected"), null);
    this.monitors.clear();
    for (const l of [...this.disconnectListeners]) l(error, this);
  }
  writesTo(characteristic: string): number[][] {
    return this.written.filter((w) => w.characteristic === characteristic).map((w) => w.bytes);
  }
}

// --- Base64 ---------------------------------------------------------------------------------------

test("base64 each way is Buffer's, at every length up to a few bytes and over every byte value", () => {
  const samples = [new Uint8Array(0), ...[1, 2, 3, 4, 5, 6].map(image), Uint8Array.from({ length: 256 }, (_, i) => i)];
  for (const bytes of samples) {
    const text = Buffer.from(bytes).toString("base64");
    assert.equal(toBase64(bytes), text);
    assert.deepEqual(fromBase64(text), bytes);
  }
  assert.throws(() => fromBase64("abc"), /not base64/);
  assert.throws(() => fromBase64("ab$="), /not base64/);
});

// --- The link -------------------------------------------------------------------------------------

test("it finds the Shimmer3R's service, retries a discovery that fails, asks for MTU 517, and carries bytes both ways", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.discoveryFailures = 1;
  const retries: number[] = [];
  const link = new BlePlxLink(fake, { retryMs: 1, onRetry: (_e, n) => retries.push(n) });
  assert.equal(link.name, "Shimmer3R-2F31-BLE");
  assert.equal(link.description, "BLE");
  await assert.rejects(link.write(new Uint8Array([0x3f])), /not open/);
  const got: number[][] = [];
  const lost: string[] = [];
  await link.open((b) => got.push([...b]), (why) => lost.push(why));
  assert.deepEqual(retries, [1]);
  assert.deepEqual(fake.requestedMtus, [517, 517]);
  assert.equal(link.description, "BLE, MTU 247");
  await link.write(new Uint8Array([0x3f]));
  fake.notify(SHIMMER3R_GATT.service, SHIMMER3R_GATT.notify, [0x25, 0x0a]);
  assert.deepEqual(fake.writesTo(SHIMMER3R_GATT.write), [[0x3f]]);
  assert.equal(fake.written[0]!.withResponse, false);
  assert.deepEqual(got, [[0x25, 0x0a]]);
  assert.ok(fake.monitors.has(`${SHIMMER3R_GATT.service}/${SHIMMER3R_GATT.rxFlow}`), "the RX flow subscribed to");
  fake.disconnect();
  fake.disconnect();
  assert.deepEqual(lost, ["the device disconnected"], "onLost once");
  await assert.rejects(link.open(() => {}, () => {}), /opened once/);
});

test("it finds the Shimmer3's service, writing to one characteristic and notified on the other", async () => {
  const fake = new FakePlxShimmer("3");
  const link = new BlePlxLink(fake);
  const got: number[][] = [];
  await link.open((b) => got.push([...b]), () => {});
  await link.write(new Uint8Array([0x3f]));
  fake.notify(SHIMMER3_GATT.service, SHIMMER3_GATT.notify, [0xff]);
  assert.deepEqual(fake.writesTo(SHIMMER3_GATT.write), [[0x3f]]);
  assert.deepEqual(got, [[0xff]]);
  await link.close();
});

test("given a Verisense's service it finds that one, and never cuts a request: one that does not fit is refused", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.services = async () => [{ uuid: VERISENSE_GATT.service }];
  fake.characteristicsForService = async () => [{ uuid: VERISENSE_GATT.write }, { uuid: VERISENSE_GATT.notify }];
  fake.grantedMtu = 23; // 20 bytes a write
  const link = new BlePlxLink(fake, { profiles: [VERISENSE_GATT] });
  const got: number[][] = [];
  await link.open((b) => got.push([...b]), () => {});
  assert.equal(link.isBle, true);
  await link.write(new Uint8Array([0x11, 0x00, 0x00]));
  await link.write(new Uint8Array([0x2a, 0x01, 0x00, 0x02]), true);
  fake.notify(VERISENSE_GATT.service, VERISENSE_GATT.notify, [0x41, 0x00, 0x00]);
  await assert.rejects(link.write(image(21)), /21 bytes does not fit the link, which carries 20 a write/);
  assert.deepEqual(
    fake.written.map((w) => [w.characteristic, w.withResponse, w.bytes]),
    [
      [VERISENSE_GATT.write, false, [0x11, 0x00, 0x00]],
      [VERISENSE_GATT.write, true, [0x2a, 0x01, 0x00, 0x02]],
    ],
  );
  assert.deepEqual(got, [[0x41, 0x00, 0x00]]);
  await link.close();
});

test("a device with neither serial service says so, after its attempts", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.services = async () => [{ uuid: "00001800-0000-1000-8000-00805f9b34fb" }];
  await assert.rejects(
    new BlePlxLink(fake, { attempts: 2, retryMs: 1 }).open(() => {}, () => {}),
    /offers neither the Shimmer3R's nor the Shimmer3's serial service/,
  );
  assert.equal(fake.connected, false, "each attempt undone");
});

test("it gives up after its attempts, and an attempt that failed leaves the device to connect afresh", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.discoveryFailures = 5;
  await assert.rejects(new BlePlxLink(fake, { attempts: 2, retryMs: 1 }).open(() => {}, () => {}), /Services discovery failed/);
  assert.equal(fake.connects, 2, "no attempt found it already connected");
  assert.equal(fake.connected, false);
});

test("a link told it is on a Mac has a Shimmer3R's first command wait, and no other does", () => {
  assert.equal(new BlePlxLink(new FakePlxShimmer("3r"), { onMac: true }).firstStreamQuiet, true);
  assert.equal(new BlePlxLink(new FakePlxShimmer("3r"), { onMac: false }).firstStreamQuiet, false);
  assert.equal(new BlePlxLink(new FakePlxShimmer("3r")).firstStreamQuiet, false);
});

test("close() disconnects, and onLost is never called after it", async () => {
  const fake = new FakePlxShimmer("3r");
  const link = new BlePlxLink(fake);
  const lost: string[] = [];
  const got: number[][] = [];
  await link.open((b) => got.push([...b]), (why) => lost.push(why));
  await link.close();
  await link.close();
  assert.equal(fake.connected, false);
  fake.notify(SHIMMER3R_GATT.service, SHIMMER3R_GATT.notify, [0x25]);
  assert.deepEqual(got, []);
  assert.deepEqual(lost, []);
  await assert.rejects(link.write(new Uint8Array([0x3f])), /closed/);
});

test("a write longer than the MTU's payload is cut, and the pieces of two writes never interleave", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.grantedMtu = 23; // 20 bytes a write
  const link = new BlePlxLink(fake);
  await link.open(() => {}, () => {});
  const first = image(45);
  const second = Uint8Array.from({ length: 25 }, (_, i) => 200 + i);
  await Promise.all([link.write(first), link.write(second)]);
  const pieces = fake.writesTo(SHIMMER3R_GATT.write);
  assert.deepEqual(pieces.map((p) => p.length), [20, 20, 5, 20, 5]);
  assert.deepEqual(pieces.flat(), [...first, ...second]);
  await link.close();
});

test("an RX flow that refuses notifications, later or at once, does not stop the link", async () => {
  for (const when of ["later", "at once"] as const) {
    const fake = new FakePlxShimmer("3r");
    fake.rxFlowFails = when;
    const link = new BlePlxLink(fake);
    const got: number[][] = [];
    await link.open((b) => got.push([...b]), () => {});
    await sleep(5);
    fake.notify(SHIMMER3R_GATT.service, SHIMMER3R_GATT.notify, [0x25]);
    assert.deepEqual(got, [[0x25]], when);
    await link.close();
  }
});

test("the scan finds each Shimmer once, by its advertised name, and stops", () => {
  let listener: Parameters<BlePlxManager["startDeviceScan"]>[2] | null = null;
  let stopped = false;
  const manager: BlePlxManager = {
    startDeviceScan: (_uuids, _options, l) => void (listener = l),
    stopDeviceScan: () => void (stopped = true),
  };
  const found: string[] = [];
  const errors: string[] = [];
  const stop = scanForShimmers(manager, (d) => found.push(d.name ?? ""), (e) => errors.push(e.message));
  const s3r = new FakePlxShimmer("3r");
  const s3 = new FakePlxShimmer("3");
  const other = Object.assign(new FakePlxShimmer("3"), { name: "Polar H10" });
  for (const d of [s3r, other, s3, s3r]) listener!(null, d);
  listener!({ message: "Bluetooth is off" }, null);
  stop();
  assert.deepEqual(found, ["Shimmer3R-2F31-BLE", "Shimmer3-6D1E"]);
  assert.deepEqual(errors, ["Bluetooth is off"]);
  assert.equal(stopped, true);
});

test("the scan waits for the adapter to be PoweredOn, and ends on a state it cannot scan in", () => {
  const states: Array<(state: string) => void> = [];
  let scans = 0;
  let stops = 0;
  let removed = 0;
  const manager: BlePlxManager = {
    startDeviceScan: () => void scans++,
    stopDeviceScan: () => void stops++,
    onStateChange: (l, emitCurrent) => {
      states.push(l);
      if (emitCurrent) l("Unknown");
      return { remove: () => void removed++ };
    },
  };
  const errors: string[] = [];
  // Unknown, then Resetting: no scan yet, which ble-plx would refuse. Then PoweredOn: the scan.
  const stop = scanForShimmers(manager, () => {}, (e) => errors.push(e.message));
  assert.equal(scans, 0);
  states[0]!("Resetting");
  assert.equal(scans, 0);
  states[0]!("PoweredOn");
  assert.equal(scans, 1);
  assert.equal(removed, 1);
  states[0]!("PoweredOn");
  assert.equal(scans, 1);
  stop();
  assert.equal(stops, 1);
  assert.deepEqual(errors, []);

  // Off: an error, and no scan. Stopped while Unknown: no scan after, and none to stop.
  const stopOff = scanForShimmers(manager, () => {}, (e) => errors.push(e.message));
  states[1]!("PoweredOff");
  stopOff();
  assert.deepEqual(errors, ["Bluetooth is off"]);
  const stopEarly = scanForShimmers(manager, () => {}, (e) => errors.push(e.message));
  stopEarly();
  states[2]!("PoweredOn");
  assert.equal(scans, 1);
  assert.equal(stops, 1);
});

test("the scan finds a Shimmer3 by its stock BLE name, a renamed Shimmer3R by its service, and a name asked for by either name", () => {
  let listener: Parameters<BlePlxManager["startDeviceScan"]>[2] | null = null;
  const manager: BlePlxManager = {
    startDeviceScan: (_uuids, _options, l) => void (listener = l),
    stopDeviceScan: () => {},
  };
  const cyspp = "65333333-A115-11E2-9E9A-0800200CA100";
  // As a Shimmer3 (RN4678) showed on macOS: advertised S3BLE-BE69, device name Shimmer3-BE69, no service.
  const s3 = Object.assign(new FakePlxShimmer("3"), { id: "be69", name: "Shimmer3-BE69", localName: "S3BLE-BE69", serviceUUIDs: null });
  const s3AdvertisedOnly = Object.assign(new FakePlxShimmer("3"), { id: "aa11", name: null, localName: "S3BLE-AA11" });
  const renamed = Object.assign(new FakePlxShimmer("3r"), { id: "86f8", name: "AcmeBLE-86F8-BLE", localName: "AcmeBLE-86F8-BLE", serviceUUIDs: [cyspp] });
  const other = Object.assign(new FakePlxShimmer("3"), { id: "polar", name: "Polar H10", localName: "Polar H10" });

  const found: string[] = [];
  const stop = scanForShimmers(manager, (d) => found.push(d.id));
  for (const d of [s3, s3AdvertisedOnly, renamed, other, s3]) listener!(null, d);
  stop();
  assert.deepEqual(found, ["be69", "aa11", "86f8"]);

  const asked: string[] = [];
  scanForShimmers(manager, (d) => asked.push(d.id), undefined, "Shimmer3-BE69");
  for (const d of [s3AdvertisedOnly, s3]) listener!(null, d);
  assert.deepEqual(asked, ["be69"]);
  const askedAdvertised: string[] = [];
  scanForShimmers(manager, (d) => askedAdvertised.push(d.id), undefined, "S3BLE-BE69");
  listener!(null, s3);
  assert.deepEqual(askedAdvertised, ["be69"]);
});

// --- The update channel -----------------------------------------------------------------------------

/** The recorded Shimmer3R on v1.01.022 for the handshake, its update channel over the stand-in; the
 * serial link is lost when the stand-in disconnects, as a BLE link's would be. */
class TestLink extends TraceSensor {
  readonly fake: FakePlxShimmer;
  constructor(fake: FakePlxShimmer) {
    super(lib, [recorded]);
    this.fake = fake;
    fake.onDisconnected(() => this.drop("the device disconnected"));
  }
  override moduleUpdate(): UpdateChannel {
    return new BlePlxLink(this.fake).moduleUpdate();
  }
}

const sessions: ShimmerSession[] = [];
after(async () => {
  for (const s of sessions) await s.close();
});

async function session(fake = new FakePlxShimmer("3r")): Promise<{ s: ShimmerSession; fake: FakePlxShimmer; ended: string[] }> {
  fake.connected = true; // as the serial link left it
  fake.mtu = fake.grantedMtu;
  const ended: string[] = [];
  const s = new ShimmerSession(lib, new TestLink(fake), { onEnded: (why) => ended.push(why) });
  sessions.push(s);
  await s.start();
  return { s, fake, ended };
}

test("an image is sent and verified over the channel, each chunk a write with response of its own", async () => {
  const { s, fake } = await session();
  const progress: number[] = [];
  const r = await s.updateModule(image(1300), { onProgress: (sent) => progress.push(sent) });
  assert.equal(r.complete, true, r.message);
  assert.equal(r.service, "plain");
  assert.deepEqual(fake.received, Array.from(image(1300)));
  const data = fake.written.filter((w) => w.characteristic === IF820_UPDATE_GATT.data);
  assert.deepEqual(data.map((w) => w.bytes.length), [512, 512, 276]);
  assert.ok(data.every((w) => w.withResponse));
  assert.deepEqual(progress, [0, 512, 1024, 1300]);
  await s.close();
});

test("the secure service is used when only it is offered", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.update = "secure";
  const { s } = await session(fake);
  const r = await s.updateModule(image(100));
  assert.equal(r.complete, true, r.message);
  assert.equal(r.service, "secure");
  await s.close();
});

test("a device without the update service says so, and it is not worth another try", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.update = "none";
  const { s } = await session(fake);
  const r = await s.updateModule(image(100));
  assert.equal(r.transient, false);
  assert.match(r.message, /has no Bluetooth module update service/);
  await s.close();
});

test("a device that is not connected is connected first", async () => {
  const fake = new FakePlxShimmer("3r");
  const channel = new BlePlxLink(fake).moduleUpdate();
  assert.equal(await channel.open(() => {}, () => {}), "plain");
  assert.equal(fake.connected, true);
  await channel.close();
});

test("cancelled before VERIFY, the module is sent ABORT, and the session goes on", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.unanswered.add(DOWNLOAD);
  const { s } = await session(fake);
  const abort = new AbortController();
  const running = s.updateModule(image(100), { signal: abort.signal });
  await sleep(100);
  abort.abort();
  const r = await running;
  assert.equal(r.cancelled, true);
  assert.deepEqual(fake.writesTo(IF820_UPDATE_GATT.controlPoint).map((b) => b[0]), [PREPARE, DOWNLOAD, ABORT]);
  await s.readBattery();
  await s.close();
});

test("one update per device: a second channel on the same device, through another link, is refused", async () => {
  const fake = new FakePlxShimmer("3r");
  const first = new BlePlxLink(fake).moduleUpdate();
  await first.open(() => {}, () => {});
  const second = new BlePlxLink(fake).moduleUpdate();
  await assert.rejects(second.open(() => {}, () => {}), (e: unknown) => e instanceof UpdateChannelError && !e.transient);
  await first.close();
  await whenModuleUpdateIdle(fake);
  const third = new BlePlxLink(fake).moduleUpdate();
  assert.equal(await third.open(() => {}, () => {}), "plain");
  await third.close();
});

test("a link that stalls on large writes is dropped and reconnected through the channel, and the update finishes at 63 bytes; the session is over", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.stallsOver = 63;
  fake.connects = 1; // the serial link's connection
  const { s, ended } = await session(fake);
  const r = await s.updateModule(image(300));
  assert.equal(r.complete, true, r.message);
  assert.equal(r.chunk, 63);
  assert.equal(fake.connects, 2, "reconnected once");
  assert.deepEqual(fake.received, Array.from(image(300)));
  assert.equal(fake.monitors.get(`${IF820_UPDATE_GATT.service}/${IF820_UPDATE_GATT.controlPoint}`)?.size ?? 0, 0, "nothing listens");
  assert.deepEqual(ended, ["the device disconnected"]);
  await assert.rejects(s.readBattery(), /disconnected/);
});

test("a reconnect given up on keeps the device leased until it settles, and leaves nothing behind", async () => {
  const fake = new FakePlxShimmer("3r");
  fake.stallsOver = 63;
  fake.connects = 1;
  const reconnected = gate();
  fake.connectGates[1] = reconnected.wait;
  const { s } = await session(fake);
  const abort = new AbortController();
  const running = s.updateModule(image(300), { signal: abort.signal });
  await sleep(6500); // the stall (4 s) and the pause before the reconnect (2 s)
  abort.abort();
  const r = await running;
  assert.equal(r.cancelled, true);
  let idle = false;
  void whenModuleUpdateIdle(fake).then(() => (idle = true));
  await assert.rejects(new BlePlxLink(fake).moduleUpdate().open(() => {}, () => {}), /still settling/);
  reconnected.open();
  await sleep(50);
  assert.equal(idle, true);
  assert.equal(fake.monitors.get(`${IF820_UPDATE_GATT.service}/${IF820_UPDATE_GATT.controlPoint}`)?.size ?? 0, 0, "the late reconnect opened nothing");
});
