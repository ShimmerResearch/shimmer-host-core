import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// What a `VerisenseSession` request was, in a VERISENSE_RESULT (SHIMMER_VERISENSE_SESSION_*).
public enum VerisenseSessionRequest: Int32, CaseIterable, Sendable {
    case startStreaming = 0
    case stopStreaming = 1
    case writeOperationalConfig = 2
}

/// Why a `VerisenseSession` failed: its ERROR's value (SHIMMER_VERISENSE_CAUSE_*), and what a
/// `VerisenseConnectRetry` weighs.
public enum VerisenseCause: Int32, CaseIterable, Sendable {
    /// A reply did not come in its time.
    case timeout = 0
    case linkLost = 1
    /// A reply of another property than the request's.
    case unexpectedReply = 2
    /// An answer the session cannot go on from.
    case refused = 3
}

/// A write a `VerisenseSession` asks for: with response (a stream's stop, and the algorithm hub's
/// firmware, acknowledged at the ATT layer) or without.
public struct VerisenseWrite: Equatable, Sendable {
    public var bytes: Data
    public var withResponse: Bool

    public init(bytes: Data, withResponse: Bool) {
        self.bytes = bytes
        self.withResponse = withResponse
    }
}

/// How a `VerisenseSession` request ended: VERISENSE_RESULT's.
public struct VerisenseSessionResult: Equatable, Sendable {
    public var request: VerisenseSessionRequest
    public var complete: Bool
    public var message: String
}

/// How the logged data's transfer ended: VERISENSE_SYNC_RESULT's.
public struct VerisenseSyncResult: Equatable, Sendable {
    public var complete: Bool
    /// The data responses handed over.
    public var payloads: Int
    public var message: String
}

extension Event {
    /// VERISENSE_RESULT's.
    public var verisenseResult: VerisenseSessionResult? {
        guard type == .verisenseResult, values.count >= 2,
            let request = VerisenseSessionRequest(rawValue: Int32(values[0]))
        else { return nil }
        return VerisenseSessionResult(request: request, complete: values[1] == 1, message: message ?? "")
    }

    /// VERISENSE_SYNC_RESULT's.
    public var verisenseSyncResult: VerisenseSyncResult? {
        guard type == .verisenseSyncResult, values.count >= 2 else { return nil }
        return VerisenseSyncResult(complete: values[0] == 1, payloads: Int(values[1]), message: message ?? "")
    }

    /// VERISENSE_SYNC_DATA's: the data response's index (its payload is `packet`).
    public var verisenseSyncIndex: Int? {
        type == .verisenseSyncData ? values.first.map { Int($0) } : nil
    }

    /// A Verisense session's ERROR's cause.
    public var verisenseCause: VerisenseCause? {
        type == .error ? values.first.flatMap { VerisenseCause(rawValue: Int32($0)) } : nil
    }
}

// MARK: - The session's operations (C ABI 23)

/// An operation a `VerisenseSession` runs from READY, in a VERISENSE_OPERATION_RESULT
/// (SHIMMER_VERISENSE_OPERATION_*).
public enum VerisenseOperation: Int32, CaseIterable, Sendable {
    case readCalibration = 0
    case writeCalibration = 1
    /// The MAX86xxx PPG LED test started: its LEDs lit.
    case startPpgLedTest = 2
    /// The MAX86xxx PPG LED test stopped: its LEDs off.
    case stopPpgLedTest = 3
    /// A debug command: the result's `command` says which.
    case debugCommand = 4
    case factoryTestReport = 5
    /// C ABI 53, as those below.
    case writeProductionConfig = 6
    /// A single hardware test, complete if it passed: the result's `test` says which.
    case hardwareTest = 7
    case enterDfuMode = 8
    case throughputTest = 9
    case uploadHubFirmware = 10

    /// The library's name for it: `read_calibration`, ...
    public var name: String {
        switch self {
        case .readCalibration: "read_calibration"
        case .writeCalibration: "write_calibration"
        case .startPpgLedTest: "start_ppg_led_test"
        case .stopPpgLedTest: "stop_ppg_led_test"
        case .debugCommand: "debug_command"
        case .factoryTestReport: "factory_test_report"
        case .writeProductionConfig: "write_production_config"
        case .hardwareTest: "hardware_test"
        case .enterDfuMode: "enter_dfu_mode"
        case .throughputTest: "throughput_test"
        case .uploadHubFirmware: "upload_hub_firmware"
        }
    }
}

/// A debug command `VerisenseSession.debugCommand` sends (SHIMMER_VERISENSE_DEBUG_*): its code is
/// the firmware's own debug mode, which the request carries after its header and length.
public enum VerisenseDebugCommand: Int32, CaseIterable, Sendable {
    /// The flash lookup table's erase: refused by the firmware, whose handler is disabled.
    case eraseFlashLookupTable = 0x02
    /// Refused by the firmware, whose handler is disabled: `eraseLoggedData` is the erase it runs.
    case eraseLongTermFlash = 0x04
    /// Refused by the firmware, which has no handler for it.
    case eraseShortTermFlash1 = 0x05
    /// Refused by the firmware, which has no handler for it.
    case eraseShortTermFlash2 = 0x06
    /// Erases the operational configuration: the device records nothing until one is written (C ABI
    /// 53).
    case eraseOperationalConfig = 0x07
    /// Erases the production configuration: the device has no ID, board version, Bluetooth name or
    /// passkey until one is written (`VerisenseSession.writeProductionConfig`). It resets when the
    /// link next closes (C ABI 53).
    case eraseProductionConfig = 0x08
    /// Erases the pending events: what the device has news of (C ABI 53).
    case clearPendingEvents = 0x09
    /// Erases all the logged data, for good. ACKed once it is done, waited for 60 s (C ABI 53).
    case eraseLoggedData = 0x0A
    /// Erases all the logged data, and is answered with the test lookup table; only firmware built
    /// with the table runs it.
    case loadTestLookupTable = 0x0C
    /// The status LED at `arg0` lit, the others off; 0xFF all off.
    case ledTest = 0x0D
    /// Answered with the bank indexes whose payload fails its CRC (`Event.payloadCrcErrors`), waited for
    /// 5 minutes: the device reads every logged payload back first.
    case checkPayloadCrcErrors = 0x0F
    /// Runs once the link closes.
    case powerProfiler = 0x11
    /// ACKed at once; the device resets when the link next closes.
    case systemReset = 0x13
    /// `arg0` loops of its stages, each `arg1` ms long.
    case icPowerConsumptionTest = 0x14
    /// Every BLE bond deleted: every bonded host must pair again.
    case deleteAllBonds = 0x15
    /// Takes the block of the logged data's flash that holds bank `arg0` (0 to 65535) out of use, for
    /// good, and erases what is logged in it (C ABI 53): for a block that reads back wrongly. Refused
    /// for a bank the flash does not have.
    case retireFlashBlock = 0x19

    /// The library's name for it: `led_test`, ...
    public var name: String {
        switch self {
        case .eraseFlashLookupTable: "erase_flash_lookup_table"
        case .eraseLongTermFlash: "erase_long_term_flash"
        case .eraseShortTermFlash1: "erase_short_term_flash_1"
        case .eraseShortTermFlash2: "erase_short_term_flash_2"
        case .eraseOperationalConfig: "erase_operational_config"
        case .eraseProductionConfig: "erase_production_config"
        case .clearPendingEvents: "clear_pending_events"
        case .eraseLoggedData: "erase_logged_data"
        case .loadTestLookupTable: "load_test_lookup_table"
        case .ledTest: "led_test"
        case .checkPayloadCrcErrors: "check_payload_crc_errors"
        case .powerProfiler: "power_profiler"
        case .systemReset: "system_reset"
        case .icPowerConsumptionTest: "ic_power_consumption_test"
        case .deleteAllBonds: "delete_all_bonds"
        case .retireFlashBlock: "retire_flash_block"
        }
    }
}

/// The link a `VerisenseSession` runs over, for the operations whose meaning or limits are the
/// link's own (SHIMMER_VERISENSE_LINK_*, C ABI 53).
public enum VerisenseLink: Int32, CaseIterable, Sendable {
    case ble = 0
    case usb = 1
}

/// One of the firmware's single hardware tests, which `VerisenseSession.runHardwareTest` runs
/// (SHIMMER_VERISENSE_HARDWARE_TEST_*, C ABI 53): its code is the firmware's own number.
/// `longTermFlash`, and so `all`, erases a block of the logged data.
public enum VerisenseHardwareTest: Int32, CaseIterable, Sendable {
    case shortTermFlash1 = 0x01
    case shortTermFlash2 = 0x02
    /// The flash the logged data is kept in. Erases a block of the logged data: for a device whose
    /// data is already read.
    case longTermFlash = 0x03
    case eeprom = 0x04
    /// The LIS2DW12.
    case accel1 = 0x05
    case batteryVoltage = 0x06
    /// Fails on a unit not plugged in.
    case usbPower = 0x07
    /// The LSM6DS3.
    case gyroAccel2 = 0x08
    /// The MAX86xxx.
    case ppg = 0x09
    /// The MAX30002.
    case bioz = 0x0B
    /// Each the board has in turn, to the first that fails. `longTermFlash` is among them, so it
    /// erases a block of the logged data.
    case all = 0xFF

    /// The library's name for it: `usb_power`, ...
    public var name: String {
        switch self {
        case .shortTermFlash1: "short_term_flash_1"
        case .shortTermFlash2: "short_term_flash_2"
        case .longTermFlash: "long_term_flash"
        case .eeprom: "eeprom"
        case .accel1: "accel1"
        case .batteryVoltage: "battery_voltage"
        case .usbPower: "usb_power"
        case .gyroAccel2: "gyro_accel2"
        case .ppg: "ppg"
        case .bioz: "bioz"
        case .all: "all"
        }
    }
}

/// Why the MAX86xxx PPG LED test did not pass (SHIMMER_VERISENSE_PPG_LED_TEST_*). The firmware
/// NACKs the test alike when the MAX86xxx does not answer, on a board without one, and when it
/// does not know the test, so the board decides which this is. Show an operator the failure, not
/// "LEDs dead".
public enum VerisensePpgLedTestFailure: Int32, CaseIterable, Sendable {
    /// Refused on a board with a MAX86xxx: the PPG did not answer, a PPG bus fault. Its LEDs are
    /// not known to be dead.
    case ppgComms = 0
    /// Refused on a board without a MAX86xxx: the test never ran. Not a fault.
    case notSupported = 1
    /// No reply in 3 s: the link's problem, no verdict on the PPG.
    case noResponse = 2
    /// Refused on a board not known, or the link lost: no verdict on the PPG.
    case unknown = 3

    /// The library's name for it: `ppg-comms`, ...
    public var name: String {
        switch self {
        case .ppgComms: "ppg-comms"
        case .notSupported: "not-supported"
        case .noResponse: "no-response"
        case .unknown: "unknown"
        }
    }
}

/// What `VerisenseSession.query` asks the device for (SHIMMER_VERISENSE_QUERY_*, C ABI 51). Each
/// one's reply is read with `VerisenseMessages.parsePayload`, as the kind named here.
public enum VerisenseQuery: Int32, CaseIterable, Sendable {
    /// The device's status (`VerisensePayloadKind.status`): its battery as the device measured it once
    /// this connection, the same on every later read, its storage and its state.
    case status = 0
    /// The same status, the battery measured afresh: what a host that shows the battery while
    /// connected asks for.
    case status2 = 1
    /// The device's clock (`VerisensePayloadKind.time`).
    case time = 2
    /// The clock set, by `VerisenseSession.setTime`: ACKed, with no payload.
    case setTime = 3
    /// The BLE link's ATT MTU, data length, connection interval and PHYs
    /// (`VerisensePayloadKind.bleLinkParameters`). Not sent before firmware v1.04.023, nor where the
    /// firmware is not known; over USB the device refuses it.
    case bleLinkParameters = 4
    /// Asks the device to speed the BLE link up: answered with the parameters as they still are and
    /// what was asked for, so read them again for what the link then has. Sent as
    /// `bleLinkParameters` is.
    case bleLinkOptimisation = 5
    /// Which properties the device has news of (`VerisensePayloadKind.pendingEvents`) (C ABI 53, as
    /// those below).
    case pendingEvents = 6
    /// The event log (`VerisensePayloadKind.eventLog`). Reading it empties it on the device.
    case eventLog = 7
    /// The record buffers the sensors write (`VerisensePayloadKind.recordBufferDetails`).
    case recordBufferDetails = 8
    /// The clock, and the wake-ups scheduled on it (`VerisensePayloadKind.rwcSchedule`).
    case rwcSchedule = 9
    /// The flash's banks and what each holds (`VerisensePayloadKind.flashLookupTable`): up to 50 KB,
    /// waited for 30 s.
    case flashLookupTable = 10
    /// The production configuration read again (`VerisensePayloadKind.productionConfig`): the session's
    /// own is then this one. One that is erased is complete too, the message saying so.
    case productionConfig = 11
    /// The operational configuration read again, its bytes the payload; as `productionConfig`.
    case operationalConfig = 12

    /// The library's name for it: `ble_link_parameters`, ...
    public var name: String {
        switch self {
        case .status: "status"
        case .status2: "status2"
        case .time: "time"
        case .setTime: "set_time"
        case .bleLinkParameters: "ble_link_parameters"
        case .bleLinkOptimisation: "ble_link_optimisation"
        case .pendingEvents: "pending_events"
        case .eventLog: "event_log"
        case .recordBufferDetails: "record_buffer_details"
        case .rwcSchedule: "rwc_schedule"
        case .flashLookupTable: "flash_lookup_table"
        case .productionConfig: "production_config"
        case .operationalConfig: "operational_config"
        }
    }
}

/// How a `VerisenseSession` query ended: VERISENSE_QUERY_RESULT's.
public struct VerisenseQueryResult: Equatable, Sendable {
    public var query: VerisenseQuery
    public var complete: Bool
    /// The reply's payload, to read with `VerisenseMessages.parsePayload`; nil where the device gave
    /// none: a clock set, or a query not complete.
    public var payload: Data?
    /// What was read, or why not.
    public var message: String
}

/// The calibration blob `VerisenseSession.readCalibration` read: VERISENSE_CALIBRATION's.
public struct VerisenseCalibrationRead: Equatable, Sendable {
    /// The blob's blocks; nil where the bytes do not read as a blob (the result says why).
    public var blocks: Int?
    /// The blob as the device sent it, to read with `VerisenseCalibration(_:)`.
    public var bytes: Data
}

/// Why the PPG LED test did not pass: VERISENSE_PPG_LED_TEST_FAILED's.
public struct VerisensePpgLedTestFailed: Equatable, Sendable {
    public var failure: VerisensePpgLedTestFailure
    /// Whether the board has a MAX86xxx; nil where the board is not known.
    public var hasMax86xxx: Bool?
}

/// An answered debug command's reply: VERISENSE_DEBUG_REPLY's.
public struct VerisenseDebugReply: Equatable, Sendable {
    public var command: VerisenseDebugCommand
    /// The reply's payload, as the device sent it: the test lookup table, or the payload CRC
    /// check's.
    public var bytes: Data
}

/// How the factory test report's run ended: VERISENSE_FACTORY_TEST_REPORT's.
public struct VerisenseFactoryTestReportResult: Equatable, Sendable {
    /// How it ended; `.incomplete` where it was given up after a quiet period, the device told to
    /// stop.
    public var outcome: FactoryTestOutcome
    /// The report as far as it came, every `.verisenseFactoryTestReportText` joined, to read with
    /// `FactoryTestReport.parseVerisense(_:)`.
    public var report: String
}

/// How a `VerisenseSession` operation ended: VERISENSE_OPERATION_RESULT's.
public struct VerisenseOperationResult: Equatable, Sendable {
    public var operation: VerisenseOperation
    /// The debug command, where the operation is one; nil for the others.
    public var command: VerisenseDebugCommand?
    /// The hardware test, where the operation is one; nil for the others (C ABI 53).
    public var test: VerisenseHardwareTest?
    public var complete: Bool
    /// What happened, or why not.
    public var message: String
}

/// What `VerisenseSession.runThroughputTest` counted: VERISENSE_THROUGHPUT's (C ABI 53).
public struct VerisenseThroughput: Equatable, Sendable {
    /// The dummy data's bytes that arrived.
    public var bytes: Int
    /// The chunks the link gave them in: over BLE, its notifications.
    public var chunks: Int
    /// From the first chunk to the last; the time asked for where one chunk alone came.
    public var elapsedMs: Int
    public var bytesPerSecond: Double
}

/// How far `VerisenseSession.uploadHubFirmware` has come: VERISENSE_HUB_FIRMWARE_PROGRESS's (C ABI
/// 53).
public struct VerisenseHubFirmwareProgress: Equatable, Sendable {
    /// The page the hub took, from 1.
    public var page: Int
    /// The image's pages in all.
    public var pages: Int
}

extension Event {
    /// VERISENSE_CALIBRATION's.
    public var verisenseCalibration: VerisenseCalibrationRead? {
        guard type == .verisenseCalibration, let blocks = values.first else { return nil }
        return VerisenseCalibrationRead(blocks: blocks < 0 ? nil : Int(blocks), bytes: packet ?? Data())
    }

    /// VERISENSE_PPG_LED_TEST_FAILED's.
    public var ppgLedTestFailed: VerisensePpgLedTestFailed? {
        guard type == .verisensePpgLedTestFailed, values.count >= 2,
            let failure = VerisensePpgLedTestFailure(rawValue: Int32(values[0]))
        else { return nil }
        return VerisensePpgLedTestFailed(failure: failure, hasMax86xxx: values[1] < 0 ? nil : values[1] == 1)
    }

    /// VERISENSE_DEBUG_REPLY's.
    public var verisenseDebugReply: VerisenseDebugReply? {
        guard type == .verisenseDebugReply, let code = values.first,
            let command = VerisenseDebugCommand(rawValue: Int32(code))
        else { return nil }
        return VerisenseDebugReply(command: command, bytes: packet ?? Data())
    }

    /// VERISENSE_PAYLOAD_CRC_ERRORS's: the bank indexes whose payload fails its CRC, none if every
    /// one passes; at most `VerisenseSession.payloadCrcCheckMost`, the firmware's limit, so a full
    /// list may leave some out.
    public var payloadCrcErrors: [Int]? {
        type == .verisensePayloadCrcErrors ? values.map { Int($0) } : nil
    }

    /// VERISENSE_FACTORY_TEST_REPORT's.
    public var verisenseFactoryTestReport: VerisenseFactoryTestReportResult? {
        guard type == .verisenseFactoryTestReport, let code = values.first,
            let outcome = FactoryTestOutcome(rawValue: Int(code))
        else { return nil }
        return VerisenseFactoryTestReportResult(outcome: outcome, report: message ?? "")
    }

    /// VERISENSE_OPERATION_RESULT's.
    public var verisenseOperationResult: VerisenseOperationResult? {
        guard type == .verisenseOperationResult, values.count >= 3,
            let operation = VerisenseOperation(rawValue: Int32(values[0]))
        else { return nil }
        // The third value is the debug command's code or the hardware test's, by the operation; else -1.
        let code = Int32(values[2])
        let command = operation == .debugCommand ? VerisenseDebugCommand(rawValue: code) : nil
        let test = operation == .hardwareTest ? VerisenseHardwareTest(rawValue: code) : nil
        return VerisenseOperationResult(
            operation: operation, command: command, test: test, complete: values[1] == 1, message: message ?? "")
    }

    /// VERISENSE_QUERY_RESULT's (C ABI 51).
    public var verisenseQueryResult: VerisenseQueryResult? {
        guard type == .verisenseQueryResult, values.count >= 3,
            let query = VerisenseQuery(rawValue: Int32(values[0]))
        else { return nil }
        return VerisenseQueryResult(
            query: query, complete: values[1] == 1, payload: values[2] == 1 ? packet ?? Data() : nil,
            message: message ?? "")
    }

    /// VERISENSE_THROUGHPUT's (C ABI 53).
    public var verisenseThroughput: VerisenseThroughput? {
        guard type == .verisenseThroughput, values.count >= 4 else { return nil }
        return VerisenseThroughput(
            bytes: Int(values[0]), chunks: Int(values[1]), elapsedMs: Int(values[2]), bytesPerSecond: values[3])
    }

    /// VERISENSE_HUB_FIRMWARE_PROGRESS's (C ABI 53).
    public var verisenseHubFirmwareProgress: VerisenseHubFirmwareProgress? {
        guard type == .verisenseHubFirmwareProgress, values.count >= 2 else { return nil }
        return VerisenseHubFirmwareProgress(page: Int(values[0]), pages: Int(values[1]))
    }

    /// VERISENSE_HUB_FIRMWARE_VERSION's: the version the algorithm hub now runs, as the hub gives it
    /// (C ABI 53).
    public var verisenseHubFirmwareVersion: String? {
        type == .verisenseHubFirmwareVersion ? message : nil
    }
}

/// A Verisense on one link (its BLE link, or a USB serial port), as the shimmer-host-core library
/// every platform uses runs it, here through its C ABI: its bootstrap, streaming, the operational
/// configuration's write and the logged data's transfer. Fed and drained as a
/// `LogAndStreamProtocol` is: `connect` once the link is open, `receive` with every notification,
/// `tick` at `nextDeadline`, `linkLost` when the link goes; each returns the writes to make, in
/// order (each with response where it says so), and the events.
///
/// Its states are a protocol's: `.connecting` the bootstrap, `.transferring` the transfer. Its
/// events are a protocol's where they are the same thing (`.stateChanged`, `.discarded`, `.error`
/// with its `verisenseCause`), and five of its own: `.verisenseReady` (then `production` and
/// `operational` give what the bootstrap read), `.verisenseResult`, `.verisenseStream` (a stream
/// payload, `packet`, to decode with a `VerisenseDataStream`), `.verisenseSyncData` (a data
/// response taken, `packet`) and `.verisenseSyncResult`.
///
/// From READY, beside streaming and the transfer, it runs one operation at a time (C ABI 23):
/// `readCalibration`, `writeCalibration`, `max86xxxLedTest`, `debugCommand` and
/// `runFactoryTestReport`. Each ends with one `.verisenseOperationResult`, the state left as it
/// was; its other events (`.verisenseCalibration`, `.verisensePpgLedTestFailed`,
/// `.verisenseDebugReply`, `.verisensePayloadCrcErrors`, `.verisenseFactoryTestReportText` and
/// `.verisenseFactoryTestReport`) come before it, after the session's own events of the same call.
/// Another call while one runs, or one out of READY, fails the session, as any call out of place
/// does.
///
/// And from READY, one at a time with the operations, `query` asks the device for what it answers at
/// once (C ABI 51): its status, its clock, its BLE link's parameters; `setTime` sets its clock. Each
/// ends with one `.verisenseQueryResult`, the state left as it was.
///
/// For production and service, operations as those above are (C ABI 53): `writeProductionConfig`,
/// `runHardwareTest`, `enterDfuMode`, `runThroughputTest` (a `.verisenseThroughput`) and
/// `uploadHubFirmware` (a `.verisenseHubFirmwareProgress` a page, then a
/// `.verisenseHubFirmwareVersion`); and `stopFactoryTestReport` stops the report under way. Several
/// change or erase what the device holds, each saying what: ask the user first.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseSession {
    /// What one call produced: the writes to make, then the events, both in order.
    public struct Output: Equatable, Sendable {
        public var writes: [VerisenseWrite]
        public var events: [Event]

        public var isEmpty: Bool { writes.isEmpty && events.isEmpty }
    }

    private let s: OpaquePointer

    public init() {
        guard let s = shimmer_host_core_verisense_session_new() else {
            preconditionFailure("the shimmer-host-core library could not make a Verisense session")
        }
        self.s = s
    }

    deinit {
        shimmer_host_core_verisense_session_free(s)
    }

    /// The link is open: the bootstrap reads the production configuration, then the operational one.
    public func connect(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_connect($0, $1) }
    }

    /// Bytes from the link, in order, in chunks of any size (each notification as it arrived).
    public func receive(_ data: Data, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { s, m in
            withBytes(data) { shimmer_host_core_verisense_session_receive(s, $0, $1, m) }
        }
    }

    /// The deadline has come.
    public func tick(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_tick($0, $1) }
    }

    /// The link went, not at the session's asking.
    public func linkLost(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_link_lost($0, $1) }
    }

    /// Starts the stream, from READY: its ACK makes it STREAMING.
    public func startStreaming(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_start_streaming($0, $1) }
    }

    /// Stops the stream: written with response, and READY at once, its ACK not waited for.
    public func stopStreaming(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_stop_streaming($0, $1) }
    }

    /// Writes an operational configuration (`VerisenseOperationalConfig.bytes`), from READY, with the
    /// firmware's comms interlock and the Bluetooth-off guard applied to its bytes; the result's
    /// message names what they changed.
    public func writeOperationalConfig(_ config: Data, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { s, m in
            withBytes(config) { shimmer_host_core_verisense_session_write_operational_config(s, $0, $1, m) }
        }
    }

    /// Transfers the logged data, from READY: each data response handed over as it passes its CRC.
    public func sync(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_sync($0, $1) }
    }

    // MARK: The session's operations (C ABI 23)

    /// The most bank indexes the payload CRC check's reply holds, the firmware's limit.
    public static let payloadCrcCheckMost = Int(SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST)
    /// The quiet period a factory test report run is given up after, unless the host has another.
    public static let reportQuietMs = UInt64(SHIMMER_VERISENSE_REPORT_QUIET_MS)
    /// The shortest quiet period a run takes: a shorter one is this.
    public static let reportQuietMinMs = UInt64(SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS)

    /// Reads the calibration blob (firmware v2.00.004 on; earlier firmware NACKs it), the whole
    /// blob waited for 8 s however many notifications carry it: a `.verisenseCalibration`, then
    /// the result.
    public func readCalibration(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_read_calibration($0, $1) }
    }

    /// Writes a calibration blob (`VerisenseCalibration.bytes`, or a `.verisenseCalibration`'s), in
    /// chunks of 128 bytes, each once the device has ACKed the one before, each waited for 3 s. A
    /// NACK or a chunk unanswered ends it, the device then holding a part-written blob until it is
    /// written again or restarts. Not sent, the result saying why: unless the device reports
    /// v2.00.006 or later, the first firmware that supports it; a blob that does not read as one, one in a format other than version 2, and one
    /// over the firmware's 1280 bytes.
    public func writeCalibration(_ blob: Data, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { s, m in
            withBytes(blob) { shimmer_host_core_verisense_session_write_calibration(s, $0, $1, m) }
        }
    }

    /// Lights the MAX86xxx PPG's LEDs (`start`) or turns them off, complete on the device's ACK.
    /// Otherwise a `.verisensePpgLedTestFailed` comes first, the board deciding what a NACK means:
    /// a PPG that does not answer is not LEDs that are dead.
    public func max86xxxLedTest(_ start: Bool, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_max86xxx_led_test($0, start ? 1 : 0, $1) }
    }

    /// Sends a debug command, waited for 3 s (the logged data's erase for 60 s, the payload CRC
    /// check for 5 minutes): complete on its ACK, or for the two the device answers, on its reply, a `.verisenseDebugReply` first (and for the
    /// payload CRC check a `.verisensePayloadCrcErrors`). Several erase what the device holds:
    /// `VerisenseDebugCommand` says what. `arg0` is the LED test's index (0 to 255), the
    /// power-consumption test's loops or a bank of the block to retire (0 to 65535 each), `arg1` that
    /// power test's stage interval in ms (0 to 65535); the others take none and ignore them. A NACK ends it, saying why the firmware
    /// refuses it. Throws `ShimmerLibraryError.invalidArgument` for an argument out of its range.
    public func debugCommand(
        _ command: VerisenseDebugCommand, arg0: Int = 0, arg1: Int = 0, monotonicMs: UInt64? = nil
    ) throws -> Output {
        let outOfRange = "\(command.name)'s arguments \(arg0) and \(arg1) are out of their range"
        let (a0, a1) = (UInt32(exactly: arg0) ?? .max, UInt32(exactly: arg1) ?? .max)
        return try call(monotonicMs, argumentError: outOfRange) { s, m in
            shimmer_host_core_verisense_session_debug_command(s, UInt32(command.rawValue), a0, a1, m)
        }
    }

    /// Runs the factory test report (test mode 0xFE) with the board's hardware version, the
    /// device's own as its production configuration reports it (the firmware takes the board from
    /// the request: major and minor 0 to 255, internal 0 to 65535), and the suite (0 everything, 1
    /// the LEDs, 2 the chips, 3 the LED states; another, up to 255, is not sent, the result saying
    /// why). After its ACK the report's text comes as `.verisenseFactoryTestReportText`, then
    /// `.verisenseFactoryTestReport` (its outcome, and the report as far as it came) and the
    /// result. It is given up once the link has been quiet for `quietMs` (at least
    /// `reportQuietMinMs`), counted from the last bytes received, so a long report that keeps
    /// printing runs to its end; the device is then told to stop. Throws
    /// `ShimmerLibraryError.invalidArgument` for a number out of its range.
    public func runFactoryTestReport(
        hardwareMajor: Int, hardwareMinor: Int, hardwareInternal: Int, suite: Int,
        quietMs: UInt64 = VerisenseSession.reportQuietMs, monotonicMs: UInt64? = nil
    ) throws -> Output {
        let outOfRange =
            "a factory test report's hardware \(hardwareMajor).\(hardwareMinor).\(hardwareInternal) or suite \(suite) is out of its range"
        let (major, minor) = (UInt32(exactly: hardwareMajor) ?? .max, UInt32(exactly: hardwareMinor) ?? .max)
        let (internalVersion, suiteCode) = (UInt32(exactly: hardwareInternal) ?? .max, UInt32(exactly: suite) ?? .max)
        return try call(monotonicMs, argumentError: outOfRange) { s, m in
            shimmer_host_core_verisense_session_run_factory_test_report(
                s, major, minor, internalVersion, suiteCode, quietMs, m)
        }
    }

    // MARK: The session's operations for production and service (C ABI 53)

    /// The longest a throughput test runs.
    public static let throughputMaxDurationMs = Int(SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS)

    /// Stops the factory test report under way: the device is told to stop, then, once it is free
    /// again (it ends the tests it is in first, which can take half a minute), a `.verisenseFactoryTestReport` with the report as far as it came (`.incomplete`) and the result,
    /// not complete. Nothing is done where no report is under way, as one can end of itself just
    /// before a host stops it.
    public func stopFactoryTestReport(monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_stop_factory_test_report($0, $1) }
    }

    /// Writes the production configuration, 11 to 56 bytes (`VerisenseMessages.buildProductionConfig`
    /// builds one), from READY: the unit's ID, its board's version, its Bluetooth name and its
    /// passkey, in place of those it had. Its ACK is waited for 3 s; the device then resets when the
    /// link next closes, and reports its own firmware version whatever is written. A configuration
    /// read from the device gives a passkey that is set as six zero bytes, so one written back would
    /// leave a unit that nobody can pair with: it is not sent, the result saying why, until its
    /// passkey is six digits, or 0xFF for none.
    public func writeProductionConfig(_ config: Data, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { s, m in
            withBytes(config) { shimmer_host_core_verisense_session_write_production_config(s, $0, $1, m) }
        }
    }

    /// Runs one of the firmware's single hardware tests, from READY, for the board whose hardware
    /// version is given (the device's own, as `runFactoryTestReport` takes it): complete if it passed,
    /// answered once the test is over and waited for 30 s. `.longTermFlash`, and so `.all`, erases a
    /// block of the logged data. A NACK is a failure or a refusal, which the firmware answers alike
    /// while a sensor records or streams. The factory test report tests more, and says what it found.
    /// Throws `ShimmerLibraryError.invalidArgument` for a number out of its range.
    public func runHardwareTest(
        _ test: VerisenseHardwareTest, hardwareMajor: Int, hardwareMinor: Int, hardwareInternal: Int,
        monotonicMs: UInt64? = nil
    ) throws -> Output {
        let outOfRange =
            "a hardware test's hardware \(hardwareMajor).\(hardwareMinor).\(hardwareInternal) is out of its range"
        let (major, minor) = (UInt32(exactly: hardwareMajor) ?? .max, UInt32(exactly: hardwareMinor) ?? .max)
        let internalVersion = UInt32(exactly: hardwareInternal) ?? .max
        return try call(monotonicMs, argumentError: outOfRange) { s, m in
            shimmer_host_core_verisense_session_run_hardware_test(
                s, UInt32(test.rawValue), major, minor, internalVersion, m)
        }
    }

    /// Asks the device to take a firmware update, from READY, over the `link` the session runs on:
    /// complete on its ACK. Over BLE its DFU service is there from the next connection; over USB it
    /// restarts in its bootloader about 300 ms later, as another USB device, and this link goes. The
    /// update is then a `VerisenseDfu`'s.
    public func enterDfuMode(_ link: VerisenseLink, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { shimmer_host_core_verisense_session_enter_dfu_mode($0, UInt32(link.rawValue), $1) }
    }

    /// Has the device send dummy data for `durationMs` (1 to `throughputMaxDurationMs`), from READY,
    /// and counts it: a `.verisenseThroughput`, then the result, once the link has been quiet for a
    /// second after the time asked for. 0, or a longer test, is not sent, the result saying why.
    /// Throws `ShimmerLibraryError.invalidArgument` for one over 65535.
    public func runThroughputTest(durationMs: Int, monotonicMs: UInt64? = nil) throws -> Output {
        let outOfRange = "a throughput test's \(durationMs) ms is out of its range"
        let duration = UInt32(exactly: durationMs) ?? .max
        return try call(monotonicMs, argumentError: outOfRange) {
            shimmer_host_core_verisense_session_run_throughput_test($0, duration, $1)
        }
    }

    /// Gives a Pulse+'s algorithm hub a new application, `image` a .msbl file's bytes, from READY,
    /// over the `link` the session runs on: a `.verisenseHubFirmwareProgress` as it takes each page, a
    /// `.verisenseHubFirmwareVersion` once it runs, then the result. A page refused, or not answered in
    /// 30 s, is sent again, up to 5 times. The hub's application is erased at the start, so an upload
    /// that does not finish leaves it with none, and the unit without PPG and heart rate, until one
    /// does. Not sent, the result saying why: a file that is not the hub's, a board known to have no
    /// hub, and over USB unless the device reports firmware v2.02.001 or later, as earlier firmware
    /// loses part of it. Its writes are made with response, in order.
    public func uploadHubFirmware(_ image: Data, link: VerisenseLink, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) { s, m in
            withBytes(image) {
                shimmer_host_core_verisense_session_upload_hub_firmware(s, $0, $1, UInt32(link.rawValue), m)
            }
        }
    }

    // MARK: The session's queries (C ABI 51)

    /// Asks the device for what it answers at once, from READY: one `.verisenseQueryResult`, on its
    /// reply, on a NACK, or with nothing for 3 s. Throws `ShimmerLibraryError.invalidArgument` for
    /// `.setTime`, which takes a time: `setTime`.
    public func query(_ query: VerisenseQuery, monotonicMs: UInt64? = nil) throws -> Output {
        if query == .setTime {
            throw ShimmerLibraryError.invalidArgument("a clock is set with setTime, which takes the time")
        }
        return try call(monotonicMs) { shimmer_host_core_verisense_session_query($0, UInt32(query.rawValue), 0, $1) }
    }

    /// Sets the device's clock, from READY, to `timeMs`: milliseconds since 1970 on the clock the host
    /// means the device to keep, which its files are named and stamped by. One
    /// `.verisenseQueryResult`, on its ACK, a NACK, or with nothing for 3 s; a time before 1970 is not
    /// sent, the result saying so.
    public func setTime(_ timeMs: Int64, monotonicMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs) {
            shimmer_host_core_verisense_session_query($0, UInt32(SHIMMER_VERISENSE_QUERY_SET_TIME), timeMs, $1)
        }
    }

    public var state: State {
        get throws {
            let code = shimmer_host_core_verisense_session_state(s)
            try check(code)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return state
        }
    }

    /// When to `tick`, on the monotonic clock; nil for no deadline.
    public var nextDeadline: UInt64? {
        let d = shimmer_host_core_verisense_session_next_deadline(s)
        return d < 0 ? nil : UInt64(d)
    }

    /// The production configuration the device reported, as `VerisenseMessages.parsePayload` reads
    /// one; nil before the bootstrap has read it, or where it is erased.
    public var production: FieldRecord? {
        let count = shimmer_host_core_verisense_session_production_field_count(s)
        if count == 0 { return nil }
        return fieldRecord(
            count, key: { shimmer_host_core_verisense_session_production_field_key(self.s, $0) },
            number: { shimmer_host_core_verisense_session_production_field_number(self.s, $0) },
            text: { shimmer_host_core_verisense_session_production_field_text(self.s, $0) })
    }

    /// The operational configuration as last read or written; nil before, or where it is erased.
    public var operational: Data? {
        var count: UInt32 = 0
        guard let bytes = shimmer_host_core_verisense_session_operational(s, &count) else { return nil }
        return data(bytes, count)
    }

    /// A call's writes and events. The library's argument error is thrown as this binding's, saying
    /// `argumentError`, where the call takes numbers it can refuse.
    private func call(
        _ monotonic: UInt64?, argumentError: String? = nil, _ f: (OpaquePointer, UInt64) -> Int32
    ) throws -> Output {
        let code = f(s, monotonic ?? monotonicMs())
        if code == SHIMMER_ERROR_ARGUMENT, let argumentError {
            throw ShimmerLibraryError.invalidArgument(argumentError)
        }
        try check(code)
        var count: UInt32 = 0
        var writes: [VerisenseWrite] = []
        while let write = shimmer_host_core_verisense_session_next_write(s, &count) {
            let bytes = data(write, count)
            writes.append(
                VerisenseWrite(bytes: bytes, withResponse: shimmer_host_core_verisense_session_write_with_response(s) == 1))
        }
        var events: [Event] = []
        while case let kind = shimmer_host_core_verisense_session_next_event(s), kind != SHIMMER_EVENT_NONE {
            guard let type = EventType(rawValue: kind) else { throw ShimmerLibraryError.unknownEvent(kind) }
            if type == .stateChanged {
                let code = shimmer_host_core_verisense_session_event_state(s)
                guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
                events.append(Event(type: type, state: state))
                continue
            }
            let values = doubles(shimmer_host_core_verisense_session_event_values(s, &count), count)
            let packet = shimmer_host_core_verisense_session_event_bytes(s, &count).map { data($0, count) }
            events.append(
                Event(
                    type: type, message: string(shimmer_host_core_verisense_session_event_text(s)), values: values,
                    packet: packet))
        }
        return Output(writes: writes, events: events)
    }
}

/// Whether a host tries a Verisense connection again, across the `VerisenseSession` of each
/// attempt: after a timeout, a link lost or an unexpected reply during the bootstrap, the retries
/// given; never once the host itself disconnected while an attempt ran (`cancel`). `begin` starts a
/// fresh round, forgetting what came before.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseConnectRetry {
    /// What to do after an attempt failed.
    public enum Decision: Equatable, Sendable {
        /// Try again: the retry about to be made, from 1, and why ("request-timeout",
        /// "gatt-disconnected", "unexpected-response-property").
        case again(retry: UInt32, reason: String)
        /// The host's own disconnect came while the attempt ran.
        case cancelled
        /// Not worth another, or none left.
        case giveUp
    }

    /// The retries a host makes by default.
    public static let defaultRetries = UInt32(SHIMMER_VERISENSE_CONNECT_RETRIES)

    private let r: OpaquePointer

    /// `retries` retries after the first attempt.
    public init(retries: UInt32 = VerisenseConnectRetry.defaultRetries) {
        guard let r = shimmer_host_core_verisense_connect_retry_new(retries) else {
            preconditionFailure("the shimmer-host-core library could not make a connection's retries")
        }
        self.r = r
    }

    deinit {
        shimmer_host_core_verisense_connect_retry_free(r)
    }

    /// A fresh round of attempts.
    public func begin() throws {
        try check(shimmer_host_core_verisense_connect_retry_begin(r))
    }

    /// The host disconnected: the attempt under way is the last.
    public func cancel() throws {
        try check(shimmer_host_core_verisense_connect_retry_cancel(r))
    }

    /// The attempt failed: with the session's ERROR cause, or nil for any other failure (the link
    /// did not open, Bluetooth is off).
    public func failed(_ cause: VerisenseCause?) throws -> Decision {
        let code = shimmer_host_core_verisense_connect_retry_failed(r, cause?.rawValue ?? -1)
        try check(code)
        switch code {
        case SHIMMER_VERISENSE_RETRY_AGAIN:
            return .again(
                retry: shimmer_host_core_verisense_connect_retry_again(r),
                reason: string(shimmer_host_core_verisense_connect_retry_reason(r)) ?? "")
        case SHIMMER_VERISENSE_RETRY_CANCELLED: return .cancelled
        default: return .giveUp
        }
    }
}

// MARK: - The firmware update

/// How a `VerisenseDfu` attempt, or buttonless entry, ended. One not complete is a result, not a
/// failure: its message says why.
public struct VerisenseDfuOutcome: Equatable, Sendable {
    /// Done: the bootloader executed the image's last object, or the unit is rebooting into its
    /// bootloader.
    public var complete: Bool
    /// The host stopped it.
    public var cancelled: Bool
    /// Worth another attempt: the link's trouble, not the bootloader's refusal.
    public var transient: Bool
    /// The bootloader's result code, when it refused a request.
    public var result: UInt8?
    /// Its extended error, when the result was 0x0B.
    public var extendedError: UInt8?
    /// The image's bytes the bootloader has executed.
    public var firmwareBytes: Int
    public var message: String

    public init(
        complete: Bool, cancelled: Bool, transient: Bool, result: UInt8? = nil, extendedError: UInt8? = nil,
        firmwareBytes: Int = 0, message: String = ""
    ) {
        self.complete = complete
        self.cancelled = cancelled
        self.transient = transient
        self.result = result
        self.extendedError = extendedError
        self.firmwareBytes = firmwareBytes
        self.message = message
    }
}

/// A Verisense's firmware update, as the shimmer-host-core library runs it through its C ABI:
/// Nordic's Secure DFU against the Verisense bootloader, over its USB port or its BLE service
/// (`init(transport:initPacket:image:...)`), or the buttonless entry into the bootloader over BLE
/// (`buttonless()`). Fed what the link reports, it returns the steps the link is to take
/// (bindings/HOST.md); no I/O and no timers of its own: the host calls `tick` at `nextDeadline`.
/// Only an application-only package is sent: one whose init packet carries a SoftDevice or a
/// bootloader finishes at its start, nothing sent.
///
/// The way in: `VerisenseMessages.request(.writeDfuMode)`; over USB a unit on bootloader v2 NACKs it
/// (`usbDfuRefused(header:)`) and is updated over BLE.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseDfu {
    /// The link an attempt runs over.
    public enum Transport: Equatable, Sendable {
        /// The v3 bootloader's USB port.
        case serial
        /// The bootloader's DFU service over BLE: `writeSize` bytes a packet write (the ATT MTU less
        /// 3), `packetGapMs` apart.
        case ble(writeSize: UInt32, packetGapMs: UInt32 = UInt32(SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS))
    }

    /// Where a write goes.
    public enum Channel: Int32, Sendable {
        case serial = 0
        /// The control point, with response.
        case controlPoint = 1
        /// The packet characteristic, without response.
        case packet = 2
        /// The application's buttonless DFU characteristic, with response.
        case buttonless = 3
    }

    /// What a transfer is sending.
    public enum Object: Int32, Sendable {
        case initPacket = 0
        case firmware = 1
    }

    /// What the link is to do, or to say, in order.
    public enum Step: Equatable, Sendable {
        /// Make this write, then `written(id:ok:)`. One at a time.
        case write(id: UInt32, channel: Channel, bytes: Data)
        case progress(object: Object, sent: Int, total: Int)
        /// For the person watching.
        case status(String)
        /// Protocol detail: an object sent again, a frame ignored.
        case log(String)
        case finished(VerisenseDfuOutcome)
    }

    private let d: OpaquePointer

    /// One attempt at sending a package's init packet and image. `pingId` is the PING's id over USB.
    /// `objectAttempts` (how often an object is sent before its CRC's failing ends the attempt) and
    /// `requestTimeoutMs` (how long a request may go unanswered) take the library's for 0.
    public init(
        transport: Transport, initPacket: Data, image: Data, pingId: UInt8 = 0, objectAttempts: UInt32 = 0,
        requestTimeoutMs: UInt32 = 0
    ) {
        let (kind, writeSize, gap): (Int32, UInt32, UInt32) =
            switch transport {
            case .serial: (SHIMMER_VERISENSE_DFU_SERIAL, 0, 0)
            case .ble(let writeSize, let packetGapMs): (SHIMMER_VERISENSE_DFU_BLE, writeSize, packetGapMs)
            }
        let handle = withBytes(initPacket) { ip, il in
            withBytes(image) { mp, ml in
                shimmer_host_core_verisense_dfu_new(
                    kind, writeSize, gap, ip, il, mp, ml, UInt32(pingId), objectAttempts, requestTimeoutMs)
            }
        }
        guard let handle else {
            preconditionFailure("the shimmer-host-core library could not make a firmware update")
        }
        d = handle
    }

    private init(handle: OpaquePointer) {
        d = handle
    }

    /// The buttonless entry into the bootloader over BLE: started once the buttonless characteristic
    /// is found and its indications are on; done when the unit answers Success, or drops the link
    /// after the write. `cancel` does nothing.
    public static func buttonless() -> VerisenseDfu {
        guard let handle = shimmer_host_core_verisense_dfu_new_buttonless() else {
            preconditionFailure("the shimmer-host-core library could not make a buttonless entry")
        }
        return VerisenseDfu(handle: handle)
    }

    deinit {
        shimmer_host_core_verisense_dfu_free(d)
    }

    /// Whether this reply's header, to WRITE_DFU_MODE over USB, says the unit cannot take its update
    /// there (a NACK of DFU_MODE, from a unit on bootloader v2): it goes over BLE instead.
    public static func usbDfuRefused(header: UInt8) -> Bool {
        shimmer_host_core_verisense_usb_dfu_refused(Int32(header)) == 1
    }

    /// The link is open: the attempt starts.
    public func start(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_verisense_dfu_start(d, monotonicMs))
    }

    /// Bytes from the link: over USB, the port's bytes in any pieces; over BLE, one notification or
    /// indication.
    public func received(_ bytes: Data, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(withBytes(bytes) { shimmer_host_core_verisense_dfu_received(d, $0, $1, monotonicMs) })
    }

    /// The write `id` was made, or failed.
    public func written(id: UInt32, ok: Bool, _ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_verisense_dfu_written(d, id, ok ? 1 : 0, monotonicMs))
    }

    /// The link went, not at the update's asking.
    public func linkLost(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_verisense_dfu_link_lost(d, monotonicMs))
    }

    /// Stops the attempt; the bootloader keeps what it has executed.
    public func cancel(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_verisense_dfu_cancel(d, monotonicMs))
    }

    /// The deadline has come.
    public func tick(_ monotonicMs: UInt64) throws -> [Step] {
        try steps(shimmer_host_core_verisense_dfu_tick(d, monotonicMs))
    }

    /// When to `tick`, on the monotonic clock; nil for no deadline.
    public var nextDeadline: UInt64? {
        let t = shimmer_host_core_verisense_dfu_next_deadline(d)
        return t < 0 ? nil : UInt64(t)
    }

    /// The most bytes in one write of an object's data; 0 before the bootloader's MTU over USB, and
    /// for the buttonless entry.
    public var writeSize: Int {
        Int(shimmer_host_core_verisense_dfu_write_size(d))
    }

    private func steps(_ code: Int32) throws -> [Step] {
        try check(code)
        var out: [Step] = []
        var count: UInt32 = 0
        while case let kind = shimmer_host_core_verisense_dfu_next_step(d), kind != SHIMMER_VERISENSE_DFU_STEP_NONE {
            let v = doubles(shimmer_host_core_verisense_dfu_step_values(d, &count), count)
            let at = { (i: Int) -> Double in i < v.count ? v[i] : .nan }
            let text = string(shimmer_host_core_verisense_dfu_step_text(d)) ?? ""
            switch kind {
            case SHIMMER_VERISENSE_DFU_STEP_WRITE:
                let bytes = data(shimmer_host_core_verisense_dfu_step_bytes(d, &count), count)
                guard let channel = Channel(rawValue: Int32(at(1))) else { throw ShimmerLibraryError.unknownEvent(kind) }
                out.append(.write(id: UInt32(at(0)), channel: channel, bytes: bytes))
            case SHIMMER_VERISENSE_DFU_STEP_PROGRESS:
                guard let object = Object(rawValue: Int32(at(0))) else { throw ShimmerLibraryError.unknownEvent(kind) }
                out.append(.progress(object: object, sent: Int(at(1)), total: Int(at(2))))
            case SHIMMER_VERISENSE_DFU_STEP_STATUS: out.append(.status(text))
            case SHIMMER_VERISENSE_DFU_STEP_LOG: out.append(.log(text))
            case SHIMMER_VERISENSE_DFU_STEP_FINISHED:
                out.append(
                    .finished(
                        VerisenseDfuOutcome(
                            complete: at(0) == 1, cancelled: at(1) == 1, transient: at(2) == 1,
                            result: at(3) < 0 ? nil : UInt8(at(3)), extendedError: at(4) < 0 ? nil : UInt8(at(4)),
                            firmwareBytes: Int(at(5)), message: text)))
            default:
                throw ShimmerLibraryError.unknownEvent(kind)
            }
        }
        return out
    }
}

/// Whether to make another attempt at entering DFU mode or at a transfer, after one finishes: only
/// after one worth another (`VerisenseDfuOutcome.transient`), and only `total` times in all.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseDfuAttempts {
    /// What a run of attempts is at.
    public enum Stage: Int32, Sendable {
        /// The buttonless entry: drop the link altogether and connect again before another.
        case enterDfuMode = 0
        /// A transfer: connect to the bootloader again, which goes on from what it still holds.
        case transfer = 1
    }

    /// Another attempt to make.
    public struct Retry: Equatable, Sendable {
        /// The attempt about to be made: 2 after the first failed.
        public var attempt: UInt32
        public var delayMs: UInt64
        /// What a person watching is told.
        public var status: String
    }

    /// The attempts a host makes by default, the first included.
    public static let defaultTotal = UInt32(SHIMMER_VERISENSE_DFU_ATTEMPTS)

    private let a: OpaquePointer

    /// `total` attempts, the first included; at least 1.
    public init(stage: Stage, total: UInt32 = VerisenseDfuAttempts.defaultTotal) {
        guard let a = shimmer_host_core_verisense_dfu_attempts_new(stage.rawValue, total) else {
            preconditionFailure("the shimmer-host-core library could not make a run of attempts")
        }
        self.a = a
    }

    deinit {
        shimmer_host_core_verisense_dfu_attempts_free(a)
    }

    public var total: UInt32 { shimmer_host_core_verisense_dfu_attempts_total(a) }

    /// The attempt being made: 1 at first.
    public var attempt: UInt32 { shimmer_host_core_verisense_dfu_attempts_attempt(a) }

    /// The attempt just made ended so: another to make, or nil.
    public func failed(_ outcome: VerisenseDfuOutcome) -> Retry? {
        let next = shimmer_host_core_verisense_dfu_attempts_failed(
            a, outcome.complete ? 1 : 0, outcome.cancelled ? 1 : 0, outcome.transient ? 1 : 0)
        if next == 0 { return nil }
        return Retry(
            attempt: next, delayMs: UInt64(SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS),
            status: string(shimmer_host_core_verisense_dfu_attempts_status(a)) ?? "")
    }
}

// MARK: - The calibration blob

/// A Verisense's calibration blob: each inertial sensor's calibration at each of its ranges, as the
/// device holds it and gives it to a host (from firmware v2.00.004: `firmwareHasBlob`), read by the
/// shimmer-host-core library through its C ABI. Read from the device's bytes (`init(_:)`), or the
/// one the firmware seeds for a board and firmware (`init(seedFor:)`). `bytes` are the same bytes it
/// was read from, to write back. Set on a `VerisenseDataStream` (`setCalibration`) or given to
/// `VerisenseDataFile.read`, it calibrates their inertial sensors' samples with the device's own
/// calibration, each sensor's default where it has no block at the sensor's range.
public final class VerisenseCalibration {
    /// The calibration sensors' IDs (SHIMMER_VERISENSE_CALIBRATION_*).
    public static let lsm6dsvAccel = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL)
    public static let lsm6dsvGyro = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO)
    public static let lis2dw12Accel = UInt16(SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL)
    public static let lsm6ds3Accel = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL)
    public static let lsm6ds3Gyro = UInt16(SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO)
    public static let lis2mdlMag = UInt16(SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG)

    /// The blob's header.
    public struct Header: Equatable, Sendable {
        public var formatVersion: Int
        /// The board and firmware that wrote it.
        public var board: VerisenseBoard
        public var reserved: Int
    }

    /// A calibration sensor's calibration at one range.
    public struct Block: Equatable, Sendable {
        public var sensorId: UInt16
        public var range: Int
        /// 0 unknown, 1 poor, 2 ok, 3 good.
        public var quality: Int
        /// When it was calibrated, seconds since 1970; 0 for a default the firmware seeded.
        public var timeS: UInt64
        /// An inertial sensor's 60 bytes, or any other kept as it is.
        public var data: Data
    }

    /// An inertial sensor's calibration at one range, each value the float32 the blob holds.
    public struct Imu: Equatable, Sendable {
        public var bias: [Double]
        public var sensitivity: [Double]
        /// Row by row: 9 values.
        public var alignment: [Double]
    }

    /// The core's handle, for a stream and files.
    let c: OpaquePointer

    private init() {
        guard let c = shimmer_host_core_verisense_calibration_new() else {
            preconditionFailure("the shimmer-host-core library could not make a calibration")
        }
        self.c = c
    }

    /// Reads a blob as the device gave it. Throws `ShimmerLibraryError.refused` with why where its
    /// lengths do not add up.
    public convenience init(_ blob: Data) throws {
        self.init()
        let code = withBytes(blob) { shimmer_host_core_verisense_calibration_parse(c, $0, $1) }
        if code == SHIMMER_ERROR_REFUSED {
            throw ShimmerLibraryError.refused(string(shimmer_host_core_verisense_calibration_refusal(c)) ?? "")
        }
        try check(code)
    }

    /// The blob the firmware seeds for this board and firmware where its EEPROM holds none. Throws
    /// `ShimmerLibraryError.refusedCall` for numbers past their fields.
    public convenience init(seedFor board: VerisenseBoard) throws {
        self.init()
        try check(
            shimmer_host_core_verisense_calibration_seed(
                c, UInt32(clamping: board.hardwareMajor), UInt32(clamping: board.hardwareMinor),
                UInt32(clamping: board.firmwareMajor), UInt32(clamping: board.firmwareMinor),
                UInt32(clamping: board.firmwareInternal)))
    }

    deinit {
        shimmer_host_core_verisense_calibration_free(c)
    }

    /// The blob's bytes, as the device holds them and takes them back.
    public var bytes: Data {
        var count: UInt32 = 0
        return data(shimmer_host_core_verisense_calibration_bytes(c, &count), count)
    }

    public var header: Header {
        var count: UInt32 = 0
        let v = doubles(shimmer_host_core_verisense_calibration_values(c, &count), count)
        let at = { (i: Int) -> Int in i < v.count ? Int(v[i]) : 0 }
        return Header(
            formatVersion: at(0),
            board: VerisenseBoard(
                hardwareMajor: at(1), hardwareMinor: at(2), firmwareMajor: at(3), firmwareMinor: at(4),
                firmwareInternal: at(5)),
            reserved: at(6))
    }

    public var blocks: [Block] {
        (0..<shimmer_host_core_verisense_calibration_block_count(c)).map { i -> Block in
            var count: UInt32 = 0
            let v = doubles(shimmer_host_core_verisense_calibration_block_values(c, i, &count), count)
            let bytes = data(shimmer_host_core_verisense_calibration_block_data(c, i, &count), count)
            return Block(sensorId: UInt16(v[0]), range: Int(v[1]), quality: Int(v[2]), timeS: UInt64(v[3]), data: bytes)
        }
    }

    /// A calibration sensor's calibration at a range, as the firmware finds it; nil where the blob
    /// has none.
    public func imu(sensorId: UInt16, range: Int) -> Imu? {
        var count: UInt32 = 0
        guard range >= 0,
            let values = shimmer_host_core_verisense_calibration_imu(c, UInt32(sensorId), UInt32(range), &count)
        else { return nil }
        let v = doubles(values, count)
        return Imu(bias: Array(v[0..<3]), sensitivity: Array(v[3..<6]), alignment: Array(v[6..<15]))
    }

    /// A blob's CRC-16/CCITT, all of its bytes: the calibration's version, which each payload the
    /// device logs carries.
    public static func crc(_ blob: Data) -> UInt16 {
        UInt16(truncatingIfNeeded: withBytes(blob) { shimmer_host_core_verisense_calibration_crc($0, $1) })
    }

    /// The calibration sensors a board's blob holds, in the blob's order.
    public static func sensors(hardwareMajor: Int, hardwareMinor: Int) -> [UInt16] {
        let major = UInt32(clamping: hardwareMajor), minor = UInt32(clamping: hardwareMinor)
        return (0..<shimmer_host_core_verisense_calibration_sensor_count(major, minor)).map {
            UInt16(shimmer_host_core_verisense_calibration_sensor(major, minor, $0))
        }
    }

    /// Whether this firmware has the blob (from v2.00.004).
    public static func firmwareHasBlob(major: Int, minor: Int, internal: Int) -> Bool {
        shimmer_host_core_verisense_calibration_firmware_has_blob(
            UInt32(clamping: major), UInt32(clamping: minor), UInt32(clamping: `internal`)) == 1
    }
}
