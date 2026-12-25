/**
 * The link, as bindings/HOST.md defines it in every binding: a byte link to one device, which
 * `ShimmerSession` drives the protocol over, and the Bluetooth module's update channel beside it.
 * Every platform's links meet these: the web's (`BleLink`, `SerialLink`, from the package's `/web`),
 * `GattLink` (the package's `/gatt`) and `TraceSensor`.
 */

import type { UpdateService } from "./if820/gatt.ts";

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
   * time, in order. A write that fails is a lost link. `withResponse` asks for a write the device's
   * Bluetooth stack acknowledges, which resolves once it has (a Verisense's stream stop); a link that
   * has no such write, a serial port's, makes it as any other. */
  write(bytes: Uint8Array<ArrayBuffer>, withResponse?: boolean): Promise<void>;
  /** Ends the link; `onLost` is not called. Closing again does nothing. */
  close(): Promise<void>;
  /** The host is about to call `close()`, once its last writes have gone (a stream's stop, for one).
   * A BLE link opened to the same device meanwhile waits for that: it would join the connection, and
   * lose it as this one closes. Absent for a link that a later one does not share a connection with. */
  willClose?(): void;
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
  /** Whether the link is a BLE connection, which a device may pair on as it opens, answering nothing
   * until it has, and which the device itself can end (`VerisenseConnection`); absent for any other. */
  readonly isBle?: boolean;
}

/** A device's serial service over BLE: what a `GattLink` looks for. */
export interface GattProfile {
  readonly service: string;
  readonly write: string;
  readonly notify: string;
  /** The module's RX flow characteristic, notified: subscribed to as well, best effort. */
  readonly rxFlow?: string;
  /** The device takes each write as one whole request, as a Verisense does: a write longer than the
   * radio carries is refused rather than cut, since the device would read each piece as a request of
   * its own. Absent for a byte stream, which any cut leaves whole. */
  readonly wholeWrites?: boolean;
  /** A second characteristic the host writes, without response: a Verisense bootloader's, which an
   * object's bytes go to while its requests go to `write` (`GattLink.writePacket`). */
  readonly packet?: string;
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
