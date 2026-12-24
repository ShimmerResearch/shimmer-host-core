/**
 * A Shimmer's BLE link and its Bluetooth module's update channel, as bindings/HOST.md defines them,
 * over any platform's Bluetooth API. The rules are here once: the serial service found by its UUID,
 * an attempt to open that fails undone and tried again, `onLost` once and never after `close()`, a
 * write cut to what the radio carries and the pieces of two writes never interleaved, the update's
 * statuses in order with none from a dropped connection reaching a later one, and one update at a
 * time per device, including any reconnect still settling that it gave up on.
 *
 * Each platform gives a `GattDevice`: Web Bluetooth's is `BleLink`'s (the package's /web), React
 * Native's is react-native-ble-plx's (@shimmerresearch/host-core-react-native).
 *
 * This is the package's `/gatt`: a transport, outside what every family shares. It finds a Shimmer3's
 * or Shimmer3R's serial service (`SHIMMER3R_GATT`, `SHIMMER3_GATT`, from `/logandstream`) unless it is
 * given another's to look for (`OpenOptions.profiles`: a Verisense's, `VERISENSE_GATT`, from
 * `/verisense`), and the Shimmer3R's module update services (`IF820_UPDATE_GATT`, from `/if820`).
 */

import { IF820_UPDATE_GATT, type UpdateService } from "./if820/gatt.ts";
import { type GattProfile, type Link, type UpdateChannel, UpdateChannelError } from "./link.ts";
import { SHIMMER3_GATT, SHIMMER3R_GATT } from "./logandstream/gatt.ts";

/** A characteristic, as a platform reaches it. */
export interface GattCharacteristic {
  startNotifications(): Promise<unknown>;
  /** Best effort. */
  stopNotifications(): Promise<unknown>;
  /** Each value notified, as its own copy; returns the listener's removal. */
  onValue(listener: (bytes: Uint8Array) => void): () => void;
  writeWithoutResponse(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  writeWithResponse(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
}

/** A service, as a platform reaches it. */
export interface GattService {
  /** Rejects if the service has no such characteristic. */
  characteristic(uuid: string): Promise<GattCharacteristic>;
}

/** One BLE device, as a platform's Bluetooth API reaches it: all `GattLink` needs. */
export interface GattDevice {
  /** Its name, for showing; its id if it gave none. */
  readonly name: string;
  /** Why the device cannot be reached at all, or null. */
  readonly unavailable: string | null;
  /** What one update at a time is held by: the same object for every `GattDevice` of one device. */
  readonly lease: object;
  readonly connected: boolean;
  connect(): Promise<void>;
  disconnect(): void;
  /** Calls `listener` each time the device disconnects, as asked or not; returns its removal. */
  onDisconnected(listener: () => void): () => void;
  /** The service, or null if the device does not offer it. Rejects with an `UpdateChannelError` if
   * the app may not reach it, and with anything else for the link's trouble. */
  service(uuid: string): Promise<GattService | null>;
  /** The most bytes one write without response carries, where the platform says; else null. */
  readonly maxWriteWithoutResponse: number | null;
  /** What the Link figure shows (bindings/CAPTURE.md): "BLE", or "BLE, MTU 247". */
  readonly description: string;
  /** Whether the host is a Mac, where a Shimmer3R's first command waits for the link's quiet spell
   * (`Link.firstStreamQuiet`); absent where the platform cannot say, which is taken as not. */
  readonly firstStreamQuiet?: boolean;
  /** Set where the platform can keep hold of a connection that drops, as Chrome on Windows does
   * (`webGatt`): how long it takes to let go of the device, in ms. A link then has it let go before the
   * next attempt, where its services could not be found. Absent where a drop leaves nothing held. */
  readonly letGoMs?: number;
}

export interface OpenOptions {
  /** Attempts to open the link before giving up. */
  attempts?: number;
  /** Between attempts. */
  retryMs?: number;
  /** How long one attempt may take before it is abandoned and the next begins. Default 20 s: Windows can
   * leave a connect pending for far longer than the device needs, and a pending connect never retries. */
  openTimeoutMs?: number;
  /** Each failed attempt, for a log. */
  onRetry?: (error: unknown, attempt: number) => void;
  /** Subscribes to the Shimmer3R's RX flow characteristic as well, best effort (bindings/HOST.md). */
  rxFlow?: boolean;
  /** The serial services to look for, in order: the Shimmer3R's, then the Shimmer3's, if not given. */
  profiles?: readonly GattProfile[];
}

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/** How long the connection made to let go of a device may take (`GattDevice.letGoMs`), its hold
 * included: where the platform holds the link it is there at once. */
const LET_GO_CONNECT_MS = 2000;
/** How long that connection is held. One disconnected within 6 ms of the link coming up left Windows
 * holding the link in 2 of 4 tries, and one held for this long in none of 4. */
const LET_GO_HOLD_MS = 500;
/** How many are made: such a connection can drop too. */
const LET_GO_TRIES = 3;

/** The devices being let go of, by `GattDevice.lease`: a new link to one waits, or it would be closed too. */
const lettingGo = new WeakMap<object, Promise<void>>();

/** A connection made in less than this was up already. After a drop, one the platform held took 0 to
 * 4 ms, 19 times in 19, and one it had to make took 71 ms or more, over 160 times. One asked for within
 * 0.2 s of the drop can be held and still coming up: it has an attempt's full time. */
const AT_ONCE_MS = 30;
/** How long such a connection has to find its services: a good one took 0.5 to 0.71 s, 117 times. */
const FIND_IF_HELD_MS = 3000;

/** The devices whose link dropped once it was up, by `GattDevice.lease`, until services are found again
 * or one is let go of. The platform may be holding such a link, and mostly is not. Letting go takes over
 * 5 s, so it is done only for a connection that is there at once and does not find its services. */
const droppedOnceUp = new WeakSet<object>();

/** The services were not found in time: the connection is up, as far as the platform says. */
class NotFoundInTime extends Error {}

/** `work`, or a rejection with `why` once `ms` have passed. */
async function within<T>(work: Promise<T>, ms: number, why: string): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new NotFoundInTime(why)), ms);
  });
  try {
    return await Promise.race([work, late]);
  } finally {
    clearTimeout(timer);
  }
}

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/**
 * The device's serial service, as a `Link`: whichever of the Shimmer3R's and the Shimmer3's it
 * offers (or of `OpenOptions.profiles`), found by the service rather than the name, which a host is
 * not always given.
 *
 * An attempt to open it that fails is closed and tried again. A link reopened soon after the
 * previous one closed can fail its service discovery ("GATT Server is disconnected"): Web
 * Bluetooth's disconnect returns before the link is down, and on Windows a Shimmer3R took about
 * 7 s after a disconnect to take the next link.
 */
export class GattLink implements Link {
  readonly name: string;
  /** BLE does not slow when it is left quiet: a session runs it without the keep-alive. */
  readonly keepAlive = false;
  readonly isBle = true;
  /** On a Mac, a Shimmer3R's first command waits for the link's quiet spell: macOS reads the
   * device's name by itself, and a Shimmer3R that is busy then (streaming hard, sending an SD
   * file, just after a logging start) often never answers it. */
  get firstStreamQuiet(): boolean {
    return this.gatt.firstStreamQuiet ?? false;
  }

  private readonly gatt: GattDevice;
  private readonly options: OpenOptions;
  private writeChar: GattCharacteristic | null = null;
  /** `GattProfile.packet`'s. */
  private packetChar: GattCharacteristic | null = null;
  /** The device takes each write whole (`GattProfile.wholeWrites`). */
  private wholeWrites = false;
  /** The writes, one after another: the pieces of two never interleave. */
  private writing: Promise<unknown> = Promise.resolve();
  /** Undoes an attempt to open: the listeners removed, the link disconnected. */
  private teardown: (() => void) | null = null;
  private opened = false;
  private isOpen = false;
  private closed = false;
  /** Counts attempts: one abandoned for time must not finish later and attach to the link. */
  private attemptNo = 0;
  /** Set once open() has given up: no later attempt will use the device, so one that connects late must let it go. */
  private gaveUp = false;
  /** An attempt has connected and not yet found the device's service. */
  private finding = false;

  constructor(gatt: GattDevice, options: OpenOptions = {}) {
    this.gatt = gatt;
    this.options = options;
    this.name = gatt.name;
  }

  get description(): string {
    return this.gatt.description;
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.opened) throw new Error("a link is opened once");
    this.opened = true;
    const attempts = this.options.attempts ?? 3;
    const retryMs = this.options.retryMs ?? 3000;
    const openTimeoutMs = this.options.openTimeoutMs ?? 20000;
    const held = lettingGo.get(this.gatt.lease);
    if (held) await held;
    for (let attempt = 1; ; attempt++) {
      if (this.closed) throw new Error("the link was closed while it opened");
      try {
        const why = `the link did not open within ${openTimeoutMs / 1000} s`;
        await within(this.openOnce(onBytes, onLost, ++this.attemptNo), openTimeoutMs, why);
      } catch (e) {
        this.attemptNo++;
        this.teardown?.();
        this.teardown = null;
        // Dropped while its services were looked for, or still up and they were not found in time.
        const held = this.finding && !this.closed && (!this.gatt.connected || e instanceof NotFoundInTime);
        this.finding = false;
        const last = attempt >= attempts || this.closed;
        if (last) this.gaveUp = true;
        // On the last attempt too, not waited for: the device is out of reach while it is held.
        const letGo = held && this.gatt.letGoMs !== undefined ? this.letGo(this.gatt.letGoMs) : undefined;
        if (!letGo && this.gatt.connected) this.gatt.disconnect();
        if (last) throw e;
        try {
          this.options.onRetry?.(e, attempt);
        } catch (retryError) {
          this.gaveUp = true;
          throw retryError;
        }
        await Promise.all([sleep(retryMs), letGo]);
        continue;
      }
      if (this.closed || !this.gatt.connected) {
        this.teardown?.();
        this.teardown = null;
        throw new Error(this.closed ? "the link was closed while it opened" : "the device disconnected while opening");
      }
      this.isOpen = true;
      return;
    }
  }

  write(bytes: Uint8Array<ArrayBuffer>, withResponse = false): Promise<void> {
    if (this.closed) return Promise.reject(new Error("the link is closed"));
    const c = this.writeChar;
    if (!c) return Promise.reject(new Error("the link is not open"));
    const max = this.gatt.maxWriteWithoutResponse;
    if (this.wholeWrites && max !== null && bytes.length > max) {
      const why = `a request of ${bytes.length} bytes does not fit the link, which carries ${max} a write, and ${this.name} takes each write as a whole request`;
      return Promise.reject(new Error(why));
    }
    const one = (piece: Uint8Array<ArrayBuffer>): Promise<void> =>
      withResponse ? c.writeWithResponse(piece) : c.writeWithoutResponse(piece);
    return this.inTurn(async () => {
      if (max === null || bytes.length <= max) return one(bytes);
      for (let at = 0; at < bytes.length; at += max) await one(bytes.slice(at, at + max));
    });
  }

  /** The most bytes one write without response carries, where the platform says; else null. */
  get packetSize(): number | null {
    return this.gatt.maxWriteWithoutResponse;
  }

  /** Writes to the profile's packet characteristic (`GattProfile.packet`), without response, in turn
   * with the other writes. */
  writePacket(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.closed) return Promise.reject(new Error("the link is closed"));
    const c = this.packetChar;
    if (!c) return Promise.reject(new Error("the link is not open, or has no packet characteristic"));
    return this.inTurn(() => c.writeWithoutResponse(bytes));
  }

  private inTurn(send: () => Promise<void>): Promise<void> {
    const done = this.writing.then(send, send);
    this.writing = done.catch(() => {});
    return done;
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.attemptNo++;
    if (this.isOpen || this.teardown) {
      this.teardown?.();
      this.teardown = null;
    // Still opening: the attempt sees `closed` and undoes itself, and a connect still pending is
    // ended, which a platform can otherwise hold forever (a reconnect's try, abandoned).
    } else if (this.opened) this.gatt.disconnect();
  }

  /** The Bluetooth module's update channel on this device. */
  moduleUpdate(): UpdateChannel {
    return new GattUpdateChannel(this.gatt);
  }

  /** Has the platform let go of a connection whose services were not found: it takes a disconnect only
   * while connected, so connects first if that dropped. Resolves once the device is free, `ms` after. */
  private letGo(ms: number): Promise<void> {
    const { gatt, attemptNo } = this;
    droppedOnceUp.delete(gatt.lease); // the next connection has its full time, whatever comes of this
    // One that connects late is let go too, unless a later attempt has come to use it.
    const unused = (): boolean => attemptNo === this.attemptNo || this.closed || this.gaveUp;
    const disconnected = (async () => {
      for (let n = 0; n < LET_GO_TRIES && !gatt.connected && unused(); n++) {
        await gatt.connect();
        await sleep(LET_GO_HOLD_MS);
      }
      if (gatt.connected && unused()) gatt.disconnect();
    })().catch(() => {});
    const free = Promise.race([disconnected, sleep(LET_GO_CONNECT_MS)])
      .then(() => sleep(ms))
      .finally(() => lettingGo.delete(gatt.lease));
    lettingGo.set(gatt.lease, free);
    return free;
  }

  private async openOnce(
    onBytes: (bytes: Uint8Array) => void,
    onLost: (reason: string) => void,
    attemptNo: number,
  ): Promise<void> {
    const stale = (): void => {
      if (attemptNo !== this.attemptNo) throw new Error("this attempt was abandoned");
    };
    const gatt = this.gatt;
    if (gatt.unavailable) throw new Error(gatt.unavailable);
    // Where the page is connected already, connect() is at once on any link.
    const suspect = gatt.letGoMs !== undefined && droppedOnceUp.has(gatt.lease) && !gatt.connected;
    const asked = performance.now();
    await gatt.connect();
    const maybeHeld = suspect && performance.now() - asked < AT_ONCE_MS;
    try {
      stale();
    } catch (e) {
      // Connected after it was abandoned: with no later attempt to use the connection, let it go.
      if ((this.closed || this.gaveUp) && gatt.connected) gatt.disconnect();
      throw e;
    }
    this.finding = true;
    // Not this device's service: try the other. Anything else (a link still settling) is the
    // attempt's failure, and open() retries it.
    const find = async (): Promise<{ profile: GattProfile; service: GattService } | null> => {
      for (const profile of this.options.profiles ?? [SHIMMER3R_GATT, SHIMMER3_GATT]) {
        const service = await gatt.service(profile.service);
        stale();
        if (service) return { profile, service };
      }
      return null;
    };
    const why = `the device's services were not found within ${FIND_IF_HELD_MS / 1000} s`;
    const found = await (maybeHeld ? within(find(), FIND_IF_HELD_MS, why) : find());
    stale();
    this.finding = false;
    droppedOnceUp.delete(gatt.lease);
    if (!found) {
      const asked = this.options.profiles?.map((p) => p.service).join(" or ");
      throw new Error(
        asked === undefined
          ? `${this.name} offers neither the Shimmer3R's nor the Shimmer3's serial service`
          : `${this.name} does not offer the service ${asked}`,
      );
    }
    const { profile, service } = found;
    const writeChar = await service.characteristic(profile.write);
    const notifyChar = profile.notify === profile.write ? writeChar : await service.characteristic(profile.notify);
    const packetChar = profile.packet === undefined ? null : await service.characteristic(profile.packet);

    stale();
    let removeDisconnected = (): void => {};
    const removeValue = notifyChar.onValue((bytes) => {
      if (!this.closed) onBytes(bytes);
    });
    const detach = (): void => {
      removeValue();
      removeDisconnected();
    };
    // Lost only once open: a disconnect while opening fails the attempt instead.
    removeDisconnected = gatt.onDisconnected(() => {
      if (this.closed) return;
      droppedOnceUp.add(gatt.lease);
      if (!this.isOpen) return;
      this.closed = true;
      detach();
      onLost("the device disconnected");
    });
    this.teardown = () => {
      detach();
      if (gatt.connected) gatt.disconnect();
    };
    await notifyChar.startNotifications();
    stale();
    if (this.options.rxFlow && profile.rxFlow) {
      try {
        await (await service.characteristic(profile.rxFlow)).startNotifications();
      } catch {
        // Best effort: a module that does not offer it carries bytes without it.
      }
    }
    try {
      stale();
    } catch (e) {
      // Abandoned while it awaited the RX-flow characteristic: undo this attempt's listeners only, and
      // leave `writeChar` to the attempt that has taken over.
      detach();
      throw e;
    }
    this.wholeWrites = profile.wholeWrites ?? false;
    this.packetChar = packetChar;
    this.writeChar = writeChar;
  }
}

/** One device's update, and the link work it has given up on but which has not yet settled. */
interface Lease {
  readonly pending: Set<Promise<unknown>>;
  ended: boolean;
  readonly idle: Promise<void>;
  release(): void;
}

/** The leases, by the device's lease object: one update at a time per device, however many objects
 * wrap it. */
const leases = new WeakMap<object, Lease>();

/** Resolves once no update holds the device with this lease object: none is running, and none has
 * link work still settling. */
export function whenGattIdle(lease: object): Promise<void> {
  return leases.get(lease)?.idle ?? Promise.resolve();
}

/**
 * The update channel. Each open or reconnect is numbered: one that finishes after a later one
 * began, or after the channel was dropped or closed, leaves nothing behind (no listener, no
 * subscription), so no status from it reaches the update.
 */
class GattUpdateChannel implements UpdateChannel {
  private readonly gatt: GattDevice;
  private readonly name: string;
  private lease: Lease | null = null;
  private generation = 0;
  private control: GattCharacteristic | null = null;
  private data: GattCharacteristic | null = null;
  private detach: (() => void) | null = null;
  private onStatus: ((status: number) => void) | null = null;
  private onLost: (() => void) | null = null;
  private closed = false;

  constructor(gatt: GattDevice) {
    this.gatt = gatt;
    this.name = gatt.name;
  }

  open(onStatus: (status: number) => void, onLost: () => void): Promise<UpdateService> {
    if (this.closed) return Promise.reject(new UpdateChannelError("the update channel is closed", false));
    if (this.gatt.unavailable) return Promise.reject(new UpdateChannelError(this.gatt.unavailable, false));
    if (!this.lease) {
      if (leases.has(this.gatt.lease)) {
        const why = "another update of this device's Bluetooth module is running, or still settling";
        return Promise.reject(new UpdateChannelError(why, false));
      }
      let release = (): void => {};
      const idle = new Promise<void>((r) => (release = r));
      this.lease = { pending: new Set(), ended: false, idle, release };
      leases.set(this.gatt.lease, this.lease);
    }
    this.onStatus = onStatus;
    this.onLost = onLost;
    return this.track(this.attach(++this.generation, false));
  }

  reconnect(): Promise<UpdateService> {
    if (this.closed || this.gatt.unavailable) {
      return Promise.reject(new UpdateChannelError("the update channel is closed", false));
    }
    return this.track(this.attach(++this.generation, true));
  }

  write(toData: boolean, bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    const c = toData ? this.data : this.control;
    if (this.closed || !c) return Promise.reject(new Error("the update channel is not open"));
    return this.track(c.writeWithResponse(bytes));
  }

  drop(): void {
    this.generation++;
    this.detach?.();
    this.detach = null;
    this.control = this.data = null;
    if (this.gatt.connected) this.gatt.disconnect();
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.generation++;
    this.detach?.();
    this.detach = null;
    const control = this.control;
    this.control = this.data = null;
    if (control && this.gatt.connected) await control.stopNotifications().catch(() => {});
    if (this.lease) {
      this.lease.ended = true;
      this.settle();
    }
  }

  /** Keeps the lease until `work` settles, even once the update has given up on it. */
  private track<T>(work: Promise<T>): Promise<T> {
    const lease = this.lease;
    if (lease) {
      lease.pending.add(work);
      const done = (): void => {
        lease.pending.delete(work);
        this.settle();
      };
      work.then(done, done);
    }
    return work;
  }

  private settle(): void {
    const lease = this.lease;
    if (!lease || !lease.ended || lease.pending.size > 0) return;
    if (leases.get(this.gatt.lease) === lease) leases.delete(this.gatt.lease);
    lease.release();
  }

  private async attach(generation: number, reconnect: boolean): Promise<UpdateService> {
    const gatt = this.gatt;
    const current = (): boolean => generation === this.generation && !this.closed;
    const stale = (): UpdateChannelError => new UpdateChannelError("given up: a later attempt, or the update ended", true);
    try {
      if (reconnect || !gatt.connected) await gatt.connect();
    } catch (e) {
      throw new UpdateChannelError(`connecting: ${message(e)}`, true);
    }
    if (!current()) throw stale();
    let found: { service: GattService; kind: UpdateService } | null = null;
    for (const [uuid, kind] of [
      [IF820_UPDATE_GATT.service, "plain"],
      [IF820_UPDATE_GATT.secureService, "secure"],
    ] as const) {
      let service: GattService | null;
      try {
        service = await gatt.service(uuid);
      } catch (e) {
        if (e instanceof UpdateChannelError) throw e;
        throw new UpdateChannelError(`finding the update service: ${message(e)}`, true);
      }
      if (service) {
        found = { service, kind };
        break;
      }
    }
    if (!found) throw new UpdateChannelError(`${this.name} has no Bluetooth module update service`, false);
    let control: GattCharacteristic;
    let data: GattCharacteristic;
    try {
      control = await found.service.characteristic(IF820_UPDATE_GATT.controlPoint);
      data = await found.service.characteristic(IF820_UPDATE_GATT.data);
      if (!current()) throw stale();
      await control.startNotifications();
    } catch (e) {
      if (e instanceof UpdateChannelError) throw e;
      throw new UpdateChannelError(`opening the update characteristics: ${message(e)}`, true);
    }
    if (!current()) {
      // Subscribed for an attempt given up on: undone, and nothing listens.
      if (gatt.connected) void control.stopNotifications().catch(() => {});
      throw stale();
    }
    // The listener goes on only now, for the current attempt; nothing comes before a command.
    this.detach?.();
    const removeValue = control.onValue((bytes) => {
      if (bytes.length > 0 && current()) this.onStatus?.(bytes[0]!);
    });
    const removeDisconnected = gatt.onDisconnected(() => {
      if (current()) {
        this.detach?.();
        this.detach = null;
        this.onLost?.();
      }
    });
    this.detach = () => {
      removeValue();
      removeDisconnected();
    };
    this.control = control;
    this.data = data;
    return found.kind;
  }
}
