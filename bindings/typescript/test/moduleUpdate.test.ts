/**
 * The Bluetooth module's update over a link (bindings/HOST.md): ShimmerSession.updateModule() on
 * the recorded Shimmer3R (its firmware version set to v1.01.022), its update channel the Web
 * Bluetooth one over a stand-in for a Shimmer3R's GATT server with the IF820's update service. What
 * the update decides is the library's, and tests/if820/main.rs holds it to its rules; these hold
 * the link and the session to theirs: the service found and granted, each write with response, the
 * statuses, a stalled link dropped and reconnected, attempts given up on leaving nothing behind, one
 * update per device, and the session's refusals.
 */

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { after, describe, test } from "node:test";

import { TraceSensor, UpdateChannelError, type Link, type UpdateChannel } from "../src/index.ts";
import { loadWasm } from "../src/wasm.ts";
import {
  BleLink,
  SHIMMER_REQUEST_OPTIONS,
  whenModuleUpdateIdle,
  type BleDevice,
} from "../src/web.ts";
import { SHIMMER3R_GATT, ShimmerSession } from "../src/logandstream.ts";
import { IF820_UPDATE_GATT } from "../src/if820.ts";
import { reportedErrors } from "./reportedErrors.ts";
import { traceUrl } from "./traceFiles.ts";

const root = new URL("../../../", import.meta.url);
const wasm =
  process.env.SHIMMER_HOST_CORE_WASM ??
  new URL("target/wasm32-unknown-unknown/release/shimmer_host_core.wasm", root);
const lib = await loadWasm(await readFile(wasm));
const trace = (name: string) => readFile(traceUrl(name), "utf8");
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

/** A gate a fake call waits at until the test opens it. */
function gate(): { wait: Promise<void>; open: () => void } {
  let open = (): void => {};
  const wait = new Promise<void>((r) => (open = r));
  return { wait, open };
}

class FakeCharacteristic {
  value: DataView | null = null;
  readonly listeners = new Set<() => void>();
  notifying = false;
  subscribeGate: Promise<void> | null = null;
  write: (bytes: Uint8Array) => Promise<void> = async () => {};
  async startNotifications(): Promise<void> {
    if (this.subscribeGate) await this.subscribeGate;
    this.notifying = true;
  }
  async stopNotifications(): Promise<void> {
    this.notifying = false;
  }
  addEventListener(_type: string, l: () => void): void {
    this.listeners.add(l);
  }
  removeEventListener(_type: string, l: () => void): void {
    this.listeners.delete(l);
  }
  writeValueWithResponse(bytes: Uint8Array): Promise<void> {
    return this.write(bytes);
  }
  writeValueWithoutResponse(): Promise<void> {
    return Promise.resolve();
  }
  notify(status: number): void {
    this.value = new DataView(Uint8Array.of(status).buffer);
    for (const l of [...this.listeners]) l();
  }
}

/** A Shimmer3R's GATT server with the IF820's update service, answering as the module does. */
class FakeShimmer3R {
  /** Which update service it offers: "plain", "secure", none, or one the page was not granted. */
  service: "plain" | "secure" | "none" | "not granted" = "plain";
  /** Data writes over this size are never answered on the first connection: the link stalls. */
  stallsOver: number | null = null;
  /** Each connect after the first waits at its gate, if one is given. */
  readonly reconnectGates: Promise<void>[] = [];
  private readonly reconnectBegun = gate();
  /** Resolves when the first reconnect begins, before it waits at its gate. */
  readonly reconnecting = this.reconnectBegun.wait;
  /** The first service discovery waits here, if given. */
  discoveryGate: Promise<void> | null = null;
  /** No answer to these commands. */
  readonly unanswered = new Set<number>();

  readonly control = new FakeCharacteristic();
  readonly data = new FakeCharacteristic();
  readonly writes: { toData: boolean; bytes: Uint8Array }[] = [];
  received: number[] = [];
  size = 0;
  connections = 0;
  connected = false;
  readonly deviceListeners = new Set<() => void>();
  /** Writes never answered: a disconnect fails them, as Web Bluetooth does. */
  readonly stalled = new Set<(e: Error) => void>();
  /** Its GATT server. `connected` reads this fake's own state, never another's: tests run side by
   * side, and one fake reading another's would see that one disconnected and leave its own link up. */
  readonly server = ((fake: FakeShimmer3R) => ({
    get connected() {
      return fake.connected;
    },
    connect: async () => {
      // The fake starts connected: each connect is a reconnect, and waits at its gate if it has one.
      const n = this.connections++;
      this.reconnectBegun.open();
      await this.reconnectGates[n];
      this.connected = true;
      return this.server;
    },
    disconnect: () => {
      if (!this.connected) return;
      this.connected = false;
      for (const fail of this.stalled) fail(Object.assign(new Error("GATT Server is disconnected"), { name: "NetworkError" }));
      this.stalled.clear();
      for (const l of [...this.deviceListeners]) l();
    },
    getPrimaryService: async (uuid: string) => {
      if (this.discoveryGate) await this.discoveryGate;
      if (uuid === SHIMMER3R_GATT.service) return { getCharacteristic: async () => new FakeCharacteristic() };
      const offered =
        (uuid === IF820_UPDATE_GATT.service && this.service === "plain") ||
        (uuid === IF820_UPDATE_GATT.secureService && this.service === "secure");
      if (this.service === "not granted") throw Object.assign(new Error("Origin is not allowed to access the service"), { name: "SecurityError" });
      if (!offered) throw Object.assign(new Error("No Services matching UUID found"), { name: "NotFoundError" });
      return {
        getCharacteristic: async (c: string) => (c === IF820_UPDATE_GATT.controlPoint ? this.control : this.data),
      };
    },
  }))(this);
  readonly device: BleDevice;

  constructor() {
    this.device = {
      id: "fake-s3r",
      name: "Shimmer3R-2F31",
      gatt: this.server as unknown as BleDevice["gatt"],
      addEventListener: (_t, l) => this.deviceListeners.add(l),
      removeEventListener: (_t, l) => this.deviceListeners.delete(l),
    };
    this.connected = true;
    this.control.write = async (bytes) => {
      this.writes.push({ toData: false, bytes: bytes.slice() });
      const command = bytes[0]!;
      const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
      if (command === DOWNLOAD) {
        this.size = view.getUint32(1, true);
        this.received = [];
      }
      if (command === ABORT || this.unanswered.has(command)) return;
      const ok = command !== VERIFY || (this.received.length === this.size && crc32(Uint8Array.from(this.received)) === view.getUint32(1, true));
      setTimeout(() => this.control.notify(ok ? 0 : 3), 5);
    };
    this.data.write = (bytes) => {
      this.writes.push({ toData: true, bytes });
      if (this.connections === 0 && this.stallsOver !== null && bytes.length > this.stallsOver) {
        return new Promise<void>((_, reject) => this.stalled.add(reject));
      }
      this.received.push(...bytes);
      return sleep(2);
    };
  }
}

/** The recorded Shimmer3R on v1.01.022 for the handshake, its update channel over the fake GATT
 * server; the serial link is lost when the fake disconnects, as a BLE link's would be. */
class TestLink extends TraceSensor {
  readonly fake: FakeShimmer3R;
  constructor(recorded: string, fake: FakeShimmer3R) {
    super(lib, [recorded]);
    this.fake = fake;
    fake.deviceListeners.add(() => this.drop("the device disconnected"));
  }
  override moduleUpdate(): UpdateChannel {
    return new BleLink(this.fake.device).moduleUpdate();
  }
}

const recorded = await trace("if820_shimmer3r_v1_01_022");

/** Every session made, closed at the end whatever a test did: an open session keeps polling. */
const sessions: ShimmerSession[] = [];
after(async () => {
  for (const s of sessions) await s.close();
});

function made(s: ShimmerSession): ShimmerSession {
  sessions.push(s);
  return s;
}

async function session(fake = new FakeShimmer3R()): Promise<{ s: ShimmerSession; fake: FakeShimmer3R; ended: string[] }> {
  const ended: string[] = [];
  const s = made(new ShimmerSession(lib, new TestLink(recorded, fake), { onEnded: (why) => ended.push(why) }));
  await s.start();
  return { s, fake, ended };
}

test("the device is requested with the update's services, which are not advertised", () => {
  assert.ok(SHIMMER_REQUEST_OPTIONS.optionalServices.includes(IF820_UPDATE_GATT.service));
  assert.ok(SHIMMER_REQUEST_OPTIONS.optionalServices.includes(IF820_UPDATE_GATT.secureService));
  assert.ok(SHIMMER_REQUEST_OPTIONS.optionalServices.includes(SHIMMER3R_GATT.service));
});

test("an image is sent and verified over the channel, each chunk a write of its own", async () => {
  const { s, fake } = await session();
  const progress: number[] = [];
  const r = await s.updateModule(image(1300).buffer, { onProgress: (sent) => progress.push(sent) });
  assert.equal(r.complete, true, r.message);
  assert.equal(r.service, "plain");
  assert.deepEqual(Array.from(fake.received), Array.from(image(1300)));
  const data = fake.writes.filter((w) => w.toData);
  assert.deepEqual(data.map((w) => w.bytes.length), [512, 512, 276]);
  for (const w of data) assert.equal(w.bytes.buffer.byteLength, w.bytes.length, "each chunk its own buffer");
  assert.deepEqual(progress, [0, 512, 1024, 1300]);
  await s.close();
});

test("the secure service is used when only it is offered", async () => {
  const fake = new FakeShimmer3R();
  fake.service = "secure";
  const { s } = await session(fake);
  const r = await s.updateModule(image(100));
  assert.equal(r.complete, true, r.message);
  assert.equal(r.service, "secure");
  await s.close();
});

test("a service the page was not granted is explained, and is not worth another try", async () => {
  const fake = new FakeShimmer3R();
  fake.service = "not granted";
  const { s } = await session(fake);
  const r = await s.updateModule(image(100));
  assert.equal(r.complete, false);
  assert.equal(r.transient, false);
  assert.match(r.message, /optionalServices/);
  await s.close();
});

test("a device without the update service says so", async () => {
  const fake = new FakeShimmer3R();
  fake.service = "none";
  const { s } = await session(fake);
  const r = await s.updateModule(image(100));
  assert.equal(r.transient, false);
  assert.match(r.message, /has no Bluetooth module update service/);
  await s.close();
});

test("a GATT server that is not connected is connected first", async () => {
  const fake = new FakeShimmer3R();
  fake.connected = false;
  const channel = new BleLink(fake.device).moduleUpdate();
  assert.equal(await channel.open(() => {}, () => {}), "plain");
  assert.equal(fake.connected, true);
  await channel.close();
});

test("the session refuses the update before anything is sent", async () => {
  // Not started.
  const idle = made(new ShimmerSession(lib, new TestLink(recorded, new FakeShimmer3R())));
  await assert.rejects(idle.updateModule(image(10)), /READY/);
  // A link without an update channel.
  const plain: Link = new TraceSensor(lib, [recorded]);
  (plain as { moduleUpdate?: unknown }).moduleUpdate = undefined;
  const s1 = made(new ShimmerSession(lib, plain));
  await s1.start();
  await assert.rejects(s1.updateModule(image(10)), /has no Bluetooth module update channel/);
  await s1.close();
  // Not a Shimmer3R on v1.01.022: the recorded unit as it is, on v1.01.016.
  const old = made(new ShimmerSession(lib, new TestLink(await trace("shimmer3r_session"), new FakeShimmer3R())));
  await old.start();
  await assert.rejects(old.updateModule(image(10)), /needs LogAndStream v1\.01\.022 or later/);
  await old.close();
  // A stream start still awaiting its ACK.
  const { s, fake } = await session();
  const starting = s.startStreaming().catch(() => {});
  await assert.rejects(s.updateModule(image(10)), /READY with nothing under way/);
  await starting;
  assert.equal(fake.writes.length, 0);
  await s.close();
});

test("while it runs, the session refuses every other command, a second update and a stream among them", async () => {
  const fake = new FakeShimmer3R();
  fake.unanswered.add(DOWNLOAD);
  const { s } = await session(fake);
  const abort = new AbortController();
  const running = s.updateModule(image(100), { signal: abort.signal });
  await sleep(100); // DOWNLOAD written, its answer never coming
  await assert.rejects(s.updateModule(image(100)), /update is running/);
  await assert.rejects(s.startStreaming(), /update is running/);
  await assert.rejects(s.readBattery(), /update is running/);
  abort.abort();
  const r = await running;
  assert.equal(r.cancelled, true);
  assert.deepEqual(fake.writes.filter((w) => !w.toData).map((w) => w.bytes[0]), [PREPARE, DOWNLOAD, ABORT]);
  // And afterwards, the session goes on.
  await s.readBattery();
  await s.close();
});

test("one update per device: a second channel on the same GATT server, through another link, is refused", async () => {
  const fake = new FakeShimmer3R();
  const first = new BleLink(fake.device).moduleUpdate();
  await first.open(() => {}, () => {});
  const second = new BleLink(fake.device).moduleUpdate();
  await assert.rejects(second.open(() => {}, () => {}), (e: unknown) => e instanceof UpdateChannelError && !e.transient);
  await first.close();
  await whenModuleUpdateIdle(fake.device);
  const third = new BleLink(fake.device).moduleUpdate();
  assert.equal(await third.open(() => {}, () => {}), "plain");
  await third.close();
});

test("a device no update has held is idle at once", async () => {
  await whenModuleUpdateIdle(new FakeShimmer3R().device);
});

test("a subscription that never starts leaves no listener behind, and the device leased until it settles", async () => {
  const fake = new FakeShimmer3R();
  const subscribed = gate();
  fake.control.subscribeGate = subscribed.wait;
  const { s } = await session(fake);
  const abort = new AbortController();
  const running = s.updateModule(image(100), { signal: abort.signal });
  await sleep(20);
  abort.abort();
  const r = await running;
  assert.equal(r.cancelled, true);
  let idle = false;
  void whenModuleUpdateIdle(fake.device).then(() => (idle = true));
  await sleep(20);
  assert.equal(idle, false, "leased while the abandoned subscription is under way");
  subscribed.open();
  await sleep(20);
  assert.equal(idle, true);
  assert.equal(fake.control.listeners.size, 0, "no listener from the attempt given up on");
  await s.close();
});

test("a first service discovery given up on keeps the device leased until it settles", async () => {
  const fake = new FakeShimmer3R();
  const discovered = gate();
  fake.discoveryGate = discovered.wait;
  const channel = new BleLink(fake.device).moduleUpdate();
  const opening = channel.open(() => {}, () => {}).catch(() => {});
  await channel.close();
  await assert.rejects(new BleLink(fake.device).moduleUpdate().open(() => {}, () => {}), /still settling/);
  fake.discoveryGate = null;
  discovered.open();
  await opening;
  await whenModuleUpdateIdle(fake.device);
  assert.equal(fake.control.listeners.size, 0);
});

describe("a link that stalls on large writes", { concurrency: true }, () => {
  test("is dropped and reconnected through the channel, and the update finishes at 63 bytes; the session is over", async () => {
    const fake = new FakeShimmer3R();
    fake.stallsOver = 63;
    const { s, ended } = await session(fake);
    const r = await s.updateModule(image(300));
    assert.equal(r.complete, true, r.message);
    assert.equal(r.chunk, 63);
    assert.equal(fake.connections, 1, "reconnected once");
    assert.deepEqual(Array.from(fake.received), Array.from(image(300)));
    assert.equal(fake.control.listeners.size, 0, "the channel closed: nothing listens");
    assert.deepEqual(ended, ["the device disconnected"]);
    await assert.rejects(s.readBattery(), /disconnected/);
  });

  // Waits on the fake's signals, never a fixed time; the timeout only bounds a signal that never comes.
  test("a reconnect given up on keeps the device leased until it settles, and leaves nothing behind", { timeout: 30_000 }, async () => {
    const fake = new FakeShimmer3R();
    fake.stallsOver = 63;
    const reconnected = gate();
    fake.reconnectGates.push(reconnected.wait);
    const { s } = await session(fake);
    const abort = new AbortController();
    const running = s.updateModule(image(300), { signal: abort.signal });
    await fake.reconnecting; // after the stall (4 s) and the pause before the reconnect (2 s), however long they took
    abort.abort();
    const r = await running;
    assert.equal(r.cancelled, true);
    assert.ok(!fake.writes.some((w) => !w.toData && w.bytes[0] === ABORT), "no ABORT over a dropped link");
    let idle = false;
    const settled = whenModuleUpdateIdle(fake.device).then(() => (idle = true));
    await assert.rejects(new BleLink(fake.device).moduleUpdate().open(() => {}, () => {}), /still settling/);
    assert.equal(idle, false, "leased while the reconnect waits");
    reconnected.open();
    await settled;
    assert.equal(fake.control.listeners.size, 0, "the late reconnect opened nothing");
  });
});

test("an update whose handlers throw every time is reported, and still sent whole", async () => {
  const reported = reportedErrors();
  const { s, fake } = await session();
  const r = await s.updateModule(image(1300), {
    onProgress: () => {
      throw new Error("an update's onProgress");
    },
    onStatus: () => {
      throw new Error("an update's onStatus");
    },
  });
  assert.equal(r.complete, true, r.message);
  assert.deepEqual(Array.from(fake.received), Array.from(image(1300)));
  assert.equal(reported("an update's onProgress").length, 4);
  assert.ok(reported("an update's onStatus").length > 0);
});
