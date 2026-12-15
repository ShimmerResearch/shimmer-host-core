/**
 * The link, as bindings/HOST.md defines it in every binding: a byte link to one device, which
 * `ShimmerSession` drives the protocol over, and the Bluetooth module's update channel beside it.
 * Also the services every BLE link finds, by their UUIDs: the Shimmer3R's and the Shimmer3's serial
 * services, and the Shimmer3R's Bluetooth module update services. Every platform's links meet these:
 * the web's (`BleLink`, `SerialLink`, from the package's `/web`) and `TraceSensor`.
 */

/**
 * A byte link to one device: all a ShimmerSession needs from a transport, as bindings/HOST.md
 * defines a link in every binding. It moves bytes and does no protocol work. The session opens it.
 */
export interface Link {
  /** The device's name, for showing; its id if it gave none. */
  readonly name: string;
  /** What the link is, for showing (bindings/CAPTURE.md's Link figure): "BLE", "Classic", "Recorded". */
  readonly description: string;
  /**
   * Connects, and resolves once the link can carry bytes, or rejects saying why; it gives up after
   * its own time. Called once: a link is not reopened. From then on `onBytes` gets every byte the
   * device sends, in order, in chunks of any size; and `onLost` is called once if the link ends
   * without `close()` (the device out of range, the radio off, the port gone), never after it.
   */
  open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void>;
  /** Sends one write, and resolves once the platform has taken it; the session makes them one at a
   * time, in order. A write that fails is a lost link. */
  write(bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  /** Ends the link; `onLost` is not called. Closing again does nothing. */
  close(): Promise<void>;
  /** The Bluetooth module's update channel on the same device (bindings/HOST.md), for a Shimmer3R
   * over BLE; a link without one returns null or does not have the method. */
  moduleUpdate?(): UpdateChannel | null;
  /** Whether a session keeps the link awake while it is quiet (`LogAndStreamProtocol.setKeepAlive`):
   * true, or absent, for a byte stream (Bluetooth Classic, USB), which slows when left quiet; false
   * for a link that does not, as BLE does not (`GattLink`). */
  readonly keepAlive?: boolean;
  /** Whether a session has a Shimmer3R's first command wait for the link's quiet spell
   * (`LogAndStreamProtocol.setFirstStreamQuiet`): true for a BLE link on macOS, which reads the
   * device's name by itself and gets no answer from a Shimmer3R that is busy; false, or
   * absent, for any other link. */
  readonly firstStreamQuiet?: boolean;
}

/**
 * A Shimmer3R's Bluetooth module update channel: Infineon's OTA firmware upgrade service, beside
 * the serial service on the same BLE connection (bindings/HOST.md). It only reaches the service;
 * `ShimmerSession.updateModule()` runs the library's update over it.
 */
export interface UpdateChannel {
  /** Finds either service, its control point and data characteristic, and subscribes to the
   * control point: resolves with the service, or rejects with an `UpdateChannelError`. From then on
   * `onStatus` gets each status byte, in order, and `onLost` is called once if the connection ends
   * without `drop()` or `close()`. A second channel on the same device fails to open until this one
   * has ended. */
  open(onStatus: (status: number) => void, onLost: () => void): Promise<UpdateService>;
  /** Writes with response to the data characteristic, or else the control point; resolves once the
   * module has taken it. */
  write(toData: boolean, bytes: Uint8Array<ArrayBuffer>): Promise<void>;
  /** Disconnects the device: the link is lost at the update's asking. */
  drop(): void;
  /** Connects to the same device again and opens the channel as `open` did. */
  reconnect(): Promise<UpdateService>;
  /** Unsubscribes and leaves the connection as it is; nothing from it is passed on afterwards. */
  close(): Promise<void>;
}

/** Why an update channel did not open: `transient` for the link's trouble, worth another try, not
 * for a device that has no update service or a page not granted it. */
export class UpdateChannelError extends Error {
  readonly transient: boolean;

  constructor(message: string, transient: boolean) {
    super(message);
    this.name = "UpdateChannelError";
    this.transient = transient;
  }
}

/** The device's serial service over BLE. */
export interface GattProfile {
  readonly service: string;
  readonly write: string;
  readonly notify: string;
  /** The module's RX flow characteristic, notified: subscribed to as well, best effort. */
  readonly rxFlow?: string;
}

const CA102 = "65333333-a115-11e2-9e9a-0800200ca102";
/** Shimmer3R: CA102 offers notify and write without response, and carries both directions; CA103 is
 * the IF820 CYSPP's RX flow. */
export const SHIMMER3R_GATT: GattProfile = {
  service: "65333333-a115-11e2-9e9a-0800200ca100",
  write: CA102,
  notify: CA102,
  rxFlow: "65333333-a115-11e2-9e9a-0800200ca103",
};
/** Shimmer3 (RN4678): its data characteristic offers notifications and indications. */
export const SHIMMER3_GATT: GattProfile = {
  service: "49535343-fe7d-4ae5-8fa9-9fafd205e455",
  write: "49535343-8841-43f4-a8d4-ecbe34729bb3",
  notify: "49535343-1e4d-4bd9-ba61-23c647249616",
};

// --- Finding a Shimmer over BLE (bindings/HOST.md) ----------------------------------------------
//
// A device has two names: the local name in its advertisement, and its device name, which a
// platform reads and caches. A Shimmer3 advertises its stock BLE name, S3BLE-XXXX, while its device
// name is its Classic one, Shimmer3-XXXX.

/** The prefixes a Shimmer's names start with: Shimmer3-XXXX, Shimmer3R-XXXX-BLE, and a Shimmer3's
 * stock BLE name, S3BLE-XXXX. */
export const SHIMMER_NAME_PREFIXES: readonly string[] = ["Shimmer", "S3BLE"];

/** Whether a device is a Shimmer: either of its names starts with one of `SHIMMER_NAME_PREFIXES`, or
 * it advertises the Shimmer3R's serial service (which a renamed Shimmer3R still does). */
export function isShimmer(
  advertised: string | null | undefined,
  device: string | null | undefined,
  services: readonly string[] | null | undefined = [],
): boolean {
  if ((services ?? []).some((u) => u.toLowerCase() === SHIMMER3R_GATT.service)) return true;
  return [advertised, device].some((n) => !!n && SHIMMER_NAME_PREFIXES.some((p) => n.startsWith(p)));
}

/** Whether a device answers to `name`: its advertised name or its device name starts with it. */
export function matchesShimmerName(name: string, advertised: string | null | undefined, device: string | null | undefined): boolean {
  return [advertised, device].some((n) => !!n && n.startsWith(name));
}

/** The name a scan lists a device under: its device name where the platform reports one, else its
 * advertised name; null for neither. */
export function shownShimmerName(advertised: string | null | undefined, device: string | null | undefined): string | null {
  return device || advertised || null;
}

/** A Shimmer3R's Bluetooth module update service (Infineon's OTA firmware upgrade), and the same
 * for signed images, with their control point and data characteristic. Neither is advertised. */
export const IF820_UPDATE_GATT = {
  service: "ae5d1e47-5c13-43a0-8635-82ad38a1381f",
  secureService: "c7261110-f425-447a-a1bd-9d7246768bd8",
  controlPoint: "a3dd50bf-f7a7-4e99-838e-570a086c661b",
  data: "a2e86c7a-d961-4091-b74f-2409e72efe26",
} as const;

/** Which of the two update services a link found: the plain one, or the one for signed images. */
export type UpdateService = "plain" | "secure";
