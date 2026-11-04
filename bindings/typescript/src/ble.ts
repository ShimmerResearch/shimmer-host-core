/**
 * A Shimmer3 or Shimmer3R over Web Bluetooth: its serial service as a `Link`, and its Bluetooth
 * module's update channel, as bindings/HOST.md defines them. `ShimmerSession` drives either.
 *
 *     const link = new BleLink(await requestShimmer());   // the browser's chooser
 *     const session = new ShimmerSession(lib, link);
 */

import type { UpdateService } from "./if820Update.ts";
import {
  IF820_UPDATE_GATT,
  SHIMMER3R_GATT,
  SHIMMER3_GATT,
  UpdateChannelError,
  type GattProfile,
  type Link,
  type UpdateChannel,
} from "./link.ts";

/* The part of Web Bluetooth used here, as structural types: the package then needs no Bluetooth
   typings, and anything shaped like it (a test double, a Node bridge) can stand in. */
interface GattCharacteristic {
  readonly value?: DataView | null;
  startNotifications(): Promise<unknown>;
  writeValueWithoutResponse(value: Uint8Array<ArrayBuffer>): Promise<void>;
  addEventListener(type: "characteristicvaluechanged", listener: () => void): void;
  removeEventListener(type: "characteristicvaluechanged", listener: () => void): void;
}
interface GattService {
  getCharacteristic(uuid: string): Promise<GattCharacteristic>;
}
interface GattServer {
  readonly connected: boolean;
  connect(): Promise<GattServer>;
  disconnect(): void;
  getPrimaryService(uuid: string): Promise<GattService>;
}
/** A Bluetooth device, as Web Bluetooth's requestDevice gives it. */
export interface BleDevice {
  readonly id: string;
  readonly name?: string;
  readonly gatt?: GattServer;
  addEventListener(type: "gattserverdisconnected", listener: () => void): void;
  removeEventListener(type: "gattserverdisconnected", listener: () => void): void;
}
interface RequestOptions {
  filters: { namePrefix?: string; name?: string; services?: string[] }[];
  optionalServices: string[];
}
interface BluetoothLike {
  requestDevice(options: RequestOptions): Promise<BleDevice>;
}

/** Both devices advertise names starting "Shimmer3", and both serial services; and the module
 * update's two services, which Web Bluetooth must be told of when the device is chosen. */
export const SHIMMER_REQUEST_OPTIONS: RequestOptions = {
  filters: [{ namePrefix: "Shimmer3" }],
  optionalServices: [
    SHIMMER3R_GATT.service,
    SHIMMER3_GATT.service,
    IF820_UPDATE_GATT.service,
    IF820_UPDATE_GATT.secureService,
  ],
};

/**
 * Opens the browser's device chooser for a Shimmer. Call it from a click: Web Bluetooth asks for
 * a user's gesture. `namePrefix` narrows the chooser to devices whose names start so.
 */
export function requestShimmer(
  namePrefix?: string,
  bluetooth: BluetoothLike | undefined = (globalThis.navigator as { bluetooth?: BluetoothLike } | undefined)?.bluetooth,
): Promise<BleDevice> {
  if (!bluetooth) return Promise.reject(new Error("this browser has no Web Bluetooth: use Chrome or Edge"));
  return bluetooth.requestDevice(
    namePrefix ? { ...SHIMMER_REQUEST_OPTIONS, filters: [{ namePrefix }] } : SHIMMER_REQUEST_OPTIONS,
  );
}

export interface OpenOptions {
  /** Attempts to open the link before giving up. */
  attempts?: number;
  /** Between attempts. */
  retryMs?: number;
  /** Each failed attempt, for a log. */
  onRetry?: (error: unknown, attempt: number) => void;
}

const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/**
 * `device`'s serial service, as a `Link`: whichever of the Shimmer3R's and the Shimmer3's it
 * offers, found by the service rather than the name, which a host is not always given.
 *
 * An attempt to open it that fails is closed and tried again. A link reopened soon after the
 * previous one closed can fail its service discovery ("GATT Server is disconnected"): Web
 * Bluetooth's disconnect returns before the link is down, and on Windows a Shimmer3R took about
 * 7 s after a disconnect to take the next link.
 */
export class BleLink implements Link {
  readonly name: string;
  readonly description = "BLE";

  private readonly device: BleDevice;
  private readonly options: OpenOptions;
  private writeChar: GattCharacteristic | null = null;
  /** Undoes an attempt to open: the listeners removed, the link disconnected. */
  private teardown: (() => void) | null = null;
  private opened = false;
  private isOpen = false;
  private closed = false;

  constructor(device: BleDevice, options: OpenOptions = {}) {
    this.device = device;
    this.options = options;
    this.name = device.name || device.id;
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.opened) throw new Error("a link is opened once");
    this.opened = true;
    const attempts = this.options.attempts ?? 3;
    const retryMs = this.options.retryMs ?? 3000;
    for (let attempt = 1; ; attempt++) {
      if (this.closed) throw new Error("the link was closed while it opened");
      try {
        await this.openOnce(onBytes, onLost);
      } catch (e) {
        this.teardown?.();
        this.teardown = null;
        if (this.device.gatt?.connected) this.device.gatt.disconnect();
        if (attempt >= attempts || this.closed) throw e;
        this.options.onRetry?.(e, attempt);
        await sleep(retryMs);
        continue;
      }
      if (this.closed) {
        this.teardown?.();
        throw new Error("the link was closed while it opened");
      }
      this.isOpen = true;
      return;
    }
  }

  write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.closed) return Promise.reject(new Error("the link is closed"));
    if (!this.writeChar) return Promise.reject(new Error("the link is not open"));
    return this.writeChar.writeValueWithoutResponse(bytes);
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    // Still opening: the attempt sees `closed` and undoes itself.
    if (this.isOpen) this.teardown?.();
  }

  /** The Bluetooth module's update channel on this device. */
  moduleUpdate(): UpdateChannel {
    return new BleUpdateChannel(this.device, this.name);
  }

  private async openOnce(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    const device = this.device;
    if (!device.gatt) throw new Error(`${this.name} has no GATT server`);
    const server = await device.gatt.connect();
    let profile: GattProfile | null = null;
    let service: GattService | null = null;
    for (const p of [SHIMMER3R_GATT, SHIMMER3_GATT]) {
      try {
        service = await server.getPrimaryService(p.service);
        profile = p;
        break;
      } catch (e) {
        // Not this device's service: try the other. Anything else (a link still settling) is the
        // attempt's failure, and open() retries it.
        if (!isNotFound(e)) throw e;
      }
    }
    if (!profile || !service) {
      throw new Error(`${this.name} offers neither the Shimmer3R's nor the Shimmer3's serial service`);
    }
    const writeChar = await service.getCharacteristic(profile.write);
    const notifyChar = profile.notify === profile.write ? writeChar : await service.getCharacteristic(profile.notify);

    // Copied at once: the characteristic's value is replaced by the next notification.
    const onValue = (): void => {
      const v = notifyChar.value;
      if (v && !this.closed) onBytes(new Uint8Array(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength)));
    };
    const detach = (): void => {
      notifyChar.removeEventListener("characteristicvaluechanged", onValue);
      device.removeEventListener("gattserverdisconnected", onDisconnected);
    };
    // Lost only once open: a disconnect while opening fails the attempt instead.
    const onDisconnected = (): void => {
      if (this.closed || !this.isOpen) return;
      this.closed = true;
      detach();
      onLost("the device disconnected");
    };
    notifyChar.addEventListener("characteristicvaluechanged", onValue);
    device.addEventListener("gattserverdisconnected", onDisconnected);
    this.teardown = () => {
      detach();
      if (server.connected) server.disconnect();
    };
    await notifyChar.startNotifications();
    this.writeChar = writeChar;
  }
}

/** Web Bluetooth's "no such service": a NotFoundError DOMException. */
function isNotFound(e: unknown): boolean {
  return (e as { name?: string } | null)?.name === "NotFoundError";
}

/** Web Bluetooth's "not granted": a service missing from the device request's optionalServices. */
function isSecurityError(e: unknown): boolean {
  return (e as { name?: string } | null)?.name === "SecurityError";
}

const message = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** A characteristic of the update service: written with response, its control point notified. */
interface UpdateCharacteristic {
  readonly value?: DataView | null;
  startNotifications(): Promise<unknown>;
  stopNotifications?(): Promise<unknown>;
  writeValueWithResponse?(value: Uint8Array<ArrayBuffer>): Promise<void>;
  writeValue?(value: Uint8Array<ArrayBuffer>): Promise<void>;
  addEventListener(type: "characteristicvaluechanged", listener: () => void): void;
  removeEventListener(type: "characteristicvaluechanged", listener: () => void): void;
}

/** One device's update, and the link work it has given up on but which has not yet settled. */
interface Lease {
  readonly pending: Set<Promise<unknown>>;
  ended: boolean;
  readonly idle: Promise<void>;
  release(): void;
}

/** The leases, by GATT server: one update at a time per device, however many objects wrap it. */
const leases = new WeakMap<object, Lease>();

/** Resolves once no update holds `device`: none is running, and none has link work still settling. */
export function whenModuleUpdateIdle(device: BleDevice): Promise<void> {
  const lease = device.gatt ? leases.get(device.gatt) : undefined;
  return lease ? lease.idle : Promise.resolve();
}

/**
 * The update channel over Web Bluetooth. Each open or reconnect is numbered: one that finishes
 * after a later one began, or after the channel was dropped or closed, leaves nothing behind (no
 * listener, no subscription), so no status from it reaches the update.
 */
class BleUpdateChannel implements UpdateChannel {
  private readonly device: BleDevice;
  private readonly name: string;
  private lease: Lease | null = null;
  private generation = 0;
  private control: UpdateCharacteristic | null = null;
  private data: UpdateCharacteristic | null = null;
  private detach: (() => void) | null = null;
  private onStatus: ((status: number) => void) | null = null;
  private onLost: (() => void) | null = null;
  private closed = false;

  constructor(device: BleDevice, name: string) {
    this.device = device;
    this.name = name;
  }

  open(onStatus: (status: number) => void, onLost: () => void): Promise<UpdateService> {
    if (this.closed) return Promise.reject(new UpdateChannelError("the update channel is closed", false));
    const server = this.device.gatt;
    if (!server) return Promise.reject(new UpdateChannelError(`${this.name} has no GATT server`, false));
    if (!this.lease) {
      if (leases.has(server)) {
        const why = "another update of this device's Bluetooth module is running, or still settling";
        return Promise.reject(new UpdateChannelError(why, false));
      }
      let release = (): void => {};
      const idle = new Promise<void>((r) => (release = r));
      this.lease = { pending: new Set(), ended: false, idle, release };
      leases.set(server, this.lease);
    }
    this.onStatus = onStatus;
    this.onLost = onLost;
    return this.track(this.attach(server, ++this.generation, false));
  }

  reconnect(): Promise<UpdateService> {
    const server = this.device.gatt;
    if (this.closed || !server) return Promise.reject(new UpdateChannelError("the update channel is closed", false));
    return this.track(this.attach(server, ++this.generation, true));
  }

  write(toData: boolean, bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    const c = toData ? this.data : this.control;
    if (this.closed || !c) return Promise.reject(new Error("the update channel is not open"));
    const write = c.writeValueWithResponse ?? c.writeValue;
    if (!write) return Promise.reject(new Error("the characteristic cannot be written with response"));
    return this.track(write.call(c, bytes));
  }

  drop(): void {
    this.generation++;
    this.detach?.();
    this.detach = null;
    this.control = this.data = null;
    const server = this.device.gatt;
    if (server?.connected) server.disconnect();
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    this.generation++;
    this.detach?.();
    this.detach = null;
    const control = this.control;
    this.control = this.data = null;
    if (control && this.device.gatt?.connected) await control.stopNotifications?.().catch(() => {});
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
    const server = this.device.gatt;
    if (!lease || !lease.ended || lease.pending.size > 0) return;
    if (server && leases.get(server) === lease) leases.delete(server);
    lease.release();
  }

  private async attach(server: GattServer, generation: number, reconnect: boolean): Promise<UpdateService> {
    const current = (): boolean => generation === this.generation && !this.closed;
    const stale = (): UpdateChannelError => new UpdateChannelError("given up: a later attempt, or the update ended", true);
    try {
      if (reconnect || !server.connected) await server.connect();
    } catch (e) {
      throw new UpdateChannelError(`connecting: ${message(e)}`, true);
    }
    if (!current()) throw stale();
    let found: { service: GattService; kind: UpdateService } | null = null;
    for (const [uuid, kind] of [
      [IF820_UPDATE_GATT.service, "plain"],
      [IF820_UPDATE_GATT.secureService, "secure"],
    ] as const) {
      try {
        found = { service: await server.getPrimaryService(uuid), kind };
        break;
      } catch (e) {
        if (isSecurityError(e)) {
          const why = "the page was not granted the update service: request the device with IF820_UPDATE_GATT's services in optionalServices (SHIMMER_REQUEST_OPTIONS has them)";
          throw new UpdateChannelError(why, false);
        }
        if (!isNotFound(e)) throw new UpdateChannelError(`finding the update service: ${message(e)}`, true);
      }
    }
    if (!found) throw new UpdateChannelError(`${this.name} has no Bluetooth module update service`, false);
    let control: UpdateCharacteristic;
    let data: UpdateCharacteristic;
    try {
      const service = found.service as unknown as { getCharacteristic(uuid: string): Promise<UpdateCharacteristic> };
      control = await service.getCharacteristic(IF820_UPDATE_GATT.controlPoint);
      data = await service.getCharacteristic(IF820_UPDATE_GATT.data);
      if (!current()) throw stale();
      await control.startNotifications();
    } catch (e) {
      if (e instanceof UpdateChannelError) throw e;
      throw new UpdateChannelError(`opening the update characteristics: ${message(e)}`, true);
    }
    if (!current()) {
      // Subscribed for an attempt given up on: undone, and nothing listens.
      if (server.connected) void control.stopNotifications?.().catch(() => {});
      throw stale();
    }
    // The listener goes on only now, for the current attempt; nothing comes before a command.
    this.detach?.();
    const onValue = (): void => {
      const v = control.value;
      if (v && v.byteLength > 0 && current()) this.onStatus?.(v.getUint8(0));
    };
    const onDisconnected = (): void => {
      if (current()) {
        this.detach?.();
        this.detach = null;
        this.onLost?.();
      }
    };
    control.addEventListener("characteristicvaluechanged", onValue);
    this.device.addEventListener("gattserverdisconnected", onDisconnected);
    this.detach = () => {
      control.removeEventListener("characteristicvaluechanged", onValue);
      this.device.removeEventListener("gattserverdisconnected", onDisconnected);
    };
    this.control = control;
    this.data = data;
    return found.kind;
  }
}
