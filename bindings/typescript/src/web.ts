/**
 * The links a browser has, as bindings/HOST.md defines a link: a Shimmer over Web Bluetooth
 * (`BleLink`, with its Bluetooth module's update channel) and over Web Serial, for Bluetooth Classic
 * (`SerialLink`). The package's `/web`, apart from what every platform shares.
 *
 *     import { ShimmerSession } from "@shimmerresearch/logandstream";
 *     import { BleLink, requestShimmer } from "@shimmerresearch/logandstream/web";
 *     const session = new ShimmerSession(lib, new BleLink(await requestShimmer()));
 */

export {
  SHIMMER_REQUEST_OPTIONS,
  BleLink,
  requestShimmer,
  whenModuleUpdateIdle,
  type BleDevice,
  type OpenOptions,
} from "./ble.ts";
export {
  SERIAL_PORT_PROFILE,
  SHIMMER_SERIAL_REQUEST_OPTIONS,
  SerialLink,
  allowedSerialPorts,
  requestSerialPort,
  type SerialOpenOptions,
  type SerialPortLike,
} from "./serial.ts";
