/**
 * A Shimmer3 or Shimmer3R over Web Bluetooth: its serial service as a `Link`, and its Bluetooth
 * module's update channel, as bindings/HOST.md defines them. `ShimmerSession` drives either. The
 * rules are the shared link's (gatt.ts); this is Web Bluetooth's `GattDevice` under it.
 *
 *     const link = new BleLink(await requestShimmer());   // the browser's chooser
 *     const session = new ShimmerSession(lib, link);
 *
 * And a Verisense, which has a chooser and a link of its own, the same link looking for its service:
 *
 *     const device = await requestVerisense();
 *     const verisense = new VerisenseConnection(lib, () => new VerisenseBleLink(device));
 */

import { GattLink, whenGattIdle, type GattCharacteristic, type GattDevice, type GattService, type OpenOptions } from "./gatt.ts";
import { IF820_UPDATE_GATT } from "./if820/gatt.ts";
import { UpdateChannelError } from "./link.ts";
import { SHIMMER3R_GATT, SHIMMER3_GATT, SHIMMER_NAME_PREFIXES } from "./logandstream/gatt.ts";
import {
  VERISENSE_BOOTLOADER_GATT,
  VERISENSE_BOOTLOADER_NAME_PREFIXES,
  VERISENSE_BUTTONLESS_GATT,
  VERISENSE_DFU_SERVICE,
  VERISENSE_GATT,
  VERISENSE_NAME_PREFIX,
} from "./verisense/gatt.ts";

export type { OpenOptions } from "./gatt.ts";

/* The part of Web Bluetooth used here, as structural types: the package then needs no Bluetooth
   typings, and anything shaped like it (a test double, a Node bridge) can stand in. */
interface WebCharacteristic {
  readonly value?: DataView | null;
  startNotifications(): Promise<unknown>;
  stopNotifications?(): Promise<unknown>;
  writeValueWithoutResponse?(value: Uint8Array<ArrayBuffer>): Promise<void>;
  writeValueWithResponse?(value: Uint8Array<ArrayBuffer>): Promise<void>;
  writeValue?(value: Uint8Array<ArrayBuffer>): Promise<void>;
  addEventListener(type: "characteristicvaluechanged", listener: () => void): void;
  removeEventListener(type: "characteristicvaluechanged", listener: () => void): void;
}
interface WebService {
  getCharacteristic(uuid: string): Promise<WebCharacteristic>;
}
interface GattServer {
  readonly connected: boolean;
  connect(): Promise<GattServer>;
  disconnect(): void;
  getPrimaryService(uuid: string): Promise<WebService>;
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

/** The chooser lists a device whose name starts with one of `SHIMMER_NAME_PREFIXES` (a Shimmer3
 * advertises its stock BLE name, `S3BLE-XXXX`), or that advertises the Shimmer3R's serial service, as
 * every binding's scan does (bindings/HOST.md); and both serial services and the module update's
 * two are named, which Web Bluetooth must be told of when the device is chosen. */
export const SHIMMER_REQUEST_OPTIONS: RequestOptions = {
  filters: [...SHIMMER_NAME_PREFIXES.map((namePrefix) => ({ namePrefix })), { services: [SHIMMER3R_GATT.service] }],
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

/** The chooser lists a device whose name starts with `VERISENSE_NAME_PREFIX`, or that advertises both a
 * Verisense's serial service and its firmware update's, as one given another name in its production
 * configuration still does; and both services are named, which Web Bluetooth must be told of when
 * the device is chosen. */
export const VERISENSE_REQUEST_OPTIONS: RequestOptions = {
  filters: [{ namePrefix: VERISENSE_NAME_PREFIX }, { services: [VERISENSE_GATT.service, VERISENSE_DFU_SERVICE] }],
  optionalServices: [VERISENSE_GATT.service, VERISENSE_DFU_SERVICE],
};

/** Opens the browser's device chooser for a Verisense, as `requestShimmer` does for a Shimmer: from a
 * click, `namePrefix` narrowing it to devices whose names start so. */
export function requestVerisense(
  namePrefix?: string,
  bluetooth: BluetoothLike | undefined = (globalThis.navigator as { bluetooth?: BluetoothLike } | undefined)?.bluetooth,
): Promise<BleDevice> {
  if (!bluetooth) return Promise.reject(new Error("this browser has no Web Bluetooth: use Chrome or Edge"));
  return bluetooth.requestDevice(
    namePrefix ? { ...VERISENSE_REQUEST_OPTIONS, filters: [{ namePrefix }] } : VERISENSE_REQUEST_OPTIONS,
  );
}

/** The chooser lists the Verisenses that are in their bootloader, by its names
 * (`VERISENSE_BOOTLOADER_NAME_PREFIXES`): to the browser it is another device than the application it
 * was. */
export const VERISENSE_BOOTLOADER_REQUEST_OPTIONS: RequestOptions = {
  filters: VERISENSE_BOOTLOADER_NAME_PREFIXES.map((namePrefix) => ({ namePrefix })),
  optionalServices: [VERISENSE_DFU_SERVICE],
};

/** Opens the browser's device chooser for a Verisense in its bootloader, for a
 * `VerisenseBootloaderBleLink`. Call it from a click. */
export function requestVerisenseBootloader(
  bluetooth: BluetoothLike | undefined = (globalThis.navigator as { bluetooth?: BluetoothLike } | undefined)?.bluetooth,
): Promise<BleDevice> {
  if (!bluetooth) return Promise.reject(new Error("this browser has no Web Bluetooth: use Chrome or Edge"));
  return bluetooth.requestDevice(VERISENSE_BOOTLOADER_REQUEST_OPTIONS);
}

/** Web Bluetooth's "no such service": a NotFoundError DOMException. */
function isNotFound(e: unknown): boolean {
  return (e as { name?: string } | null)?.name === "NotFoundError";
}

/** Web Bluetooth's "not granted": a service missing from the device request's optionalServices. */
function isSecurityError(e: unknown): boolean {
  return (e as { name?: string } | null)?.name === "SecurityError";
}

function notGranted(uuid: string): string {
  const update = uuid === IF820_UPDATE_GATT.service || uuid === IF820_UPDATE_GATT.secureService;
  return update
    ? "the page was not granted the update service: request the device with IF820_UPDATE_GATT's services in optionalServices (SHIMMER_REQUEST_OPTIONS has them)"
    : `the page was not granted the service ${uuid}: request the device with it in optionalServices (SHIMMER_REQUEST_OPTIONS and VERISENSE_REQUEST_OPTIONS have the serial services)`;
}

function characteristic(c: WebCharacteristic): GattCharacteristic {
  return {
    startNotifications: () => c.startNotifications(),
    stopNotifications: () => c.stopNotifications?.() ?? Promise.resolve(),
    onValue(listener) {
      // Copied at once: the characteristic's value is replaced by the next notification.
      const onChanged = (): void => {
        const v = c.value;
        if (v) listener(new Uint8Array(v.buffer.slice(v.byteOffset, v.byteOffset + v.byteLength)));
      };
      c.addEventListener("characteristicvaluechanged", onChanged);
      return () => c.removeEventListener("characteristicvaluechanged", onChanged);
    },
    writeWithoutResponse(bytes) {
      if (!c.writeValueWithoutResponse) return Promise.reject(new Error("the characteristic cannot be written without response"));
      return c.writeValueWithoutResponse(bytes);
    },
    writeWithResponse(bytes) {
      const write = c.writeValueWithResponse ?? c.writeValue;
      if (!write) return Promise.reject(new Error("the characteristic cannot be written with response"));
      return write.call(c, bytes);
    },
  };
}

function service(s: WebService): GattService {
  return { characteristic: async (uuid) => characteristic(await s.getCharacteristic(uuid)) };
}

/** The longest Windows is given to end a link once Chrome has let go of it. It ends one about 3 s after the
 * last program on the computer closes the device: 3.1 to 3.5 s on a device that is not paired, and up to
 * 57 s on one that is, which another program had open. */
const WINDOWS_LET_GO_MS = 75_000;

/** `device` as the shared link reaches it. Web Bluetooth gives no MTU, so writes are not cut. */
function webGatt(device: BleDevice): GattDevice {
  const name = device.name || device.id;
  const server = device.gatt;
  return {
    name,
    unavailable: server ? null : `${name} has no GATT server`,
    // By GATT server: one update at a time per device, however many objects wrap it.
    lease: server ?? device,
    get connected() {
      return server?.connected ?? false;
    },
    async connect() {
      await server!.connect();
    },
    disconnect() {
      server?.disconnect();
    },
    onDisconnected(listener) {
      device.addEventListener("gattserverdisconnected", listener);
      return () => device.removeEventListener("gattserverdisconnected", listener);
    },
    async service(uuid) {
      try {
        return service(await server!.getPrimaryService(uuid));
      } catch (e) {
        if (isNotFound(e)) return null;
        if (isSecurityError(e)) throw new UpdateChannelError(notGranted(uuid), false);
        throw e;
      }
    },
    maxWriteWithoutResponse: null,
    description: "BLE",
    firstStreamQuiet: onMac(),
    // A device can miss the start of a connection, which then drops within 50 ms. Chrome on Windows
    // keeps hold of it: Windows opens the link again by itself, `connect()` then resolves at once and
    // `getPrimaryService` never settles, and `disconnect()` does nothing, as the page was told of the
    // drop. It does the same with some links that had been up. Measured on Chrome 159; not seen, and not
    // looked for, on another platform.
    ...(onWindows() ? { letGoMs: WINDOWS_LET_GO_MS } : {}),
  };
}

/** Whether the browser runs on Windows, as far as it says. False where there is no navigator. */
function onWindows(): boolean {
  const n = (globalThis as { navigator?: { userAgentData?: { platform?: string }; platform?: string } }).navigator;
  return /^win/i.test(n?.userAgentData?.platform ?? n?.platform ?? "");
}

/** Whether the browser runs on macOS, as far as it says: `navigator.userAgentData.platform` where
 * there is one (Chrome, Edge), else `navigator.platform` on a device with no touch screen, since
 * an iPad's browsers say "MacIntel" there too. False where there is no navigator. */
export function onMac(nav: unknown = (globalThis as { navigator?: unknown }).navigator): boolean {
  const n = nav as
    | { userAgentData?: { platform?: string }; platform?: string; maxTouchPoints?: number }
    | null
    | undefined;
  const reported = n?.userAgentData?.platform;
  if (reported !== undefined) return /^mac/i.test(reported);
  return /^mac/i.test(n?.platform ?? "") && !n?.maxTouchPoints;
}

/**
 * `device`'s serial service, as a `Link`, and its Bluetooth module's update channel
 * (`moduleUpdate()`): the shared link (gatt.ts) over Web Bluetooth.
 */
export class BleLink extends GattLink {
  constructor(device: BleDevice, options: OpenOptions = {}) {
    super(webGatt(device), options);
  }
}

/** A Verisense's serial service over BLE, as a `Link` for `VerisenseConnection`: the shared link
 * (gatt.ts) over Web Bluetooth, looking for `VERISENSE_GATT`. */
export class VerisenseBleLink extends BleLink {
  constructor(device: BleDevice, options: Omit<OpenOptions, "profiles" | "rxFlow"> = {}) {
    super(device, { ...options, profiles: [VERISENSE_GATT] });
  }
}

/** A Verisense's bootloader over BLE, for one attempt of `updateVerisenseFirmware`, which makes the
 * attempts: so the link opens once, unless it is told otherwise. */
export class VerisenseBootloaderBleLink extends BleLink {
  constructor(device: BleDevice, options: Omit<OpenOptions, "profiles" | "rxFlow"> = {}) {
    super(device, { attempts: 1, ...options, profiles: [VERISENSE_BOOTLOADER_GATT] });
  }
}

/** How long a link to the buttonless characteristic may take to open: a unit with a passkey asks the
 * computer to pair as it does, and a person may have to type it. */
const BUTTONLESS_OPEN_MS = 60_000;

/** A Verisense's buttonless characteristic over BLE, for one attempt of `enterVerisenseBootloader`. */
export class VerisenseButtonlessBleLink extends BleLink {
  constructor(device: BleDevice, options: Omit<OpenOptions, "profiles" | "rxFlow"> = {}) {
    super(device, { attempts: 1, openTimeoutMs: BUTTONLESS_OPEN_MS, ...options, profiles: [VERISENSE_BUTTONLESS_GATT] });
  }
}

/** Resolves once no update holds `device`: none is running, and none has link work still settling. */
export function whenModuleUpdateIdle(device: BleDevice): Promise<void> {
  return device.gatt ? whenGattIdle(device.gatt) : Promise.resolve();
}

/** The links a `ReconnectingSession` tries, over Web Bluetooth: each a new `BleLink` to the device it
 * already has, with no chooser, made once no module update holds the device (`whenModuleUpdateIdle`),
 * since a link opened while one settles would fail. */
export function bleLinkFactory(device: BleDevice, options: OpenOptions = {}): () => Promise<BleLink> {
  return async () => {
    await whenModuleUpdateIdle(device);
    return new BleLink(device, options);
  };
}
