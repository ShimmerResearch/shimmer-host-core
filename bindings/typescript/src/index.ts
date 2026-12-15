/**
 * The shimmer-host-core library: the one implementation of the protocols and device models of
 * Shimmer's product families, which every platform uses. This module is what more than one family
 * uses; each family's own is its module beside it, and the engine and the links are the platform's.
 *
 *     import { loadWasm } from "@shimmerresearch/host-core/wasm";   // or new HostCore(core)
 *     import { LogAndStreamProtocol } from "@shimmerresearch/host-core/logandstream";
 *     const lib = await loadWasm(fetch("shimmer_host_core.wasm"));
 *     const p = new LogAndStreamProtocol(lib);
 *     let out = p.connect();                 // once the link is open
 *     out = p.receive(notification);         // every chunk of bytes from the device
 *     out = p.tick();                        // when p.nextDeadline is due
 *     // out.writes: send each to the device, in order; out.events: states, samples, errors
 *
 * | Product | Module |
 * |---|---|
 * | Shimmer3, Shimmer3R, and their single docks | `@shimmerresearch/host-core/logandstream` |
 * | Consensys Base6 and Base15 | `@shimmerresearch/host-core/smartdock` |
 * | Verisense | `@shimmerresearch/host-core/verisense` |
 * | NeuroLynQ: the Span and its nodes | `@shimmerresearch/host-core/neurolynq` |
 * | A Shimmer3R's Bluetooth module (IF820) update | `@shimmerresearch/host-core/if820` |
 *
 * The library is a `HostCore`, over an engine, a `Core`: in a browser or Node, `WasmCore`, the core
 * built as WebAssembly, from the package's `/wasm`. Each family's objects are made from it. The
 * transport is the host's: a `Link`, as bindings/HOST.md defines a link. The web's are `BleLink`
 * (Web Bluetooth) and `SerialLink` (Web Serial, for Bluetooth Classic), from the package's `/web`;
 * `TraceSensor` answers from a recorded session. `GattLink` is a Shimmer's BLE link over any
 * platform's Bluetooth, and `tapLink` shows what crosses a link.
 *
 * What more than one family uses is here: the states and events every protocol gives (`State`,
 * `EventType`, `Event`, `Output`); the reconnect a host runs after a lost link, which the library
 * times (`Reconnector`, C ABI 33), and `startAutoReconnect`, which runs one over timers; the
 * factory test report and the file records the families' readers give; and the recorded sensor.
 */

export { ABI_VERSION, type Core, type Handle } from "./core.ts";
export { HostCore } from "./library.ts";
export {
  type FactoryTestReport,
  type FactoryTestReportFailure,
  type FactoryTestReportTest,
} from "./factoryTestReport.ts";
export { type FileRecord, type FileRecords } from "./fileRecords.ts";
export {
  DEFAULT_RECONNECT_POLICY,
  Reconnector,
  type ReconnectAbandonReason,
  type ReconnectAction,
  type ReconnectClock,
  type ReconnectOutcome,
  type ReconnectPolicy,
} from "./reconnect.ts";
export { startAutoReconnect, type AutoReconnect, type AutoReconnectOptions, type AutoReconnectResult } from "./autoReconnect.ts";
export {
  IF820_UPDATE_GATT,
  SHIMMER3R_GATT,
  SHIMMER3_GATT,
  SHIMMER_NAME_PREFIXES,
  UpdateChannelError,
  isShimmer,
  matchesShimmerName,
  shownShimmerName,
  type GattProfile,
  type Link,
  type UpdateChannel,
  type UpdateService,
} from "./link.ts";
export {
  RawByteLines,
  formatHexLine,
  tapLink,
  type LinkTapControl,
  type LinkTapOptions,
  type RawByteLinesOptions,
  type TapChunk,
  type TappedLink,
} from "./linkTap.ts";
export {
  GattLink,
  whenGattIdle,
  type GattCharacteristic,
  type GattDevice,
  type GattService,
  type OpenOptions,
} from "./gatt.ts";
export {
  RecordedSensor,
  TraceSensor,
  type HeldReplies,
  type RecordedProtocol,
  type RecordedSensorOptions,
  type RecordedUpdateOptions,
  type WriteMatch,
} from "./traceSensor.ts";
export {
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  State,
  monotonicMs,
  nameOf,
  wallMs,
  type BaseVersion,
  type Battery,
  type Event,
  type Output,
  type Setting,
  type SettingOption,
} from "./types.ts";
