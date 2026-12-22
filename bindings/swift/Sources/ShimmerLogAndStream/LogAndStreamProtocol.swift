import CShimmerHostCore
import Foundation
import ShimmerHostCore

/// The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
/// device model behind it: the shimmer-host-core library every platform uses, here through its
/// C ABI.
///
/// The host owns the transport and the clocks. It calls `connect()` once the link is open, passes
/// every received chunk to `receive(_:)`, and calls `tick()` when `nextDeadline` is due. Each call
/// returns an `Output`: the bytes to write, then the events. Nothing here blocks, starts a thread
/// or calls back into the host.
///
/// Every call takes the time on two clocks: `monotonicMs`, which the timeouts use, and `wallMs`,
/// which sets the device's clock and stamps each sample. Both default to now.
///
/// Not thread-safe: one thread (or one actor) at a time. One object serves one link; the core's
/// protocol is freed with it.
public final class LogAndStreamProtocol {
    private let p: OpaquePointer
    /// The columns of every sample, in the order of `Event.values`: known from the INITIALISED
    /// event on, and the same until the next one (a configuration write). Empty before.
    public private(set) var channels: [Channel] = []

    public init() {
        guard let p = shimmer_host_core_logandstream_new() else {
            preconditionFailure("the shimmer-host-core library could not make a protocol")
        }
        self.p = p
    }

    deinit {
        shimmer_host_core_logandstream_free(p)
    }

    /// The core's protocol, for a call on another object that takes this one
    /// (`Configuration.applyFirmwareRules(of:)`).
    var handle: OpaquePointer { p }

    // MARK: Calls from the host

    /// Call once the link is open. The handshake starts from `tick()` once it is quiet.
    public func connect(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_connect($0, $1, $2) }
    }

    /// Bytes received from the device, in the order they arrived.
    public func receive(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            withBytes(data) { shimmer_host_core_logandstream_receive(p, $0, $1, m, w) }
        }
    }

    /// Starts the handshake once the link is quiet, and fires a command timeout if one is due.
    public func tick(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_tick($0, $1, $2) }
    }

    public func startStreaming(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_start_streaming($0, $1, $2) }
    }

    public func stopStreaming(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_stop_streaming($0, $1, $2) }
    }

    /// Runs the firmware's data-rate test for `durationMs`, from READY: the device sends test
    /// packets as fast as the link carries them, and the core counts what arrives, to measure the
    /// link itself. The state is TESTING meanwhile. DATA_RATE_PROGRESS events come every 250 ms,
    /// then exactly one DATA_RATE_RESULT, and the state is READY again. The device refuses the test
    /// while it is logging to its SD card: a result that is not complete.
    public func startDataRateTest(
        durationMs: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_start_data_rate_test($0, durationMs, $1, $2) }
    }

    /// Sets the sampling rate, from READY, as the Java driver's writeShimmerAndSensorsSamplingRate
    /// does: corrected to a rate the device's clock divides to, with every sensor's own rate
    /// re-derived so that each enabled sensor keeps up. The changed configuration is written, read
    /// back and taken in, the state CONFIGURING meanwhile; then an INITIALISED (the channels may
    /// have changed: see `channels`), exactly one CONFIGURATION_RESULT, and READY again. The device
    /// refuses a configuration while it is logging to its SD card: a result that is not complete.
    public func setSamplingRate(_ rateHz: Double, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_set_sampling_rate($0, rateHz, $1, $2) }
    }

    /// Writes configuration bytes the host built, from READY, as the Java driver's writeConfigBytes
    /// does: the device's whole configuration (`configuration`) with the host's changes in it.
    /// Written, read back and reported as `setSamplingRate(_:)`. Bytes of another length than the
    /// device's configuration fail the protocol, as an argument a call does not take does.
    public func writeConfiguration(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { p, m, w in
            withBytes(data) { shimmer_host_core_logandstream_write_configuration(p, $0, $1, m, w) }
        }
    }

    /// Writes the two ExG chips' registers, from READY, as the Java driver's writeEXGConfiguration
    /// does: 20 bytes, chip 1's ten then chip 2's (configuration bytes 10-29, as a `Configuration`
    /// edits them). Each chip that differs from the device's is sent, then the configuration is read
    /// back and reported as `setSamplingRate(_:)`. Another length fails the protocol, as an
    /// argument a call does not take does.
    public func writeExgRegisters(_ registers: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { p, m, w in
            withBytes(registers) { shimmer_host_core_logandstream_write_exg_registers(p, $0, $1, m, w) }
        }
    }

    /// Writes one sensor's calibration at one range, from READY, as the Java driver writes one: its
    /// sensor ID and range, then the offset (3 values), sensitivity (3) and alignment (9, by rows).
    /// The device's whole calibration dump, with that one set, is written, read back and reported
    /// as `setSamplingRate(_:)`. A calibration the device has no place for, or a value that is not
    /// a number, ends with a CONFIGURATION_RESULT that is not complete, and nothing is written.
    /// Throws `ShimmerLibraryError.invalidArgument` if the values are not 3, 3 and 9.
    public func writeCalibration(
        sensorId: UInt32, range: UInt32, offset: [Double], sensitivity: [Double], alignment: [Double],
        monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        for (values, count, what) in [(offset, 3, "offset"), (sensitivity, 3, "sensitivity"), (alignment, 9, "alignment")]
        where values.count != count {
            throw ShimmerLibraryError.invalidArgument("a calibration's \(what) is \(count) values, not \(values.count)")
        }
        return try call(monotonicMs, wallMs) { p, m, w in
            offset.withUnsafeBufferPointer { o in
                sensitivity.withUnsafeBufferPointer { s in
                    alignment.withUnsafeBufferPointer { a in
                        shimmer_host_core_logandstream_write_calibration(
                            p, sensorId, range, o.baseAddress, s.baseAddress, a.baseAddress, m, w)
                    }
                }
            }
        }
    }

    /// Reads the device's clock, from READY, as the Java driver's readRealTimeClock: a
    /// REAL_TIME_CLOCK event when the reply comes.
    public func readRealTimeClock(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_real_time_clock($0, $1, $2) }
    }

    /// Sets the device's clock to the wall clock, from READY, as the handshake does for a device not
    /// logging (the Java driver's writeRealTimeClock).
    public func setRealTimeClock(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_set_real_time_clock($0, $1, $2) }
    }

    /// Sets the device's clock to `atMs`, milliseconds since the Unix epoch, from READY (C ABI 27), as
    /// the Java driver's writeRealWorldClock(long) writes a time it is given: SET_RWC with that time
    /// in the device's ticks. It goes as `setRealTimeClock` goes: no event; unanswered, the protocol
    /// fails.
    public func setRealTimeClockAt(_ atMs: UInt64, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_set_real_time_clock_at($0, atMs, $1, $2) }
    }

    /// Whether the protocol sets the device's clock on its own (C ABI 27), as the Java driver does: at
    /// the handshake (unless the device is logging) and before a logging start from READY. True
    /// unless turned off. Off, the device's clock is set only by `setRealTimeClock` and
    /// `setRealTimeClockAt`. Setting it sends nothing; it can change at any time, and takes effect at
    /// the next handshake or logging start: before `connect`, for the handshake to leave the clock
    /// alone.
    public var autoClock: Bool {
        get { shimmer_host_core_logandstream_auto_clock(p) == 1 }
        set { _ = shimmer_host_core_logandstream_set_auto_clock(p, newValue ? 1 : 0) }
    }

    /// Whether the protocol keeps a quiet READY link awake (C ABI 38), as the Java driver's status
    /// timer does: GET_STATUS once the link has carried nothing for 5 s, never while the device logs
    /// to its SD card. True unless turned off. A byte stream (Bluetooth Classic, USB) slows when it
    /// is left quiet, and its next command could miss its time; BLE does not, so a host turns it off
    /// over `BleLink`. A status asked for (`readStatus`) is read either way. Setting it sends
    /// nothing, and it can change at any time.
    public var keepAlive: Bool {
        get { shimmer_host_core_logandstream_keep_alive(p) == 1 }
        set { _ = shimmer_host_core_logandstream_set_keep_alive(p, newValue ? 1 : 0) }
    }

    /// Whether the protocol writes to the device every 2 s while streaming (C ABI 39), so that the
    /// link never goes quiet from the host's side. False unless turned on. Android puts a Bluetooth
    /// Classic link into sniff mode once the phone has written nothing to it for 5 s, and a device
    /// whose radio accepts sniff (the RN4678) then loses samples; a Mac has not been seen to sniff a
    /// streaming link, and BLE has no sniff mode. It writes DUMMY_COMMAND where the firmware takes it
    /// unanswered, otherwise a status read. Setting it sends nothing, and it can change at any time.
    public var streamKeepAlive: Bool {
        get { shimmer_host_core_logandstream_stream_keep_alive(p) == 1 }
        set { _ = shimmer_host_core_logandstream_set_stream_keep_alive(p, newValue ? 1 : 0) }
    }

    /// Whether the first command after a Shimmer3R's handshake, whichever it is, waits until the
    /// host has written nothing to the device for 2.5 s (C ABI 40). False unless turned on; a host
    /// turns it on for a BLE link on macOS (`BleLink.firstStreamQuiet`). macOS reads a connected
    /// device's name by itself shortly after the app's writes stop, once a link, and a Shimmer3R
    /// that is busy then (streaming hard, sending an SD file, just after a logging start) often
    /// never answers it, after which no write leaves the Mac. With it on, the call changes state at
    /// once as it does (a stream's start to STARTING) and its command is written after the quiet
    /// spell, with no event to say so; `nextDeadline` is when it goes. Nothing waits once the link
    /// has had such a spell, and a Shimmer3 is never held. The name is the first case it covered,
    /// a stream's start. Setting it sends nothing, and it can change at any time.
    public var firstStreamQuiet: Bool {
        get { shimmer_host_core_logandstream_first_stream_quiet(p) == 1 }
        set { _ = shimmer_host_core_logandstream_set_first_stream_quiet(p, newValue ? 1 : 0) }
    }

    /// Whether a Bluetooth stream gets the RealTime channel (C ABI 32): each sample's time on the
    /// device's clock, calibrated, in milliseconds since the Unix epoch, last of the channels, as
    /// log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute
    /// timeline. False unless turned on. Setting it sends nothing, and takes effect when the
    /// channels are next listed (the handshake's INITIALISED, and after a configuration write or an
    /// inquiry): set it before `connect`. The last clock read before the stream
    /// (`readRealTimeClock`) anchors it; `timeline` says how.
    public var sensorClockTime: Bool {
        get { shimmer_host_core_logandstream_sensor_clock_time(p) == 1 }
        set { _ = shimmer_host_core_logandstream_set_sensor_clock_time(p, newValue ? 1 : 0) }
    }

    /// Starts logging to the device's SD card, from READY or while streaming, as the Java driver's
    /// startSDLogging: from READY, the device's clock set first, unless the device is known to be
    /// logging, then START_LOGGING_ONLY; while streaming, START_LOGGING_ONLY alone, its ACK taken
    /// from between two packets. The device then logs on its own, and the state stays as it was. It
    /// ends with one LOGGING_RESULT; an acknowledged start does not say the device logs (it does
    /// only if it can: an SD card in and usable, not docked), so read its status (`readStatus()`).
    /// A start the device does not acknowledge ends not complete, and the link is kept.
    public func startLogging(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_start_logging($0, $1, $2) }
    }

    /// Stops logging to the device's SD card, from READY or while streaming, as the Java driver's
    /// stopSDLogging (STOP_LOGGING_ONLY); it ends as `startLogging()` ends.
    public func stopLogging(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_stop_logging($0, $1, $2) }
    }

    /// Starts streaming and logging to the device's SD card together, from READY, as the Java
    /// driver's startDataLogAndStreaming (START_SDBT): it goes as `startStreaming()` goes, and its
    /// ACK is taken for logging too. The firmware logs only if it can (an SD card in and usable, not
    /// docked) and says nothing more, so read its status (`readStatus()`).
    public func startStreamingAndLogging(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_start_streaming_and_logging($0, $1, $2) }
    }

    /// Stops streaming and logging together, as the Java driver's stopStreamingAndLogging
    /// (STOP_SDBT): while streaming it goes as `stopStreaming()` goes; from READY it stops logging
    /// alone, and ends as `stopLogging()` ends, with one LOGGING_RESULT.
    public func stopStreamingAndLogging(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_stop_streaming_and_logging($0, $1, $2) }
    }

    /// Runs the firmware's factory self-test, from READY: SET_FACTORY_TEST with the suite, 0
    /// everything, 1 the LEDs, 2 the chips, 3 the LEDs in the device's operating states. The
    /// everything and chips suites test the SD card by creating, writing, reading and deleting a
    /// file on it. The device prints its report on the link as plain text, which the protocol
    /// collects; the state is FACTORY_TESTING meanwhile, and a call that needs READY is refused
    /// unsent. It ends with one FACTORY_TEST_RESULT, then READY. A suite the firmware does not run
    /// (above 3, or the LED states on a Shimmer3R before LogAndStream v1.00.031) fails the protocol.
    /// The device's status is read first: a device that is sensing (streaming, or logging to its SD
    /// card), which would refuse the test, is not sent it, and the test ends refused, a DISCARDED
    /// saying why. A status read unanswered does not stop the test. `FactoryTestReport` reads the
    /// report test by test.
    public func startFactoryTest(suite: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws
        -> Output
    {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_start_factory_test($0, suite, $1, $2) }
    }

    /// Reads the Bluetooth module's version, from READY, as the Java driver's readBtFwVersion
    /// (GET_BT_VERSION_STR). It ends with one COMMAND_RESULT, whose message, if complete, is the
    /// module's own text, whole (an RN4678's ends in CR LF), or empty if the firmware has none.
    /// Unanswered, the protocol fails.
    public func readBluetoothModuleVersion(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_bluetooth_module_version($0, $1, $2) }
    }

    /// Flips the red LED, from READY or while streaming, as the Java driver's toggleLed
    /// (TOGGLE_LED). It ends with one COMMAND_RESULT. The device's STATUS says whether the LED is
    /// on: to set it, read the status and toggle if it differs. Unanswered, the protocol fails from
    /// READY; while streaming, the result is not complete after 2 s and the stream carries on.
    public func toggleLed(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_toggle_led($0, $1, $2) }
    }

    /// Has the device rewrite the configuration file on its SD card, from READY (UPD_SDLOG_CFG): it
    /// does if its configuration has changed since the file was written, it has an SD card in and
    /// it is not docked. It ends with one COMMAND_RESULT, not complete if the device refuses it (it
    /// does while logging to its SD card). Unanswered, the protocol fails.
    public func updateSdLogConfig(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_update_sd_log_config($0, $1, $2) }
    }

    // MARK: The last small commands (C ABI 21)
    //
    // Each from READY; a call in another state is refused unsent, a DISCARDED saying why, and the
    // session goes on.

    /// Sets the link's checksum mode, as the Java driver's writeBtCommsCrcMode (SET_CRC): 0 off, or
    /// 1 or 2 bytes of CRC on every frame from the device, framed for from the command on. It ends
    /// with one COMMAND_RESULT; a mode the firmware does not take ends with one at once, not
    /// complete, saying why, and nothing is sent.
    public func setCrcMode(_ mode: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_set_crc_mode($0, mode, $1, $2) }
    }

    /// The link's checksum mode in force: 0 off, or the bytes each frame carries, 1 or 2.
    public var crcMode: Int { Int(shimmer_host_core_logandstream_crc_mode(p)) }

    /// The checksum mode the handshake turns on (C ABI 28), as `setHandshakeCrcMode` left it: 1
    /// unless chosen otherwise.
    public var handshakeCrcMode: Int { Int(shimmer_host_core_logandstream_handshake_crc_mode(p)) }

    /// Chooses the checksum mode the handshake turns on (C ABI 28), for a host that wants the link in
    /// its own mode from the start, without a second SET_CRC (`setCrcMode`) after the handshake: 1
    /// byte by default, as the Java driver; 2; or 0 for none, for which the handshake sends SET_CRC 0,
    /// as a device whose last link dropped unseen keeps that link's mode.
    ///
    /// With none, nothing from the device is checked: a damaged data packet is decoded as a good
    /// sample, a 0xFF met while finding the next frame can be taken for an ACK (an SD download's
    /// too), and a STOP's ACK cannot be told from the stream.
    ///
    /// The handshake sends SET_CRC only where the firmware has it, 1 or 2 only where it keeps
    /// checksums, and 1 byte where it refuses 2; `crcMode` gives the mode in force. Set it before
    /// `connect`: a protocol serves one link, and the setting is read when the firmware version
    /// arrives in the handshake. It sends nothing. Throws `ShimmerLibraryError.invalidArgument` for a
    /// mode other than 0, 1 or 2, the setting left as it was.
    public func setHandshakeCrcMode(_ mode: Int) throws {
        guard (0...2).contains(mode) else {
            throw ShimmerLibraryError.invalidArgument("the handshake's checksum mode is 0, 1 or 2, not \(mode)")
        }
        try check(shimmer_host_core_logandstream_set_handshake_crc_mode(p, UInt32(mode)))
    }

    /// How many frames from the device failed their checksum on this link: data packets and
    /// in-stream replies, each dropped, and replies to commands, reported but not enforced; a
    /// damaged frame once. With checksums off nothing is checked, and it does not move.
    public var crcFailures: UInt64 { shimmer_host_core_logandstream_crc_failures(p) }

    /// Has the device apply its calibration dump again (UPD_CALIB_DUMP), then reads the
    /// configuration back as a configuration write does: one CONFIGURATION_RESULT saying how many
    /// configuration bytes changed. Not complete if the device refuses it (while logging); refused
    /// unsent on a Shimmer3 before LogAndStream v0.6.7.
    public func updateCalibrationDump(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_update_calibration_dump($0, $1, $2) }
    }

    /// Reads the device's whole configuration memory again and replaces the held configuration with
    /// it (C ABI 34): one COMMAND_RESULT (0x8E) saying how many bytes differ from what was held.
    /// Nothing is written. READY only; refused unsent on a Shimmer3 before LogAndStream v0.5.4.
    public func readConfiguration(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_configuration($0, $1, $2) }
    }

    /// Asks the device for its channels again, from READY (C ABI 27): INQUIRY alone, as a
    /// configuration write's read-back ends, taken in as the handshake takes it (`inquiryResponse`).
    /// CONFIGURING meanwhile; then READY, INITIALISED (the channels may have changed) and one
    /// COMMAND_RESULT (0x01). Unanswered, the protocol fails, the result first, not complete.
    public func inquire(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_inquire($0, $1, $2) }
    }

    /// Reads the calibration dump again, from READY (C ABI 27): GET_CALIB_DUMP's pages alone, taken in
    /// as the handshake takes them (`calibrationDump`, nil until the read is whole). CONFIGURING
    /// meanwhile; then READY and one COMMAND_RESULT (0x9A), complete if a whole dump is now held: not
    /// for one whose length reads 0xFFFF (an erased calibration memory). Refused unsent, its result
    /// at once and not complete, on a Shimmer3 before LogAndStream v0.6.7. Unanswered, the protocol
    /// fails, the result first, not complete.
    public func readCalibrationDump(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_calibration_dump($0, $1, $2) }
    }

    /// Sets what the device runs (C ABI 35) by the setting commands the Java
    /// driver sends to a running device, so a sampling rate and sensors can be chosen without a
    /// configuration write. Each command goes only if its
    /// value differs from what the device runs; the channels are then asked for again, and one
    /// CONFIGURATION_RESULT names the settings sent. The firmware copies each value into its configuration image, as a configuration write does, and
    /// the held configuration is not changed (read it afresh). READY only;
    /// a device logging to its SD card refuses them (not complete). A value out of range is an error
    /// and nothing is sent.
    /// `rateHz` zero or less, `sensors` nil (else 3 bytes), `gsrRange` nil (else 0 to 7) and
    /// `internalExpPower` nil each leave that setting as it is.
    public func writeRunningSettings(
        rateHz: Double, sensors: Data? = nil, gsrRange: Int32? = nil, internalExpPower: Bool? = nil,
        monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        let gsr = gsrRange ?? -1
        let power: Int32 = internalExpPower.map { $0 ? 1 : 0 } ?? -1
        return try call(monotonicMs, wallMs) { p, m, w in
            guard let sensors else {
                return shimmer_host_core_logandstream_write_running_settings(p, rateHz, nil, 0, gsr, power, m, w)
            }
            return withBytes(sensors) { shimmer_host_core_logandstream_write_running_settings(p, rateHz, $0, $1, gsr, power, m, w) }
        }
    }

    /// Writes a calibration dump the host built (C ABI 26), from READY, as the Java driver's
    /// writeCalibrationDump: the whole dump, in `calibrationDump`'s form (its two length bytes
    /// first), in chunks of 128 from address 0 (SET_CALIB_DUMP). The firmware applies it once it has
    /// as many bytes as its first two say, to its configuration too, so the configuration and the
    /// dump are read back, as `writeCalibration` does: one CONFIGURATION_RESULT, saying how many
    /// bytes the device holds other than written. Not complete if the device refuses it (while
    /// logging); refused unsent on a Shimmer3 before LogAndStream v0.6.7. No bytes write nothing.
    /// Refused unsent too (a result at once, not complete) unless it is 10 to 1024 bytes and its
    /// first two say how many follow them, as the firmware takes a dump whole.
    public func writeCalibrationDump(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            withBytes(data) { shimmer_host_core_logandstream_write_calibration_dump(p, $0, $1, m, w) }
        }
    }

    /// Reads `length` bytes of the configuration memory from `offset` (0 its first byte), in chunks
    /// of 128 (GET_INFOMEM), leaving `configuration` as it is: one COMMAND_RESULT, and the bytes are
    /// then `memoryRead`. A range outside the configuration fails the protocol and is not sent.
    public func readConfigurationMemory(
        offset: UInt32, length: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_configuration_memory($0, offset, length, $1, $2) }
    }

    /// Puts the bytes into the device's configuration at `offset` and writes it as
    /// `writeConfiguration(_:)` writes, ending as it ends.
    public func writeConfigurationMemory(
        offset: UInt32, _ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            withBytes(data) { shimmer_host_core_logandstream_write_configuration_memory(p, offset, $0, $1, m, w) }
        }
    }

    /// Reads `length` bytes of the expansion board's EEPROM from host `offset` (0 to 2031), in
    /// chunks of 128 (GET_DAUGHTER_CARD_MEM): one COMMAND_RESULT, and the bytes are then
    /// `memoryRead`. A Shimmer3 before LogAndStream v1.00.003 is not sent it.
    public func readExpansionBoardMemory(
        offset: UInt32, length: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_expansion_board_memory($0, offset, length, $1, $2) }
    }

    /// Writes the bytes to the expansion board's EEPROM at host `offset`, in chunks of 128
    /// (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: one COMMAND_RESULT, not complete
    /// if a chunk was refused. Nothing is read back.
    public func writeExpansionBoardMemory(
        offset: UInt32, _ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            withBytes(data) { shimmer_host_core_logandstream_write_expansion_board_memory(p, offset, $0, $1, m, w) }
        }
    }

    /// Programs the board's identity, its SR number (C ABI 24), from READY, as Consensys's factory
    /// build does: the whole 16-byte identity page, `[boardId, revision, specialRevision, 0xFF x 13]`
    /// (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray), by SET_DAUGHTER_CARD_ID
    /// (0x64), then read back and taken into the device. One COMMAND_RESULT (0x64), complete only if
    /// the board read back is the one written; an ID of 0 or 255 ends with one at once, not complete,
    /// and nothing is sent. The device keeps what it decided from its old board at boot until it
    /// restarts. Throws for a value past 255; `SrBoard.list(forHardwareVersion:)` lists the boards to
    /// offer.
    public func writeExpansionBoard(
        boardId: UInt32, revision: UInt32, specialRevision: UInt32, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) {
            shimmer_host_core_logandstream_write_expansion_board($0, boardId, revision, specialRevision, $1, $2)
        }
    }

    /// What the last complete read by address read; nil before one.
    public var memoryRead: MemoryRead? {
        var count: UInt32 = 0
        guard let bytes = shimmer_host_core_logandstream_memory_read(p, &count) else { return nil }
        let read = data(bytes, count)
        let v = doubles(shimmer_host_core_logandstream_memory_read_values(p, &count), count)
        return MemoryRead(command: Int(v[0]), offset: Int(v[1]), bytes: read)
    }

    /// Writes configuration bytes the host built, on any LogAndStream release. Where the release has
    /// configuration memory it is `writeConfiguration(_:)`. On a Shimmer3 before LogAndStream v0.5.4
    /// the bytes are the settings `editOlderConfiguration()` edits, and each setting that changed
    /// goes out by its own command, as the Java driver's configureFromClone sends them, then an
    /// INQUIRY reads them back. A refusal (NACK) ends the commands there; bytes that change what no
    /// command carries are refused unsent.
    public func configure(_ data: Data, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            withBytes(data) { shimmer_host_core_logandstream_configure(p, $0, $1, m, w) }
        }
    }

    // MARK: The event channel and audio recording (C ABI 22)
    //
    // Each from READY; a call in another state is refused unsent, a DISCARDED saying why, and the
    // session goes on. No version says whether a
    // firmware has the event channel, and one release has to be asked whether it records audio, so
    // a host asks: the two probes. `editConfiguration()` offers configuration byte 232's settings
    // (button_mode, log_triggers, ttl_input) only once the device has said it has the event
    // channel, and byte 233's (audio_mode, sound_level) only once it has said it records audio:
    // probe first, then take the configuration to edit.

    /// Asks whether the firmware has the event channel, without changing anything (SET_FEATURE with
    /// the event stream off, as a link starts): one EVENT_STREAM_RESULT (`Event.eventStream`),
    /// complete if the device acknowledged it, and `eventChannel` answers from then on. A NACK says
    /// the firmware has none; firmware older than SET_FEATURE (a Shimmer3 before LogAndStream
    /// v1.00.017, a Shimmer3R before v1.00.052) is not sent it, and has none.
    public func probeEventChannel(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_probe_event_channel($0, $1, $2) }
    }

    /// Opts this link in to the event channel's records (`enabled` true) or out: one
    /// EVENT_STREAM_RESULT (`Event.eventStream`), complete if the device acknowledged it, enabled as
    /// asked. Once in, each record comes as an EVENT_RECORD (`Event.eventRecord`): the inputs' state
    /// at the opt-in first, then every button and TTL edge and every loss, whether the device is
    /// idle, streaming, logging or sending a file from its card; not during the data-rate test or
    /// the factory test, so opt out before either. It lasts for this link only. A record can come
    /// after packets sampled later than its edge: order by its ticks.
    public func setEventStream(_ enabled: Bool, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_set_event_stream($0, enabled ? 1 : 0, $1, $2) }
    }

    /// Reads the event channel's status (GET_EVENT_CHANNEL_STATUS): an EVENT_CHANNEL_STATUS
    /// (`Event.eventChannelStatus`). It is sent only once the device has said it has the event
    /// channel (`probeEventChannel()`); otherwise a DISCARDED says so.
    public func readEventChannelStatus(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_event_channel_status($0, $1, $2) }
    }

    /// Asks whether the firmware records audio: one AUDIO_SUPPORT (`Event.audioSupport`), and
    /// `audio` answers from then on. LogAndStream v1.01.026 is the first release with it and is not
    /// asked: its version says yes, as every earlier release's and every Shimmer3's says no. Only
    /// v1.01.025 is sent GET_AUDIO_STATUS: a reply within a second says yes, silence no, and does
    /// not fail the protocol. Raw audio records speech: see `Configuration.audioModeRecordsSpeech(_:)`.
    public func probeAudio(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_probe_audio($0, $1, $2) }
    }

    /// Reads the audio recorder's status (GET_AUDIO_STATUS): an AUDIO_STATUS (`Event.audioStatus`).
    /// It is sent only once the device has said it records audio (`probeAudio()`); otherwise a
    /// DISCARDED says so. The STATUS event carries the recorder too (`DeviceStatus.audioRecording`
    /// and `audioFault`), which a device pushes whenever either changes.
    public func readAudioStatus(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_audio_status($0, $1, $2) }
    }

    /// Whether the firmware has the event channel and configuration byte 232, as the device
    /// answered `probeEventChannel()`; nil until it has been asked.
    public var eventChannel: Bool? {
        let answer = shimmer_host_core_logandstream_event_channel(p)
        return answer < 0 ? nil : answer == 1
    }

    /// Whether the firmware records audio and has configuration byte 233, as `probeAudio()` found;
    /// nil until the device has been asked.
    public var audio: Bool? {
        let answer = shimmer_host_core_logandstream_audio(p)
        return answer < 0 ? nil : answer == 1
    }

    // MARK: The SD card over Bluetooth
    //
    // A Shimmer3R on LogAndStream v1.01.011 or later. Each call is from READY and ends with one
    // SD_RESULT; a device or path that cannot take it is refused at once, nothing sent. Paths are 1
    // to 96 characters of printable ASCII, "/" for the card's root. The device refuses them all
    // while it senses, logs or streams, and while docked or on USB.

    /// The card's free and total space (SD_FREE_SPACE): the result's figures are the free and total
    /// KiB. The device mounts and reads the card's filesystem, which can take seconds. Unanswered
    /// within 20 s, the protocol fails.
    public func sdFreeSpace(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_sd_free_space($0, $1, $2) }
    }

    /// Up to 16 entries of a directory from the `start`th (SD_LIST_DIR): the result's entries, and
    /// its figures the start and 1 if more follow (ask again from the start plus the entries
    /// given). Unanswered within 5 s, the protocol fails.
    public func sdListDirectory(
        _ path: String, start: UInt16 = 0, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            path.withCString { shimmer_host_core_logandstream_sd_list_directory(p, $0, UInt32(start), m, w) }
        }
    }

    /// A file's or directory's size and date (SD_FILE_STAT): complete, the result's one entry,
    /// named by its path.
    public func sdFileInfo(_ path: String, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            path.withCString { shimmer_host_core_logandstream_sd_file_info(p, $0, m, w) }
        }
    }

    /// Deletes a file or an empty directory inside data/, or events/ and audio/ on
    /// firmware that writes them (SD_DELETE); the device refuses anything
    /// else.
    public func sdDelete(_ path: String, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            path.withCString { shimmer_host_core_logandstream_sd_delete(p, $0, m, w) }
        }
    }

    /// Downloads a file from `offset` (0, or the bytes already held, to resume) to its end, in
    /// windows of 128 KiB (SD_FILE_READ): TRANSFERRING, each verified run of bytes an SD_DATA in
    /// order, a bad block or a stalled window asked for again (three times in a row at most), then
    /// the SD_RESULT, complete at the end of the file, its figures the end (where to resume), the
    /// windows, the re-reads and the start; then READY.
    public func sdDownload(
        _ path: String, offset: UInt64 = 0, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil
    ) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            path.withCString { shimmer_host_core_logandstream_sd_download(p, $0, offset, m, w) }
        }
    }

    /// Stops a download under way (SD_TRANSFER_ABORT): the window's status and the abort's
    /// ACK, in either order, or 2 s, end it.
    public func sdAbort(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_sd_abort($0, $1, $2) }
    }

    /// Where a file downloaded from `cardPath` goes for Consensys to import it ("Import Data From
    /// Backup Directory"): `<importStamp>/<the device's MAC, 12 lower-case hex digits>/<cardPath>`,
    /// `importStamp` this host's local time as yyyy-MM-dd_HH.mm.ss. Without a MAC, the session
    /// folder's device name, else Unknown_Shimmer. Empty for a card path that would leave the folder
    /// a host chose (`..`, an empty name, a `\` or a `:` in one, and the like): write no file for it.
    public func sdBackupPath(_ cardPath: String, importStamp: String) -> String {
        cardPath.withCString { card in
            importStamp.withCString { string(shimmer_host_core_logandstream_sd_backup_path(p, card, $0)) }
        } ?? ""
    }

    /// The path of a data path's companion of a kind (C ABI 22): the event file, the audio WAV or
    /// the audio fingerprint file the firmware writes beside a data file, each kind under a root of
    /// its own on the card. `kind` is a kind's `index` (`SdCompanionKind.all` lists them). A
    /// folder's companion is a folder (`data/T_1/S-000` is `events/T_1/S-000`); a data file's is a
    /// file, with the kind's extension `fileExtension`, an index into the kind's `extensions`,
    /// where its files have one (`data/T_1/S-000/001` is `audio/T_1/S-000/001.WAV`); nil for a
    /// folder, and for a kind whose files have none. Nil when `dataPath` is not under data/, and
    /// for a kind or an extension out of range. Pairing by path is a first guess: a copied file is
    /// paired by its header, whose `file_open_ticks` or `data_file_ticks` is the data file's own
    /// initial timestamp (`FileRecords`).
    public func sdCompanionPath(_ dataPath: String, kind: Int, fileExtension: Int? = nil) -> String? {
        guard let kindIndex = UInt32(exactly: kind) else { return nil }
        let extensionIndex: Int32 = fileExtension.map { Int32(clamping: $0) } ?? SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION
        return dataPath.withCString {
            string(shimmer_host_core_logandstream_sd_companion_path(p, $0, kindIndex, extensionIndex))
        }
    }

    /// The data path a companion path belongs with (C ABI 22), the other way from
    /// `sdCompanionPath(_:kind:fileExtension:)`: `audio/T_1/S-000/001.AFP` is `data/T_1/S-000/001`.
    /// Nil when `path` is under no kind's root.
    public func sdDataPath(forCompanion path: String) -> String? {
        path.withCString { string(shimmer_host_core_logandstream_sd_data_path_for_companion(p, $0)) }
    }

    // MARK: The device's names
    //
    // The brand record in the expansion board's EEPROM. Only a Shimmer3R on LogAndStream v1.01.009
    // or later, or a Shimmer3 on v1.01.004 or later, has it; on another each call says so at once
    // and sends nothing. From READY.

    /// Reads the name record (GET_DAUGHTER_CARD_MEM): a NAMES_RESULT, and the record is `names`.
    public func readNames(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_names($0, $1, $2) }
    }

    /// Writes the names (SET_DAUGHTER_CARD_MEM), then reads them back: a NAMES_RESULT, complete if
    /// read back as written. A name the device would not take (`nameProblem`) is refused unsent;
    /// the device refuses the write while logging. It takes them at its next Bluetooth start.
    public func writeNames(_ names: Names, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            names.btClassic.withCString { c in
                names.ble.withCString { b in
                    names.usbProduct.withCString { u in
                        names.usbManufacturer.withCString { shimmer_host_core_logandstream_write_names(p, c, b, u, $0, m, w) }
                    }
                }
            }
        }
    }

    /// Writes this hardware's stock names, as `writeNames` does.
    public func restoreStockNames(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_restore_stock_names($0, $1, $2) }
    }

    /// Arms (or disarms) the device's reboot when the link drops (SET_FEATURE), so that it takes
    /// new names: one-shot, skipped while it is sensing. A COMMAND_RESULT.
    public func setRebootOnDisconnect(_ arm: Bool, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_set_reboot_on_disconnect($0, arm ? 1 : 0, $1, $2) }
    }

    /// The name record last read, or read back after a write; nil before.
    public var names: NameRecord? {
        let valid = shimmer_host_core_logandstream_names_valid(p)
        guard valid >= 0 else { return nil }
        var names = Names(btClassic: "", ble: "", usbProduct: "", usbManufacturer: "")
        for f in NameField.allCases {
            names[f] = string(shimmer_host_core_logandstream_names(p, f.rawValue)) ?? ""
        }
        return NameRecord(names: names, valid: valid == 1)
    }

    /// The most characters of `field` this device carries (8 for a Shimmer3's BLE prefix).
    /// The platform that wrote the name record last read (C ABI 47), whether the record is valid
    /// or not; nil before a record is read.
    public var namesPlatform: NamePlatform? {
        NamePlatform(rawValue: shimmer_host_core_logandstream_names_platform(p))
    }

    public func nameLimit(_ field: NameField) -> Int {
        Int(shimmer_host_core_logandstream_name_limit(p, field.rawValue))
    }

    /// Why this device's Bluetooth module may not be updated; nil if it may (a Shimmer3R on
    /// LogAndStream v1.01.022 or later). Not known before the handshake.
    public var if820Unsupported: String? {
        string(shimmer_host_core_if820_unsupported(p))
    }

    /// `if820Unsupported`'s reason as a code a host acts on (C ABI 47): `.none` if the module may
    /// be updated, `.unknown` before the handshake.
    public var if820UnsupportedReason: If820Unsupported {
        get throws {
            let reason = shimmer_host_core_if820_unsupported_reason(p)
            try check(reason)
            guard let known = If820Unsupported(rawValue: reason) else {
                throw ShimmerLibraryError.refusedCall(reason)
            }
            return known
        }
    }

    /// An IF820's version from its banner (`readBluetoothModuleVersion`'s text), e.g. "1.4.18.18";
    /// nil for another module.
    public func if820ModuleVersion(_ banner: String) -> String? {
        banner.withCString { string(shimmer_host_core_if820_module_version(p, $0)) }
    }

    /// Why this device's Bluetooth module may not take an image (C ABI 48), as `if820Unsupported`,
    /// for an image that is a test build when `testBuild`: one needs LogAndStream v1.01.027 or
    /// later, the first that names the build the module runs; any other v1.01.022 or later. Nil if
    /// it may.
    public func if820Unsupported(testBuild: Bool) -> String? {
        string(shimmer_host_core_if820_unsupported_for(p, testBuild ? 1 : 0))
    }

    /// `if820Unsupported(testBuild:)`'s reason as a code (C ABI 48).
    public func if820UnsupportedReason(testBuild: Bool) throws -> If820Unsupported {
        let reason = shimmer_host_core_if820_unsupported_reason_for(p, testBuild ? 1 : 0)
        try check(reason)
        guard let known = If820Unsupported(rawValue: reason) else {
            throw ShimmerLibraryError.refusedCall(reason)
        }
        return known
    }

    /// The Infineon test build an IF820 runs, from its banner (C ABI 48): "test_249" for
    /// `..., build=test_249`, which LogAndStream v1.01.027 and later add. Nil for a public release
    /// and for another module.
    public func if820ModuleBuild(_ banner: String) -> String? {
        banner.withCString { string(shimmer_host_core_if820_module_build(p, $0)) }
    }

    /// The Bluetooth module's label, as every app shows it (C ABI 48), from
    /// `readBluetoothModuleVersion`'s text: "IF820 v1.4.18.18 test_249", "RN4678 v1.23". A text no
    /// rule knows comes back as it came, on one line; nil for an empty text (no module read).
    public func bluetoothModuleLabel(_ text: String) -> String? {
        text.withCString { string(shimmer_host_core_logandstream_bluetooth_module_label(p, $0)) }
    }

    /// Why `text` cannot be `field` on this device: empty, too long, not printable ASCII, a comma;
    /// nil if it can.
    public func nameProblem(_ field: NameField, _ text: String) -> String? {
        text.withCString { string(shimmer_host_core_logandstream_name_problem(p, field.rawValue, $0)) }
    }

    /// The name `text` makes on this device, e.g. "Acme-2F31-BT" (XXXX before the MAC is known).
    public func namePreview(_ field: NameField, _ text: String) -> String {
        text.withCString { string(shimmer_host_core_logandstream_name_preview(p, field.rawValue, $0)) } ?? ""
    }

    /// This hardware's stock name.
    public func stockName(_ field: NameField) -> String {
        string(shimmer_host_core_logandstream_stock_name(p, field.rawValue)) ?? ""
    }

    /// Reads the battery now, as the Java driver's readBattery: a BATTERY event when the reply
    /// comes. While streaming, it comes among the packets; in another state than READY or
    /// STREAMING, it is read once the device is READY or streaming again. A read already on its way
    /// is not asked for twice.
    public func readBattery(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_battery($0, $1, $2) }
    }

    /// Reads the device's status now, as the Java driver's readStatusLogAndStream: a STATUS event
    /// when the reply comes. As `readBattery()`.
    public func readStatus(monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { shimmer_host_core_logandstream_read_status($0, $1, $2) }
    }

    /// The host lost the link. The protocol then stays DISCONNECTED.
    public func linkLost(reason: String, monotonicMs: UInt64? = nil, wallMs: UInt64? = nil) throws -> Output {
        try call(monotonicMs, wallMs) { p, m, w in
            reason.withCString { shimmer_host_core_logandstream_link_lost(p, $0, m, w) }
        }
    }

    // MARK: Queries

    public var state: State {
        get throws {
            let code = shimmer_host_core_logandstream_state(p)
            try check(code)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return state
        }
    }

    /// When to call `tick()` next, on the monotonic clock; nil if nothing is pending.
    public var nextDeadline: UInt64? {
        let deadline = shimmer_host_core_logandstream_next_deadline(p)
        return deadline < 0 ? nil : UInt64(deadline)
    }

    /// The sampling rate in Hz, from the handshake; NaN before.
    public var samplingRate: Double {
        shimmer_host_core_logandstream_sampling_rate(p)
    }

    /// The configuration bytes the device holds, as the handshake or the last write read them back;
    /// empty before. See `writeConfiguration(_:)`.
    public var configuration: Data {
        var count: UInt32 = 0
        let bytes = shimmer_host_core_logandstream_configuration(p, &count)
        return data(bytes, count)
    }

    /// The device's calibration dump as the handshake, or the read-back after a configuration or
    /// dump write, read it (C ABI 26): its two length bytes, then as many bytes as they say, as the
    /// device sent them. What `writeCalibrationDump(_:)` takes. Nil while no complete dump is held:
    /// on a Shimmer3 before LogAndStream v0.6.7, which has none; before the handshake reads it; from
    /// a write's start until its read-back has read it again; and when its length reads 0xFFFF (an
    /// erased calibration memory) or more than is read, which leaves the dump unapplied.
    public var calibrationDump: Data? {
        var count: UInt32 = 0
        guard let bytes = shimmer_host_core_logandstream_calibration_dump(p, &count) else { return nil }
        return data(bytes, count)
    }

    /// The last inquiry reply, the handshake's or the one after a configuration write (C ABI 26):
    /// its payload after the response's opcode (0x02), without the link's checksum. That is the
    /// divider (2 bytes, least significant first), the sensors' configuration bytes (4 on a
    /// Shimmer3, 7 on a Shimmer3R), the channel count, the buffer size, then the channel IDs in
    /// packet order. Nil before an inquiry is answered.
    public var inquiryResponse: Data? {
        var count: UInt32 = 0
        guard let bytes = shimmer_host_core_logandstream_inquiry_response(p, &count) else { return nil }
        return data(bytes, count)
    }

    /// The last inquiry reply's channel IDs, in the order of the data packet (C ABI 26): empty for a
    /// device with no sensor on, nil before an inquiry is answered.
    public var inquiryChannelIds: Data? {
        var count: UInt32 = 0
        guard let bytes = shimmer_host_core_logandstream_inquiry_channel_ids(p, &count) else { return nil }
        return data(bytes, count)
    }

    /// The last status the device sent, the reply to a GET_STATUS or one it pushed unasked (C ABI
    /// 26): its status bytes as received, without the frame's ACK, 0x8A and 0x71 or the link's
    /// checksum (1 byte on a Shimmer3, 2 on a Shimmer3R from LogAndStream v1.00.024). Nil before a
    /// status. It is the latest status received by the last call that gave the core input, not
    /// necessarily the STATUS event being handled: two statuses in one receive (a read's reply and
    /// a push in one notification) are two STATUS events, and while the first is handled this, and
    /// `statusPushed`, are already the second's.
    public var statusBytes: Data? {
        var count: UInt32 = 0
        guard let bytes = shimmer_host_core_logandstream_status_bytes(p, &count) else { return nil }
        return data(bytes, count)
    }

    /// Whether the last status (`statusBytes`) was pushed by the firmware unasked (true), or
    /// answered a GET_STATUS the core sent (false); nil before a status. The core tells them by
    /// when they come: a status that arrives while a GET_STATUS is awaited is taken as its reply,
    /// and one that arrives when none is awaited as pushed, even the late reply to a read it gave
    /// up on.
    public var statusPushed: Bool? {
        let pushed = shimmer_host_core_logandstream_status_pushed(p)
        return pushed < 0 ? nil : pushed == 1
    }

    /// The configuration bytes the firmware rewrites itself on a write (the Bluetooth MAC address and
    /// the SD configuration-file flag's bit), for this device's layout; empty before the handshake.
    public var configRewrittenRanges: [RewrittenRange] {
        (0..<shimmer_host_core_logandstream_config_rewritten_range_count(p)).map { i in
            RewrittenRange(
                start: Int(shimmer_host_core_logandstream_config_rewritten_range_start(p, i)),
                length: Int(shimmer_host_core_logandstream_config_rewritten_range_length(p, i)),
                mask: Int(shimmer_host_core_logandstream_config_rewritten_range_mask(p, i)))
        }
    }

    /// The device's Bluetooth MAC address from its configuration, as the Java driver gives it: 12
    /// upper-case hex digits, e.g. "E747AA7D2F31". Nil before the handshake has read the
    /// configuration, and for a unit not provisioned (all 0xFF).
    public var macAddress: String? {
        string(shimmer_host_core_logandstream_mac_address(p))
    }

    /// The device's calibrations, as the handshake read them over each sensor's defaults: one for
    /// every inertial sensor and range it has, by the calibration dump's sensor ID then range; empty
    /// before the handshake. Listed afresh each time: a calibration write is read back.
    public var calibrations: [Calibration] {
        (0..<shimmer_host_core_logandstream_calibration_count(p)).map { i in
            var count: UInt32 = 0
            let v = shimmer_host_core_logandstream_calibration_values(p, i, &count)
                .map { Array(UnsafeBufferPointer(start: $0, count: Int(count))) } ?? []
            return Calibration(
                sensorId: Int(shimmer_host_core_logandstream_calibration_sensor_id(p, i)),
                range: Int(shimmer_host_core_logandstream_calibration_range(p, i)),
                sensor: string(shimmer_host_core_logandstream_calibration_sensor_key(p, i)) ?? "",
                rangeLabel: string(shimmer_host_core_logandstream_calibration_range_label(p, i)) ?? "",
                values: v)
        }
    }

    /// What to tell a person about the device's calibrations (C ABI 30): each calibration the
    /// handshake read that a host should warn about, as the Java driver warns of it; empty before
    /// the handshake. Found afresh each time. The calibrations stay in force, so decoded values are
    /// unchanged: show each once a connection. See `CalibrationWarning`.
    public var calibrationWarnings: [CalibrationWarning] {
        (0..<shimmer_host_core_logandstream_calibration_warning_count(p)).map { i in
            CalibrationWarning(
                key: string(shimmer_host_core_logandstream_calibration_warning_key(p, i)) ?? "",
                message: string(shimmer_host_core_logandstream_calibration_warning(p, i)) ?? "")
        }
    }

    /// How the stream's RealTime values were placed (C ABI 32; `sensorClockTime`): exact on a
    /// Shimmer3R, estimated on a Shimmer3, or on the host's clock without a clock read since the
    /// clock was last set. Nil until a stream's first sample is placed (each stream start clears
    /// it), and for a stream without the channel. A gap in the stream longer than half the
    /// counter's period has its hidden wraps added back from the host's clock
    /// (`Timeline.recoveredWraps`); Timestamp is left as the Java driver computes it.
    public var timeline: Timeline? {
        var count: UInt32 = 0
        return Timeline(values: doubles(shimmer_host_core_logandstream_timeline_values(p, &count), count))
    }

    /// The device's hardware, firmware and expansion board; nil before the handshake has read them.
    public var deviceIdentity: DeviceIdentity? {
        let items = (Int32(SHIMMER_DEVICE_HARDWARE_VERSION)...Int32(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL))
            .map { Int(shimmer_host_core_logandstream_device(p, $0)) }
        guard items.allSatisfy({ $0 >= 0 }) else { return nil }
        return DeviceIdentity(
            hardwareVersion: items[0], firmwareIdentifier: items[1], firmwareMajor: items[2],
            firmwareMinor: items[3], firmwareInternal: items[4], expansionBoardId: items[5],
            expansionBoardRevision: items[6], expansionBoardSpecial: items[7])
    }

    /// The configuration the device holds (`configuration`), to edit as the Java driver changes
    /// it; nil before the handshake has read it. It does not depend on this protocol afterwards;
    /// write its bytes with `writeConfiguration(_:)`. It offers configuration byte 232's settings
    /// where the device had said it has the event channel (`eventChannel`) when this was called,
    /// and byte 233's where it had said it records audio (`audio`): take it again after a probe.
    public func editConfiguration() -> Configuration? {
        shimmer_host_core_logandstream_config_new_from_device(p).map(Configuration.init(handle:))
    }

    /// A Shimmer3 before LogAndStream v0.5.4's settings, as its handshake read them by their own
    /// commands, to edit and write with `configure(_:)`: only the settings and sensors a command
    /// carries are offered. Nil before the handshake has read them, and on a release with
    /// configuration memory (`editConfiguration()` is its).
    public func editOlderConfiguration() -> Configuration? {
        shimmer_host_core_logandstream_config_new_from_older_device(p).map(Configuration.init(handle:))
    }

    /// Where a channel is in `Event.values`; nil if there is none.
    public func channelIndex(_ name: String, format: Format = .calibrated) -> Int? {
        channels.index(of: name, format)
    }

    // MARK: Internals

    private func call(_ monotonic: UInt64?, _ wall: UInt64?, _ f: (OpaquePointer, UInt64, UInt64) -> Int32)
        throws -> Output
    {
        try check(f(p, monotonic ?? monotonicMs(), wall ?? wallMs()))
        return try drain()
    }

    /// Everything the last call produced: every write, then every event.
    private func drain() throws -> Output {
        var count: UInt32 = 0
        var writes: [Data] = []
        while let write = shimmer_host_core_logandstream_next_write(p, &count) {
            writes.append(data(write, count))
        }
        var events: [Event] = []
        while case let kind = shimmer_host_core_logandstream_next_event(p), kind != SHIMMER_EVENT_NONE {
            events.append(try event(kind))
        }
        return Output(writes: writes, events: events)
    }

    private func event(_ kind: Int32) throws -> Event {
        guard let type = EventType(rawValue: kind) else { throw ShimmerLibraryError.unknownEvent(kind) }
        if type == .stateChanged {
            let code = shimmer_host_core_logandstream_event_state(p)
            guard let state = State(rawValue: code) else { throw ShimmerLibraryError.unknownState(code) }
            return Event(type: type, state: state)
        }
        if type == .initialised {
            channels = try readChannels(
                count: shimmer_host_core_logandstream_channel_count(p),
                name: { shimmer_host_core_logandstream_channel_name(self.p, $0) },
                units: { shimmer_host_core_logandstream_channel_units(self.p, $0) },
                format: { shimmer_host_core_logandstream_channel_format(self.p, $0) })
        }
        var count: UInt32 = 0
        let values = doubles(shimmer_host_core_logandstream_event_values(p, &count), count)
        let packet = shimmer_host_core_logandstream_event_packet(p, &count).map { data($0, count) }
        let entries = (0..<shimmer_host_core_logandstream_sd_entry_count(p)).map { i in
            SdEntry(
                name: string(shimmer_host_core_logandstream_sd_entry_name(p, i)) ?? "",
                values: doubles(shimmer_host_core_logandstream_sd_entry_values(p, i, &count), count))
        }
        return Event(
            type: type, message: string(shimmer_host_core_logandstream_event_text(p)), values: values, packet: packet,
            sdEntries: entries)
    }
}
