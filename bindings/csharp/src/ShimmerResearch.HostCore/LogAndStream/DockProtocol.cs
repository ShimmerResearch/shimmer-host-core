using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>What a <see cref="DockProtocol"/> request asked, as the C ABI numbers them (SHIMMER_DOCK_REQUEST_).</summary>
    public enum DockRequest
    {
        ReadBattery = Abi.DockRequestReadBattery,
        ReadRealTimeClock = Abi.DockRequestReadRealTimeClock,
        SetRealTimeClock = Abi.DockRequestSetRealTimeClock,
        ReadConfiguration = Abi.DockRequestReadConfiguration,
        WriteConfiguration = Abi.DockRequestWriteConfiguration,
        ReadExpansionBoardMemory = Abi.DockRequestReadExpansionBoardMemory,
        WriteExpansionBoardMemory = Abi.DockRequestWriteExpansionBoardMemory,
        ReadBluetoothModuleVersion = Abi.DockRequestReadBluetoothModuleVersion,
        ReadClockSetTime = Abi.DockRequestReadClockSetTime,
        WriteExpansionBoardId = Abi.DockRequestWriteExpansionBoardId,
        EnterBootloader = Abi.DockRequestEnterBootloader,
        /// <summary><see cref="DockProtocol.ReadCalibrationFlags"/> (C ABI 48).</summary>
        ReadCalibrationFlags = Abi.DockRequestReadCalibrationFlags,
        /// <summary><see cref="DockProtocol.ReadCalibrationDump"/> (C ABI 48).</summary>
        ReadCalibrationDump = Abi.DockRequestReadCalibrationDump,
        /// <summary><see cref="DockProtocol.ClearCalibrationFlag"/> (C ABI 48).</summary>
        ClearCalibrationFlag = Abi.DockRequestClearCalibrationFlag,
    }

    /// <summary>How a <see cref="DockProtocol"/> request ended, as the C ABI numbers them (SHIMMER_DOCK_).</summary>
    public enum DockOutcome
    {
        Complete = Abi.DockComplete,
        /// <summary>BAD_CMD: the device does not take that component and property.</summary>
        BadCommand = Abi.DockBadCommand,
        /// <summary>BAD_ARG: it takes that property with another length or argument.</summary>
        BadArgument = Abi.DockBadArgument,
        /// <summary>BAD_CRC: it received the request damaged; asking again may work.</summary>
        BadCrc = Abi.DockBadCrc,
        /// <summary>No reply within 500 ms.</summary>
        Unanswered = Abi.DockUnanswered,
        /// <summary>The reply's own CRC failed.</summary>
        DamagedReply = Abi.DockDamagedReply,
        /// <summary>The reply does not hold what its property holds.</summary>
        MalformedReply = Abi.DockMalformedReply,
        /// <summary>The link was lost, or the protocol failed, first.</summary>
        Unfinished = Abi.DockUnfinished,
        /// <summary>The calibration image changed during each of three reads (C ABI 48).</summary>
        ChangedDuringRead = Abi.DockChangedDuringRead,
    }

    /// <summary>
    /// How a <see cref="DockProtocol"/> request ended: every call but Connect and StartFactoryTest ends
    /// with exactly one, in the order the calls were made. One not complete is a result, not a failure.
    /// </summary>
    /// <param name="Message">What was done, or why not; for a complete ReadBluetoothModuleVersion, the module's own text (empty if the firmware has none).</param>
    public sealed record DockResult(DockRequest Request, DockOutcome Outcome, string Message)
    {
        /// <summary>How a dock's request ended, as a <see cref="EventType.DockResult"/> event says; null for any other event.</summary>
        public static DockResult? Of(Event e) => e.Carried<DockResult>();

        public bool Complete => Outcome == DockOutcome.Complete;

        /// <summary>The request and the outcome, as the C ABI gives them.</summary>
        public double[] Values => new[] { (double)(int)Request, (int)Outcome };

        internal static DockResult FromValues(double[] v, string message) =>
            new DockResult((DockRequest)(int)v[0], (DockOutcome)(int)v[1], message);
    }

    /// <summary>
    /// The docked unit's calibration flags and its calibration image in RAM (C ABI 48), as a
    /// <see cref="EventType.CalibrationDump"/> event gives them: <see cref="DockProtocol.ReadCalibrationFlags"/>'s
    /// without the image, <see cref="DockProtocol.ReadCalibrationDump"/>'s with it.
    /// </summary>
    /// <param name="Flags">The calibration flags; bit 0 is <see cref="DockProtocol.CalibrationRamNewer"/>.</param>
    /// <param name="Count">How many times the image has changed since the unit booted, 8 bits and wrapping.</param>
    /// <param name="Image">The image: its two length bytes and as many as they say, a calibration dump as the card's file holds one; empty for the flags alone.</param>
    public sealed record DockCalibrationDump(int Flags, int Count, byte[] Image)
    {
        /// <summary>The docked calibration a <see cref="EventType.CalibrationDump"/> event carries; null for any other event.</summary>
        public static DockCalibrationDump? Of(Event e) => e.Carried<DockCalibrationDump>();

        /// <summary>Whether undocking will write the image in RAM over the card's calibration file: the flags' bit 0.</summary>
        public bool RamNewer => (Flags & DockProtocol.CalibrationRamNewer) != 0;

        internal static DockCalibrationDump FromValues(double[] v, byte[] image) =>
            new DockCalibrationDump((int)v[0], (int)v[1], image);
    }

    /// <summary>
    /// The dock protocol (C ABI 17): what a Shimmer3R speaks over its USB-C port, and a docked Shimmer3
    /// over its dock's UART, as the Java driver's CommsProtocolWiredShimmerViaDock speaks it. A
    /// different protocol from the Bluetooth one, with no streaming: the device's identity, its
    /// configuration, battery and clock, its expansion board's memory (where its names are), the
    /// Bluetooth module's version, the calibration it holds in RAM while docked (C ABI 48) and the
    /// factory self-test.
    /// </summary>
    /// <remarks>
    /// <para>Driven as <see cref="LogAndStreamProtocol"/> is: the host opens the serial port
    /// (bindings/HOST.md says how), calls <see cref="Connect"/>, passes every chunk it reads to
    /// <see cref="Receive"/>, calls <see cref="Tick"/> when <see cref="NextDeadline"/> is due, writes
    /// each of an <see cref="Output"/>'s writes as one write, and calls <see cref="LinkLost"/> when the
    /// port goes. Every request ends with one DockResult event (<see cref="DockResult.Of(Event)"/>), in the order
    /// made; calls made while one is under way wait their turn. Both clocks default to now.</para>
    /// <para>Not thread-safe: one thread at a time. One object serves one port; dispose of it when done.</para>
    /// </remarks>
    public sealed class DockProtocol : IDisposable
    {
        /// <summary>The expansion board memory the dock reaches: host offsets 0 to 2031.</summary>
        public const int ExpansionBoardMemorySize = Abi.DockExpansionBoardMemorySize;

        /// <summary>Where the name record is in that memory.</summary>
        public const int NameRecordOffset = Abi.NameRecordOffset;

        public const int NameRecordSize = Abi.NameRecordSize;

        /// <summary>
        /// The calibration flags' bit 0 (C ABI 48): set, undocking writes the calibration image in RAM
        /// over the card's calibration file.
        /// </summary>
        public const int CalibrationRamNewer = Abi.DockCalibrationRamNewer;

        /// <summary>The most calibration image the unit holds in RAM, in bytes (C ABI 48).</summary>
        public const int CalibrationRamSize = Abi.DockCalibrationRamSize;

        private readonly DockHandle _d;

        public DockProtocol()
        {
            Library.EnsureLoaded();
            _d = Native.shimmer_host_core_logandstream_dock_new();
            if (_d.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a dock");
        }

        // --- Calls from the host ------------------------------------------------------------

        /// <summary>
        /// Call once the port is open: identifies the device (its MAC, asked twice if need be, its
        /// versions and expansion board) and reads its configuration; Initialised and READY, or an
        /// Error and FAILED.
        /// </summary>
        public Output Connect(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_connect, monotonicMs, wallMs);

        /// <summary>Bytes read from the port, in the order they arrived.</summary>
        public Output Receive(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_receive(d, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>Call when <see cref="NextDeadline"/> is due: a reply not come in 500 ms ends its request.</summary>
        public Output Tick(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_tick, monotonicMs, wallMs);

        /// <summary>The port went: every request not yet ended ends unfinished; DISCONNECTED for good.</summary>
        public Output LinkLost(string? reason, long? monotonicMs = null, long? wallMs = null)
        {
            var z = reason == null ? null : Utf8.Z(reason);
            return Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_link_lost(d, z, m, w), monotonicMs, wallMs);
        }

        /// <summary>READ BAT VALUE, as the Java driver's readBattStatus: a Battery, then its result.</summary>
        public Output ReadBattery(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_read_battery, monotonicMs, wallMs);

        /// <summary>READ CURR_LOCAL_TIME, as the Java driver's readCurrentTime: a RealTimeClock, then its result.</summary>
        public Output ReadRealTimeClock(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_read_real_time_clock, monotonicMs, wallMs);

        /// <summary>Sets the device's clock to <paramref name="wallMs"/> when the frame is sent (WRITE RTC_CFG_TIME).</summary>
        public Output SetRealTimeClock(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_set_real_time_clock, monotonicMs, wallMs);

        /// <summary>Reads the configuration again, as <see cref="Connect"/> reads it, into <see cref="ConfigurationBytes"/>.</summary>
        public Output ReadConfiguration(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_read_configuration, monotonicMs, wallMs);

        /// <summary>
        /// Writes the device's whole configuration as the host built it (<see cref="EditConfiguration"/>):
        /// the 128-byte chunks that differ from what it holds, then read back. Its result counts the
        /// chunks written and the bytes the device stored otherwise. Bytes of another length fail the
        /// protocol.
        /// </summary>
        /// <remarks>
        /// From C ABI 31, while <see cref="ClockWithConfiguration"/> is on (the default), the device's
        /// clock is set to <paramref name="wallMs"/> first (WRITE RTC_CFG_TIME, stamped when sent), as
        /// Consensys writes a docked device's configuration (BasicDock.CallableWriteConfig), even when
        /// no chunk differs. If the device does not acknowledge the clock, no chunk is sent and what it
        /// holds is still read back. The result's message says which: what the chunks did follows
        /// "the clock set to the wall clock, then ", or, after the clock's failure, "the clock not
        /// set, so ".
        /// </remarks>
        public Output WriteConfiguration(byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_write_configuration(d, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Whether <see cref="WriteConfiguration"/> sets the device's clock to the wall clock first
        /// (C ABI 31), as Consensys does (BasicDock.CallableWriteConfig): true unless turned off. Off,
        /// a configuration write leaves the clock alone, and the clock is set only by
        /// <see cref="SetRealTimeClock"/>. Setting it sends nothing; a write takes it as it is when
        /// the write is called.
        /// </summary>
        public bool ClockWithConfiguration
        {
            get => Native.shimmer_host_core_logandstream_dock_clock_with_configuration(Handle) == 1;
            set => Library.Check(Native.shimmer_host_core_logandstream_dock_set_clock_with_configuration(Handle, value ? 1 : 0), "dock");
        }

        /// <summary>
        /// Reads <paramref name="length"/> bytes of the expansion board's memory from host
        /// <paramref name="offset"/> (0 to 2031), in chunks of 128: an ExpansionBoardMemory, then its
        /// result. A range outside the memory fails the protocol.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">An offset past 65535, which the frame cannot carry.</exception>
        public Output ReadExpansionBoardMemory(uint offset, uint length, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_read_expansion_board_memory(d, offset, length, m, w), monotonicMs, wallMs);

        /// <summary>Writes bytes to the expansion board's memory at host <paramref name="offset"/>, in chunks of 128.</summary>
        /// <exception cref="ShimmerLibraryException">An offset past 65535, which the frame cannot carry.</exception>
        public Output WriteExpansionBoardMemory(uint offset, byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_write_expansion_board_memory(d, offset, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// READ RADIO_BLUETOOTH BT_FW_VER, as the Java driver's readBtFwVersion: complete, the result's
        /// message is the module's own text (empty if the firmware has none).
        /// </summary>
        public Output ReadBluetoothModuleVersion(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_read_bluetooth_module_version, monotonicMs, wallMs);

        /// <summary>
        /// Runs the factory self-test's suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED
        /// states), as over Bluetooth: FACTORY_TESTING, then one FactoryTestResult with the report,
        /// then READY. Calls made meanwhile wait.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A suite past 255, which the frame cannot carry.</exception>
        public Output StartFactoryTest(uint suite, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_start_factory_test(d, suite, m, w), monotonicMs, wallMs);

        /// <summary>
        /// READ RTC_CFG_TIME, as the Java driver's readRealWorldClockConfigTime: the time the device's
        /// clock was last set to, the result's message, and <see cref="ClockSetTime"/> then.
        /// </summary>
        public Output ReadClockSetTime(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_read_clock_set_time, monotonicMs, wallMs);

        /// <summary>
        /// WRITE CARD_ID, as the Java driver's writeDaughterCardId: bytes into the expansion board's
        /// 16-byte identity page at <paramref name="offset"/>, then the page read back and the board it
        /// names taken into the device. A range outside the page fails the protocol.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">An offset past 255.</exception>
        public Output WriteExpansionBoardId(uint offset, byte[] data, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_write_expansion_board_id(d, offset, data, (uint)data.Length, m, w), monotonicMs, wallMs);

        /// <summary>
        /// WRITE ENTER_BOOTLOADER, as the Java driver's writeJumpToBootloaderMode: a Shimmer3R reboots
        /// into its bootloader <paramref name="seconds"/> from now (0 cancels one armed before). A
        /// Shimmer3, and a Shimmer3R before LogAndStream v1.00.027, are not sent it: BadCommand at once.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">Seconds past 255.</exception>
        public Output EnterBootloader(uint seconds, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_enter_bootloader(d, seconds, m, w), monotonicMs, wallMs);

        /// <summary>
        /// Programs the board's identity, its SR number (C ABI 24), as Consensys's factory build
        /// does (DockManager.writeExpansionBoardId): the whole 16-byte identity page at offset 0,
        /// written and read back as <see cref="WriteExpansionBoardId"/> does, its result that
        /// request's. A page that reads back other than written ends MalformedReply; an ID of 0 or
        /// 255 is not sent, BadArgument at once.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A value past 255.</exception>
        public Output WriteExpansionBoard(uint boardId, uint revision, uint specialRevision, long? monotonicMs = null, long? wallMs = null) =>
            Call((d, m, w) => Native.shimmer_host_core_logandstream_dock_write_expansion_board(d, boardId, revision, specialRevision, m, w), monotonicMs, wallMs);

        /// <summary>
        /// READ CALIB_DUMP with length 0 (C ABI 48): the docked unit's calibration flags and change
        /// count, a CalibrationDump without the image (<see cref="DockCalibrationDump.Of(Event)"/>), then
        /// its result, whose message says what the flag means. While docked, a calibration written over
        /// Bluetooth stays in RAM and sets the flag (<see cref="CalibrationRamNewer"/>), and undocking
        /// writes the image over the card's calibration file. Firmware without the property ends
        /// BadCommand, saying it is not supported, and the dock stays READY.
        /// </summary>
        public Output ReadCalibrationFlags(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_read_calibration_flags, monotonicMs, wallMs);

        /// <summary>
        /// Reads the docked unit's calibration image in RAM, whole (C ABI 48): READ CALIB_DUMP in pages
        /// of 128 from offset 0, then a CalibrationDump with the image, a calibration dump as the card's
        /// file holds one, then its result. If the change count moves between pages the image is read
        /// again from offset 0, a Discarded saying so; after three reads that each changed it ends
        /// ChangedDuringRead. A length past <see cref="CalibrationRamSize"/> ends MalformedReply.
        /// </summary>
        public Output ReadCalibrationDump(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_read_calibration_dump, monotonicMs, wallMs);

        /// <summary>
        /// WRITE CALIB_DUMP 0 (C ABI 48): clears the docked unit's calibration flag, so that at undock it
        /// loads the card's calibration file. Clear it only once the file the unit should take is
        /// written: otherwise a calibration written over Bluetooth while docked is lost.
        /// </summary>
        public Output ClearCalibrationFlag(long? monotonicMs = null, long? wallMs = null) =>
            Call(Native.shimmer_host_core_logandstream_dock_clear_calibration_flag, monotonicMs, wallMs);

        // --- Queries ---------------------------------------------------------------------------

        /// <summary>
        /// The time the device's clock was last set to, in milliseconds since 1970, as
        /// <see cref="ReadClockSetTime"/> last read it; null before.
        /// </summary>
        public long? ClockSetTime
        {
            get
            {
                var ms = Native.shimmer_host_core_logandstream_dock_clock_set_time(Handle);
                return double.IsNaN(ms) ? (long?)null : (long)ms;
            }
        }

        /// <summary>DISCONNECTED, CONNECTING, READY, FAILED or FACTORY_TESTING.</summary>
        public State State
        {
            get
            {
                var code = Native.shimmer_host_core_logandstream_dock_state(Handle);
                Library.Check(code, "dock");
                return (State)code;
            }
        }

        /// <summary>When to call <see cref="Tick"/> next, on the monotonic clock; null if nothing is pending.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_host_core_logandstream_dock_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The MAC the device answered READ MAC with, 12 upper-case hex digits; null before.</summary>
        public string? MacAddress => Utf8.Read(Native.shimmer_host_core_logandstream_dock_mac_address(Handle));

        /// <summary>The configuration bytes the device holds, as last read; empty before.</summary>
        public unsafe byte[] ConfigurationBytes
        {
            get
            {
                var ptr = Native.shimmer_host_core_logandstream_dock_configuration(Handle, out var len);
                return Utf8.Bytes(ptr, len);
            }
        }

        /// <summary>The device's hardware, firmware and expansion board; null before the configuration is read.</summary>
        public DeviceIdentity? DeviceIdentity
        {
            get
            {
                var items = Enumerable.Range(0, 8).Select(i => Native.shimmer_host_core_logandstream_dock_device(Handle, Abi.DeviceHardwareVersion + i)).ToArray();
                if (items.Min() < 0) return null;
                return new DeviceIdentity(items[0], items[1], items[2], items[3], items[4], items[5], items[6], items[7]);
            }
        }

        /// <summary>
        /// The configuration the device holds, to edit as <see cref="LogAndStreamProtocol.EditConfiguration"/>
        /// gives a Bluetooth device's; null before it is read. Write its bytes with
        /// <see cref="WriteConfiguration"/>, and dispose of it when done.
        /// </summary>
        public Configuration? EditConfiguration()
        {
            var handle = Native.shimmer_host_core_logandstream_config_new_from_dock(Handle);
            if (handle.IsInvalid) { handle.Dispose(); return null; }
            return new Configuration(handle);
        }

        // --- The calibrations, their warnings and the bytes the firmware rewrites (C ABI 36) ---

        /// <summary>
        /// The device's calibrations, as <see cref="LogAndStreamProtocol.Calibrations"/> gives a
        /// connection's: the configuration's calibration blocks (for the ranges in use) over each
        /// sensor's defaults, since the dock reads no calibration dump. Empty before the configuration
        /// is read; listed afresh each time.
        /// </summary>
        public unsafe IReadOnlyList<Calibration> Calibrations
        {
            get
            {
                var d = Handle;
                var count = Native.shimmer_host_core_logandstream_dock_calibration_count(d);
                var list = new List<Calibration>((int)count);
                for (uint i = 0; i < count; i++)
                {
                    var ptr = Native.shimmer_host_core_logandstream_dock_calibration_values(d, i, out var n);
                    var v = ptr == null ? new double[33] : Utf8.Doubles(ptr, n);
                    list.Add(new Calibration(
                        Native.shimmer_host_core_logandstream_dock_calibration_sensor_id(d, i),
                        Native.shimmer_host_core_logandstream_dock_calibration_range(d, i),
                        Utf8.Read(Native.shimmer_host_core_logandstream_dock_calibration_sensor_key(d, i)) ?? "",
                        Utf8.Read(Native.shimmer_host_core_logandstream_dock_calibration_range_label(d, i)) ?? "",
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
        /// What to tell a person about those calibrations, as
        /// <see cref="LogAndStreamProtocol.CalibrationWarnings"/> gives a connection's. Empty before the
        /// configuration is read; found afresh each time.
        /// </summary>
        public IReadOnlyList<CalibrationWarning> CalibrationWarnings
        {
            get
            {
                var d = Handle;
                return CalibrationWarning.Read(Native.shimmer_host_core_logandstream_dock_calibration_warning_count(d),
                    i => Native.shimmer_host_core_logandstream_dock_calibration_warning_key(d, i),
                    i => Native.shimmer_host_core_logandstream_dock_calibration_warning(d, i));
            }
        }

        /// <summary>
        /// The configuration bytes the firmware rewrites itself on a write, as
        /// <see cref="LogAndStreamProtocol.ConfigRewrittenRanges"/> gives a connection's. Empty before
        /// the device's versions are read.
        /// </summary>
        public IReadOnlyList<RewrittenRange> ConfigRewrittenRanges
        {
            get
            {
                var d = Handle;
                var ranges = new List<RewrittenRange>();
                var n = Native.shimmer_host_core_logandstream_dock_config_rewritten_range_count(d);
                for (uint i = 0; i < n; i++)
                {
                    ranges.Add(new RewrittenRange(Native.shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, i),
                        Native.shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, i),
                        Native.shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, i)));
                }
                return ranges;
            }
        }

        // --- The names, in the expansion board's memory ---------------------------------------

        /// <summary>Why this device's firmware has no name record; null if it has one (and before Connect).</summary>
        public string? NamesUnsupported => Utf8.Read(Native.shimmer_host_core_logandstream_dock_names_unsupported(Handle));

        /// <summary>
        /// Reads a name record, the bytes an ExpansionBoardMemory at <see cref="NameRecordOffset"/>
        /// gave: true if the firmware takes it (it uses its stock names otherwise). Its names are then
        /// <see cref="NameRecord"/>, and why it is not valid <see cref="NamesProblem"/>.
        /// </summary>
        public bool ReadNames(byte[] record)
        {
            var valid = Native.shimmer_host_core_logandstream_dock_read_names(Handle, record, (uint)record.Length);
            Library.Check(valid, "dock");
            return valid == 1;
        }

        /// <summary>
        /// The record <see cref="ReadNames"/> last read: its names, as far as they could be read, and
        /// whether the firmware takes it; null before.
        /// </summary>
        public NameRecord? NameRecord
        {
            get
            {
                var d = Handle;
                var fields = new string?[4];
                for (var f = 0; f < 4; f++) fields[f] = Utf8.Read(Native.shimmer_host_core_logandstream_dock_names(d, (uint)f));
                if (fields.Any(f => f == null)) return null;
                return new NameRecord(new Names(fields[0]!, fields[1]!, fields[2]!, fields[3]!), NamesProblem == null);
            }
        }

        /// <summary>Why the record <see cref="ReadNames"/> last read is not valid; null if it is, or before one is read.</summary>
        public string? NamesProblem => Utf8.Read(Native.shimmer_host_core_logandstream_dock_names_problem(Handle));

        /// <summary>
        /// The platform that wrote the record <see cref="ReadNames"/> last read (C ABI 47), whether the
        /// record is valid or not; null before one is read.
        /// </summary>
        public NamePlatform? NamesPlatform
        {
            get
            {
                var platform = Native.shimmer_host_core_logandstream_dock_names_platform(Handle);
                return platform < 0 ? (NamePlatform?)null : (NamePlatform)platform;
            }
        }

        /// <summary>
        /// The 80-byte record of these names for this device, to write at <see cref="NameRecordOffset"/>
        /// with <see cref="WriteExpansionBoardMemory"/>; null before the device is identified, or for
        /// a name it would not take (<see cref="NameProblem"/> says why).
        /// </summary>
        public unsafe byte[]? BuildNames(Names names)
        {
            var ptr = Native.shimmer_host_core_logandstream_dock_build_names(Handle,
                Utf8.Z(names.BtClassic), Utf8.Z(names.Ble), Utf8.Z(names.UsbProduct), Utf8.Z(names.UsbManufacturer), out var len);
            return ptr == null ? null : Utf8.Bytes(ptr, len);
        }

        /// <summary>As <see cref="LogAndStreamProtocol.NameLimit"/>, for the docked device.</summary>
        public int NameLimit(NameField field) => Native.shimmer_host_core_logandstream_dock_name_limit(Handle, (uint)field);

        /// <summary>As <see cref="LogAndStreamProtocol.NameProblem"/>, for the docked device.</summary>
        public string? NameProblem(NameField field, string text) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_dock_name_problem(Handle, (uint)field, Utf8.Z(text)));

        /// <summary>As <see cref="LogAndStreamProtocol.NamePreview"/>, with the MAC the device answered READ MAC with.</summary>
        public string NamePreview(NameField field, string text) =>
            Utf8.Read(Native.shimmer_host_core_logandstream_dock_name_preview(Handle, (uint)field, Utf8.Z(text))) ?? "";

        /// <summary>As <see cref="LogAndStreamProtocol.StockName"/>, for the docked device.</summary>
        public string StockName(NameField field) => Utf8.Read(Native.shimmer_host_core_logandstream_dock_stock_name(Handle, (uint)field)) ?? "";

        /// <summary>Frees the core's dock. Further calls throw ObjectDisposedException; disposing again does nothing.</summary>
        public void Dispose() => _d.Dispose();

        // --- Internals -------------------------------------------------------------------------

        private DockHandle Handle
        {
            get
            {
                if (_d.IsClosed) throw new ObjectDisposedException(nameof(DockProtocol));
                return _d;
            }
        }

        private Output Call(Func<DockHandle, ulong, ulong, int> f, long? monotonicMs, long? wallMs)
        {
            var d = Handle;
            var m = (ulong)(monotonicMs ?? Library.MonotonicMs());
            var w = (ulong)(wallMs ?? Library.WallMs());
            Library.Check(f(d, m, w), "dock");
            return Drain(d);
        }

        /// <summary>Everything the last call produced: every write, then every event.</summary>
        private static unsafe Output Drain(DockHandle d)
        {
            List<byte[]>? writes = null;
            while (true)
            {
                var ptr = Native.shimmer_host_core_logandstream_dock_next_write(d, out var len);
                if (ptr == null) break;
                (writes ??= new List<byte[]>()).Add(Utf8.Bytes(ptr, len));
            }
            List<Event>? events = null;
            while (true)
            {
                var kind = Native.shimmer_host_core_logandstream_dock_next_event(d);
                if (kind == Abi.EventNone) break;
                (events ??= new List<Event>()).Add(ReadEvent(d, kind));
            }
            if (writes == null && events == null) return Output.Empty;
            return new Output((IReadOnlyList<byte[]>?)writes ?? Array.Empty<byte[]>(), (IReadOnlyList<Event>?)events ?? Array.Empty<Event>());
        }

        /// <summary>One of the dock's events: the protocol's that it shares, and its own three.</summary>
        private static unsafe Event ReadEvent(DockHandle d, int kind)
        {
            double[] Values() { var v = Native.shimmer_host_core_logandstream_dock_event_values(d, out var n); return Utf8.Doubles(v, n); }
            string Text() => Utf8.Read(Native.shimmer_host_core_logandstream_dock_event_text(d)) ?? "";

            switch (kind)
            {
                case Abi.EventStateChanged:
                    return new Event(EventType.StateChanged) { State = (State)Native.shimmer_host_core_logandstream_dock_event_state(d) };
                case Abi.EventBattery:
                {
                    var v = Values();
                    return new Event(EventType.Battery) { Values = v, Battery = Battery.FromValues(v), Message = Text() };
                }
                case Abi.EventRealTimeClock:
                {
                    var v = Values();
                    return new Event(EventType.RealTimeClock) { Values = v, RealTimeClockMs = (long)v[0] };
                }
                case Abi.EventFactoryTestResult:
                {
                    var v = Values();
                    var report = Text();
                    return new Event(EventType.FactoryTestResult) { Values = v, Message = report }.With(FactoryTestResult.FromValues(v, report));
                }
                case Abi.EventExpansionBoardMemory:
                {
                    var v = Values();
                    var b = Native.shimmer_host_core_logandstream_dock_event_bytes(d, out var n);
                    return new Event(EventType.ExpansionBoardMemory) { Values = v, Packet = Utf8.Bytes(b, n), MemoryOffset = (long)v[0] };
                }
                case Abi.EventCalibrationDump:
                {
                    // The flags alone have no bytes: a pointer with length 0, read as empty.
                    var v = Values();
                    var b = Native.shimmer_host_core_logandstream_dock_event_bytes(d, out var n);
                    var image = Utf8.Bytes(b, n);
                    return new Event(EventType.CalibrationDump) { Values = v, Packet = image }.With(DockCalibrationDump.FromValues(v, image));
                }
                case Abi.EventDockResult:
                {
                    var v = Values();
                    var message = Text();
                    return new Event(EventType.DockResult) { Values = v, Message = message }.With(DockResult.FromValues(v, message));
                }
                case Abi.EventInitialised:
                case Abi.EventError:
                case Abi.EventDiscarded:
                case Abi.EventLinkLost:
                    return new Event((EventType)kind) { Message = Text() };
                default:
                    throw new ShimmerLibraryException($"unknown dock event kind {kind} from the shimmer-host-core library");
            }
        }
    }
}
