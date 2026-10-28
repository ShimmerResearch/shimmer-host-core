/**
 * A Shimmer3 or Shimmer3R over Bluetooth Classic, through Web Serial: a `Link` for
 * `ShimmerSession`, as `openBleLink` is for BLE.
 *
 *     const link = await openSerialLink(await requestSerialPort());   // the browser's port chooser
 *     const [port] = await allowedSerialPorts();                      // or one allowed before
 *     const session = new ShimmerSession(lib, link);
 *     await session.start();
 *
 * Both devices offer Bluetooth Classic's serial port profile (SPP), so the chooser lists the paired
 * Shimmers that offer it. Pair the sensor with the computer first. The protocol is the same as over
 * BLE; only the bytes' path differs, and the library frames whatever chunks arrive.
 */

import type { Link } from "./ble.ts";

/** Bluetooth Classic's serial port profile (SPP), the service both devices offer. */
export const SERIAL_PORT_PROFILE = "00001101-0000-1000-8000-00805f9b34fb";

/** For `requestPort`: the ports that offer SPP, which the page may then open. */
export const SHIMMER_SERIAL_REQUEST_OPTIONS = {
  filters: [{ bluetoothServiceClassId: SERIAL_PORT_PROFILE }],
  allowedBluetoothServiceClassIds: [SERIAL_PORT_PROFILE],
};

/* The part of Web Serial used here, as structural types: the package then needs no Web Serial
   typings, and anything shaped like it (a test double) can stand in. */
interface SerialReader {
  read(): Promise<{ value?: Uint8Array; done: boolean }>;
  cancel(reason?: unknown): Promise<void>;
  releaseLock(): void;
}
interface SerialWriter {
  write(chunk: Uint8Array<ArrayBuffer>): Promise<void>;
  releaseLock(): void;
}
/** A serial port, as Web Serial's `requestPort` gives it. */
export interface SerialPortLike {
  readonly readable: { getReader(): SerialReader } | null;
  readonly writable: { getWriter(): SerialWriter } | null;
  open(options: { baudRate: number }): Promise<void>;
  close(): Promise<void>;
  setSignals?(signals: { dataTerminalReady?: boolean; requestToSend?: boolean }): Promise<void>;
  /** The port's Bluetooth service, for a Bluetooth port: a UUID, or its 16-bit short form. */
  getInfo?(): { bluetoothServiceClassId?: string | number };
}
interface SerialLike {
  requestPort(options?: typeof SHIMMER_SERIAL_REQUEST_OPTIONS): Promise<SerialPortLike>;
  getPorts?(): Promise<SerialPortLike[]>;
}

/** Whether a port's Bluetooth service is the serial port profile, in either form. */
function offersSerialPortProfile(id: string | number | undefined): boolean {
  return typeof id === "number" ? id === 0x1101 : String(id).toLowerCase() === SERIAL_PORT_PROFILE;
}

/**
 * The Shimmer serial ports this page is already allowed to open, with no chooser. Chrome remembers
 * a port a person picked, for that site and that browser profile, until it is forgotten. Web Serial
 * gives no device name, so with more than one allowed, which is which is not known.
 */
export async function allowedSerialPorts(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike[]> {
  if (!serial?.getPorts) return [];
  return (await serial.getPorts()).filter((p) => offersSerialPortProfile(p.getInfo?.().bluetoothServiceClassId));
}

/**
 * Opens the browser's chooser for a Shimmer's Bluetooth Classic serial port. Call it from a click:
 * Web Serial asks for a user's gesture.
 */
export function requestSerialPort(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike> {
  if (!serial) return Promise.reject(new Error("this browser has no Web Serial: use Chrome or Edge"));
  return serial.requestPort(SHIMMER_SERIAL_REQUEST_OPTIONS);
}

export interface SerialOpenOptions {
  /** The link's name, for showing: Web Serial gives no device name. */
  name?: string;
  /** How long opening may take: the computer makes the Bluetooth connection then. */
  timeoutMs?: number;
}

/** The baud rate is the serial port's, not the radio's: Bluetooth Classic ignores it. */
const BAUD_RATE = 115200;

/**
 * Opens `port` and makes a `Link` of it. The computer makes the Bluetooth connection as the port
 * opens, so opening can take seconds, and fails if the sensor is off or holds another link.
 */
export async function openSerialLink(port: SerialPortLike, options: SerialOpenOptions = {}): Promise<Link> {
  const timeoutMs = options.timeoutMs ?? 20000;
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      port.open({ baudRate: BAUD_RATE }),
      new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new Error(`the serial port did not open within ${timeoutMs / 1000} s`)), timeoutMs);
      }),
    ]);
  } catch (e) {
    await port.close().catch(() => {});
    throw e;
  } finally {
    clearTimeout(timer);
  }
  // DTR and RTS asserted, as the Python host's serial port has them. Some serial stacks cannot set
  // them, and a Bluetooth link does not need them.
  await port.setSignals?.({ dataTerminalReady: true, requestToSend: true }).catch(() => {});
  if (!port.readable || !port.writable) {
    await port.close().catch(() => {});
    throw new Error("the serial port opened without its streams");
  }
  const reader = port.readable.getReader();
  const writer = port.writable.getWriter();

  let closed = false;
  const link: Link = {
    name: options.name ?? "Bluetooth Classic",
    onBytes: null,
    onClosed: null,
    write: (bytes) => writer.write(bytes),
    async close() {
      if (closed) return;
      closed = true;
      await reader.cancel().catch(() => {});
      writer.releaseLock();
      await port.close().catch(() => {});
    },
  };
  const lost = (reason: string): void => {
    if (closed) return;
    closed = true;
    writer.releaseLock();
    void port.close().catch(() => {});
    link.onClosed?.(reason);
  };
  void (async () => {
    try {
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        if (value?.length && !closed) link.onBytes?.(value);
      }
      lost("the serial port closed");
    } catch (e) {
      lost(`the serial port failed: ${e instanceof Error ? e.message : String(e)}`);
    } finally {
      reader.releaseLock();
    }
  })();
  return link;
}
