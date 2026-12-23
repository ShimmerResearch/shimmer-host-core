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
 * transport is the host's: a `Link`, as bindings/HOST.md defines a link, with its module update
 * channel (`UpdateChannel`). The web's are `BleLink` (Web Bluetooth) and `SerialLink` (Web Serial,
 * for Bluetooth Classic), from the package's `/web`; `GattLink`, from the package's `/gatt`, is a
 * Shimmer3's or Shimmer3R's BLE link over any platform's Bluetooth; `TraceSensor` answers from a
 * recorded session, and `tapLink` shows what crosses a link.
 *
 * What more than one family uses is here, and it names no family's type: the states and events
 * every protocol gives (`State`, `EventType`, `Event`, `Output`), whose own values each family
 * reads from an event (`DeviceStatus.of(event)`, from `/logandstream`); the reconnect a host runs
 * after a lost link, which the library times (`Reconnector`, C ABI 33), and `startAutoReconnect`,
 * which runs one over timers; the drift of a device's clock against the host's, which the library
 * fits (`ClockDriftMonitor`, C ABI 50); the factory test report (`FactoryTestReport.parse`) and
 * the files the firmware writes beside a data file (`FileRecords`), read into records of named
 * fields (`FieldRecord`); and the recorded sensor.
 */

export { ABI_VERSION, type Core, type Handle } from "./core.ts";
export { HostCore } from "./library.ts";
export { FactoryTestReport, type FactoryTestReportFailure, type FactoryTestReportTest } from "./factoryTestReport.ts";
export { FileRecords } from "./fileRecords.ts";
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
export { ClockDriftEventKind, ClockDriftMonitor, type ClockDriftEvent, type ClockDriftReading } from "./clockDrift.ts";
export { UpdateChannelError, type Link, type UpdateChannel } from "./link.ts";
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
  type Battery,
  type Event,
  type FieldRecord,
  type Output,
  type Setting,
  type SettingOption,
} from "./types.ts";
