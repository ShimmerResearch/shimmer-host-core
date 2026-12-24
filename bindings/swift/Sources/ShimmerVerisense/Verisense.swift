import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// The requests a host writes to a Verisense, each with its C ABI code (SHIMMER_VERISENSE_REQUEST_).
public enum VerisenseRequest: Int32, CaseIterable, Sendable {
    case readStatus = 1
    /// The status with the battery measured afresh.
    case readStatus2 = 2
    case readPendingEvents = 3
    case startStreaming = 4
    case stopStreaming = 5
    /// Takes a time: `VerisenseMessages.writeTime(_:)`.
    case writeTime = 6
    case readTime = 7
    case readLoggedData = 8
    case writeLoggedDataAck = 9
    case writeLoggedDataNack = 10
    /// Takes a configuration: `VerisenseMessages.writeProductionConfig(_:)`.
    case writeProductionConfig = 11
    case readProductionConfig = 12
    case readOperationalConfig = 13
    /// Takes a configuration: `VerisenseMessages.writeOperationalConfig(_:)`.
    case writeOperationalConfig = 14
    case writeDisconnectDeviceSide = 15
    case readRwcSchedule = 16
    case readFlashLookupTable = 17
    case readSensorEventLog = 18
    case readRecordBufferDetails = 19
    /// Takes the production configuration: `VerisenseMessages.readBleLinkParameters(_:)`.
    case readBleLinkParameters = 20
    /// Takes the production configuration: `VerisenseMessages.writeBleLinkOptimisation(_:)`.
    case writeBleLinkOptimisation = 21
    case writeEraseProductionConfiguration = 22
    case writeEraseOperationalConfiguration = 23
    case writeClearPendingEvents = 24
    /// Erases the logged data and the flash lookup table.
    case writeEraseLoggedData = 25
    /// Turns the application's DFU service on over BLE, or over USB reboots a unit on bootloader v3
    /// into it; a unit on bootloader v2 NACKs it over USB (`VerisenseDfu.usbDfuRefused(header:)`).
    case writeDfuMode = 26

    /// Whether the request takes something, and is built by the method named for it.
    var takesSomething: Bool {
        switch self {
        case .writeTime, .writeProductionConfig, .writeOperationalConfig, .readBleLinkParameters,
            .writeBleLinkOptimisation:
            true
        default:
            false
        }
    }
}

/// The payloads the library reads, each with its C ABI code (SHIMMER_VERISENSE_PAYLOAD_).
public enum VerisensePayloadKind: Int32, CaseIterable, Sendable {
    /// The STATUS and STATUS2 responses.
    case status = 1
    /// With what its board decides: the charger chip and whether the battery is a fixed LiPo.
    case productionConfig = 2
    case time = 3
    case pendingEvents = 4
    case rwcSchedule = 5
    /// An entry per buffer.
    case recordBufferDetails = 6
    /// An entry per event.
    case eventLog = 7
    /// The tail and head, and an entry per bank.
    case flashLookupTable = 8
    /// An entry per bank index.
    case crcErrorBankIndexes = 9
    case bleLinkParameters = 10
}

/// A payload a Verisense sent, read as named fields (`VerisenseMessages.parsePayload(_:_:)`): every
/// kind the same way. `fields` are the payload's own; each of `entries` is one of its entries (a
/// record buffer, an event-log entry, a bank of the flash lookup table, a bank index). A field is a
/// number or text, named as the library names it in every binding ("battery_level_millivolts",
/// "verisense_id"); a field the payload does not hold (a status too short for it, say) is not there.
/// A flag is 1 or 0; an enum's value is text, its name as the Java driver and the firmware write it
/// ("CHARGING", "BATTERY_VOLTAGE").
public struct VerisensePayload: Equatable, Sendable {
    public var kind: VerisensePayloadKind
    public var fields: FieldRecord
    public var entries: [FieldRecord]
}

/// What a notification completed: a message, or bytes skipped.
public enum VerisenseReceived: Equatable, Sendable {
    /// A message: its header byte (the command in the high nibble, the property in the low) and its
    /// payload, possibly empty.
    case message(header: UInt8, payload: Data)
    /// Bytes skipped: bytes no message the device sends can start with, or that started a stream
    /// message whose CRC failed.
    case dropped(Int)
}

/// A Verisense's messages on one BLE link, from the shimmer-host-core library every platform
/// uses, here through its C ABI. A Verisense speaks its own protocol, not LogAndStream: messages of
/// a header byte, a payload length and the payload.
///
/// `request(_:)` and the methods named for the requests that take something build each request the
/// host writes, as one write: as the Java driver's VerisenseProtocolByteCommunication writes it, or
/// as the firmware's protocol document gives it where the driver has none. A request the firmware
/// would refuse is refused here, with `ShimmerLibraryError.refused` and why. `receive(_:)` takes each
/// notification as it arrived, and returns the messages it completed and the bytes skipped before
/// one: a message may arrive across notifications, and several in one. One not finished is kept
/// until `reset()`, which the host calls as it writes each request. `parsePayload(_:_:)` reads a
/// message's payload as named fields. Which reply answers which request, and when to give up
/// waiting, are the host's.
///
///     let m = VerisenseMessages()
///     try link.write(m.request(.readStatus))
///     for case .message(_, let payload) in try m.receive(notification) {
///         let status = try m.parsePayload(.status, payload)
///     }
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseMessages {
    private let m: OpaquePointer

    public init() {
        guard let m = shimmer_host_core_verisense_new() else {
            preconditionFailure("the shimmer-host-core library could not make a Verisense's messages")
        }
        self.m = m
    }

    deinit {
        shimmer_host_core_verisense_free(m)
    }

    /// A request that takes nothing. Throws `ShimmerLibraryError.invalidArgument` for one that takes
    /// something: use the method named for it.
    public func request(_ request: VerisenseRequest) throws -> Data {
        if request.takesSomething {
            throw ShimmerLibraryError.invalidArgument("\(request) takes something: use the method named for it")
        }
        return try build(request, 0, Data())
    }

    /// Sets the device's clock to `timeMs`, milliseconds since 1970 on the clock the host means it to
    /// keep. Throws `ShimmerLibraryError.refused` for a time before 1970.
    public func writeTime(_ timeMs: Int64) throws -> Data {
        try build(.writeTime, timeMs, Data())
    }

    /// Writes a production configuration. Throws `ShimmerLibraryError.refused` outside 11 to 56
    /// bytes, which the firmware refuses.
    public func writeProductionConfig(_ config: Data) throws -> Data {
        try build(.writeProductionConfig, 0, config)
    }

    /// Writes an operational configuration (`VerisenseOperationalConfig.bytes`). Throws
    /// `ShimmerLibraryError.refused` under 50 bytes, which the firmware refuses.
    public func writeOperationalConfig(_ config: Data) throws -> Data {
        try build(.writeOperationalConfig, 0, config)
    }

    /// A production configuration to write, all 56 bytes, from its fields, for
    /// `VerisenseSession.writeProductionConfig` (C ABI 53): the ID's 12 hex digits; the board's hardware
    /// version and the firmware version (0 to 255, the internal ones to 65535); the passkey ID (2
    /// characters), the passkey (6 digits) and the advertising name's prefix (up to 32 characters),
    /// each nil or empty where it is not to be set; and whether its BLE DFU service is on at boot.
    /// Throws `ShimmerLibraryError.refused`, with the library's reason, for a field that is not right,
    /// and `ShimmerLibraryError.invalidArgument` for a number out of its range or text holding a NUL.
    public func buildProductionConfig(
        verisenseId: String, hardwareMajor: Int, hardwareMinor: Int, hardwareInternal: Int,
        firmwareMajor: Int, firmwareMinor: Int, firmwareInternal: Int, passkeyId: String? = nil,
        passkey: String? = nil, advertisingNamePrefix: String? = nil, dfuEnabled: Bool = true
    ) throws -> Data {
        let texts: [String] = [verisenseId, passkeyId ?? "", passkey ?? "", advertisingNamePrefix ?? ""]
        for text in texts where text.utf8.contains(0) {
            throw ShimmerLibraryError.invalidArgument("a production configuration's text cannot hold a NUL")
        }
        let numbers: [Int] = [
            hardwareMajor, hardwareMinor, hardwareInternal, firmwareMajor, firmwareMinor, firmwareInternal,
        ]
        let versions: [UInt32] = numbers.map { UInt32(exactly: $0) ?? .max }
        let code = shimmer_host_core_verisense_build_production_config(
            m, texts[0], versions[0], versions[1], versions[2], versions[3], versions[4], versions[5],
            texts[1], texts[2], texts[3], dfuEnabled ? 1 : 0)
        if code == SHIMMER_ERROR_ARGUMENT {
            throw ShimmerLibraryError.invalidArgument(
                "a production configuration's hardware or firmware version is out of its range: \(numbers)")
        }
        try check(code)
        return built()
    }

    /// Reads the BLE link's parameters, from firmware v1.04.023 on: `productionConfig` is the
    /// production configuration the device sent, whose firmware decides; nil where it has not been
    /// read. Throws `ShimmerLibraryError.refused` before v1.04.023, or where the firmware is not known.
    public func readBleLinkParameters(_ productionConfig: Data?) throws -> Data {
        try build(.readBleLinkParameters, 0, productionConfig ?? Data())
    }

    /// Asks the device to speed the BLE link up, as `readBleLinkParameters(_:)`.
    public func writeBleLinkOptimisation(_ productionConfig: Data?) throws -> Data {
        try build(.writeBleLinkOptimisation, 0, productionConfig ?? Data())
    }

    /// One notification, as it arrived: the messages it completed, and the bytes skipped, in order.
    public func receive(_ notification: Data) throws -> [VerisenseReceived] {
        try check(withBytes(notification) { shimmer_host_core_verisense_receive(m, $0, $1) })
        var received: [VerisenseReceived] = []
        while case let kind = shimmer_host_core_verisense_next_received(m), kind != SHIMMER_VERISENSE_RECEIVED_NONE {
            if kind == SHIMMER_VERISENSE_RECEIVED_MESSAGE {
                var count: UInt32 = 0
                let payload = shimmer_host_core_verisense_received_payload(m, &count)
                let header = UInt8(truncatingIfNeeded: shimmer_host_core_verisense_received_header(m))
                received.append(.message(header: header, payload: data(payload, count)))
            } else {
                received.append(.dropped(Int(shimmer_host_core_verisense_received_dropped(m))))
            }
        }
        return received
    }

    /// Drops the bytes of a message not yet finished: call it as each request is written, so that a
    /// reply no longer awaited cannot take the next reply's bytes.
    public func reset() throws {
        try check(shimmer_host_core_verisense_reset(m))
    }

    /// Reads a payload as named fields. Throws `ShimmerLibraryError.refused` with why for a payload
    /// shorter than the firmware ever sends, or of a shape it never sends.
    public func parsePayload(_ kind: VerisensePayloadKind, _ payload: Data) throws -> VerisensePayload {
        try check(withBytes(payload) { shimmer_host_core_verisense_parse_payload(m, kind.rawValue, $0, $1) })
        let records = (0..<shimmer_host_core_verisense_payload_record_count(m)).map { r in
            FieldRecord(
                fields: (0..<shimmer_host_core_verisense_payload_field_count(m, r)).map { i -> Field in
                    let key = string(shimmer_host_core_verisense_payload_field_key(m, r, i)) ?? ""
                    if let text = string(shimmer_host_core_verisense_payload_field_text(m, r, i)) {
                        return Field(key: key, value: .text(text))
                    }
                    return Field(
                        key: key, value: .number(shimmer_host_core_verisense_payload_field_number(m, r, i)))
                })
        }
        return VerisensePayload(
            kind: kind, fields: records.first ?? FieldRecord(fields: []), entries: Array(records.dropFirst()))
    }

    /// Whether a data response's payload passes its CRC: the host answers it with
    /// `.writeLoggedDataAck`, or `.writeLoggedDataNack` when it fails.
    public static func crcCheck(_ payload: Data) -> Bool {
        withBytes(payload) { shimmer_host_core_verisense_crc_check($0, $1) } == 1
    }

    // MARK: Internals

    private func build(_ request: VerisenseRequest, _ timeMs: Int64, _ data: Data) throws -> Data {
        try check(withBytes(data) { shimmer_host_core_verisense_request(m, request.rawValue, timeMs, $0, $1) })
        return built()
    }

    /// The request, or the production configuration, last built.
    private func built() -> Data {
        var count: UInt32 = 0
        let bytes = shimmer_host_core_verisense_request_bytes(m, &count)
        return data(bytes, count)
    }

    /// A call's outcome: a refusal throws with the core's reason, read at once.
    private func check(_ code: Int32) throws {
        if code == SHIMMER_ERROR_REFUSED {
            throw ShimmerLibraryError.refused(string(shimmer_host_core_verisense_refusal(m)) ?? "")
        }
        try ShimmerHostCore.check(code)
    }
}

/// A Verisense's board and firmware, as its production configuration gives them.
public struct VerisenseBoard: Equatable, Sendable {
    public var hardwareMajor: Int
    public var hardwareMinor: Int
    public var firmwareMajor: Int
    public var firmwareMinor: Int
    public var firmwareInternal: Int

    public init(hardwareMajor: Int, hardwareMinor: Int, firmwareMajor: Int, firmwareMinor: Int, firmwareInternal: Int) {
        self.hardwareMajor = hardwareMajor
        self.hardwareMinor = hardwareMinor
        self.firmwareMajor = firmwareMajor
        self.firmwareMinor = firmwareMinor
        self.firmwareInternal = firmwareInternal
    }
}

/// A Verisense's operational configuration under edit, from the shimmer-host-core library: made
/// from the bytes the device sent (`.readOperationalConfig`) on the board and firmware its
/// production configuration gives, and padded to the second-generation layout's 92 bytes, so that
/// every field is there. The host writes `bytes` with `VerisenseMessages.writeOperationalConfig(_:)`.
///
/// Settings are numbers by name ("accel1_rate", "bluetooth_enabled", ...): `settings` lists those
/// the board and firmware have, each with a label and its options where it is a choice, worded as
/// the firmware's documentation words them; every one can be set. `set(_:to:)` writes a setting
/// into its field alone, a value past the field's limits held to them. Sensors are turned on and off
/// by name ("accel1", "gsr", ...): a sensor turned on whose rate is off gets a rate, and a rate is
/// turned off with the last sensor sharing it. After any change Bluetooth and USB are kept as the
/// firmware keeps them: never both off, and Bluetooth on for firmware before v2.01.003 or of no
/// known version. Each change returns what else it made, one note each. A change that is refused
/// (no such setting or sensor, a code the firmware reserves) throws `ShimmerLibraryError.refused` with
/// the core's reason, and changes nothing.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseOperationalConfig {
    /// The core's configuration, for `VerisenseDataStream`.
    let c: OpaquePointer

    /// The operational configuration a Verisense sent, on the board and firmware its production
    /// configuration gives (its payload's hardware_major, hardware_minor, firmware_major,
    /// firmware_minor and firmware_internal). Throws `ShimmerLibraryError.invalidArgument` for a board
    /// that is not a Verisense's, fewer than the 50 bytes the firmware takes, or bytes that are not a
    /// configuration.
    public init(_ data: Data, board: VerisenseBoard) throws {
        let handle = withBytes(data) {
            shimmer_host_core_verisense_config_new(
                UInt32(clamping: board.hardwareMajor), UInt32(clamping: board.hardwareMinor),
                UInt32(clamping: board.firmwareMajor), UInt32(clamping: board.firmwareMinor),
                UInt32(clamping: board.firmwareInternal), $0, $1)
        }
        guard let handle else {
            throw ShimmerLibraryError.invalidArgument(
                "not a Verisense's operational configuration: a board that is not a Verisense's, fewer than 50 bytes, or bytes that are not one"
            )
        }
        c = handle
    }

    deinit {
        shimmer_host_core_verisense_config_free(c)
    }

    /// The bytes as edited so far, to write with `VerisenseMessages.writeOperationalConfig(_:)`.
    public var bytes: Data {
        var count: UInt32 = 0
        let bytes = shimmer_host_core_verisense_config_bytes(c, &count)
        return data(bytes, count)
    }

    /// The settings this board and firmware have: every one a number, and settable.
    public var settings: [Setting] {
        (0..<shimmer_host_core_verisense_config_setting_count(c)).map { i -> Setting in
            let options = (0..<shimmer_host_core_verisense_config_setting_option_count(c, i)).map { j in
                SettingOption(
                    value: shimmer_host_core_verisense_config_setting_option_value(c, i, j),
                    label: string(shimmer_host_core_verisense_config_setting_option_label(c, i, j)) ?? "")
            }
            return Setting(
                key: string(shimmer_host_core_verisense_config_setting_key(c, i)) ?? "",
                label: string(shimmer_host_core_verisense_config_setting_label(c, i)) ?? "",
                isText: false, readOnly: nil, options: options)
        }
    }

    /// A setting's value: the code or number its field holds. Throws for a setting this
    /// configuration does not have.
    public func get(_ key: String) throws -> Int64 {
        var value: Int64 = 0
        try check(shimmer_host_core_verisense_config_get(c, key, &value))
        return value
    }

    /// Writes a setting into its field alone; what else that changed (Bluetooth and USB kept as the
    /// firmware keeps them), one note each. Throws `ShimmerLibraryError.refused` with why for a setting
    /// this configuration does not have, or a code the firmware reserves.
    @discardableResult
    public func set(_ key: String, to value: Int64) throws -> [String] {
        try check(shimmer_host_core_verisense_config_set(c, key, value))
        return notes()
    }

    /// The sensors this board can turn on, by name (e.g. "accel1", "gsr").
    public var sensors: [String] {
        (0..<shimmer_host_core_verisense_config_sensor_count(c)).map {
            string(shimmer_host_core_verisense_config_sensor_key(c, $0)) ?? ""
        }
    }

    /// Whether a sensor is on. Throws for a sensor this board does not have.
    public func sensorEnabled(_ key: String) throws -> Bool {
        let on = shimmer_host_core_verisense_config_sensor_enabled(c, key)
        if on < 0 {
            throw ShimmerLibraryError.refused("this board has no sensor \(key)")
        }
        return on == 1
    }

    /// Turns a sensor on or off; what else that changed (its rate, Bluetooth and USB), one note
    /// each. Throws `ShimmerLibraryError.refused` with why for a sensor this board does not have.
    @discardableResult
    public func setSensorEnabled(_ key: String, _ on: Bool) throws -> [String] {
        try check(shimmer_host_core_verisense_config_set_sensor_enabled(c, key, on ? 1 : 0))
        return notes()
    }

    /// Whether this board and firmware stream the PPG only while the algorithm hub runs
    /// (`algo_hub` on): a Pulse+ from revision 9 on firmware before v2.02.000, where the board
    /// offers the hub (`algo_hub`, from firmware v1.04.023) (C ABI 29).
    public var ppgNeedsAlgorithmHub: Bool {
        shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(c) == 1
    }

    /// What in the bytes as they are leaves the algorithm hub sending nothing, or the PPG empty or
    /// saturated: each issue's key (`ppg_without_algorithm_hub`, `algorithm_report_mode_off`,
    /// `algorithm_afe_off`) and what it means. Nothing is changed: show them, and let the user
    /// decide (C ABI 29).
    public func algorithmHubIssues() -> [(key: String, message: String)] {
        (0..<shimmer_host_core_verisense_config_issue_count(c)).map {
            (
                key: string(shimmer_host_core_verisense_config_issue_key(c, $0)) ?? "",
                message: string(shimmer_host_core_verisense_config_issue(c, $0)) ?? ""
            )
        }
    }

    // MARK: Internals

    private func notes() -> [String] {
        (0..<shimmer_host_core_verisense_config_note_count(c)).map {
            string(shimmer_host_core_verisense_config_note(c, $0)) ?? ""
        }
    }

    /// A change's outcome: a refusal throws with the core's reason, read at once.
    private func check(_ code: Int32) throws {
        if code == SHIMMER_ERROR_REFUSED {
            throw ShimmerLibraryError.refused(string(shimmer_host_core_verisense_config_refusal(c)) ?? "")
        }
        try ShimmerHostCore.check(code)
    }
}

// MARK: - A Verisense's data

/// One of a data block's channels: the Java driver's name for it ("Accel1_X") and its calibrated
/// values' units ("m/(s^2)"), and whether the block holds its raw values (false for a channel the
/// driver computes).
public struct VerisenseDataChannel: Equatable, Sendable {
    public var name: String
    public var units: String
    public var hasRaw: Bool
}

/// A Verisense's data block, decoded by the library into samples as the Java driver decodes them,
/// each value calibrated with its sensor's default calibration: a streamed payload's
/// (`VerisenseDataStream.decode(_:)`) or a logged file's (`VerisenseDataFile`).
///
/// `fields` are the block's own, named fields as a payload's are: "sensor_id", "end_ticks",
/// "end_time_ms" (its last sample's), "sampling_rate" (the rate its samples are timed at) and
/// "continuous" (1 if it follows on from the sensor's block before it, 0 if not; not there for the
/// sensor's first); a file's block adds "index" (its place in its payload), "uc_end_time_ms", "run"
/// (START, GAP or MIDDAY_OR_MIDNIGHT, where a new run of the sensor's samples starts) and "split_at"
/// (the first of its samples after midday or midnight), where it has them.
///
/// Its samples are columns: `channels`, in the order the samples first hold them; `times`, every
/// sample's time in milliseconds (on the microcontroller's clock for a streamed block, the
/// real-world clock's for a file's); and each channel's `calibrated` and `raw` values over the
/// samples. A value is NaN where the sample does not hold the channel (an LSM6DSV block holds its
/// accel's samples, then its gyro's, then its mag's, each timed on its own), and a raw value where
/// the channel has none.
public struct VerisenseDataBlock: Equatable, Sendable {
    public var fields: FieldRecord
    public var channels: [VerisenseDataChannel]
    public var times: [Double]
    /// Each channel's calibrated values, in the order of `channels`, one per sample.
    public var calibrated: [[Double]]
    /// Each channel's raw values, as `calibrated`.
    public var raw: [[Double]]

    /// A channel's calibrated values, by its name; nil for one the block does not hold.
    public func values(_ channel: String) -> [Double]? {
        channels.firstIndex { $0.name == channel }.map { calibrated[$0] }
    }

    /// A channel's raw values, by its name; nil for one the block does not hold.
    public func rawValues(_ channel: String) -> [Double]? {
        channels.firstIndex { $0.name == channel }.map { raw[$0] }
    }
}

/// A block the core gave, copied out of it.
func verisenseBlock(_ b: OpaquePointer?) -> VerisenseDataBlock {
    let fields = fieldRecord(
        shimmer_host_core_verisense_block_field_count(b),
        key: { shimmer_host_core_verisense_block_field_key(b, $0) },
        number: { shimmer_host_core_verisense_block_field_number(b, $0) },
        text: { shimmer_host_core_verisense_block_field_text(b, $0) })
    let channels = (0..<shimmer_host_core_verisense_block_channel_count(b)).map { i -> VerisenseDataChannel in
        VerisenseDataChannel(
            name: string(shimmer_host_core_verisense_block_channel_name(b, i)) ?? "",
            units: string(shimmer_host_core_verisense_block_channel_units(b, i)) ?? "",
            hasRaw: shimmer_host_core_verisense_block_channel_has_raw(b, i) == 1)
    }
    var count: UInt32 = 0
    let timesPointer = shimmer_host_core_verisense_block_times(b, &count)
    let times = doubles(timesPointer, count)
    let calibratedPointer = shimmer_host_core_verisense_block_calibrated(b, &count)
    let calibrated = doubles(calibratedPointer, count)
    let rawPointer = shimmer_host_core_verisense_block_raw(b, &count)
    let raw = doubles(rawPointer, count)
    let n = times.count
    let byChannel = { (values: [Double]) -> [[Double]] in
        (0..<channels.count).map { c -> [Double] in Array(values[c * n..<(c + 1) * n]) }
    }
    return VerisenseDataBlock(
        fields: fields, channels: channels, times: times, calibrated: byChannel(calibrated),
        raw: byChannel(raw))
}

/// A Verisense's stream of data, decoded by the shimmer-host-core library every platform uses,
/// here through its C ABI. Made from the device's operational configuration (a copy, with its board
/// and firmware: an edit afterwards does not reach it), it decodes the payload of each STREAMING
/// message in turn (`decode(_:)`) into a `VerisenseDataBlock`, carrying what one block passes to
/// the next: the minutes the ticks have wrapped, counted from the stream's first block, so that its
/// times are on the microcontroller's clock from then; the battery's charge; and each sensor's last
/// block, which says whether the next follows on. A new stream starts afresh.
///
///     let s = VerisenseDataStream(config)
///     for case .message(0x3A, let payload) in try m.receive(notification) {
///         let block = try s.decode(payload)
///     }
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseDataStream {
    private let s: OpaquePointer

    /// A stream decoded with this operational configuration's sensors.
    public init(_ config: VerisenseOperationalConfig) {
        guard let s = shimmer_host_core_verisense_stream_new(config.c) else {
            preconditionFailure("the shimmer-host-core library could not make a stream")
        }
        self.s = s
    }

    deinit {
        shimmer_host_core_verisense_stream_free(s)
    }

    /// Decodes a STREAMING message's payload (its CRC passed) into the stream's next block. Throws
    /// `ShimmerLibraryError.refused` with why for one the core cannot decode: too short for a block, a
    /// sensor ID with no decoder, a sensor the configuration has off, a rate that is off, samples
    /// that are not whole.
    public func decode(_ payload: Data) throws -> VerisenseDataBlock {
        let code = withBytes(payload) { shimmer_host_core_verisense_stream_decode(s, $0, $1) }
        if code == SHIMMER_ERROR_REFUSED {
            throw ShimmerLibraryError.refused(string(shimmer_host_core_verisense_stream_refusal(s)) ?? "")
        }
        try ShimmerHostCore.check(code)
        return verisenseBlock(shimmer_host_core_verisense_stream_block(s))
    }

    /// Calibrates the inertial sensors' samples from the next block on with the device's blob (a
    /// copy): each sensor with the blob's block at the range it is at, and with its default where the
    /// blob has none. nil goes back to the defaults.
    public func setCalibration(_ calibration: VerisenseCalibration?) throws {
        try ShimmerHostCore.check(shimmer_host_core_verisense_stream_set_calibration(s, calibration?.c))
    }
}

/// A binary file a Verisense logged and a host synced (a `.bin`, whole), read by the library as
/// ASM_PC's file parser reads it: `read(_:)` reads one alone, `recoverRtc(_:)` one device's
/// together. `payloads` are those read, in order; `problems` what could not be read, or is warned
/// of, each a record of fields whose "kind" is CUT_SHORT, ERASED, CRC, UNSUPPORTED_DESIGN,
/// UNREADABLE, NOT_DECODED, LIGHT_RATE, CLOCK_NOT_RECOVERED or HUB_PPG_COLUMNS (a warning, with its
/// text). A file is always read: what cannot be is a problem.
public struct VerisenseDataFile: Equatable, Sendable {
    /// A payload of the file: its `fields` ("offset" in the file; its header's "index", "length",
    /// "design", firmware and board, "reset_reason", "reset_counter", "first_index_after_reset"; on
    /// a Pulse+ from revision 9 from firmware v2.02.000 "ppg_fw_control", 1 where the firmware ran
    /// the PPG itself, and then "ppg_led_green_ma", "ppg_led_ir_ma" and "ppg_led_red_ma"; and
    /// "ppg_both_pds", 1 where its PPG blocks hold both photodiodes of each colour; its
    /// footer's "temperature_raw", "temperature_c" and "battery_mv"; "start_time_ms" and
    /// "end_time_ms" on the real-world clock; from payload design v10 "uc_start_time_ms",
    /// "uc_end_time_ms", "rwc_offset_ms" and "clock_set"; and "restart", CONFIGURATION_CHANGED,
    /// RESET or MIDDAY_OR_MIDNIGHT, where the parser starts afresh), and its `blocks`, decoded on
    /// the real-world clock.
    public struct Payload: Equatable, Sendable {
        public var fields: FieldRecord
        public var blocks: [VerisenseDataBlock]
    }

    public var payloads: [Payload]
    public var problems: [FieldRecord]

    /// Reads one file, alone; its inertial sensors' samples calibrated with the device's blob where
    /// one is given (which blob the file was recorded against, its payloads' calibration CRC, is the
    /// host's to match).
    public static func read(_ file: Data, calibration: VerisenseCalibration? = nil) -> VerisenseDataFile {
        verisenseFiles([file], recover: false, calibration: calibration)[0]
    }

    /// Reads one device's files together, in order, with ASM_PC's RTC recovery: the payloads a
    /// device stored before its clock was set take their real-world time from the next payload of
    /// the same boot with it set, and those that cannot are each a CLOCK_NOT_RECOVERED problem.
    public static func recoverRtc(_ files: [Data], calibration: VerisenseCalibration? = nil) -> [VerisenseDataFile] {
        verisenseFiles(files, recover: true, calibration: calibration)
    }
}

/// Files read through the core, alone or together with RTC recovery, copied out of it.
func verisenseFiles(_ files: [Data], recover: Bool, calibration: VerisenseCalibration?) -> [VerisenseDataFile] {
    guard let f = shimmer_host_core_verisense_files_new() else {
        preconditionFailure("the shimmer-host-core library could not make a files handle")
    }
    defer { shimmer_host_core_verisense_files_free(f) }
    if let calibration {
        _ = shimmer_host_core_verisense_files_set_calibration(f, calibration.c)
    }
    for file in files {
        _ = withBytes(file) { shimmer_host_core_verisense_files_read(f, $0, $1) }
    }
    if recover {
        _ = shimmer_host_core_verisense_files_recover_rtc(f)
    }
    return (0..<shimmer_host_core_verisense_files_count(f)).map { i -> VerisenseDataFile in
        let payloads = (0..<shimmer_host_core_verisense_files_payload_count(f, i)).map {
            p -> VerisenseDataFile.Payload in
            VerisenseDataFile.Payload(
                fields: fieldRecord(
                    shimmer_host_core_verisense_files_payload_field_count(f, i, p),
                    key: { shimmer_host_core_verisense_files_payload_field_key(f, i, p, $0) },
                    number: { shimmer_host_core_verisense_files_payload_field_number(f, i, p, $0) },
                    text: { shimmer_host_core_verisense_files_payload_field_text(f, i, p, $0) }),
                blocks: (0..<shimmer_host_core_verisense_files_block_count(f, i, p)).map {
                    verisenseBlock(shimmer_host_core_verisense_files_block(f, i, p, $0))
                })
        }
        let problems = (0..<shimmer_host_core_verisense_files_problem_count(f, i)).map {
            k -> FieldRecord in
            fieldRecord(
                shimmer_host_core_verisense_files_problem_field_count(f, i, k),
                key: { shimmer_host_core_verisense_files_problem_field_key(f, i, k, $0) },
                number: { shimmer_host_core_verisense_files_problem_field_number(f, i, k, $0) },
                text: { shimmer_host_core_verisense_files_problem_field_text(f, i, k, $0) })
        }
        return VerisenseDataFile(payloads: payloads, problems: problems)
    }
}
