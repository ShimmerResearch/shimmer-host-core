/**
 * The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
 * device model behind it, from the shimmer-host-core library: the one implementation every
 * platform uses. This is what every platform shares; the engine and the links are the platform's.
 *
 *     import { loadWasm } from "@shimmerresearch/host-core/wasm";   // or new LogAndStream(core)
 *     const lib = await loadWasm(fetch("shimmer_host_core.wasm"));
 *     const p = lib.protocol();
 *     let out = p.connect();                 // once the link is open
 *     out = p.receive(notification);         // every chunk of bytes from the device
 *     out = p.tick();                        // when p.nextDeadline is due
 *     // out.writes: send each to the device, in order; out.events: states, samples, errors
 *
 * The engine is a `Core`: in a browser or Node, `WasmCore`, the core built as WebAssembly, from the
 * package's `/wasm`. The transport is the host's. `ShimmerSession` drives the protocol over a `Link`,
 * as bindings/HOST.md defines a link: the web's are `BleLink` (Web Bluetooth) and `SerialLink` (Web
 * Serial, for Bluetooth Classic), from the package's `/web`; `TraceSensor` answers from a recorded
 * session. `ReconnectingSession` keeps one device connected across lost links, a new session on a
 * new link each time, timed by the library's `Reconnector` (C ABI 33), and puts back the stream as
 * `planStreamResume` says. The files the same firmware logs to its SD card are read by `SdDataFile`, as Consensys
 * imports them; a file it does not read (one logged with SD sync, for one) throws `SdDataFileError`.
 * A logging session's files are read as one recording by `SdSession`. The factory test's report is
 * read test by test by `LogAndStream.parseFactoryTestReport`. The files the firmware writes beside
 * a data file (the event file, the audio WAV and fingerprint) are read by
 * `LogAndStream.parseEventFile`, `parseAudioWavHeader` and `parseAudioFingerprintFile`.
 * A device's configuration is edited with `Configuration`, as the Java driver changes it: a
 * connected device's from `LogAndStreamProtocol.editConfiguration()`, then written with
 * `writeConfiguration`.
 *
 * A Shimmer3R's USB-C port, and a Shimmer3 in its dock, speak the dock protocol: `DockProtocol`
 * (`LogAndStream.dock()`), which `DockSession` drives over a serial port's link (`UsbSerialLink`,
 * from the package's `/web`, in a browser). A multi-slot dock, a Base6 or a Base15, has a command
 * port of its own: `SmartDockProtocol` (`LogAndStream.smartDock()`, run by `SmartDockSession`)
 * selects a slot, whose Shimmer is then a `DockSession`'s on the base's other port.
 *
 * NeuroLynQ's Span, the USB dongle that polls its nodes over an 802.15.4 radio, speaks the dock
 * protocol's frames on its own port: `SpanProtocol` (`LogAndStream.span()`) reads and writes its
 * radio settings, scans the band, and sends the nodes their commands, reading their answers.
 * `SpanSession` runs one over a link (`SpanSerialLink`, from the package's `/web`, in a browser).
 * A node over its own link, a ShimmerGQ in its dock or a Verisense node over USB, speaks the same
 * frames: `NodeProtocol` (`LogAndStream.node()`), run by `NodeSession` over a `NodeSerialLink`.
 *
 * A Verisense NeuroLynQ node logs its sessions as the files a ShimmerGQ writes to its SD card:
 * `LogAndStream.checkGqFile` checks one from its bytes and `nodeRecords` reads a node's records;
 * `planNodeBackup` lays a node's download out in NeuroLynQ's Backup tree, `verifyNodeBackupFile`
 * checks each file before it is published there, and `nodeStorageRefusal` says why a node's storage
 * cannot be downloaded in the state it is in.
 *
 * A trial's plan is the library's too (C ABI 42): `LogAndStream.neurolynqPlanner` gives each node its
 * slot, surveys the band (`SpectrumAccumulator`), ranks the channels and deals the nodes across the
 * Spans; and `probePort` says what is at the other end of a port (a Span, a node, a Verisense, its
 * bootloader) before anything else speaks to it, never sending `$` to a Verisense first.
 *
 * A Verisense speaks its own protocol over BLE: `VerisenseMessages` builds its requests, joins the
 * messages it sends from its notifications, and reads their payloads as named fields;
 * `VerisenseOperationalConfig` edits its operational configuration. Its data is decoded into
 * `VerisenseDataBlock`s of samples: streamed, by `VerisenseDataStream`; logged, in the files
 * `LogAndStream.readVerisenseFile` reads. `VerisenseSession` runs one on a link, and
 * `VerisenseUtilities` (`LogAndStream.verisenseUtilities`) does what a host does around one: its
 * advertised name, its pairing PIN, the names of the files it syncs.
 */

export { ABI_VERSION, type Core, type Handle } from "./core.ts";
export { LogAndStream } from "./library.ts";
export { Configuration } from "./configuration.ts";
export { LogAndStreamProtocol } from "./protocol.ts";
export { DockProtocol, EXPANSION_BOARD_MEMORY_SIZE, NAME_RECORD_OFFSET, NAME_RECORD_SIZE } from "./dock.ts";
export { DockSession, type DockSessionHandlers } from "./dockSession.ts";
export { SETTLE_WITHOUT_SD_CARD_MS, SETTLE_WITH_SD_CARD_MS, SmartDockProtocol } from "./smartDock.ts";
export { SmartDockSession, type SmartDockSessionHandlers } from "./smartDockSession.ts";
export {
  SPAN_DEFAULT_HIGHEST_ADDRESS,
  SPAN_DEFAULT_WINDOW_TICKS,
  SPAN_REPLY_TIMEOUT_MS,
  SPAN_RETRIES,
  SpanProtocol,
  SpanTest,
} from "./span.ts";
export { SpanSession, type SpanFrameEvent, type SpanReply, type SpanSessionHandlers } from "./spanSession.ts";
export {
  NODE_INFOMEM,
  NODE_INFOMEM_CHUNK,
  NODE_INFOMEM_SIZE,
  NODE_REPLY_TIMEOUT_MS,
  NodeProtocol,
  type NodeBoard,
} from "./node.ts";
export {
  NodeSession,
  type NodeDownloadedFile,
  type NodeListedSession,
  type NodeReply,
  type NodeSessionHandlers,
} from "./nodeSession.ts";
export {
  ChannelMetric,
  NeuroLynqPlanner,
  PAIRING_DEFAULTS,
  SPECTRUM_SURVEY_DEFAULTS,
  SpectrumAccumulator,
  UnpairedReason,
  type ChannelSelectionOptions,
  type ChannelSurveyEntry,
  type PairedNode,
  type PairingOptions,
  type PairingPlan,
  type PlannedSpan,
  type SlotFit,
  type SlotObservation,
  type SpanInTrial,
  type Spectrum,
  type TrialPlan,
  type UnpairedNode,
} from "./neurolynqPlan.ts";
export {
  PROBE_TIMEOUT_MS,
  PROBE_WRITE_MS,
  PortProbeRole,
  UsbPortKind,
  isNordicVid,
  isShimmerBridge,
  isVerisenseDfu,
  probePort,
  usbHintOf,
  usbPortKind,
  type ProbeOptions,
  type ProbeResult,
  type ProbeRole,
  type ProbeStep,
  type UsbHint,
} from "./neurolynqProbe.ts";
export { SdDataFile, SdDataFileError } from "./sdDataFile.ts";
export { SdSession } from "./sdSession.ts";
export {
  type FactoryTestReport,
  type FactoryTestReportFailure,
  type FactoryTestReportTest,
} from "./factoryTestReport.ts";
export { type FileRecord, type FileRecords } from "./fileRecords.ts";
export {
  GQ_FILE,
  GQ_RECORD,
  NodeStorageError,
  backupStamp,
  type CheckGqFileOptions,
  type GqBlockLayout,
  type GqFileCheck,
  type GqFileHeader,
  type NodeBackupFile,
  type NodeBackupFileEntry,
  type NodeBackupPlan,
  type NodeBackupSession,
  type NodeRecord,
} from "./neurolynqFiles.ts";
export { If820Update, type ModuleUpdateResult, type UpdateService, type UpdateStep } from "./if820Update.ts";
export {
  DEFAULT_RECONNECT_POLICY,
  Reconnector,
  planStreamResume,
  type ActivityAtDrop,
  type ReconnectAbandonReason,
  type ReconnectAction,
  type ReconnectOutcome,
  type ReconnectPolicy,
  type StatusAfter,
  type StreamResume,
} from "./reconnect.ts";
export { startAutoReconnect, type AutoReconnect, type AutoReconnectOptions, type AutoReconnectResult } from "./autoReconnect.ts";
export {
  ReconnectingSession,
  type LinkFactory,
  type ReconnectClock,
  type Reconnected,
  type ReconnectingSessionOptions,
} from "./reconnectingSession.ts";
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
  ShimmerSession,
  type CommandResult,
  type ConfigurationResult,
  type DataRateResult,
  type LoggingResult,
  type FactoryTestOptions,
  type ModuleUpdateOptions,
  type SessionHandlers,
  type SessionOptions,
} from "./session.ts";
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
  VerisenseDataStream,
  VerisenseMessages,
  VerisenseOperationalConfig,
  VerisensePayloadKind,
  VerisenseRequest,
  type VerisenseBoard,
  type VerisenseDataBlock,
  type VerisenseDataChannel,
  type VerisenseDataFile,
  type VerisenseFields,
  type VerisenseFilePayload,
  type VerisensePayload,
  type VerisenseReceived,
} from "./verisense.ts";
export {
  VERISENSE_CONNECT_RETRIES,
  VERISENSE_PAYLOAD_CRC_CHECK_MOST,
  VERISENSE_REPORT_QUIET_MIN_MS,
  VERISENSE_REPORT_QUIET_MS,
  VerisenseCause,
  VerisenseConnectRetry,
  VerisenseDebugCommand,
  VerisenseOperation,
  VerisensePpgLedTestFailure,
  VerisenseSession,
  VerisenseSessionRequest,
  verisenseDebugCommandName,
  verisenseOperationName,
  verisensePpgLedTestFailureName,
  type VerisenseRetry,
  type VerisenseSessionEvent,
  type VerisenseSessionOutput,
  type VerisenseWrite,
} from "./verisenseSession.ts";
export { VerisenseUtilities, type VerisenseAdvertisedName } from "./verisenseUtilities.ts";
export {
  VERISENSE_DFU_ATTEMPTS,
  VERISENSE_DFU_BLE_PACKET_GAP_MS,
  VERISENSE_DFU_RETRY_DELAY_MS,
  VerisenseDfu,
  VerisenseDfuAttempts,
  type VerisenseDfuChannel,
  type VerisenseDfuOptions,
  type VerisenseDfuOutcome,
  type VerisenseDfuRetry,
  type VerisenseDfuStep,
  type VerisenseDfuTransport,
} from "./verisenseDfu.ts";
export {
  VerisenseCalibration,
  VerisenseCalibrationSensor,
  type VerisenseCalibrationBlock,
  type VerisenseCalibrationHeader,
  type VerisenseImuCalibration,
} from "./verisenseCalibration.ts";
export {
  BaseOutcome,
  BaseRequest,
  ButtonLogging,
  ButtonMode,
  CalibrationSource,
  DockOutcome,
  DockRequest,
  EventType,
  FactoryTestOutcome,
  FactoryTestVerdict,
  Format,
  NameField,
  SdCommand,
  SlotAccess,
  SPAN_BROADCAST,
  SpanOutcome,
  SpanRequest,
  NodeKind,
  NodeLed,
  NodeOutcome,
  NodeRequest,
  NodeStorageErase,
  NodeStorageFormat,
  nodeResultFrom,
  State,
  TimelineSource,
  monotonicMs,
  nameOf,
  wallMs,
  type ActiveSlot,
  type AudioStatus,
  type AudioSupport,
  type BaseResult,
  type BaseVersion,
  type Battery,
  type ButtonLoggingOption,
  type ButtonModeParts,
  type SrBoard,
  type Calibration,
  type CalibrationValues,
  type CalibrationWarning,
  type Channel,
  type DataRate,
  type DeviceIdentity,
  type MemoryRead,
  type RewrittenRange,
  type ExgMode,
  type RateRow,
  type DeviceStatus,
  type DockResult,
  type Event,
  type EventChannelStatus,
  type EventRecord,
  type EventStreamResult,
  type FactoryTestResult,
  type NameRecord,
  type Names,
  type NodeData,
  type NodeStatus,
  type RadioFrame,
  type SpanResult,
  type NodeResult,
  type NodeStorageFile,
  type NodeStorageInfo,
  type NodeStorageProgress,
  type NodeStorageSession,
  type NodeStorageWindow,
  type SpanSettings,
  type NamesResult,
  type Output,
  type SdCompanionKind,
  type SdEntry,
  type SdResult,
  type Setting,
  type SettingOption,
  type Timeline,
} from "./types.ts";
