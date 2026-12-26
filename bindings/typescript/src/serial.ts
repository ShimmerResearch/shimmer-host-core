/**
 * A Shimmer3 or Shimmer3R over Bluetooth Classic, through Web Serial: a `Link` for
 * `ShimmerSession`, as `BleLink` is for BLE. And a port that speaks the dock protocol, a
 * Shimmer3R's USB-C port or a dock's (`UsbSerialLink`), a multi-slot dock's two ports
 * (`requestSmartDockPort`), a NeuroLynQ Span's port and a node's (`SpanSerialLink`,
 * `NodeSerialLink`), and a Verisense's (`VerisenseUsbLink`, at the end).
 *
 *     const link = new SerialLink(await requestSerialPort());   // the browser's port chooser
 *     const [port] = await allowedSerialPorts();                // or one allowed before
 *     const session = new ShimmerSession(lib, link);
 *     await session.start();                                    // opens the port, then the handshake
 *
 * Both devices offer Bluetooth Classic's serial port profile (SPP). Pair the sensor with the
 * computer first. The chooser lists every serial port, not only the ones that offer SPP: Chrome on
 * Windows gives a paired device's Bluetooth serial port no service class, so a filter on SPP would
 * match none of them. The protocol is the same as over BLE; only the bytes' path differs, and the
 * library frames whatever chunks arrive.
 */

import type { HostCore } from "./library.ts";
import type { Link } from "./link.ts";
import { startProbe, type ProbeResult, type ProbeRun } from "./neurolynq/probe.ts";

/** Bluetooth Classic's serial port profile (SPP), the service both devices offer. */
export const SERIAL_PORT_PROFILE = "00001101-0000-1000-8000-00805f9b34fb";

/**
 * For `requestPort`: every serial port, with SPP allowed. No filter: Chrome on Windows gives a paired
 * device's Bluetooth serial port no service class (its `getInfo()` is empty), so a filter on SPP
 * would match none of them, and the chooser would be empty.
 */
export const SHIMMER_SERIAL_REQUEST_OPTIONS = {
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
/** How a port is opened, as Web Serial's `open` takes it. */
export interface SerialOpenSettings {
  readonly baudRate: number;
  readonly dataBits?: number;
  readonly stopBits?: number;
  readonly parity?: "none" | "even" | "odd";
  readonly flowControl?: "none" | "hardware";
}
/** The control lines, as Web Serial's `setSignals` takes them. */
export interface SerialSignals {
  readonly dataTerminalReady: boolean;
  readonly requestToSend: boolean;
}
export interface SerialPortLike {
  readonly readable: { getReader(): SerialReader } | null;
  readonly writable: { getWriter(): SerialWriter } | null;
  open(options: SerialOpenSettings): Promise<void>;
  close(): Promise<void>;
  setSignals?(signals: { dataTerminalReady?: boolean; requestToSend?: boolean }): Promise<void>;
  /** The port's Bluetooth service, for a Bluetooth port: a UUID, or its 16-bit short form; and its
   * USB device's ids, for a USB port. */
  getInfo?(): { bluetoothServiceClassId?: string | number; usbVendorId?: number; usbProductId?: number };
}
/** What `requestPort` takes, as Web Serial's `SerialPortRequestOptions`. */
interface SerialRequestOptions {
  readonly filters?: readonly { bluetoothServiceClassId?: string; usbVendorId?: number; usbProductId?: number }[];
  readonly allowedBluetoothServiceClassIds?: readonly string[];
}
interface SerialLike {
  requestPort(options?: SerialRequestOptions): Promise<SerialPortLike>;
  getPorts?(): Promise<SerialPortLike[]>;
}

/** Whether a port's Bluetooth service is the serial port profile, in either form. */
function offersSerialPortProfile(id: string | number | undefined): boolean {
  return typeof id === "number" ? id === 0x1101 : String(id).toLowerCase() === SERIAL_PORT_PROFILE;
}

/**
 * Whether a port may be a Shimmer's Bluetooth Classic port: it offers SPP, or it says nothing of
 * itself, neither a Bluetooth service nor USB ids, as Chrome on Windows gives a paired device's
 * Bluetooth serial port. A port with USB ids, or another Bluetooth service, is not one.
 */
function mayBeBluetoothClassic(port: SerialPortLike): boolean {
  const info = port.getInfo?.() ?? {};
  if (info.bluetoothServiceClassId !== undefined) return offersSerialPortProfile(info.bluetoothServiceClassId);
  return info.usbVendorId === undefined && info.usbProductId === undefined;
}

/**
 * The Shimmer serial ports this page is already allowed to open, with no chooser: those that offer
 * SPP, and those that say nothing of themselves (Chrome on Windows). Chrome remembers a port a person
 * picked, for that site and that browser profile, until it is forgotten. Web Serial gives no device
 * name, so with more than one allowed, which is which is not known.
 */
export async function allowedSerialPorts(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike[]> {
  if (!serial?.getPorts) return [];
  return (await serial.getPorts()).filter(mayBeBluetoothClassic);
}

/**
 * Opens the browser's chooser for a Shimmer's Bluetooth Classic serial port. It lists every serial
 * port (`SHIMMER_SERIAL_REQUEST_OPTIONS`), so the person picks the sensor's. Call it from a click:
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

/** How long a link waits, as it opens, for the last one on its port to close. */
const CLOSING_LIMIT_MS = 3000;
/** How long a port is taken to be busy with one of them: another link is then tried all the same. */
const BUSY_LIMIT_MS = 20_000;

/** What each port is still busy with: a link that closes it, or that was closed before it had
 * opened. Web Serial refuses to open a port until that is over. */
const busy = new WeakMap<SerialPortLike, Promise<unknown>>();

const keepBusy = (port: SerialPortLike, work: Promise<unknown>): void =>
  void busy.set(port, Promise.all([busy.get(port), closingOf(work, BUSY_LIMIT_MS)]));

/** Settles when `closing` does, whichever way, and after `limitMs` at the latest: a port that never says
 * it has closed is still tried again. */
const closingOf = (closing: Promise<unknown>, limitMs = CLOSING_LIMIT_MS): Promise<void> =>
  new Promise((done) => {
    const timer = setTimeout(done, limitMs);
    const end = (): void => {
      clearTimeout(timer);
      done();
    };
    closing.then(end, end);
  });

/**
 * `port` as a `Link`. The computer makes the Bluetooth connection as the port opens, so opening can
 * take seconds, and fails if the sensor is off or holds another link. A link to a port that another one
 * is still closing, or was closed as it opened, waits for that first.
 */
export class SerialLink implements Link {
  readonly name: string;
  readonly description: string = "Classic";

  private readonly port: SerialPortLike;
  private readonly timeoutMs: number;
  private reader: SerialReader | null = null;
  private writer: SerialWriter | null = null;
  private opened = false;
  private closed = false;
  /** Settles once `open()` has, and its port is closed if it failed. */
  private opening: Promise<void> = Promise.resolve();

  constructor(port: SerialPortLike, options: SerialOpenOptions = {}) {
    this.port = port;
    this.name = options.name ?? "Bluetooth Classic";
    this.timeoutMs = options.timeoutMs ?? 20000;
  }

  async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.opened) throw new Error("a link is opened once");
    this.opened = true;
    this.opening = this.openPort(onBytes, onLost);
    return this.opening;
  }

  private async openPort(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    const port = this.port;
    const last = busy.get(port);
    if (last) await last;
    if (this.closed) throw new Error("the link was closed while it opened");
    const opening = port.open(this.openOptions());
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      await Promise.race([
        opening,
        new Promise<never>((_, reject) => {
          timer = setTimeout(
            () => reject(new Error(`the serial port did not open within ${this.timeoutMs / 1000} s`)),
            this.timeoutMs,
          );
        }),
      ]);
    } catch (e) {
      // A port cannot be closed while it opens, so one that opens too late is closed then.
      keepBusy(port, closingOf(opening.then(() => port.close())));
      await closingOf(port.close());
      throw e;
    } finally {
      clearTimeout(timer);
    }
    // A link closed meanwhile sets no control lines: on a dock they reach the sensor's reset.
    const closeIfEnded = async (): Promise<void> => {
      if (!this.closed) return;
      await closingOf(port.close());
      throw new Error("the link was closed while it opened");
    };
    await closeIfEnded();
    // Some serial stacks cannot set the control lines, and a Bluetooth link does not need them.
    await port.setSignals?.(this.signals()).catch(() => {});
    await closeIfEnded();
    if (!port.readable || !port.writable) {
      await closingOf(port.close());
      throw new Error("the serial port opened without its streams");
    }
    const reader = port.readable.getReader();
    const writer = port.writable.getWriter();
    this.reader = reader;
    this.writer = writer;

    const lost = (reason: string): void => {
      if (this.closed) return;
      this.closed = true;
      writer.releaseLock();
      keepBusy(port, closingOf(port.close()));
      onLost(reason);
    };
    void (async () => {
      try {
        for (;;) {
          const { value, done } = await reader.read();
          if (done) break;
          if (value?.length && !this.closed) onBytes(value);
        }
        lost("the serial port closed");
      } catch (e) {
        lost(`the serial port failed: ${e instanceof Error ? e.message : String(e)}`);
      } finally {
        reader.releaseLock();
      }
    })();
  }

  /** How the port is opened: Bluetooth Classic ignores the rate. */
  protected openOptions(): SerialOpenSettings {
    return { baudRate: BAUD_RATE };
  }

  /** The control lines once it is open: DTR and RTS asserted, as the Python host's serial port has
   * them. */
  protected signals(): SerialSignals {
    return { dataTerminalReady: true, requestToSend: true };
  }

  write(bytes: Uint8Array<ArrayBuffer>): Promise<void> {
    if (this.closed) return Promise.reject(new Error("the link is closed"));
    if (!this.writer) return Promise.reject(new Error("the link is not open"));
    return this.writer.write(bytes);
  }

  /** The port's USB ids, as Web Serial gives them (`usbHintOf` takes this link). */
  getInfo(): { usbVendorId?: number; usbProductId?: number; bluetoothServiceClassId?: string | number } {
    return this.port.getInfo?.() ?? {};
  }

  async close(): Promise<void> {
    if (this.closed) return;
    this.closed = true;
    const { reader, writer } = this;
    if (!reader || !writer) {
      // Still opening: open() sees `closed` and closes the port.
      if (this.opened) keepBusy(this.port, this.opening);
      return;
    }
    const closing = closingOf(
      (async () => {
        await reader.cancel().catch(() => {});
        writer.releaseLock();
        await this.port.close();
      })(),
    );
    keepBusy(this.port, closing);
    await closing;
  }
}


/**
 * How a port that speaks the dock protocol is opened (bindings/HOST.md, the USB link): 115200 baud,
 * 8 data bits, no parity, 1 stop bit, no flow control, as Consensys opens a dock's port
 * (BasicDock.initialiseDock, SHIMMER_UART_BAUD_RATES.SHIMMER3_DOCKED, through SerialPortCommJssc)
 * and both firmwares run their dock UART. A Shimmer3R's USB-C port is a CDC-ACM port, which ignores
 * the rate.
 */
export const DOCK_SERIAL_OPTIONS = {
  baudRate: 115200,
  dataBits: 8,
  stopBits: 1,
  parity: "none",
  flowControl: "none",
} as const;

export interface UsbSerialOpenOptions extends SerialOpenOptions {
  /** DTR asserted once the port is open. By default it follows the port's USB vendor, as Consensys
   * opens each port (`dockDataTerminalReady`): deasserted for an FTDI port (a Shimmer3's dock, or a
   * base's ports), asserted otherwise (a Shimmer3R's USB-C port). RTS is asserted either way. */
  dataTerminalReady?: boolean;
}

/** FTDI's USB vendor ID: a Shimmer3's dock (an FT2232, 0403:6010) and a base (an FT4232H, 0403:6011). */
export const FTDI_USB_VENDOR_ID = 0x0403;

/**
 * Whether Consensys asserts DTR on a port that speaks the dock protocol, from the port's USB vendor:
 * not on an FTDI port, a Shimmer3's dock or a base's command port or Shimmer UART (SerialPortCommJssc's
 * default, and SmartDockUart's setParams); yes on any other, a Shimmer3R's USB-C port
 * (BasicDock.initialiseDock, setDtrOnConnect for a Shimmer3R). A port that gives no USB vendor is
 * taken for a Shimmer3R's.
 */
export function dockDataTerminalReady(port: SerialPortLike): boolean {
  return port.getInfo?.().usbVendorId !== FTDI_USB_VENDOR_ID;
}

/**
 * The ports this page is already allowed to open that are not a Bluetooth device's: a Shimmer3R's
 * USB-C port, or a dock's.
 */
export async function allowedUsbSerialPorts(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike[]> {
  if (!serial?.getPorts) return [];
  return (await serial.getPorts()).filter((p) => p.getInfo?.().bluetoothServiceClassId === undefined);
}

/**
 * Opens the browser's chooser for a USB serial port: a Shimmer3R's USB-C port, or a dock's. Call it
 * from a click.
 */
export function requestUsbSerialPort(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike> {
  if (!serial) return Promise.reject(new Error("this browser has no Web Serial: use Chrome or Edge"));
  return serial.requestPort();
}

/**
 * A port that speaks the dock protocol, as a `Link` (bindings/HOST.md, the USB link): a Shimmer3R's
 * USB-C port, or a Shimmer3 in its dock. It moves bytes as `SerialLink` does; the dock protocol is
 * `DockProtocol`'s. A USB port opens at once or fails at once.
 */
export class UsbSerialLink extends SerialLink {
  override readonly description: string = "USB";
  private readonly dataTerminalReady: boolean;

  constructor(port: SerialPortLike, options: UsbSerialOpenOptions = {}) {
    super(port, { name: options.name ?? "USB", timeoutMs: options.timeoutMs ?? 5000 });
    this.dataTerminalReady = options.dataTerminalReady ?? dockDataTerminalReady(port);
  }

  protected override openOptions(): SerialOpenSettings {
    return DOCK_SERIAL_OPTIONS;
  }

  protected override signals(): SerialSignals {
    return { dataTerminalReady: this.dataTerminalReady, requestToSend: true };
  }
}

/**
 * For `requestPort`: a Base6's or a Base15's ports. A base is an FTDI FT4232H, USB 0403:6011, as
 * Consensys finds one (HwDriverShimmerDeviceDetails.COMP_DEV_BASE), with four serial ports, one per
 * channel: A the base's bootloader, B its command port, C the Shimmer's bootloader and D the
 * Shimmer's UART (DeviceInfoWin.findMatchingCompositeSubDevices, by interface MI_00 to MI_03).
 * Web Serial gives a port's USB ids but not its channel, so the chooser lists all four, and the
 * person picks B, then D (bindings/HOST.md, the base's link).
 */
export const SMARTDOCK_SERIAL_REQUEST_OPTIONS = {
  filters: [{ usbVendorId: 0x0403, usbProductId: 0x6011 }],
} as const;

/**
 * Opens the browser's chooser for one of a base's ports: its command port, or the Shimmer's UART.
 * Open either as a `UsbSerialLink`, which leaves DTR deasserted on a base's FTDI ports, as Consensys
 * opens both (SmartDockUart's setParams, and SerialPortCommJssc's default for the Shimmer's UART).
 * Call it from a click.
 */
export function requestSmartDockPort(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike> {
  if (!serial) return Promise.reject(new Error("this browser has no Web Serial: use Chrome or Edge"));
  return serial.requestPort(SMARTDOCK_SERIAL_REQUEST_OPTIONS);
}

/**
 * How a NeuroLynQ Span's port is opened (bindings/HOST.md, the Span's link): 230400 baud, 8 data
 * bits, no parity, 1 stop bit, no flow control, as the NeuroLynQ application opens it
 * (SpanComms.createSpanCommsInterface, SHIMMER_UART_BAUD_RATES.SPAN, through SerialPortCommJssc).
 * The nRF52840 Span's port is a CDC-ACM port, which ignores the rate.
 */
export const SPAN_SERIAL_OPTIONS = {
  baudRate: 230400,
  dataBits: 8,
  stopBits: 1,
  parity: "none",
  flowControl: "none",
} as const;

/**
 * A Span's USB ids. An SR9 is an FTDI FT2232H, 0403:6010, with two ports, the second the Span's
 * (Span.mSpanUARTComPort); a Shimmer3's dock is the same chip, so a chooser filtered on it lists
 * both. The nRF52840 Span is one CDC port, 1915:5210, a product ID its firmware chose under Nordic's
 * vendor ID that is not yet allocated (verisense-firmware SR9_SPAN_NRF52840, span_config.h), so it
 * changes once one is.
 */
export const SPAN_USB_IDS = {
  SR9: { usbVendorId: FTDI_USB_VENDOR_ID, usbProductId: 0x6010 },
  NRF52840: { usbVendorId: 0x1915, usbProductId: 0x5210 },
} as const;

/** For `requestPort`: an SR9's ports, and the nRF52840 Span's. */
export const SPAN_SERIAL_REQUEST_OPTIONS = {
  filters: [SPAN_USB_IDS.SR9, SPAN_USB_IDS.NRF52840],
} as const;

/**
 * Why `port` is not a Span's, or null if it may be one. A port on Nordic's vendor ID with another
 * product ID is a Verisense's (its application, 1915:520F, or its bootloader, 1915:521F), and a '$'
 * sent to a Verisense reads as a write to its operational configuration; so that is refused before
 * anything is sent. A Bluetooth port is not a Span's either, and nor is a port that gives no USB
 * ids: a Span is always on USB, and such a port may be a Verisense's.
 */
export function notASpanPort(port: SerialPortLike): string | null {
  const info = port.getInfo?.() ?? {};
  if (info.bluetoothServiceClassId !== undefined) return "a Bluetooth serial port is not a Span's";
  if (info.usbVendorId === undefined || info.usbProductId === undefined) {
    return "the port gives no USB ids, and a Span's always has them: it may be a Verisense's, which would read a Span's request as a write to its configuration";
  }
  const nordic = SPAN_USB_IDS.NRF52840;
  if (info.usbVendorId === nordic.usbVendorId && info.usbProductId !== nordic.usbProductId) {
    const product = info.usbProductId?.toString(16).toUpperCase().padStart(4, "0") ?? "????";
    return `USB 1915:${product} is a Nordic device that is not a Span (a Verisense, say), which would read a Span's request as a write to its configuration`;
  }
  return null;
}

/** The Span ports this page is already allowed to open: those with an SR9's or the nRF52840 Span's
 * USB ids. An SR9 gives two, and only the second is the Span's. */
export async function allowedSpanPorts(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike[]> {
  if (!serial?.getPorts) return [];
  const isSpan = (p: SerialPortLike) => {
    const info = p.getInfo?.() ?? {};
    return SPAN_SERIAL_REQUEST_OPTIONS.filters.some(
      (f) => f.usbVendorId === info.usbVendorId && f.usbProductId === info.usbProductId,
    );
  };
  return (await serial.getPorts()).filter(isSpan);
}

/** Opens the browser's chooser for a Span's port (`SPAN_SERIAL_REQUEST_OPTIONS`); on an SR9, pick
 * the second of its two. Call it from a click. */
export function requestSpanPort(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike> {
  if (!serial) return Promise.reject(new Error("this browser has no Web Serial: use Chrome or Edge"));
  return serial.requestPort(SPAN_SERIAL_REQUEST_OPTIONS);
}

/**
 * A NeuroLynQ Span's port, as a `Link` for `SpanSession` (bindings/HOST.md, the Span's link):
 * `SPAN_SERIAL_OPTIONS`, RTS asserted and DTR deasserted, as the NeuroLynQ application opens it
 * (setRtsOnConnect true, setDtrOnConnect false). It refuses, before sending anything, a port that
 * `notASpanPort` says is not a Span's.
 */
export class SpanSerialLink extends SerialLink {
  override readonly description: string = "USB";
  private readonly refusal: string | null;

  constructor(port: SerialPortLike, options: SerialOpenOptions = {}) {
    super(port, { name: options.name ?? "Span", timeoutMs: options.timeoutMs ?? 5000 });
    this.refusal = notASpanPort(port);
  }

  override open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.refusal !== null) return Promise.reject(new Error(`not opened: ${this.refusal}`));
    return super.open(onBytes, onLost);
  }

  protected override openOptions(): SerialOpenSettings {
    return SPAN_SERIAL_OPTIONS;
  }

  protected override signals(): SerialSignals {
    return { dataTerminalReady: false, requestToSend: true };
  }
}

/**
 * A NeuroLynQ node's USB ids. A ShimmerGQ's dock is an FTDI FT2232H, 0403:6010 (the same chip as an
 * SR9 Span and a Shimmer3's dock), whose second port is the node's. A Verisense running NeuroLynQ's
 * node firmware keeps the Verisense's own application id, 1915:520F, so a stock Verisense and a node
 * are told apart only by what they answer (`NodeSerialLink`).
 */
export const NODE_USB_IDS = {
  GQ_DOCK: { usbVendorId: FTDI_USB_VENDOR_ID, usbProductId: 0x6010 },
  VERISENSE: { usbVendorId: 0x1915, usbProductId: 0x520f },
} as const;

/** For `requestPort`: a ShimmerGQ dock's ports, and a Verisense's. */
export const NODE_SERIAL_REQUEST_OPTIONS = {
  filters: [NODE_USB_IDS.GQ_DOCK, NODE_USB_IDS.VERISENSE],
} as const;

/** Opens the browser's chooser for a node's port (`NODE_SERIAL_REQUEST_OPTIONS`); on a ShimmerGQ's
 * dock, pick the second of its two. Call it from a click. */
export function requestNodePort(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike> {
  if (!serial) return Promise.reject(new Error("this browser has no Web Serial: use Chrome or Edge"));
  return serial.requestPort(NODE_SERIAL_REQUEST_OPTIONS);
}

/** Why a probe's result is not a node, or null for a node: a ShimmerGQ, or a Verisense running
 * NeuroLynQ's node firmware. */
function notANode(result: ProbeResult): string | null {
  switch (result.role) {
    case "gq":
    case "verisense-neurolynq":
      return null;
    case "verisense-native":
      return "this Verisense answered its own status read, so it runs the Verisense firmware, not NeuroLynQ's node firmware, and would read a node request as a write to its configuration";
    case "verisense-dfu":
      return "USB 1915:521F is a Verisense's bootloader, which is sent nothing";
    case "span":
      return "a NeuroLynQ Span answered, not a node (open it with SpanSerialLink)";
    case "silent":
      return "nothing answered: no node is on this port (on a ShimmerGQ's dock, choose the second of its two ports)";
    case "unknown":
      return `a device that is not a NeuroLynQ node answered (${result.steps.at(-1)?.note ?? "no READ VER reply"})`;
  }
}

/**
 * A NeuroLynQ node's port, as a `Link` for `NodeSession` (bindings/HOST.md, the node's link):
 * `DOCK_SERIAL_OPTIONS` with DTR and RTS asserted. Before it opens for the session, it runs the
 * library's probe (`probePort`'s, C ABI 42) on the port, and opens only for a ShimmerGQ or a
 * Verisense running NeuroLynQ's node firmware. On Nordic's vendor ID, and on a port with no ids,
 * the Verisense's own status read goes first, for `PROBE_TIMEOUT_MS` at least: a stock Verisense
 * answers it, and would read the dock protocol's '$' as a write to its configuration, so the link
 * refuses to open; the node firmware stays silent, and READ VER follows (verisense-firmware
 * `docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md`, §1). A node's power-on frame as the port opens is
 * passed over. A Verisense's bootloader is sent nothing, and a Span, a silent port and any other
 * device are refused. A refused port is closed, as is one whose write fails or is not taken within
 * `PROBE_WRITE_MS`. A Bluetooth port is refused unopened.
 */
export class NodeSerialLink extends SerialLink {
  override readonly description: string = "USB";
  private readonly lib: HostCore;
  private readonly nodePort: SerialPortLike;

  constructor(lib: HostCore, port: SerialPortLike, options: SerialOpenOptions = {}) {
    super(port, { name: options.name ?? "node", timeoutMs: options.timeoutMs ?? 5000 });
    this.lib = lib;
    this.nodePort = port;
  }

  override async open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    const info = this.nodePort.getInfo?.() ?? {};
    if (info.bluetoothServiceClassId !== undefined) throw new Error("not opened: a Bluetooth serial port is not a node's");
    let probe: ProbeRun | null = null;
    let probing = true;
    let lostFirst: string | null = null;
    await super.open(
      (bytes) => {
        if (probing) probe?.receive(bytes);
        else onBytes(bytes);
      },
      (reason) => {
        if (!probing) onLost(reason);
        else if (probe) probe.lost(reason);
        else lostFirst = reason;
      },
    );
    try {
      if (lostFirst !== null) throw new Error(`the port went: ${lostFirst}`);
      probe = startProbe(this.lib, (bytes) => this.write(bytes), {
        usb: { vendorId: info.usbVendorId, productId: info.usbProductId },
      });
      const why = notANode(await probe.result);
      if (why !== null) throw new Error(why);
    } catch (e) {
      await this.close();
      throw new Error(`not opened: ${e instanceof Error ? e.message : String(e)}`, { cause: e });
    } finally {
      probing = false;
    }
  }

  protected override openOptions(): SerialOpenSettings {
    return DOCK_SERIAL_OPTIONS;
  }

  protected override signals(): SerialSignals {
    return { dataTerminalReady: true, requestToSend: true };
  }
}

/**
 * A Verisense's USB ids: its application, and its bootloader (v3), which takes only a firmware update.
 * One running NeuroLynQ's node firmware keeps the application's (`NODE_USB_IDS`), and answers nothing
 * a Verisense is asked.
 */
export const VERISENSE_USB_IDS = {
  APPLICATION: { usbVendorId: 0x1915, usbProductId: 0x520f },
  BOOTLOADER: { usbVendorId: 0x1915, usbProductId: 0x521f },
} as const;

/** For `requestPort`: a Verisense's application. */
export const VERISENSE_SERIAL_REQUEST_OPTIONS = { filters: [VERISENSE_USB_IDS.APPLICATION] } as const;

/** Opens the browser's chooser for a Verisense's USB port (`VERISENSE_SERIAL_REQUEST_OPTIONS`). Call it
 * from a click. */
export function requestVerisensePort(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike> {
  if (!serial) return Promise.reject(new Error("this browser has no Web Serial: use Chrome or Edge"));
  return serial.requestPort(VERISENSE_SERIAL_REQUEST_OPTIONS);
}

/** For `requestPort`: a Verisense in its bootloader, version 3, which alone updates over USB. */
export const VERISENSE_BOOTLOADER_SERIAL_REQUEST_OPTIONS = { filters: [VERISENSE_USB_IDS.BOOTLOADER] } as const;

/** Opens the browser's chooser for the USB port of a Verisense in its bootloader, for a
 * `VerisenseBootloaderUsbLink`: another port than its application's, there about 2 s after the unit was
 * asked for DFU mode. Call it from a click. */
export function requestVerisenseBootloaderPort(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike> {
  if (!serial) return Promise.reject(new Error("this browser has no Web Serial: use Chrome or Edge"));
  return serial.requestPort(VERISENSE_BOOTLOADER_SERIAL_REQUEST_OPTIONS);
}

/** Whether `port` has these USB ids. */
function hasUsbIds(port: SerialPortLike, ids: { readonly usbVendorId: number; readonly usbProductId: number }): boolean {
  const info = port.getInfo?.() ?? {};
  return info.usbVendorId === ids.usbVendorId && info.usbProductId === ids.usbProductId;
}

/** The Verisense ports this page is already allowed to open. */
export async function allowedVerisensePorts(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike[]> {
  if (!serial?.getPorts) return [];
  return (await serial.getPorts()).filter((p) => hasUsbIds(p, VERISENSE_USB_IDS.APPLICATION));
}

/** The ports of Verisenses in their bootloader that this page is already allowed to open. */
export async function allowedVerisenseBootloaderPorts(
  serial: SerialLike | undefined = (globalThis.navigator as { serial?: SerialLike } | undefined)?.serial,
): Promise<SerialPortLike[]> {
  if (!serial?.getPorts) return [];
  return (await serial.getPorts()).filter((p) => hasUsbIds(p, VERISENSE_USB_IDS.BOOTLOADER));
}

/** Why `port` is not a Verisense's application, or null if it is. */
function notAVerisensePort(port: SerialPortLike): string | null {
  if (hasUsbIds(port, VERISENSE_USB_IDS.APPLICATION)) return null;
  if (hasUsbIds(port, VERISENSE_USB_IDS.BOOTLOADER)) {
    return "USB 1915:521F is a Verisense in its bootloader, which takes only a firmware update";
  }
  return "the port is not a Verisense's (USB 1915:520F)";
}

/**
 * A Verisense's USB port, as a `Link` for `VerisenseConnection` (bindings/HOST.md, a Verisense's link):
 * a CDC-ACM port, which ignores the rate, with DTR asserted, which is how the device knows the port is
 * open. It refuses, unopened, a port that is not a Verisense's application.
 */
export class VerisenseUsbLink extends SerialLink {
  override readonly description: string = "USB";
  private readonly refusal: string | null;

  constructor(port: SerialPortLike, options: SerialOpenOptions = {}) {
    super(port, { name: options.name ?? "Verisense", timeoutMs: options.timeoutMs ?? 5000 });
    this.refusal = notAVerisensePort(port);
  }

  override open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (this.refusal !== null) return Promise.reject(new Error(`not opened: ${this.refusal}`));
    return super.open(onBytes, onLost);
  }

  protected override openOptions(): SerialOpenSettings {
    return DOCK_SERIAL_OPTIONS;
  }
}

/** The USB port of a Verisense in its bootloader, for one attempt of `updateVerisenseFirmware`: a
 * CDC-ACM port, DTR asserted. It refuses, unopened, a port that is not one. */
export class VerisenseBootloaderUsbLink extends SerialLink {
  override readonly description: string = "USB";
  private readonly isBootloader: boolean;

  constructor(port: SerialPortLike, options: SerialOpenOptions = {}) {
    super(port, { name: options.name ?? "Verisense bootloader", timeoutMs: options.timeoutMs ?? 5000 });
    this.isBootloader = hasUsbIds(port, VERISENSE_USB_IDS.BOOTLOADER);
  }

  override open(onBytes: (bytes: Uint8Array) => void, onLost: (reason: string) => void): Promise<void> {
    if (!this.isBootloader) {
      return Promise.reject(new Error("not opened: the port is not a Verisense's in its bootloader (USB 1915:521F)"));
    }
    return super.open(onBytes, onLost);
  }

  protected override openOptions(): SerialOpenSettings {
    return DOCK_SERIAL_OPTIONS;
  }
}
