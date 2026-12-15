/**
 * LogAndStream: a Shimmer3 or Shimmer3R, over Bluetooth or in its dock, as every LogAndStream
 * release speaks to a host. The package's `/logandstream`; what every family shares is the
 * package's own.
 *
 *     const p = new LogAndStreamProtocol(lib);       // lib: a HostCore
 *     const session = new ShimmerSession(lib, link); // the protocol, driven over a Link
 *
 * `ShimmerSession` drives the protocol over a `Link`; `ReconnectingSession` keeps one device
 * connected across lost links, a new session on a new link each time, timed by the library's
 * `Reconnector`, and puts back the stream as `planStreamResume` says. A device's configuration is
 * edited with `Configuration`, as the Java driver changes it: a connected device's from
 * `LogAndStreamProtocol.editConfiguration()`, other bytes' with `Configuration.fromBytes()`.
 *
 * A Shimmer3R's USB-C port, and a Shimmer3 in its dock, speak the dock protocol: `DockProtocol`,
 * which `DockSession` drives over a serial port's link (`UsbSerialLink`, from the package's `/web`,
 * in a browser).
 *
 * The files the firmware logs to its SD card are read by `SdDataFile`, as Consensys imports them;
 * a file it does not read (one logged with SD sync, for one) throws `SdDataFileError`. A logging
 * session's files are read as one recording by `SdSession`, after `chooseSessionFiles`. The files
 * the firmware writes beside a data file (the event file, the audio WAV and fingerprint) are read
 * by `parseEventFile`, `parseAudioWavHeader` and `parseAudioFingerprintFile`. The factory test's
 * report is read test by test by `parseFactoryTestReport`.
 */

export { LogAndStreamProtocol } from "./logandstream/protocol.ts";
export {
  Configuration,
  audioModeRecordsSpeech,
  buttonLoggingOptions,
  canRecordPressesWith,
  joinButtonMode,
  splitButtonMode,
  withPressRecording,
} from "./logandstream/configuration.ts";
export { DockProtocol, EXPANSION_BOARD_MEMORY_SIZE, NAME_RECORD_OFFSET, NAME_RECORD_SIZE } from "./logandstream/dock.ts";
export { DockSession, type DockSessionHandlers } from "./logandstream/dockSession.ts";
export { srBoards } from "./logandstream/expansionBoard.ts";
export { parseFactoryTestReport } from "./logandstream/factoryTestReport.ts";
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
} from "./logandstream/session.ts";
export {
  ReconnectingSession,
  type LinkFactory,
  type Reconnected,
  type ReconnectingSessionOptions,
} from "./logandstream/reconnectingSession.ts";
export { planStreamResume, type ActivityAtDrop, type StatusAfter, type StreamResume } from "./logandstream/streamResume.ts";
export { SdDataFile, SdDataFileError } from "./logandstream/sdDataFile.ts";
export { SdSession, chooseSessionFiles } from "./logandstream/sdSession.ts";
export {
  parseAudioFingerprintFile,
  parseAudioWavHeader,
  parseEventFile,
  sdCompanionKinds,
} from "./logandstream/sdCompanions.ts";
export {
  ButtonLogging,
  ButtonMode,
  CalibrationSource,
  DockOutcome,
  DockRequest,
  Format,
  NameField,
  SdCommand,
  TimelineSource,
  type AudioStatus,
  type AudioSupport,
  type ButtonLoggingOption,
  type ButtonModeParts,
  type Calibration,
  type CalibrationValues,
  type CalibrationWarning,
  type Channel,
  type DataRate,
  type DeviceIdentity,
  type DeviceStatus,
  type DockResult,
  type EventChannelStatus,
  type EventRecord,
  type EventStreamResult,
  type ExgMode,
  type FactoryTestResult,
  type MemoryRead,
  type NameRecord,
  type Names,
  type NamesResult,
  type RateRow,
  type RewrittenRange,
  type SdCompanionKind,
  type SdEntry,
  type SdResult,
  type SrBoard,
  type Timeline,
} from "./logandstream/types.ts";
