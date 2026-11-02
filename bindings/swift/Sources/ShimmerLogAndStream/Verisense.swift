import CShimmerLogAndStream
import Foundation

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

/// A payload field's value: a number or text.
public enum VerisenseValue: Equatable, Sendable {
    case number(Double)
    case text(String)
}

/// One named field of a payload.
public struct VerisenseField: Equatable, Sendable {
    public var key: String
    public var value: VerisenseValue
}

/// Named fields, in the order the library gives them.
public struct VerisenseRecord: Equatable, Sendable {
    public var fields: [VerisenseField]

    /// A field's value; nil for a field the payload does not hold.
    public subscript(key: String) -> VerisenseValue? {
        fields.first { $0.key == key }?.value
    }

    /// A number field's value; nil for a field the payload does not hold, or a text one.
    public func number(_ key: String) -> Double? {
        if case .number(let n) = self[key] { return n }
        return nil
    }

    /// A text field's value; nil for a field the payload does not hold, or a number one.
    public func text(_ key: String) -> String? {
        if case .text(let t) = self[key] { return t }
        return nil
    }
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
    public var fields: VerisenseRecord
    public var entries: [VerisenseRecord]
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

/// A Verisense's messages on one BLE link, from the shimmer-logandstream library every platform
/// uses, here through its C ABI. A Verisense speaks its own protocol, not LogAndStream: messages of
/// a header byte, a payload length and the payload.
///
/// `request(_:)` and the methods named for the requests that take something build each request the
/// host writes, as one write: as the Java driver's VerisenseProtocolByteCommunication writes it, or
/// as the firmware's protocol document gives it where the driver has none. A request the firmware
/// would refuse is refused here, with `LogAndStreamError.refused` and why. `receive(_:)` takes each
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
        guard let m = shimmer_logandstream_verisense_new() else {
            preconditionFailure("the shimmer-logandstream library could not make a Verisense's messages")
        }
        self.m = m
    }

    deinit {
        shimmer_logandstream_verisense_free(m)
    }

    /// A request that takes nothing. Throws `LogAndStreamError.invalidArgument` for one that takes
    /// something: use the method named for it.
    public func request(_ request: VerisenseRequest) throws -> Data {
        if request.takesSomething {
            throw LogAndStreamError.invalidArgument("\(request) takes something: use the method named for it")
        }
        return try build(request, 0, Data())
    }

    /// Sets the device's clock to `timeMs`, milliseconds since 1970 on the clock the host means it to
    /// keep. Throws `LogAndStreamError.refused` for a time before 1970.
    public func writeTime(_ timeMs: Int64) throws -> Data {
        try build(.writeTime, timeMs, Data())
    }

    /// Writes a production configuration. Throws `LogAndStreamError.refused` outside 11 to 56
    /// bytes, which the firmware refuses.
    public func writeProductionConfig(_ config: Data) throws -> Data {
        try build(.writeProductionConfig, 0, config)
    }

    /// Writes an operational configuration (`VerisenseOperationalConfig.bytes`). Throws
    /// `LogAndStreamError.refused` under 50 bytes, which the firmware refuses.
    public func writeOperationalConfig(_ config: Data) throws -> Data {
        try build(.writeOperationalConfig, 0, config)
    }

    /// Reads the BLE link's parameters, from firmware v1.04.023 on: `productionConfig` is the
    /// production configuration the device sent, whose firmware decides; nil where it has not been
    /// read. Throws `LogAndStreamError.refused` before v1.04.023, or where the firmware is not known.
    public func readBleLinkParameters(_ productionConfig: Data?) throws -> Data {
        try build(.readBleLinkParameters, 0, productionConfig ?? Data())
    }

    /// Asks the device to speed the BLE link up, as `readBleLinkParameters(_:)`.
    public func writeBleLinkOptimisation(_ productionConfig: Data?) throws -> Data {
        try build(.writeBleLinkOptimisation, 0, productionConfig ?? Data())
    }

    /// One notification, as it arrived: the messages it completed, and the bytes skipped, in order.
    public func receive(_ notification: Data) throws -> [VerisenseReceived] {
        try check(withBytes(notification) { shimmer_logandstream_verisense_receive(m, $0, $1) })
        var received: [VerisenseReceived] = []
        while case let kind = shimmer_logandstream_verisense_next_received(m), kind != SHIMMER_VERISENSE_RECEIVED_NONE {
            if kind == SHIMMER_VERISENSE_RECEIVED_MESSAGE {
                var count: UInt32 = 0
                let payload = shimmer_logandstream_verisense_received_payload(m, &count)
                let header = UInt8(truncatingIfNeeded: shimmer_logandstream_verisense_received_header(m))
                received.append(.message(header: header, payload: data(payload, count)))
            } else {
                received.append(.dropped(Int(shimmer_logandstream_verisense_received_dropped(m))))
            }
        }
        return received
    }

    /// Drops the bytes of a message not yet finished: call it as each request is written, so that a
    /// reply no longer awaited cannot take the next reply's bytes.
    public func reset() throws {
        try check(shimmer_logandstream_verisense_reset(m))
    }

    /// Reads a payload as named fields. Throws `LogAndStreamError.refused` with why for a payload
    /// shorter than the firmware ever sends, or of a shape it never sends.
    public func parsePayload(_ kind: VerisensePayloadKind, _ payload: Data) throws -> VerisensePayload {
        try check(withBytes(payload) { shimmer_logandstream_verisense_parse_payload(m, kind.rawValue, $0, $1) })
        let records = (0..<shimmer_logandstream_verisense_payload_record_count(m)).map { r in
            VerisenseRecord(
                fields: (0..<shimmer_logandstream_verisense_payload_field_count(m, r)).map { i -> VerisenseField in
                    let key = string(shimmer_logandstream_verisense_payload_field_key(m, r, i)) ?? ""
                    if let text = string(shimmer_logandstream_verisense_payload_field_text(m, r, i)) {
                        return VerisenseField(key: key, value: .text(text))
                    }
                    return VerisenseField(
                        key: key, value: .number(shimmer_logandstream_verisense_payload_field_number(m, r, i)))
                })
        }
        return VerisensePayload(
            kind: kind, fields: records.first ?? VerisenseRecord(fields: []), entries: Array(records.dropFirst()))
    }

    /// Whether a data response's payload passes its CRC: the host answers it with
    /// `.writeLoggedDataAck`, or `.writeLoggedDataNack` when it fails.
    public static func crcCheck(_ payload: Data) -> Bool {
        withBytes(payload) { shimmer_logandstream_verisense_crc_check($0, $1) } == 1
    }

    // MARK: Internals

    private func build(_ request: VerisenseRequest, _ timeMs: Int64, _ data: Data) throws -> Data {
        try check(withBytes(data) { shimmer_logandstream_verisense_request(m, request.rawValue, timeMs, $0, $1) })
        var count: UInt32 = 0
        let bytes = shimmer_logandstream_verisense_request_bytes(m, &count)
        return ShimmerLogAndStream.data(bytes, count)
    }

    /// A call's outcome: a refusal throws with the core's reason, read at once.
    private func check(_ code: Int32) throws {
        if code == SHIMMER_ERROR_REFUSED {
            throw LogAndStreamError.refused(string(shimmer_logandstream_verisense_refusal(m)) ?? "")
        }
        try ShimmerLogAndStream.check(code)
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

/// A Verisense's operational configuration under edit, from the shimmer-logandstream library: made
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
/// (no such setting or sensor, a code the firmware reserves) throws `LogAndStreamError.refused` with
/// the core's reason, and changes nothing.
///
/// Not thread-safe: one thread (or one actor) at a time.
public final class VerisenseOperationalConfig {
    private let c: OpaquePointer

    /// The operational configuration a Verisense sent, on the board and firmware its production
    /// configuration gives (its payload's hardware_major, hardware_minor, firmware_major,
    /// firmware_minor and firmware_internal). Throws `LogAndStreamError.invalidArgument` for a board
    /// that is not a Verisense's, fewer than the 50 bytes the firmware takes, or bytes that are not a
    /// configuration.
    public init(_ data: Data, board: VerisenseBoard) throws {
        let handle = withBytes(data) {
            shimmer_logandstream_verisense_config_new(
                UInt32(clamping: board.hardwareMajor), UInt32(clamping: board.hardwareMinor),
                UInt32(clamping: board.firmwareMajor), UInt32(clamping: board.firmwareMinor),
                UInt32(clamping: board.firmwareInternal), $0, $1)
        }
        guard let handle else {
            throw LogAndStreamError.invalidArgument(
                "not a Verisense's operational configuration: a board that is not a Verisense's, fewer than 50 bytes, or bytes that are not one"
            )
        }
        c = handle
    }

    deinit {
        shimmer_logandstream_verisense_config_free(c)
    }

    /// The bytes as edited so far, to write with `VerisenseMessages.writeOperationalConfig(_:)`.
    public var bytes: Data {
        var count: UInt32 = 0
        let bytes = shimmer_logandstream_verisense_config_bytes(c, &count)
        return data(bytes, count)
    }

    /// The settings this board and firmware have: every one a number, and settable.
    public var settings: [Setting] {
        (0..<shimmer_logandstream_verisense_config_setting_count(c)).map { i -> Setting in
            let options = (0..<shimmer_logandstream_verisense_config_setting_option_count(c, i)).map { j in
                SettingOption(
                    value: shimmer_logandstream_verisense_config_setting_option_value(c, i, j),
                    label: string(shimmer_logandstream_verisense_config_setting_option_label(c, i, j)) ?? "")
            }
            return Setting(
                key: string(shimmer_logandstream_verisense_config_setting_key(c, i)) ?? "",
                label: string(shimmer_logandstream_verisense_config_setting_label(c, i)) ?? "",
                isText: false, readOnly: nil, options: options)
        }
    }

    /// A setting's value: the code or number its field holds. Throws for a setting this
    /// configuration does not have.
    public func get(_ key: String) throws -> Int64 {
        var value: Int64 = 0
        try check(shimmer_logandstream_verisense_config_get(c, key, &value))
        return value
    }

    /// Writes a setting into its field alone; what else that changed (Bluetooth and USB kept as the
    /// firmware keeps them), one note each. Throws `LogAndStreamError.refused` with why for a setting
    /// this configuration does not have, or a code the firmware reserves.
    @discardableResult
    public func set(_ key: String, to value: Int64) throws -> [String] {
        try check(shimmer_logandstream_verisense_config_set(c, key, value))
        return notes()
    }

    /// The sensors this board can turn on, by name (e.g. "accel1", "gsr").
    public var sensors: [String] {
        (0..<shimmer_logandstream_verisense_config_sensor_count(c)).map {
            string(shimmer_logandstream_verisense_config_sensor_key(c, $0)) ?? ""
        }
    }

    /// Whether a sensor is on. Throws for a sensor this board does not have.
    public func sensorEnabled(_ key: String) throws -> Bool {
        let on = shimmer_logandstream_verisense_config_sensor_enabled(c, key)
        if on < 0 {
            throw LogAndStreamError.refused("this board has no sensor \(key)")
        }
        return on == 1
    }

    /// Turns a sensor on or off; what else that changed (its rate, Bluetooth and USB), one note
    /// each. Throws `LogAndStreamError.refused` with why for a sensor this board does not have.
    @discardableResult
    public func setSensorEnabled(_ key: String, _ on: Bool) throws -> [String] {
        try check(shimmer_logandstream_verisense_config_set_sensor_enabled(c, key, on ? 1 : 0))
        return notes()
    }

    // MARK: Internals

    private func notes() -> [String] {
        (0..<shimmer_logandstream_verisense_config_note_count(c)).map {
            string(shimmer_logandstream_verisense_config_note(c, $0)) ?? ""
        }
    }

    /// A change's outcome: a refusal throws with the core's reason, read at once.
    private func check(_ code: Int32) throws {
        if code == SHIMMER_ERROR_REFUSED {
            throw LogAndStreamError.refused(string(shimmer_logandstream_verisense_config_refusal(c)) ?? "")
        }
        try ShimmerLogAndStream.check(code)
    }
}
