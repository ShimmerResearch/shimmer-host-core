/**
 * Verisense: its own protocol over BLE, its data and its files. The package's `/verisense`.
 *
 *     const m = new VerisenseMessages(lib);   // lib: a HostCore
 *
 * `VerisenseMessages` builds a Verisense's requests, joins the messages it sends from its
 * notifications, and reads their payloads as named fields; `VerisenseOperationalConfig` edits its
 * operational configuration. Its data is decoded into `VerisenseDataBlock`s of samples: streamed,
 * by `VerisenseDataStream`; logged, in the files `readVerisenseFile` and `recoverVerisenseRtc`
 * read. `VerisenseConnection` connects to one over a `Link` and runs it, each request a promise;
 * `VerisenseSession` is the protocol under it, for a host with its own. `updateVerisenseFirmware`
 * updates its firmware over a link to its bootloader, which `enterVerisenseBootloader` restarts it in;
 * `VerisenseDfu` is one attempt at either, for a host with its own link. `VerisenseUtilities` does what a host does around one: its advertised name, its pairing PIN, the
 * names of the files it syncs. Its calibration blob is a `VerisenseCalibration`, and its factory
 * test report is read by `FactoryTestReport.parseVerisense`.
 */

export {
  VerisenseDataStream,
  VerisenseMessages,
  VerisenseOperationalConfig,
  VerisensePayloadKind,
  VerisenseRequest,
  readVerisenseFile,
  recoverVerisenseRtc,
  type VerisenseBoard,
  type VerisenseDataBlock,
  type VerisenseDataChannel,
  type VerisenseDataFile,
  type VerisenseFilePayload,
  type VerisensePayload,
  type VerisenseProductionConfigFields,
  type VerisenseReceived,
} from "./verisense/messages.ts";
export {
  VERISENSE_CONNECT_RETRIES,
  VERISENSE_PAYLOAD_CRC_CHECK_MOST,
  VERISENSE_REPORT_QUIET_MIN_MS,
  VERISENSE_REPORT_QUIET_MS,
  VERISENSE_THROUGHPUT_MAX_DURATION_MS,
  VerisenseCause,
  VerisenseConnectRetry,
  VerisenseDebugCommand,
  VerisenseHardwareTest,
  VerisenseLink,
  VerisenseOperation,
  VerisensePpgLedTestFailure,
  VerisenseQuery,
  VerisenseSession,
  VerisenseSessionRequest,
  verisenseDebugCommandName,
  verisenseHardwareTestName,
  verisenseOperationName,
  verisensePpgLedTestFailureName,
  verisenseQueryName,
  type VerisenseRetry,
  type VerisenseSessionEvent,
  type VerisenseSessionOutput,
  type VerisenseWrite,
} from "./verisense/session.ts";
export {
  VERISENSE_PAIRING_MS,
  VerisenseConnection,
  type VerisenseConnectionHandlers,
  type VerisenseConnectionOptions,
  type VerisenseConnectionRetry,
  type VerisenseQueryReply,
  type VerisenseReady,
  type VerisenseReply,
} from "./verisense/connection.ts";
export {
  VERISENSE_BOOTLOADER_GATT,
  VERISENSE_BOOTLOADER_NAME_PREFIXES,
  VERISENSE_BUTTONLESS_GATT,
  VERISENSE_DFU_SERVICE,
  VERISENSE_GATT,
  VERISENSE_NAME_PREFIX,
} from "./verisense/gatt.ts";
export { VerisenseUtilities, type VerisenseAdvertisedName } from "./verisense/utilities.ts";
export {
  VERISENSE_DFU_ATTEMPTS,
  VERISENSE_DFU_BLE_PACKET_GAP_MS,
  VERISENSE_DFU_RETRY_DELAY_MS,
  VerisenseDfu,
  VerisenseDfuAttempts,
  verisenseUsbDfuRefused,
  type VerisenseDfuChannel,
  type VerisenseDfuOptions,
  type VerisenseDfuOutcome,
  type VerisenseDfuRetry,
  type VerisenseDfuStep,
  type VerisenseDfuTransport,
} from "./verisense/dfu.ts";
export {
  enterVerisenseBootloader,
  updateVerisenseFirmware,
  verisensePackageRefusal,
  type VerisenseBootloaderEntryOptions,
  type VerisenseBootloaderLink,
  type VerisenseFirmwarePackage,
  type VerisenseFirmwareUpdateOptions,
} from "./verisense/update.ts";
export {
  VerisenseCalibration,
  VerisenseCalibrationSensor,
  parseVerisenseCalibration,
  seedVerisenseCalibration,
  verisenseCalibrationCrc,
  verisenseCalibrationSensors,
  verisenseFirmwareHasCalibration,
  type VerisenseCalibrationBlock,
  type VerisenseCalibrationHeader,
  type VerisenseImuCalibration,
} from "./verisense/calibration.ts";
