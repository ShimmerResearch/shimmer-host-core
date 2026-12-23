using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>
    /// The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
    /// device model behind it: the shimmer-host-core library every platform uses, here through its
    /// C ABI.
    /// </summary>
    /// <remarks>
    /// <para>The host owns the transport and the clocks. It calls <see cref="Connect"/> once the link is
    /// open, passes every received chunk to <see cref="Receive"/>, and calls <see cref="Tick"/> when
    /// <see cref="NextDeadline"/> is due. Each call returns an <see cref="Output"/>: the bytes to write,
    /// then the events. Nothing here blocks, starts a thread or calls back into the host.</para>
    /// <para>Every call takes the time on two clocks: <c>monotonicMs</c>, which the timeouts use, and
    /// <c>wallMs</c>, which sets the device's clock and stamps each sample. Both default to now
    /// (<see cref="Library.MonotonicMs"/>, <see cref="Library.WallMs"/>).</para>
    /// <para>Not thread-safe: one thread at a time. One object serves one link; dispose of it when done.</para>
    /// </remarks>
    public sealed class LogAndStreamProtocol : IDisposable
    {
        private readonly ProtocolHandle _p;
        private IReadOnlyList<Channel> _channels = Array.Empty<Channel>();

        public LogAndStreamProtocol()
        {
            Library.EnsureLoaded();
            _p = Native.shimmer_host_core_logandstream_new();
            if (_p.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a protocol");
        }

        // --- Calls from the host ------------------------------------------------------------

        /// <summary>Call once the link is open. The handshake starts from <see cref="Tick"/> once it is quiet.</summary>
        public Output Connect(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_connect, monotonicMs, wallMs);

        /// <summary>Bytes received from the device, in the order they arrived, in chunks of any size.</summary>
        public Output Receive(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_receive(p, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>Starts the handshake once the link is quiet, and fires whatever timeout is due.</summary>
        public Output Tick(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_tick, monotonicMs, wallMs);

        public Output StartStreaming(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_start_streaming, monotonicMs, wallMs);

        public Output StopStreaming(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_stop_streaming, monotonicMs, wallMs);

        /// <summary>
        /// Runs the firmware's data-rate test for <paramref name="durationMs"/>, from READY: the device
        /// sends test packets as fast as the link carries them. TESTING meanwhile; DataRateProgress
        /// every 250 ms, then exactly one DataRateResult, and READY again. The device refuses it while
        /// logging to its SD card: a result that is not complete.
        /// </summary>
        public Output StartDataRateTest(uint durationMs, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_start_data_rate_test(p, durationMs, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Sets the sampling rate, from READY, as the Java driver does: corrected to a rate the
        /// device's clock divides to, every sensor's own rate re-derived. Written, read back and taken
        /// in (CONFIGURING meanwhile); then an Initialised (the channels may have changed), exactly one
        /// ConfigurationResult, and READY again.
        /// </summary>
        public Output SetSamplingRate(double rateHz, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_set_sampling_rate(p, rateHz, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Writes configuration bytes the host built (the device's whole <see cref="Configuration"/>
        /// with its changes; see <see cref="EditConfiguration"/>), from READY, as the Java driver's
        /// writeConfigBytes. Reported as <see cref="SetSamplingRate"/>. Another length than the
        /// device's configuration fails the protocol.
        /// </summary>
        public Output WriteConfiguration(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_write_configuration(p, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Writes the two ExG chips' registers, from READY: 20 bytes, chip 1's ten then chip 2's. Each
        /// chip that differs is sent, then the configuration read back and reported as
        /// <see cref="SetSamplingRate"/>.
        /// </summary>
        public Output WriteExgRegisters(byte[] registers, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_write_exg_registers(p, registers, (uint)registers.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Writes one sensor's calibration at one range, from READY: the device's whole calibration
        /// dump with that one set, read back and reported as <see cref="SetSamplingRate"/>. One the
        /// device has no place for, or a value that is not a number, ends with a result that is not
        /// complete, and nothing is written.
        /// </summary>
        /// <param name="offset">3 values.</param>
        /// <param name="sensitivity">3 values.</param>
        /// <param name="alignment">9 values, row by row.</param>
        /// <exception cref="ArgumentException">The values are not 3, 3 and 9.</exception>
        public Output WriteCalibration(uint sensorId, uint range, IReadOnlyList<double> offset, IReadOnlyList<double> sensitivity,
            IReadOnlyList<double> alignment, long? monotonicMs = null, long? wallMs = null)
        {
            var o = Doubles(offset, 3, nameof(offset));
            var s = Doubles(sensitivity, 3, nameof(sensitivity));
            var a = Doubles(alignment, 9, nameof(alignment));
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_write_calibration(p, sensorId, range, o, s, a, m, w), monotonicMs, wallMs);
        }

        /// <summary>Reads the device's clock, from READY: a RealTimeClock event when the reply comes.</summary>
        public Output ReadRealTimeClock(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_real_time_clock, monotonicMs, wallMs);

        /// <summary>Sets the device's clock to the wall clock, from READY.</summary>
        public Output SetRealTimeClock(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_set_real_time_clock, monotonicMs, wallMs);

        /// <summary>
        /// Sets the device's clock to <paramref name="atMs"/>, milliseconds since the Unix epoch, from
        /// READY (C ABI 27), as the Java driver's writeRealWorldClock(long) writes a time it is given:
        /// SET_RWC with that time in the device's ticks. It goes as <see cref="SetRealTimeClock"/>
        /// goes: no event; unanswered, the protocol fails.
        /// </summary>
        /// <exception cref="ArgumentOutOfRangeException">A time before the epoch; nothing is sent.</exception>
        public Output SetRealTimeClockAt(long atMs, long? monotonicMs = null, long? wallMs = null)
        {
            if (atMs < 0)
                throw new ArgumentOutOfRangeException(nameof(atMs), atMs, "a time is milliseconds since the Unix epoch, from 0");
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_set_real_time_clock_at(p, (ulong)atMs, m, w), monotonicMs, wallMs);
        }

        /// <summary>
        /// Whether the protocol sets the device's clock on its own (C ABI 27), as the Java driver does:
        /// at the handshake (unless the device is logging) and before a logging start from READY. True
        /// unless turned off. Off, the device's clock is set only by <see cref="SetRealTimeClock"/> and
        /// <see cref="SetRealTimeClockAt"/>. Setting it sends nothing; it can change at any time, and
        /// takes effect at the next handshake or logging start: before <see cref="Connect"/>, for the
        /// handshake to leave the clock alone.
        /// </summary>
        public bool AutoClock
        {
            get => Native.shimmer_host_core_logandstream_auto_clock(Handle) == 1;
            set => Library.Check(Native.shimmer_host_core_logandstream_set_auto_clock(Handle, value ? 1 : 0), "protocol");
        }

        /// <summary>
        /// Whether the protocol keeps a quiet READY link awake (C ABI 38), as the Java driver's status
        /// timer does: GET_STATUS once the link has carried nothing for 5 s, never while the device logs
        /// to its SD card. True unless turned off. A byte stream (Bluetooth Classic, USB) slows when it is
        /// left quiet, and its next command could miss its time; BLE does not, so a BLE link turns it off.
        /// A status asked for (<see cref="ReadStatus"/>) is read either way. Setting it sends nothing, and
        /// it can change at any time.
        /// </summary>
        public bool KeepAlive
        {
            get => Native.shimmer_host_core_logandstream_keep_alive(Handle) == 1;
            set => Library.Check(Native.shimmer_host_core_logandstream_set_keep_alive(Handle, value ? 1 : 0), "protocol");
        }

        /// <summary>
        /// Whether the protocol writes to the device every 2 s while streaming (C ABI 39), so that the
        /// link never goes quiet from the host's side. False unless turned on. Android puts a Bluetooth
        /// Classic link into sniff mode once the phone has written nothing to it for 5 s, and a device
        /// whose radio accepts sniff (the RN4678) then loses samples; a PC does not sniff a streaming
        /// link, and BLE has no sniff mode. It writes DUMMY_COMMAND where the firmware takes it
        /// unanswered, otherwise a status read. Setting it sends nothing, and it can change at any time.
        /// </summary>
        public bool StreamKeepAlive
        {
            get => Native.shimmer_host_core_logandstream_stream_keep_alive(Handle) == 1;
            set => Library.Check(Native.shimmer_host_core_logandstream_set_stream_keep_alive(Handle, value ? 1 : 0), "protocol");
        }

        /// <summary>
        /// Whether the first command after a Shimmer3R's handshake, whichever it is, waits until
        /// the host has written nothing to the device for 2.5 s (C ABI 40). False unless turned
        /// on; a BLE link on macOS turns it on. macOS reads a connected device's name by itself
        /// shortly after the app's writes stop, once a link, and a Shimmer3R that is busy then
        /// (streaming hard, sending an SD file, just after a logging start) often never answers it,
        /// after which no write leaves the Mac. With it on, the call changes state at once as it
        /// does (a stream's start to STARTING) and its command is written after the quiet spell,
        /// with no event to say so; NextDeadline is when it goes. Nothing waits once the link has had such a spell,
        /// and a Shimmer3 is never held. The name is the first case it covered, a stream's start.
        /// Setting it sends nothing, and it can change at any time.
        /// </summary>
        public bool FirstStreamQuiet
        {
            get => Native.shimmer_host_core_logandstream_first_stream_quiet(Handle) == 1;
            set => Library.Check(Native.shimmer_host_core_logandstream_set_first_stream_quiet(Handle, value ? 1 : 0), "protocol");
        }

        /// <summary>
        /// Whether a Bluetooth stream gets the RealTime channel (C ABI 32): each sample's time on the
        /// device's clock, calibrated, in ms since the Unix epoch, last of the channels. False unless
        /// turned on. Setting it sends nothing; it takes effect when the channels are next listed (the
        /// handshake's Initialised, and after a configuration write or an inquiry), so a host sets it
        /// before <see cref="Connect"/>. The last <see cref="ReadRealTimeClock"/> before the stream, and
        /// since the clock was last set, anchors it, as log-and-stream-common's
        /// docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream; without one the first packet's arrival on
        /// the host's clock does. <see cref="Timeline"/> says which.
        /// </summary>
        public bool SensorClockTime
        {
            get => Native.shimmer_host_core_logandstream_sensor_clock_time(Handle) == 1;
            set => Library.Check(Native.shimmer_host_core_logandstream_set_sensor_clock_time(Handle, value ? 1 : 0), "protocol");
        }

        /// <summary>
        /// Starts logging to the device's SD card, from READY or while streaming (its ACK taken from
        /// between two packets, the stream going on), as the Java driver's startSDLogging. It ends
        /// with one LoggingResult; an acknowledged start does not say the device logs, so read its
        /// status (<see cref="ReadStatus"/>).
        /// </summary>
        public Output StartLogging(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_start_logging, monotonicMs, wallMs);

        /// <summary>
        /// Stops logging to the device's SD card, from READY or while streaming; it ends as
        /// <see cref="StartLogging"/> ends.
        /// </summary>
        public Output StopLogging(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_stop_logging, monotonicMs, wallMs);

        /// <summary>
        /// Starts streaming and logging to the SD card together, from READY, as the Java driver's
        /// ShimmerBluetooth.startDataLogAndStreaming (START_SDBT): it goes as <see cref="StartStreaming"/>
        /// goes, and its ACK is taken for logging too. The device's status says whether it logs.
        /// </summary>
        public Output StartStreamingAndLogging(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_start_streaming_and_logging, monotonicMs, wallMs);

        /// <summary>
        /// Stops streaming and logging together, as the Java driver's
        /// ShimmerBluetooth.stopStreamingAndLogging (STOP_SDBT): while streaming it goes as
        /// <see cref="StopStreaming"/> goes; from READY it stops logging alone, ending with one
        /// LoggingResult as <see cref="StopLogging"/> does.
        /// </summary>
        public Output StopStreamingAndLogging(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_stop_streaming_and_logging, monotonicMs, wallMs);

        /// <summary>
        /// Runs the firmware's factory self-test, from READY, with a suite: 0 everything, 1 the LEDs,
        /// 2 the chips, 3 the LEDs in the device's operating states. FACTORY_TESTING meanwhile; one
        /// FactoryTestResult, then READY. The device's status is read first: a device that is sensing
        /// (streaming, or logging to its SD card) is not sent the test, which ends refused, a Discarded
        /// event saying why; a status read unanswered does not stop it. Its report is read test by test
        /// with <see cref="FactoryTestReport.Parse"/>.
        /// </summary>
        public Output StartFactoryTest(uint suite, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_start_factory_test(p, suite, m, w), monotonicMs, wallMs);

        /// <summary>Reads the Bluetooth module's version, from READY: one CommandResult, its message the module's own text.</summary>
        public Output ReadBluetoothModuleVersion(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_bluetooth_module_version, monotonicMs, wallMs);

        /// <summary>Flips the red LED, from READY or while streaming: one CommandResult. The status says whether it is on.</summary>
        public Output ToggleLed(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_toggle_led, monotonicMs, wallMs);

        /// <summary>Has the device rewrite the configuration file on its SD card, from READY: one CommandResult.</summary>
        public Output UpdateSdLogConfig(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_update_sd_log_config, monotonicMs, wallMs);

        // --- The last small commands ------------------------------------------------------------
        // Each from READY; a call in another state is refused unsent, a Discarded saying why, and the
        // session goes on.

        /// <summary>
        /// Sets the link's checksum mode, as the Java driver's writeBtCommsCrcMode (SET_CRC): 0 off, or
        /// 1 or 2 bytes of CRC on every frame from the device, framed for from the command on. One
        /// CommandResult; a mode the firmware does not take ends with one at once, not complete,
        /// saying why, and nothing is sent.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A mode past 255.</exception>
        public Output SetCrcMode(uint mode, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_set_crc_mode(p, mode, m, w), monotonicMs, wallMs);

        /// <summary>The link's checksum mode in force: 0 off, or the bytes each frame carries, 1 or 2.</summary>
        public int CrcMode => Native.shimmer_host_core_logandstream_crc_mode(Handle);

        /// <summary>
        /// The checksum mode the handshake turns on (C ABI 28), for a host that wants the link in its
        /// own mode from the start, without a second SET_CRC (<see cref="SetCrcMode"/>) after the
        /// handshake: 1 byte by default, as the Java driver; 2; or 0 for none, for which the
        /// handshake sends SET_CRC 0, as a device whose last link dropped unseen keeps that link's
        /// mode. With none, nothing from the device is checked: a damaged data packet is decoded as
        /// a good sample, a 0xFF met while finding the next frame can be taken for an ACK (an SD
        /// download's too), and a STOP's ACK cannot be told from the stream. The handshake sends
        /// SET_CRC only where the firmware has it, 1 or 2 only where it keeps checksums, and 1 byte
        /// where it refuses 2; <see cref="CrcMode"/> gives the mode in force. Set it before
        /// <see cref="Connect"/>: a protocol serves one link, and the setting is read when the
        /// firmware version arrives in the handshake. Setting it sends nothing. Anything but 0, 1
        /// or 2 throws, the setting left as it was.
        /// </summary>
        public int HandshakeCrcMode
        {
            get => Native.shimmer_host_core_logandstream_handshake_crc_mode(Handle);
            set
            {
                if (value < 0 || value > 2)
                    throw new ArgumentOutOfRangeException(nameof(value), value, "the handshake's checksum mode is 0, 1 or 2");
                Library.Check(Native.shimmer_host_core_logandstream_set_handshake_crc_mode(Handle, (uint)value), "protocol");
            }
        }

        /// <summary>
        /// How many frames from the device failed their checksum on this link: data packets and
        /// in-stream replies, each dropped, and replies to commands, reported but not enforced; a
        /// damaged frame once. With checksums off nothing is checked, and it does not move.
        /// </summary>
        public ulong CrcFailures => Native.shimmer_host_core_logandstream_crc_failures(Handle);

        /// <summary>
        /// Has the device apply its calibration dump again (UPD_CALIB_DUMP), then reads the
        /// configuration back as a configuration write does: one ConfigurationResult saying how many
        /// configuration bytes changed. Not complete if the device refuses it (while logging); refused
        /// unsent on a Shimmer3 before LogAndStream v0.6.7.
        /// </summary>
        public Output UpdateCalibrationDump(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_update_calibration_dump, monotonicMs, wallMs);

        /// <summary>
        /// Reads the device's whole configuration memory again and replaces the held configuration
        /// with it (C ABI 34): one CommandResult (0x8E) saying how many bytes differ from what was
        /// held. Nothing is written. READY only; refused unsent on a Shimmer3 before LogAndStream v0.5.4.
        /// </summary>
        public Output ReadConfiguration(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_configuration, monotonicMs, wallMs);

        /// <summary>
        /// Asks the device for its channels again, from READY (C ABI 27): INQUIRY alone, as a
        /// configuration write's read-back ends, taken in as the handshake takes it
        /// (<see cref="InquiryResponse"/>). CONFIGURING meanwhile; then READY, Initialised (the
        /// channels may have changed) and one CommandResult (0x01). Unanswered, the protocol fails, the
        /// result first, not complete.
        /// </summary>
        public Output Inquire(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_inquire, monotonicMs, wallMs);

        /// <summary>
        /// Reads the calibration dump again, from READY (C ABI 27): GET_CALIB_DUMP's pages alone, as the
        /// Java driver's readCalibrationDump reads them, taken in as the handshake takes them
        /// (<see cref="CalibrationDump"/>, null until the read is whole). CONFIGURING meanwhile; then
        /// READY and one CommandResult (0x9A), complete if a whole dump is now held: not for one whose
        /// length reads 0xFFFF (an erased calibration memory). Refused unsent, its result at once and
        /// not complete, on a Shimmer3 before LogAndStream v0.6.7. Unanswered, the protocol fails, the
        /// result first, not complete.
        /// </summary>
        public Output ReadCalibrationDump(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_calibration_dump, monotonicMs, wallMs);

        /// <summary>
        /// Sets what the device runs (C ABI 35) by the setting commands the Java
        /// driver sends to a running device, so a sampling rate and sensors can be chosen without a
        /// configuration write. Each command goes only if its
        /// value differs from what the device runs; the channels are then asked for again, and one
        /// CONFIGURATION_RESULT names the settings sent. The firmware copies each value into its configuration image, as a configuration write does, and
        /// the held configuration is not changed (read it afresh). READY only;
        /// a device logging to its SD card refuses them (not complete). A value out of range is an error
        /// and nothing is sent.
        /// </summary>
        /// <param name="rateHz">The sampling rate; zero or less leaves it as it is.</param>
        /// <param name="sensors">The 3 bytes of the enabled-sensors bitmap, or null to leave them.</param>
        /// <param name="gsrRange">0 to 7, or null to leave it.</param>
        /// <param name="internalExpPower">Internal expansion power, or null to leave it.</param>
        /// <exception cref="ArgumentException"><paramref name="sensors"/> is not 3 bytes.</exception>
        public Output WriteRunningSettings(double rateHz, byte[]? sensors = null, int? gsrRange = null, bool? internalExpPower = null,
            long? monotonicMs = null, long? wallMs = null)
        {
            if (sensors != null && sensors.Length != 3) throw new ArgumentException("sensors must be 3 bytes", nameof(sensors));
            var sensorsLen = (uint)(sensors?.Length ?? 0);
            var gsr = gsrRange ?? -1;
            var power = internalExpPower is null ? -1 : (internalExpPower.Value ? 1 : 0);
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_write_running_settings(p, rateHz, sensors, sensorsLen, gsr, power, m, w), monotonicMs, wallMs);
        }

        /// <summary>
        /// Writes a calibration dump the host built (C ABI 26), from READY, as the Java driver's
        /// writeCalibrationDump: the whole dump, in <see cref="CalibrationDump"/>'s form (its two
        /// length bytes first), in chunks of 128 from address 0 (SET_CALIB_DUMP). The firmware
        /// applies it once it has as many bytes as its first two say, to its configuration too, so
        /// the configuration and the dump are read back, as <see cref="WriteCalibration"/> does: one
        /// ConfigurationResult, saying how many bytes the device holds other than written. Not
        /// complete if the device refuses it (while logging); refused unsent on a Shimmer3 before
        /// LogAndStream v0.6.7. No bytes write nothing. Refused unsent too (a result at once, not
        /// complete) unless it is 10 to 1024 bytes and its first two say how many follow them, as the
        /// firmware takes a dump whole.
        /// </summary>
        public Output WriteCalibrationDump(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_write_calibration_dump(p, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// The device's calibration dump as the handshake, or the read-back after a configuration or
        /// dump write, read it (C ABI 26): its two length bytes, then as many bytes as they say, as the
        /// device sent them; a copy. What <see cref="WriteCalibrationDump"/> takes. Null while no
        /// complete dump is held: on a Shimmer3 before LogAndStream v0.6.7, which has none; before
        /// the handshake reads it; from a write's start until its read-back has read it again; and
        /// when its length reads 0xFFFF (an erased calibration memory) or more than is read, which
        /// leaves the dump unapplied.
        /// </summary>
        public unsafe byte[]? CalibrationDump
        {
            get
            {
                var ptr = Native.shimmer_host_core_logandstream_calibration_dump(Handle, out var len);
                return ptr == null ? null : Utf8.Bytes(ptr, len);
            }
        }

        /// <summary>
        /// The last inquiry reply, the handshake's or the one after a configuration write (C ABI 26):
        /// its payload after the response's opcode (0x02), without the link's checksum; a copy. That
        /// is the divider (2 bytes, least significant first), the sensors' configuration bytes (4 on a
        /// Shimmer3, 7 on a Shimmer3R), the channel count, the buffer size, then the channel IDs in
        /// packet order. Null before an inquiry is answered.
        /// </summary>
        public unsafe byte[]? InquiryResponse
        {
            get
            {
                var ptr = Native.shimmer_host_core_logandstream_inquiry_response(Handle, out var len);
                return ptr == null ? null : Utf8.Bytes(ptr, len);
            }
        }

        /// <summary>
        /// The last inquiry reply's channel IDs, in the order of the data packet (C ABI 26): empty for
        /// a device with no sensor on, null before an inquiry is answered.
        /// </summary>
        public unsafe byte[]? InquiryChannelIds
        {
            get
            {
                var ptr = Native.shimmer_host_core_logandstream_inquiry_channel_ids(Handle, out var len);
                return ptr == null ? null : Utf8.Bytes(ptr, len);
            }
        }

        /// <summary>
        /// The last status the device sent, the reply to a GET_STATUS or one it pushed unasked (C ABI
        /// 26): its status bytes as received, without the frame's ACK, 0x8A and 0x71 or the link's
        /// checksum (1 byte on a Shimmer3, 2 on a Shimmer3R from LogAndStream v1.00.024); a copy. Null
        /// before a status. It is the latest status received by the last call that gave the core
        /// input, not necessarily the STATUS event being handled: two statuses in one receive (a
        /// read's reply and a push in one notification) are two STATUS events, and while the first is
        /// handled this, and <see cref="StatusPushed"/>, are already the second's.
        /// </summary>
        public unsafe byte[]? StatusBytes
        {
            get
            {
                var ptr = Native.shimmer_host_core_logandstream_status_bytes(Handle, out var len);
                return ptr == null ? null : Utf8.Bytes(ptr, len);
            }
        }

        /// <summary>
        /// Whether the last status (<see cref="StatusBytes"/>) was pushed by the firmware unasked
        /// (true), or answered a GET_STATUS the core sent (false); null before a status. The core
        /// tells them by when they come: a status that arrives while a GET_STATUS is awaited is taken
        /// as its reply, and one that arrives when none is awaited as pushed, even the late reply to a
        /// read it gave up on.
        /// </summary>
        public bool? StatusPushed
        {
            get
            {
                var pushed = Native.shimmer_host_core_logandstream_status_pushed(Handle);
                return pushed < 0 ? (bool?)null : pushed == 1;
            }
        }

        /// <summary>
        /// Reads <paramref name="length"/> bytes of the configuration memory from
        /// <paramref name="offset"/> (0 its first byte), in chunks of 128 (GET_INFOMEM): one
        /// CommandResult, and the bytes are then <see cref="MemoryRead"/>. A range outside the
        /// configuration fails the protocol and is not sent.
        /// </summary>
        public Output ReadConfigurationMemory(uint offset, uint length, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_read_configuration_memory(p, offset, length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Puts the bytes into the device's configuration at <paramref name="offset"/> and writes it
        /// as <see cref="WriteConfiguration"/> writes, ending as it ends.
        /// </summary>
        public Output WriteConfigurationMemory(uint offset, byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_write_configuration_memory(p, offset, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Reads <paramref name="length"/> bytes of the expansion board's EEPROM from host
        /// <paramref name="offset"/> (0 to 2031), in chunks of 128 (GET_DAUGHTER_CARD_MEM): one
        /// CommandResult, and the bytes are then <see cref="MemoryRead"/>. A Shimmer3 before
        /// LogAndStream v1.00.003 is not sent it.
        /// </summary>
        public Output ReadExpansionBoardMemory(uint offset, uint length, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_read_expansion_board_memory(p, offset, length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Writes bytes to the expansion board's EEPROM at host <paramref name="offset"/>, in chunks of
        /// 128 (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: one CommandResult, not
        /// complete if a chunk was refused. Nothing is read back.
        /// </summary>
        public Output WriteExpansionBoardMemory(uint offset, byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_write_expansion_board_memory(p, offset, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Programs the board's identity, its SR number (C ABI 24), from READY, as Consensys's
        /// factory build does: the whole 16-byte identity page, [boardId, revision,
        /// specialRevision, 0xFF x 13] (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray),
        /// by SET_DAUGHTER_CARD_ID (0x64), then read back and taken into the device. One
        /// COMMAND_RESULT (0x64), complete only if the board read back is the one written; an ID of
        /// 0 or 255 ends with one at once, not complete, and nothing is sent. The device keeps what
        /// it decided from its old board at boot until it restarts. <see cref="SrBoard.ListFor"/>
        /// lists the boards to offer.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A value past 255.</exception>
        public Output WriteExpansionBoard(uint boardId, uint revision, uint specialRevision, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_write_expansion_board(p, boardId, revision, specialRevision, m, w), monotonicMs, wallMs);

        /// <summary>What the last complete read by address read; null before one.</summary>
        public unsafe MemoryRead? MemoryRead
        {
            get
            {
                var p = Handle;
                var ptr = Native.shimmer_host_core_logandstream_memory_read(p, out var len);
                if (ptr == null) return null;
                var bytes = Utf8.Bytes(ptr, len);
                var v = Utf8.Doubles(Native.shimmer_host_core_logandstream_memory_read_values(p, out var n), n);
                return new MemoryRead((int)v[0], (int)v[1], bytes);
            }
        }

        /// <summary>
        /// Writes configuration bytes the host built, on any LogAndStream release. Where the release
        /// has configuration memory it is <see cref="WriteConfiguration"/>. On a Shimmer3 before
        /// LogAndStream v0.5.4 the bytes are the settings <see cref="EditOlderConfiguration"/> edits,
        /// and each setting that changed goes out by its own command, as the Java driver's
        /// configureFromClone sends them, then an INQUIRY reads them back. A refusal (NACK) ends the
        /// commands there; bytes that change what no command carries are refused unsent.
        /// </summary>
        public Output Configure(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_configure(p, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// A Shimmer3 before LogAndStream v0.5.4's settings, as its handshake read them by their own
        /// commands, to edit and write with <see cref="Configure"/>: only the settings and sensors a
        /// command carries are offered. Null before the handshake has read them, and on a release with
        /// configuration memory (<see cref="EditConfiguration"/> is its).
        /// </summary>
        public Configuration? EditOlderConfiguration()
        {
            var handle = Native.shimmer_host_core_logandstream_config_new_from_older_device(Handle);
            if (handle.IsInvalid) { handle.Dispose(); return null; }
            return new Configuration(handle);
        }

        // --- The event channel and audio recording ----------------------------------------------
        // C ABI 22. Each from READY; a call in another state is refused unsent, a Discarded saying why,
        // and the session goes on.

        /// <summary>
        /// Asks whether the firmware has the event channel, without changing anything (SET_FEATURE
        /// with the event stream off, as a link starts): one EventStreamResult, complete if the device
        /// acknowledged it. A NACK says the firmware has none; firmware older than SET_FEATURE (a
        /// Shimmer3 before LogAndStream v1.00.017, a Shimmer3R before v1.00.052) is not sent it, and
        /// has none. <see cref="EventChannel"/> then answers.
        /// </summary>
        public Output ProbeEventChannel(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_probe_event_channel, monotonicMs, wallMs);

        /// <summary>
        /// Opts this link in to the event channel's records, or out: one EventStreamResult. Once in,
        /// each record comes as an EventRecord, the inputs' state at the opt-in first, then every
        /// button and TTL edge and every loss, whether the device is idle, streaming, logging or
        /// sending a file from its card; not during the data-rate test or the factory test, so opt
        /// out before either. It lasts for this link only.
        /// </summary>
        public Output SetEventStream(bool enabled, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_set_event_stream(p, enabled ? 1u : 0u, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Reads the event channel's status (GET_EVENT_CHANNEL_STATUS): one EventChannelStatus. It is
        /// sent only once the device has said it has the event channel (<see cref="ProbeEventChannel"/>);
        /// otherwise a Discarded says so.
        /// </summary>
        public Output ReadEventChannelStatus(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_event_channel_status, monotonicMs, wallMs);

        /// <summary>
        /// Asks whether the firmware records audio: one AudioSupport. LogAndStream v1.01.026 is the
        /// first release with it and is not asked: its version says yes, as every earlier release's
        /// and every Shimmer3's says no. Only v1.01.025, which the builds before that release report,
        /// is sent GET_AUDIO_STATUS: a reply within a second says yes, silence no, and does not fail
        /// the protocol. <see cref="Audio"/> then answers.
        /// </summary>
        public Output ProbeAudio(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_probe_audio, monotonicMs, wallMs);

        /// <summary>
        /// Reads the audio recorder's status (GET_AUDIO_STATUS): one AudioStatus. It is sent only once
        /// the device has said it records audio (<see cref="ProbeAudio"/>); otherwise a Discarded
        /// says so.
        /// </summary>
        public Output ReadAudioStatus(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_audio_status, monotonicMs, wallMs);

        /// <summary>
        /// Whether the firmware has the event channel and configuration byte 232, as the device
        /// answered (<see cref="ProbeEventChannel"/>); null until it has been asked.
        /// </summary>
        public bool? EventChannel => Answer(Native.shimmer_host_core_logandstream_event_channel(Handle));

        /// <summary>
        /// Whether the firmware records audio and has configuration byte 233, as
        /// <see cref="ProbeAudio"/> found; null until the device has been asked.
        /// </summary>
        public bool? Audio => Answer(Native.shimmer_host_core_logandstream_audio(Handle));

        // --- The SD card over Bluetooth -----------------------------------------------------
        // A Shimmer3R on LogAndStream v1.01.011 or later. Each call is from READY and ends with one
        // SdResult; paths are 1 to 96 characters of printable ASCII, "/" for the card's root.

        /// <summary>The card's free and total space: the result's figures, in KiB.</summary>
        public Output SdFreeSpace(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_sd_free_space, monotonicMs, wallMs);

        /// <summary>Up to 16 entries of a directory from the <paramref name="start"/>th; the figures are the start and 1 if more follow.</summary>
        public Output SdListDirectory(string path, uint start = 0, long? monotonicMs = null, long? wallMs = null)
        {
            var z = Utf8.Z(path);
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_sd_list_directory(p, z, start, m, w), monotonicMs, wallMs);
        }

        /// <summary>A file's or directory's size and date: complete, the result's one entry, named by its path.</summary>
        public Output SdFileInfo(string path, long? monotonicMs = null, long? wallMs = null)
        {
            var z = Utf8.Z(path);
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_sd_file_info(p, z, m, w), monotonicMs, wallMs);
        }

        /// <summary>Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware that writes them; the device refuses anything else.</summary>
        public Output SdDelete(string path, long? monotonicMs = null, long? wallMs = null)
        {
            var z = Utf8.Z(path);
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_sd_delete(p, z, m, w), monotonicMs, wallMs);
        }

        /// <summary>
        /// Downloads a file from <paramref name="offset"/> (0, or the bytes already held, to resume) to
        /// its end: TRANSFERRING, each verified run of bytes an SdData in order, then the SdResult.
        /// </summary>
        public Output SdDownload(string path, ulong offset = 0, long? monotonicMs = null, long? wallMs = null)
        {
            var z = Utf8.Z(path);
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_sd_download(p, z, offset, m, w), monotonicMs, wallMs);
        }

        /// <summary>Stops a download under way: the window's status and the abort's ACK, in
        /// either order, or 2 s, end it.</summary>
        public Output SdAbort(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_sd_abort, monotonicMs, wallMs);

        /// <summary>
        /// Where a file downloaded from <paramref name="cardPath"/> goes for Consensys to import it:
        /// &lt;importStamp&gt;/&lt;MAC, lower-case&gt;/&lt;cardPath&gt;, the stamp this host's local time as
        /// yyyy-MM-dd_HH.mm.ss. Empty for a card path that would leave the folder a host chose (.., an
        /// empty name, a \ or a : in one, and the like): write no file for it.
        /// </summary>
        public string SdBackupPath(string cardPath, string importStamp) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_sd_backup_path(Handle, Utf8.Z(cardPath), Utf8.Z(importStamp))) ?? "";

        /// <summary>
        /// A data path's companion of a kind (C ABI 22): where the firmware writes the event file or
        /// the audio files beside a data file. <paramref name="kind"/> is a
        /// <see cref="SdCompanionKind"/>'s index. With no <paramref name="extension"/> it is a folder's
        /// folder (and an event file, which has the data file's own name); with one, an index into the
        /// kind's extensions, a data file's file. Null when <paramref name="dataPath"/> is not under
        /// data/, and for a kind or an extension out of range. Pairing by path is a first guess: a
        /// copied file is paired by its header.
        /// </summary>
        public string? SdCompanionPath(string dataPath, int kind, int? extension = null) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_sd_companion_path(Handle, Utf8.Z(dataPath), (uint)kind, extension ?? Abi.SdCompanionNoExtension));

        /// <summary>The data path a companion path belongs with (C ABI 22); null when <paramref name="path"/> is under no kind's root.</summary>
        public string? SdDataPathForCompanion(string path) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_sd_data_path_for_companion(Handle, Utf8.Z(path)));

        // --- The device's names -------------------------------------------------------------
        // The brand record in the expansion board's EEPROM: a Shimmer3R on LogAndStream v1.01.009 or
        // later, or a Shimmer3 on v1.01.004 or later. From READY.

        /// <summary>Reads the name record: a NamesResult, and the record is <see cref="NameRecord"/>.</summary>
        public Output ReadNames(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_names, monotonicMs, wallMs);

        /// <summary>Writes the names, then reads them back: a NamesResult, complete if read back as written.</summary>
        public Output WriteNames(Names names, long? monotonicMs = null, long? wallMs = null)
        {
            var c = Utf8.Z(names.BtClassic);
            var b = Utf8.Z(names.Ble);
            var u = Utf8.Z(names.UsbProduct);
            var f = Utf8.Z(names.UsbManufacturer);
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_write_names(p, c, b, u, f, m, w), monotonicMs, wallMs);
        }

        /// <summary>Writes this hardware's stock names, as <see cref="WriteNames"/> does.</summary>
        public Output RestoreStockNames(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_restore_stock_names, monotonicMs, wallMs);

        /// <summary>Arms (or disarms) the device's reboot when the link drops, so that it takes new names: a CommandResult.</summary>
        public Output SetRebootOnDisconnect(bool arm, long? monotonicMs = null, long? wallMs = null) =>
            Call((p, m, w) => Native.shimmer_host_core_logandstream_set_reboot_on_disconnect(p, arm ? 1u : 0u, m, w), monotonicMs, wallMs);

        /// <summary>The name record last read, or read back after a write; null before.</summary>
        public NameRecord? NameRecord
        {
            get
            {
                var valid = Native.shimmer_host_core_logandstream_names_valid(Handle);
                if (valid < 0) return null;
                string Field(NameField f) => Utf8.Read(Native.shimmer_host_core_logandstream_names(Handle, (uint)f)) ?? "";
                return new NameRecord(
                    new Names(Field(NameField.BtClassic), Field(NameField.Ble), Field(NameField.UsbProduct), Field(NameField.UsbManufacturer)),
                    valid == 1);
            }
        }

        /// <summary>
        /// The platform that wrote the name record last read (C ABI 47), whether the record is valid
        /// or not; null before a record is read.
        /// </summary>
        public NamePlatform? NamesPlatform
        {
            get
            {
                var platform = Native.shimmer_host_core_logandstream_names_platform(Handle);
                return platform < 0 ? (NamePlatform?)null : (NamePlatform)platform;
            }
        }

        /// <summary>The most characters of <paramref name="field"/> this device carries (8 for a Shimmer3's BLE prefix).</summary>
        public int NameLimit(NameField field) => Native.shimmer_host_core_logandstream_name_limit(Handle, (uint)field);

        /// <summary>Why <paramref name="text"/> cannot be <paramref name="field"/> on this device; null if it can.</summary>
        public string? NameProblem(NameField field, string text) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_name_problem(Handle, (uint)field, Utf8.Z(text)));

        /// <summary>The name <paramref name="text"/> makes on this device (XXXX before the MAC is known).</summary>
        public string NamePreview(NameField field, string text) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_name_preview(Handle, (uint)field, Utf8.Z(text))) ?? "";

        /// <summary>This hardware's stock name.</summary>
        public string StockName(NameField field) => Utf8.Read(Native.shimmer_host_core_logandstream_stock_name(Handle, (uint)field)) ?? "";

        // --- The Bluetooth module ------------------------------------------------------------

        /// <summary>
        /// Why this device's Bluetooth module may not be updated; null if it may (a Shimmer3R on
        /// LogAndStream v1.01.022 or later). Not known before the handshake. See <see cref="If820.If820Update"/>.
        /// </summary>
        public string? If820Unsupported => Utf8.Read(Native.shimmer_host_core_if820_unsupported(Handle));

        /// <summary>
        /// <see cref="If820Unsupported"/>'s reason as a code a host acts on (C ABI 47):
        /// <see cref="If820.Unsupported.None"/> if the module may be updated,
        /// <see cref="If820.Unsupported.Unknown"/> before the handshake.
        /// </summary>
        public If820.Unsupported If820UnsupportedReason
        {
            get
            {
                var reason = Native.shimmer_host_core_if820_unsupported_reason(Handle);
                Library.Check(reason, "protocol");
                return (If820.Unsupported)reason;
            }
        }

        /// <summary>An IF820's version from its banner (<see cref="ReadBluetoothModuleVersion"/>'s text), e.g. "1.4.18.18"; null for another module.</summary>
        public string? If820ModuleVersion(string banner) =>
            Utf8.Read(Native.shimmer_host_core_if820_module_version(Handle, Utf8.Z(banner)));

        /// <summary>
        /// Why this device's Bluetooth module may not take an image (C ABI 48), as
        /// <see cref="If820Unsupported"/>, for an image that is a test build when
        /// <paramref name="testBuild"/>: one needs LogAndStream v1.01.027 or later, the first that names
        /// the build the module runs; any other v1.01.022 or later. Null if it may.
        /// </summary>
        public string? If820UnsupportedFor(bool testBuild) =>
            Utf8.Read(Native.shimmer_host_core_if820_unsupported_for(Handle, testBuild ? 1 : 0));

        /// <summary><see cref="If820UnsupportedFor"/>'s reason as a code (C ABI 48).</summary>
        public If820.Unsupported If820UnsupportedReasonFor(bool testBuild)
        {
            var reason = Native.shimmer_host_core_if820_unsupported_reason_for(Handle, testBuild ? 1 : 0);
            Library.Check(reason, "protocol");
            return (If820.Unsupported)reason;
        }

        /// <summary>
        /// The Infineon test build an IF820 runs, from its banner (C ABI 48): "test_249" for
        /// <c>..., build=test_249</c>, which LogAndStream v1.01.027 and later add. Null for a public
        /// release and for another module.
        /// </summary>
        public string? If820ModuleBuild(string banner) =>
            Utf8.Read(Native.shimmer_host_core_if820_module_build(Handle, Utf8.Z(banner)));

        /// <summary>
        /// The Bluetooth module's label, as every app shows it (C ABI 48), from
        /// <see cref="ReadBluetoothModuleVersion"/>'s text: "IF820 v1.4.18.18 test_249", "RN4678 v1.23".
        /// A text no rule knows comes back as it came, on one line; null for an empty text (no module
        /// read).
        /// </summary>
        public string? BluetoothModuleLabel(string text) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_bluetooth_module_label(Handle, Utf8.Z(text)));

        // --- The battery, the status, the link ------------------------------------------------

        /// <summary>Reads the battery now: a Battery event when the reply comes (among the packets while streaming).</summary>
        public Output ReadBattery(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_battery, monotonicMs, wallMs);

        /// <summary>Reads the device's status now: a Status event when the reply comes.</summary>
        public Output ReadStatus(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_read_status, monotonicMs, wallMs);

        /// <summary>The host lost the link. The protocol then stays DISCONNECTED.</summary>
        public Output LinkLost(string? reason, long? monotonicMs = null, long? wallMs = null)
        {
            var z = reason == null ? null : Utf8.Z(reason);
            return Call((p, m, w) => Native.shimmer_host_core_logandstream_link_lost(p, z, m, w), monotonicMs, wallMs);
        }

        // --- Queries ---------------------------------------------------------------------------

        public State State
        {
            get
            {
                var code = Native.shimmer_host_core_logandstream_state(Handle);
                Library.Check(code, "protocol");
                return (State)code;
            }
        }

        /// <summary>When to call <see cref="Tick"/> next, on the monotonic clock; null if nothing is pending.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_host_core_logandstream_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The sampling rate in Hz, from the handshake; NaN before.</summary>
        public double SamplingRate => Native.shimmer_host_core_logandstream_sampling_rate(Handle);

        /// <summary>
        /// The columns of every sample, in the order of <see cref="Event.Values"/>: known from the
        /// Initialised event on, read again at each one. Empty before.
        /// </summary>
        public IReadOnlyList<Channel> Channels => _channels;

        /// <summary>Where a channel is in a sample's values.</summary>
        /// <exception cref="KeyNotFoundException">There is no such channel.</exception>
        public int ChannelIndex(string name, Format format = Format.Calibrated) => IndexOf(_channels, name, format);

        /// <summary>The configuration bytes the device holds, as the handshake or the last write read them back; empty before.</summary>
        public unsafe byte[] ConfigurationBytes
        {
            get
            {
                var ptr = Native.shimmer_host_core_logandstream_configuration(Handle, out var len);
                return Utf8.Bytes(ptr, len);
            }
        }

        /// <summary>
        /// The configuration bytes the firmware rewrites itself on a write (the Bluetooth MAC address and
        /// the SD configuration-file flag's bit), for this device's layout: a read-back that differs from
        /// what was written only there is no fault. Empty before the handshake.
        /// </summary>
        public IReadOnlyList<RewrittenRange> ConfigRewrittenRanges
        {
            get
            {
                var ranges = new List<RewrittenRange>();
                var n = Native.shimmer_host_core_logandstream_config_rewritten_range_count(Handle);
                for (uint i = 0; i < n; i++)
                {
                    ranges.Add(new RewrittenRange(Native.shimmer_host_core_logandstream_config_rewritten_range_start(Handle, i),
                        Native.shimmer_host_core_logandstream_config_rewritten_range_length(Handle, i),
                        Native.shimmer_host_core_logandstream_config_rewritten_range_mask(Handle, i)));
                }
                return ranges;
            }
        }

        /// <summary>The device's Bluetooth MAC address, 12 upper-case hex digits; null before the handshake and for a unit not provisioned.</summary>
        public string? MacAddress => Utf8.Read(Native.shimmer_host_core_logandstream_mac_address(Handle));

        /// <summary>
        /// The device's calibrations, as the handshake read them over each sensor's defaults: one for
        /// every inertial sensor and range, by sensor ID then range; empty before the handshake. Listed
        /// afresh each time.
        /// </summary>
        public unsafe IReadOnlyList<Calibration> Calibrations
        {
            get
            {
                var p = Handle;
                var count = Native.shimmer_host_core_logandstream_calibration_count(p);
                var list = new List<Calibration>((int)count);
                for (uint i = 0; i < count; i++)
                {
                    var ptr = Native.shimmer_host_core_logandstream_calibration_values(p, i, out var n);
                    var v = ptr == null ? new double[33] : Utf8.Doubles(ptr, n);
                    list.Add(new Calibration(
                        Native.shimmer_host_core_logandstream_calibration_sensor_id(p, i),
                        Native.shimmer_host_core_logandstream_calibration_range(p, i),
                        Utf8.Read(Native.shimmer_host_core_logandstream_calibration_sensor_key(p, i)) ?? "",
                        Utf8.Read(Native.shimmer_host_core_logandstream_calibration_range_label(p, i)) ?? "",
                        CalibrationValues.FromValues(v, 0),
                        CalibrationValues.FromValues(v, 15),
                        v[30] == 1,
                        (CalibrationSource)(int)v[31],
                        v[32]));
                }
                return list;
            }
        }

        /// <summary>
        /// What to tell a person about the device's calibrations (C ABI 30), found afresh each time
        /// from what the handshake read; empty before it, and when there is nothing to tell. Today one
        /// warning: <see cref="CalibrationWarning.StaleLowNoiseAccelDefault"/>, a Shimmer3 holding the
        /// pre-2025 low-noise accel default. The calibration stays in force (<see cref="Calibrations"/>),
        /// so decoded values are unchanged: show the warning once a connection.
        /// </summary>
        public IReadOnlyList<CalibrationWarning> CalibrationWarnings
        {
            get
            {
                var p = Handle;
                return CalibrationWarning.Read(Native.shimmer_host_core_logandstream_calibration_warning_count(p),
                    i => Native.shimmer_host_core_logandstream_calibration_warning_key(p, i),
                    i => Native.shimmer_host_core_logandstream_calibration_warning(p, i));
            }
        }

        /// <summary>
        /// How the stream's RealTime values were placed (C ABI 32; see <see cref="SensorClockTime"/>),
        /// read afresh each time: null before a stream's first sample, and for a stream without the
        /// RealTime channel. It lasts until the next stream starts.
        /// </summary>
        public unsafe Timeline? Timeline
        {
            get
            {
                var v = Utf8.Doubles(Native.shimmer_host_core_logandstream_timeline_values(Handle, out var n), n);
                if (v.Length < 6 || v[0] == 0) return null;
                return new Timeline((TimelineSource)(int)v[0], v[1], v[2], (int)v[3], v[4], v[5]);
            }
        }

        /// <summary>The device's hardware, firmware and expansion board; null before the handshake has read them.</summary>
        public DeviceIdentity? DeviceIdentity
        {
            get
            {
                var items = Enumerable.Range(0, 8).Select(i => Native.shimmer_host_core_logandstream_device(Handle, Abi.DeviceHardwareVersion + i)).ToArray();
                if (items.Min() < 0) return null;
                return new DeviceIdentity(items[0], items[1], items[2], items[3], items[4], items[5], items[6], items[7]);
            }
        }

        /// <summary>
        /// The configuration the device holds, to edit as the Java driver changes it; null before the
        /// handshake has read it. It does not depend on this protocol afterwards; write its bytes with
        /// <see cref="WriteConfiguration"/>, and dispose of it when done. It offers configuration byte
        /// 232's settings (the event channel's) and byte 233's (audio recording's) only where the
        /// device had said it has them when this was called: probe first (<see cref="ProbeEventChannel"/>,
        /// <see cref="ProbeAudio"/>), and take it afresh after.
        /// </summary>
        public Configuration? EditConfiguration()
        {
            var handle = Native.shimmer_host_core_logandstream_config_new_from_device(Handle);
            if (handle.IsInvalid) { handle.Dispose(); return null; }
            return new Configuration(handle);
        }

        /// <summary>Frees the core's protocol. Further calls throw ObjectDisposedException; disposing again does nothing.</summary>
        public void Dispose() => _p.Dispose();

        // --- Internals -------------------------------------------------------------------------

        private ProtocolHandle Handle
        {
            get
            {
                if (_p.IsClosed) throw new ObjectDisposedException(nameof(LogAndStreamProtocol));
                return _p;
            }
        }

        /// <summary>The core's protocol, for a configuration's firmware rules.</summary>
        internal ProtocolHandle NativeHandle => Handle;

        /// <summary>A query's 1, 0 or -1: yes, no, or not known yet.</summary>
        private static bool? Answer(int code) => code < 0 ? (bool?)null : code != 0;

        internal static int IndexOf(IReadOnlyList<Channel> channels, string name, Format format)
        {
            for (var i = 0; i < channels.Count; i++)
                if (channels[i].Name == name && channels[i].Format == format) return i;
            throw new KeyNotFoundException($"{name} ({format.ToString().ToLowerInvariant()}) is not a channel");
        }

        internal static double[] Doubles(IReadOnlyList<double> values, int count, string what)
        {
            if (values.Count != count)
                throw new ArgumentException($"a calibration's {what} is {count} values, not {values.Count}", what);
            return values.ToArray();
        }

        private Output Call(Func<ProtocolHandle, ulong, ulong, int> f, long? monotonicMs, long? wallMs)
        {
            var p = Handle;
            var m = (ulong)(monotonicMs ?? Library.MonotonicMs());
            var w = (ulong)(wallMs ?? Library.WallMs());
            Library.Check(f(p, m, w), "protocol");
            return Drain(p);
        }

        /// <summary>Everything the last call produced: every write, then every event.</summary>
        private unsafe Output Drain(ProtocolHandle p)
        {
            List<byte[]>? writes = null;
            while (true)
            {
                var ptr = Native.shimmer_host_core_logandstream_next_write(p, out var len);
                if (ptr == null) break;
                (writes ??= new List<byte[]>()).Add(Utf8.Bytes(ptr, len));
            }
            List<Event>? events = null;
            while (true)
            {
                var kind = Native.shimmer_host_core_logandstream_next_event(p);
                if (kind == Abi.EventNone) break;
                (events ??= new List<Event>()).Add(ReadEvent(p, kind));
            }
            if (writes == null && events == null) return Output.Empty;
            return new Output((IReadOnlyList<byte[]>?)writes ?? Array.Empty<byte[]>(), (IReadOnlyList<Event>?)events ?? Array.Empty<Event>());
        }

        private unsafe Event ReadEvent(ProtocolHandle p, int kind)
        {
            double[] Values() { var v = Native.shimmer_host_core_logandstream_event_values(p, out var n); return Utf8.Doubles(v, n); }
            byte[] Packet() { var b = Native.shimmer_host_core_logandstream_event_packet(p, out var n); return Utf8.Bytes(b, n); }
            string Text() => Utf8.Read(Native.shimmer_host_core_logandstream_event_text(p)) ?? "";

            if (!Enum.IsDefined(typeof(EventType), kind))
                throw new ShimmerLibraryException($"unknown event kind {kind} from the shimmer-host-core library");
            var e = new Event((EventType)kind);
            switch (e.Type)
            {
                case EventType.StateChanged:
                    e.State = (State)Native.shimmer_host_core_logandstream_event_state(p);
                    break;
                case EventType.Sample:
                    e.Values = Values();
                    e.Packet = Packet();
                    break;
                case EventType.DataRateProgress:
                    e.Values = Values();
                    e.With(DataRate.FromValues((double[])e.Values));
                    break;
                case EventType.DataRateResult:
                    e.Values = Values();
                    e.With(DataRate.FromValues((double[])e.Values));
                    e.Message = Text();
                    break;
                case EventType.ConfigurationResult:
                case EventType.LoggingResult:
                case EventType.CommandResult:
                    e.Values = Values();
                    e.Message = Text();
                    break;
                case EventType.FactoryTestReportText:
                    e.Message = Text();
                    break;
                case EventType.Battery:
                    e.Values = Values();
                    e.Battery = Battery.FromValues((double[])e.Values);
                    e.Message = Text();
                    break;
                case EventType.Status:
                    e.Values = Values();
                    e.With(DeviceStatus.FromValues((double[])e.Values));
                    e.Message = Text();
                    break;
                case EventType.RealTimeClock:
                    e.Values = Values();
                    e.RealTimeClockMs = (long)e.Values[0];
                    break;
                case EventType.FactoryTestResult:
                    e.Values = Values();
                    e.Message = Text();
                    e.With(FactoryTestResult.FromValues((double[])e.Values, e.Message));
                    break;
                case EventType.SdResult:
                {
                    e.Values = Values();
                    e.Message = Text();
                    var count = Native.shimmer_host_core_logandstream_sd_entry_count(p);
                    var entries = new List<SdEntry>((int)count);
                    for (uint i = 0; i < count; i++)
                    {
                        var v = Native.shimmer_host_core_logandstream_sd_entry_values(p, i, out var n);
                        var name = Utf8.Read(Native.shimmer_host_core_logandstream_sd_entry_name(p, i)) ?? "";
                        entries.Add(SdEntry.FromValues(name, Utf8.Doubles(v, n)));
                    }
                    e.With(SdResult.FromValues((double[])e.Values, entries, e.Message));
                    break;
                }
                case EventType.SdData:
                    e.Values = Values();
                    e.Packet = Packet();
                    e.SdOffset = (long)e.Values[0];
                    break;
                case EventType.NamesResult:
                    e.Values = Values();
                    e.Message = Text();
                    e.With(NamesResult.FromValues((double[])e.Values, e.Message));
                    break;
                case EventType.EventStreamResult:
                    e.Values = Values();
                    e.Message = Text();
                    e.With(EventStreamResult.FromValues((double[])e.Values, e.Message));
                    break;
                case EventType.EventRecord:
                    e.Values = Values();
                    e.Message = Text();
                    e.With(EventRecord.FromValues((double[])e.Values, e.Message));
                    break;
                case EventType.EventChannelStatus:
                    e.Values = Values();
                    e.Message = Text();
                    e.With(EventChannelStatus.FromValues((double[])e.Values, e.Message));
                    break;
                case EventType.AudioSupport:
                    e.Values = Values();
                    e.Message = Text();
                    e.With(AudioSupport.FromValues((double[])e.Values, e.Message));
                    break;
                case EventType.AudioStatus:
                    e.Values = Values();
                    e.Message = Text();
                    e.With(AudioStatus.FromValues((double[])e.Values, e.Message));
                    break;
                case EventType.Initialised:
                    _channels = ReadChannels(p);
                    e.Message = Text();
                    break;
                default: // Error, Discarded, LinkLost
                    e.Message = Text();
                    break;
            }
            return e;
        }

        private static IReadOnlyList<Channel> ReadChannels(ProtocolHandle p)
        {
            var count = Native.shimmer_host_core_logandstream_channel_count(p);
            var channels = new Channel[count];
            for (uint i = 0; i < count; i++)
                channels[i] = new Channel(
                    Utf8.Read(Native.shimmer_host_core_logandstream_channel_name(p, i)) ?? "",
                    (Format)Native.shimmer_host_core_logandstream_channel_format(p, i),
                    Utf8.Read(Native.shimmer_host_core_logandstream_channel_units(p, i)) ?? "");
            return channels;
        }
    }
}
