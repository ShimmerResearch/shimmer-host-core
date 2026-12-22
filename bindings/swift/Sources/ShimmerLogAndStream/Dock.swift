import CShimmerHostCore
import Foundation
import ShimmerHostCore

// The dock protocol (C ABI 17).

/// What a `DockProtocol` call asked, by the C ABI's fixed codes (SHIMMER_DOCK_REQUEST_).
public enum DockRequest: Int32, CaseIterable, Sendable {
    case readBattery = 0
    case readRealTimeClock = 1
    case setRealTimeClock = 2
    case readConfiguration = 3
    case writeConfiguration = 4
    case readExpansionBoardMemory = 5
    case writeExpansionBoardMemory = 6
    case readBluetoothModuleVersion = 7
    case readClockSetTime = 8
    case writeExpansionBoardId = 9
    case enterBootloader = 10
    /// The docked calibration (C ABI 48).
    case readCalibrationFlags = 11
    case readCalibrationDump = 12
    case clearCalibrationFlag = 13
}

/// How it ended, by the C ABI's fixed codes (SHIMMER_DOCK_).
public enum DockOutcome: Int32, CaseIterable, Sendable {
    case complete = 0
    /// BAD_CMD: the device does not take that component and property.
    case badCommand = 1
    /// BAD_ARG: it takes that property with another length or argument.
    case badArgument = 2
    /// BAD_CRC: it received the request damaged; asking again may work.
    case badCrc = 3
    /// No reply within 500 ms.
    case unanswered = 4
    /// The reply's own CRC failed.
    case damagedReply = 5
    /// The reply does not hold what its property holds.
    case malformedReply = 6
    /// The link was lost, or the protocol failed, first.
    case unfinished = 7
    /// The calibration image changed during each of three reads (C ABI 48): a Bluetooth write
    /// landed between its pages every time.
    case changedDuringRead = 8
}

/// How a `DockProtocol` request ended (`Event.dock`): every call but `connect` and
/// `startFactoryTest` ends with exactly one, in the order the calls were made.
public struct DockResult: Equatable, Sendable {
    public var request: DockRequest
    public var outcome: DockOutcome
    /// What was done, or why not; for a complete `readBluetoothModuleVersion`, the module's own
    /// text (empty if the firmware has none).
    public var message: String

    public var complete: Bool { outcome == .complete }

    /// The request and the outcome as the C ABI gives them.
    public var values: [Double] { [Double(request.rawValue), Double(outcome.rawValue)] }

    /// From DOCK_RESULT's values and message; nil for codes this binding does not know.
    public init?(values v: [Double], message: String) {
        guard v.count >= 2, let request = DockRequest(rawValue: Int32(v[0])),
            let outcome = DockOutcome(rawValue: Int32(v[1]))
        else { return nil }
        self.request = request
        self.outcome = outcome
        self.message = message
    }
}

/// The docked unit's calibration in RAM, as a CALIBRATION_DUMP gives it (`Event.calibrationDump`,
/// C ABI 48): its flags and change count, and the image `DockProtocol.readCalibrationDump` read.
public struct DockCalibrationDump: Equatable, Sendable {
    /// The flags; bit 0 is `DockProtocol.calibrationRamNewer` (`ramNewer`).
    public var flags: Int
    /// The count of changes to the image since the unit booted, 8 bits and wrapping.
    public var count: Int
    /// The image: its two length bytes and as many as they say, a calibration dump as the card's
    /// calibration file holds one (`CalibrationCodecs.parseDump(_:)` reads it). Empty for
    /// `DockProtocol.readCalibrationFlags`, which reads the flags alone.
    public var image: Data

    /// The flags' bit 0: undocking will write the image in RAM over the card's calibration file.
    /// Clear, undocking loads the card's file. A Shimmer3R on a USB-C cable, in no dock, writes the
    /// card's file itself and leaves this clear, so the host's view of the file may be out of date.
    public var ramNewer: Bool { flags & DockProtocol.calibrationRamNewer != 0 }

    public init(flags: Int, count: Int, image: Data) {
        self.flags = flags
        self.count = count
        self.image = image
    }

    /// From CALIBRATION_DUMP's values and bytes; nil without its two values.
    public init?(values v: [Double], image: Data?) {
        guard v.count >= 2, let flags = Int(exactly: v[0]), let count = Int(exactly: v[1]) else { return nil }
        self.init(flags: flags, count: count, image: image ?? Data())
    }
}

/// The dock protocol: what a Shimmer3R speaks over its USB-C port, and a docked Shimmer3 over its
/// dock's UART, as the Java driver's CommsProtocolWiredShimmerViaDock speaks it. A different
/// protocol from the Bluetooth one, with no streaming: the device's identity, its configuration,
/// battery and clock, its expansion board's memory (where its names are), the Bluetooth module's
/// version, the factory self-test and (C ABI 48) the calibration in its RAM.
///
/// Driven as `LogAndStreamProtocol` is: the host opens the serial port (bindings/HOST.md), calls
/// `connect()`, passes every chunk it reads to `receive(_:)`, calls `tick()` when `nextDeadline` is
/// due, writes each of `Output.writes` as one write, and calls `linkLost(reason:)` when the port
/// goes. Every request ends with one DOCK_RESULT (`Event.dock`), in the order made; calls made while
/// one is under way wait their turn. Both clocks default to now.
///
/// Not thread-safe: one thread (or one actor) at a time. One object serves one port; the core's dock
/// is freed with it.
public final class DockProtocol {
    /// The expansion board memory the dock reaches: host offsets 0 to 2031.
    public static let expansionBoardMemorySize = Int(SHIMMER_LOGANDSTREAM_DOCK_EXPANSION_BOARD_MEMORY_SIZE)
    /// The calibration flags' bit 0 (C ABI 48): undocking will write the image in RAM over the
    /// card's calibration file (`DockCalibrationDump.ramNewer`).
    public static let calibrationRamNewer = Int(SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER)
    /// The most calibration image the unit holds in RAM, in bytes (C ABI 48).
    public static let calibrationRamSize = Int(SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE)
    /// Where the name record is in that memory, and its size.
    public static let nameRecordOffset = UInt32(SHIMMER_LOGANDSTREAM_NAME_RECORD_OFFSET)
    public static let nameRecordSize = UInt32(SHIMMER_LOGANDSTREAM_NAME_RECORD_SIZE)

    private let d: OpaquePointer

    public init() {
        guard let d = shimmer_host_core_logandstream_dock_new() else {
            preconditionFailure("the shimmer-host-core library could not make a dock")
        }
        self.d = d
    }

    deinit {
        shimmer_host_core_logandstream_dock_free(d)
    }

    // MARK: Calls from the host

    /// Call once the port is open: identifies the device (its MAC, asked twice if need be, its
    /// versions and expansion board) and reads its configuration; INITIALISED and READY, or an
    /// ERROR and FAILED.
    public func connect(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_connect($0, $1, $2) }
    }

    /// Bytes read from the port, in the order they arrived.
    public func receive(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { d, m, w in
            withBytes(data) { shimmer_host_core_logandstream_dock_receive(d, $0, $1, m, w) }
        }
    }

    /// Call when `nextDeadline` is due: a reply not come in 500 ms ends its request.
    public func tick(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_tick($0, $1, $2) }
    }

    /// The port went: every request not yet ended ends unfinished; DISCONNECTED for good.
    public func linkLost(reason: String, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_link_lost($0, reason, $1, $2) }
    }

    /// READ BAT VALUE, as the Java driver's readBattStatus: a BATTERY, then its result.
    public func readBattery(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_battery($0, $1, $2) }
    }

    /// READ CURR_LOCAL_TIME, as the Java driver's readCurrentTime: a REAL_TIME_CLOCK, then its
    /// result.
    public func readRealTimeClock(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_real_time_clock($0, $1, $2) }
    }

    /// Sets the device's clock to `wallMs` when the frame is sent (WRITE RTC_CFG_TIME).
    public func setRealTimeClock(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_set_real_time_clock($0, $1, $2) }
    }

    /// Reads the configuration again, as `connect()` reads it, into `configuration`.
    public func readConfiguration(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_configuration($0, $1, $2) }
    }

    /// Writes the device's whole configuration as the host built it (`editConfiguration()`): the
    /// 128-byte chunks that differ from what it holds, then read back. Its result counts the chunks
    /// written and the bytes the device stored otherwise. Bytes of another length fail the protocol.
    /// From C ABI 31, while `clockWithConfiguration` is on, the device's clock is set to `wallMs`
    /// first, even when no chunk differs; if the device does not acknowledge it, no chunk is sent.
    public func writeConfiguration(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { d, m, w in
            withBytes(data) { shimmer_host_core_logandstream_dock_write_configuration(d, $0, $1, m, w) }
        }
    }

    /// Whether `writeConfiguration(_:)` sets the device's clock to the wall clock first (WRITE
    /// RTC_CFG_TIME, stamped when sent), as Consensys writes a docked device's configuration
    /// (BasicDock.CallableWriteConfig; C ABI 31). True unless turned off. Setting it sends
    /// nothing; a write takes it as it is when the write is called.
    public var clockWithConfiguration: Bool {
        get { shimmer_host_core_logandstream_dock_clock_with_configuration(d) == 1 }
        set { _ = shimmer_host_core_logandstream_dock_set_clock_with_configuration(d, newValue ? 1 : 0) }
    }

    /// Reads `length` bytes of the expansion board's memory from host `offset` (0 to 2031), in
    /// chunks of 128: an EXPANSION_BOARD_MEMORY, then its result. A range outside the memory fails
    /// the protocol.
    public func readExpansionBoardMemory(
        offset: UInt32, length: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_expansion_board_memory($0, offset, length, $1, $2) }
    }

    /// Writes bytes to the expansion board's memory at host `offset`, in chunks of 128.
    public func writeExpansionBoardMemory(
        offset: UInt32, _ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { d, m, w in
            withBytes(data) { shimmer_host_core_logandstream_dock_write_expansion_board_memory(d, offset, $0, $1, m, w) }
        }
    }

    /// READ RADIO_BLUETOOTH BT_FW_VER, as the Java driver's readBtFwVersion: complete, the result's
    /// message is the module's own text (empty if the firmware has none).
    public func readBluetoothModuleVersion(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_bluetooth_module_version($0, $1, $2) }
    }

    /// Runs the factory self-test's suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states),
    /// as over Bluetooth: FACTORY_TESTING, then one FACTORY_TEST_RESULT with the report, then READY.
    /// Calls made meanwhile wait.
    public func startFactoryTest(suite: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_start_factory_test($0, suite, $1, $2) }
    }

    /// READ RTC_CFG_TIME, as the Java driver's readRealWorldClockConfigTime: the time the device's
    /// clock was last set to, the result's message, and `clockSetTime` then (C ABI 21).
    public func readClockSetTime(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_clock_set_time($0, $1, $2) }
    }

    /// WRITE CARD_ID, as the Java driver's writeDaughterCardId: bytes into the expansion board's
    /// 16-byte identity page at `offset`, then the page read back and the board it names taken into
    /// `deviceIdentity` (C ABI 21). A range outside the page fails the protocol.
    public func writeExpansionBoardId(
        offset: UInt32, _ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { d, m, w in
            withBytes(data) { shimmer_host_core_logandstream_dock_write_expansion_board_id(d, offset, $0, $1, m, w) }
        }
    }

    /// WRITE ENTER_BOOTLOADER, as the Java driver's writeJumpToBootloaderMode: a Shimmer3R reboots
    /// into its bootloader `seconds` from now, 0 cancelling one armed before (C ABI 21). A Shimmer3,
    /// and a Shimmer3R before LogAndStream v1.00.027, are not sent it: `.badCommand` at once.
    public func enterBootloader(seconds: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_enter_bootloader($0, seconds, $1, $2) }
    }

    /// Programs the board's identity, its SR number (C ABI 24), as Consensys's factory build does
    /// (DockManager.writeExpansionBoardId): the whole 16-byte identity page at offset 0, written and
    /// read back as `writeExpansionBoardId` does, its result that request's. A page that reads back
    /// other than written ends `.malformedReply`; an ID of 0 or 255 is not sent, `.badArgument` at
    /// once. Throws for a value past 255.
    public func writeExpansionBoard(
        boardId: UInt32, revision: UInt32, specialRevision: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) {
            shimmer_host_core_logandstream_dock_write_expansion_board($0, boardId, revision, specialRevision, $1, $2)
        }
    }

    // MARK: The docked calibration (C ABI 48)

    // While a unit is docked the card is the host's, so a calibration written over Bluetooth stays
    // in RAM and the unit sets a flag; undocking then writes the image in RAM over the card's
    // calibration file. Firmware without it answers each BAD_CMD: `.badCommand`, its message saying
    // it is not supported, and the dock stays READY.

    /// READ CALIB_DUMP with length 0 (C ABI 48): a CALIBRATION_DUMP with the flags and the change
    /// count and no image (`Event.calibrationDump`), then its result, whose message says what the
    /// flag means.
    public func readCalibrationFlags(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_calibration_flags($0, $1, $2) }
    }

    /// Reads the calibration image in the unit's RAM, whole (C ABI 48): READ CALIB_DUMP in pages of
    /// 128 from offset 0, for as long as its first two bytes say; one CALIBRATION_DUMP with the
    /// image, then its result. If the change count moves between pages, a Bluetooth write landed
    /// between them: a DISCARDED, and the image is read again from offset 0; after three reads that
    /// each changed, `.changedDuringRead`. A length past `calibrationRamSize` ends `.malformedReply`.
    public func readCalibrationDump(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_read_calibration_dump($0, $1, $2) }
    }

    /// WRITE CALIB_DUMP 0 (C ABI 48): clears the flag, so that at undock the unit loads the card's
    /// calibration file rather than writing its image in RAM over it. Clear it only once the file
    /// the unit should take is written: cleared before, a calibration written over Bluetooth while
    /// docked is given up.
    public func clearCalibrationFlag(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_dock_clear_calibration_flag($0, $1, $2) }
    }

    // MARK: Queries

    /// DISCONNECTED, CONNECTING, READY, FAILED or FACTORY_TESTING.
    public var state: State {
        get throws {
            let code = shimmer_host_core_logandstream_dock_state(d)
            try check(code)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return state
        }
    }

    /// When to call `tick()` next, on the monotonic clock; nil if nothing is pending.
    public var nextDeadline: UInt64? {
        let deadline = shimmer_host_core_logandstream_dock_next_deadline(d)
        return deadline < 0 ? nil : UInt64(deadline)
    }

    /// The MAC the device answered READ MAC with, 12 upper-case hex digits; nil before.
    public var macAddress: String? {
        string(shimmer_host_core_logandstream_dock_mac_address(d))
    }

    /// The time the device's clock was last set to, in milliseconds since 1970, as
    /// `readClockSetTime()` last read it; nil before.
    public var clockSetTime: Int64? {
        let ms = shimmer_host_core_logandstream_dock_clock_set_time(d)
        return ms.isNaN ? nil : Int64(ms)
    }

    /// The configuration bytes the device holds, as last read; empty before.
    public var configuration: Data {
        var count: UInt32 = 0
        let bytes = shimmer_host_core_logandstream_dock_configuration(d, &count)
        return data(bytes, count)
    }

    /// The device's hardware, firmware and expansion board; nil before the configuration is read.
    public var deviceIdentity: DeviceIdentity? {
        let items = (Int32(SHIMMER_DEVICE_HARDWARE_VERSION)...Int32(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL))
            .map { Int(shimmer_host_core_logandstream_dock_device(d, $0)) }
        guard items.allSatisfy({ $0 >= 0 }) else { return nil }
        return DeviceIdentity(
            hardwareVersion: items[0], firmwareIdentifier: items[1], firmwareMajor: items[2],
            firmwareMinor: items[3], firmwareInternal: items[4], expansionBoardId: items[5],
            expansionBoardRevision: items[6], expansionBoardSpecial: items[7])
    }

    /// The configuration the device holds, to edit as `LogAndStreamProtocol.editConfiguration()`
    /// gives a Bluetooth device's; nil before it is read. Write its bytes with
    /// `writeConfiguration(_:)`.
    public func editConfiguration() -> Configuration? {
        shimmer_host_core_logandstream_config_new_from_dock(d).map(Configuration.init(handle:))
    }

    // MARK: The calibrations, their warnings and the bytes the firmware rewrites (C ABI 36)

    /// The device's calibrations, as `LogAndStreamProtocol.calibrations` gives a connection's: the
    /// configuration's calibration blocks (for the ranges in use) over each sensor's defaults, since
    /// the dock reads no calibration dump. Empty before the configuration is read; listed afresh
    /// each time.
    public var calibrations: [Calibration] {
        (0..<shimmer_host_core_logandstream_dock_calibration_count(d)).map { i in
            var count: UInt32 = 0
            let v = shimmer_host_core_logandstream_dock_calibration_values(d, i, &count)
                .map { Array(UnsafeBufferPointer(start: $0, count: Int(count))) } ?? []
            return Calibration(
                sensorId: Int(shimmer_host_core_logandstream_dock_calibration_sensor_id(d, i)),
                range: Int(shimmer_host_core_logandstream_dock_calibration_range(d, i)),
                sensor: string(shimmer_host_core_logandstream_dock_calibration_sensor_key(d, i)) ?? "",
                rangeLabel: string(shimmer_host_core_logandstream_dock_calibration_range_label(d, i)) ?? "",
                values: v)
        }
    }

    /// What to tell a person about those calibrations, as
    /// `LogAndStreamProtocol.calibrationWarnings` gives a connection's. Empty before the
    /// configuration is read; found afresh each time.
    public var calibrationWarnings: [CalibrationWarning] {
        (0..<shimmer_host_core_logandstream_dock_calibration_warning_count(d)).map { i in
            CalibrationWarning(
                key: string(shimmer_host_core_logandstream_dock_calibration_warning_key(d, i)) ?? "",
                message: string(shimmer_host_core_logandstream_dock_calibration_warning(d, i)) ?? "")
        }
    }

    /// The configuration bytes the firmware rewrites itself on a write, as
    /// `LogAndStreamProtocol.configRewrittenRanges` gives a connection's. Empty before the device's
    /// versions are read.
    public var configRewrittenRanges: [RewrittenRange] {
        (0..<shimmer_host_core_logandstream_dock_config_rewritten_range_count(d)).map { i in
            RewrittenRange(
                start: Int(shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, i)),
                length: Int(shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, i)),
                mask: Int(shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, i)))
        }
    }

    // MARK: The names, in the expansion board's memory

    /// Why this device's firmware has no name record; nil if it has one (and before connect).
    public var namesUnsupported: String? {
        string(shimmer_host_core_logandstream_dock_names_unsupported(d))
    }

    /// Reads a name record, the bytes an EXPANSION_BOARD_MEMORY at `nameRecordOffset` gave: true if
    /// the firmware takes it (it uses its stock names otherwise). The record is then `names`, and
    /// why it is not valid `namesProblem`.
    @discardableResult
    public func readNames(_ record: Data) throws -> Bool {
        let valid = withBytes(record) { shimmer_host_core_logandstream_dock_read_names(d, $0, $1) }
        try check(valid)
        return valid == 1
    }

    /// The record `readNames(_:)` last read: its names, as far as they could be read, and whether
    /// the firmware takes it; nil before.
    public var names: NameRecord? {
        var names = Names(btClassic: "", ble: "", usbProduct: "", usbManufacturer: "")
        for f in NameField.allCases {
            guard let name = string(shimmer_host_core_logandstream_dock_names(d, f.rawValue)) else { return nil }
            names[f] = name
        }
        return NameRecord(names: names, valid: namesProblem == nil)
    }

    /// Why the record `readNames(_:)` last read is not valid; nil if it is, or before one is read.
    public var namesProblem: String? {
        string(shimmer_host_core_logandstream_dock_names_problem(d))
    }

    /// The platform that wrote the record `readNames(_:)` last read (C ABI 47), whether the record
    /// is valid or not; nil before one is read.
    public var namesPlatform: NamePlatform? {
        NamePlatform(rawValue: shimmer_host_core_logandstream_dock_names_platform(d))
    }

    /// The 80-byte record of these names for this device, to write at `nameRecordOffset` with
    /// `writeExpansionBoardMemory(offset:_:)`; nil before the device is identified, or for a name it
    /// would not take (`nameProblem(_:_:)` says why).
    public func buildNames(_ names: Names) -> Data? {
        var count: UInt32 = 0
        let record = shimmer_host_core_logandstream_dock_build_names(
            d, names.btClassic, names.ble, names.usbProduct, names.usbManufacturer, &count)
        return record.map { data($0, count) }
    }

    /// As `LogAndStreamProtocol.nameLimit(_:)`, for the docked device.
    public func nameLimit(_ field: NameField) -> Int {
        Int(shimmer_host_core_logandstream_dock_name_limit(d, field.rawValue))
    }

    /// As `LogAndStreamProtocol.nameProblem(_:_:)`, for the docked device.
    public func nameProblem(_ field: NameField, _ text: String) -> String? {
        string(shimmer_host_core_logandstream_dock_name_problem(d, field.rawValue, text))
    }

    /// As `LogAndStreamProtocol.namePreview(_:_:)`, with the MAC the device answered READ MAC with.
    public func namePreview(_ field: NameField, _ text: String) -> String {
        string(shimmer_host_core_logandstream_dock_name_preview(d, field.rawValue, text)) ?? ""
    }

    /// As `LogAndStreamProtocol.stockName(_:)`, for the docked device.
    public func stockName(_ field: NameField) -> String {
        string(shimmer_host_core_logandstream_dock_stock_name(d, field.rawValue)) ?? ""
    }

    // MARK: Internals

    private func call(_ monotonic: UInt64?, _ wall: UInt64?, _ f: (OpaquePointer, UInt64, UInt64) -> Int32)
        throws -> Output
    {
        try check(f(d, monotonic ?? monotonicMs(), wall ?? wallMs()))
        return try drain()
    }

    /// Everything the last call produced: every write, then every event.
    private func drain() throws -> Output {
        var count: UInt32 = 0
        var writes: [Data] = []
        while let write = shimmer_host_core_logandstream_dock_next_write(d, &count) {
            writes.append(data(write, count))
        }
        var events: [Event] = []
        while case let kind = shimmer_host_core_logandstream_dock_next_event(d), kind != SHIMMER_EVENT_NONE {
            events.append(try event(kind))
        }
        return Output(writes: writes, events: events)
    }

    private func event(_ kind: Int32) throws -> Event {
        guard let type = EventType(rawValue: kind) else { throw ShimmerLibraryError.unknownEvent(kind) }
        if type == .stateChanged {
            let code = shimmer_host_core_logandstream_dock_event_state(d)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return Event(type: type, state: state)
        }
        var count: UInt32 = 0
        let values = doubles(shimmer_host_core_logandstream_dock_event_values(d, &count), count)
        let bytes = shimmer_host_core_logandstream_dock_event_bytes(d, &count).map { data($0, count) }
        return Event(type: type, message: string(shimmer_host_core_logandstream_dock_event_text(d)), values: values, packet: bytes)
    }
}
