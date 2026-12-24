/**
 * The links a browser has, as bindings/HOST.md defines a link: a Shimmer over Web Bluetooth
 * (`BleLink`, with its Bluetooth module's update channel) and over Web Serial, for Bluetooth
 * Classic (`SerialLink`) and for the dock protocol over USB (`UsbSerialLink`, a Shimmer3R's USB-C
 * port or a dock's, or a base's two ports, `requestSmartDockPort`), a NeuroLynQ Span's port
 * (`SpanSerialLink`, `requestSpanPort`), and a Verisense over either (`VerisenseBleLink`,
 * `requestVerisense`; `VerisenseUsbLink`, `requestVerisensePort`). The package's `/web`, apart from
 * what every platform shares.
 *
 *     import { ShimmerSession } from "@shimmerresearch/host-core";
 *     import { BleLink, requestShimmer } from "@shimmerresearch/host-core/web";
 *     const session = new ShimmerSession(lib, new BleLink(await requestShimmer()));
 */

export {
  SHIMMER_REQUEST_OPTIONS,
  VERISENSE_REQUEST_OPTIONS,
  BleLink,
  VerisenseBleLink,
  bleLinkFactory,
  requestShimmer,
  requestVerisense,
  whenModuleUpdateIdle,
  type BleDevice,
  type OpenOptions,
} from "./ble.ts";
export {
  DOCK_SERIAL_OPTIONS,
  FTDI_USB_VENDOR_ID,
  NODE_SERIAL_REQUEST_OPTIONS,
  NODE_USB_IDS,
  NodeSerialLink,
  SERIAL_PORT_PROFILE,
  SHIMMER_SERIAL_REQUEST_OPTIONS,
  SMARTDOCK_SERIAL_REQUEST_OPTIONS,
  SPAN_SERIAL_OPTIONS,
  SPAN_SERIAL_REQUEST_OPTIONS,
  SPAN_USB_IDS,
  SerialLink,
  SpanSerialLink,
  UsbSerialLink,
  VERISENSE_SERIAL_REQUEST_OPTIONS,
  VERISENSE_USB_IDS,
  VerisenseUsbLink,
  allowedSerialPorts,
  allowedSpanPorts,
  allowedUsbSerialPorts,
  allowedVerisensePorts,
  dockDataTerminalReady,
  notASpanPort,
  requestNodePort,
  requestSerialPort,
  requestSmartDockPort,
  requestSpanPort,
  requestUsbSerialPort,
  requestVerisensePort,
  type SerialOpenOptions,
  type SerialOpenSettings,
  type SerialPortLike,
  type SerialSignals,
  type UsbSerialOpenOptions,
} from "./serial.ts";
