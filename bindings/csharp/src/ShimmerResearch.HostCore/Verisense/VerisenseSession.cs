using System;
using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.Verisense
{
    /// <summary>A write to make to a Verisense: with response (acknowledged at the ATT layer) for a stream's stop and the algorithm hub's firmware, else without.</summary>
    public sealed record VerisenseWrite(byte[] Data, bool WithResponse);

    /// <summary>What a Verisense session event is.</summary>
    public enum VerisenseEventKind
    {
        /// <summary>The state changed: see <see cref="VerisenseEvent.State"/>.</summary>
        StateChanged = Abi.EventStateChanged,
        /// <summary>The session failed: see <see cref="VerisenseEvent.Cause"/> and the text. It is now FAILED.</summary>
        Error = Abi.EventError,
        /// <summary>Something dropped or ignored, for information: the text.</summary>
        Discarded = Abi.EventDiscarded,
        /// <summary>The bootstrap read both configurations: see <see cref="VerisenseSession.Production"/> and <see cref="VerisenseSession.Operational"/>.</summary>
        Ready = Abi.EventVerisenseReady,
        /// <summary>A request's end: <see cref="VerisenseEvent.Request"/>, <see cref="VerisenseEvent.Complete"/> and the text.</summary>
        Result = Abi.EventVerisenseResult,
        /// <summary>A stream payload, as the device sent it: <see cref="VerisenseEvent.Data"/>.</summary>
        Stream = Abi.EventVerisenseStream,
        /// <summary>A data response taken in the transfer: <see cref="VerisenseEvent.Index"/> and its whole payload, <see cref="VerisenseEvent.Data"/>.</summary>
        SyncData = Abi.EventVerisenseSyncData,
        /// <summary>The transfer's end: <see cref="VerisenseEvent.Complete"/>, <see cref="VerisenseEvent.Payloads"/> and the text.</summary>
        SyncResult = Abi.EventVerisenseSyncResult,
        /// <summary>
        /// The calibration blob read (C ABI 23): <see cref="VerisenseEvent.Blocks"/> and the blob as the
        /// device sent it, <see cref="VerisenseEvent.Data"/>, to read with <see cref="VerisenseCalibration"/>.
        /// </summary>
        Calibration = Abi.EventVerisenseCalibration,
        /// <summary>
        /// The PPG LED test did not pass (C ABI 23): <see cref="VerisenseEvent.PpgLedTestFailure"/> and
        /// <see cref="VerisenseEvent.HasMax86xxx"/>. Show an operator the failure, not "LEDs dead".
        /// </summary>
        PpgLedTestFailed = Abi.EventVerisensePpgLedTestFailed,
        /// <summary>An answered debug command's reply (C ABI 23): <see cref="VerisenseEvent.DebugCommand"/> and its payload, <see cref="VerisenseEvent.Data"/>.</summary>
        DebugReply = Abi.EventVerisenseDebugReply,
        /// <summary>The payload CRC check's banks that fail (C ABI 23): <see cref="VerisenseEvent.BankIndexes"/>, after its <see cref="DebugReply"/>.</summary>
        PayloadCrcErrors = Abi.EventVerisensePayloadCrcErrors,
        /// <summary>The factory test report's next part, as it came (C ABI 23): the text.</summary>
        FactoryTestReportText = Abi.EventVerisenseFactoryTestReportText,
        /// <summary>
        /// The factory test report's end (C ABI 23): <see cref="VerisenseEvent.Outcome"/> and the report as
        /// far as it came, the text, to read with <see cref="FactoryTestReport.ParseVerisense"/>.
        /// </summary>
        FactoryTestReport = Abi.EventVerisenseFactoryTestReport,
        /// <summary>
        /// An operation's end (C ABI 23): <see cref="VerisenseEvent.Operation"/> (and for a debug command
        /// <see cref="VerisenseEvent.DebugCommand"/>, for a hardware test <see cref="VerisenseEvent.HardwareTest"/>),
        /// <see cref="VerisenseEvent.Complete"/>, and the text: what happened, or why not. Its other events
        /// come before it.
        /// </summary>
        OperationResult = Abi.EventVerisenseOperationResult,
        /// <summary>
        /// A query's end (C ABI 51): <see cref="VerisenseEvent.Query"/>, <see cref="VerisenseEvent.Complete"/>,
        /// whether the device answered with a payload (<see cref="VerisenseEvent.Answered"/>) and the
        /// payload, <see cref="VerisenseEvent.Data"/>, and the text: what was read, or why not. The
        /// session goes on either way.
        /// </summary>
        QueryResult = Abi.EventVerisenseQueryResult,
        /// <summary>What a throughput test measured (C ABI 53): <see cref="VerisenseEvent.Throughput"/>.</summary>
        Throughput = Abi.EventVerisenseThroughput,
        /// <summary>The algorithm hub took a page of its firmware (C ABI 53): <see cref="VerisenseEvent.Page"/> of <see cref="VerisenseEvent.Pages"/>.</summary>
        HubFirmwareProgress = Abi.EventVerisenseHubFirmwareProgress,
        /// <summary>The firmware the algorithm hub now runs (C ABI 53): the text.</summary>
        HubFirmwareVersion = Abi.EventVerisenseHubFirmwareVersion,
    }

    /// <summary>
    /// What <see cref="VerisenseSession.Query"/> asks the device for (C ABI 51). The payload each gives
    /// is the device's own bytes, laid out as the protocol's payload of the same name: this binding does
    /// not read a Verisense's payloads as fields.
    /// </summary>
    public enum VerisenseQuery
    {
        /// <summary>The device's status: its battery as the device measured it once this connection, the same on every later read, its storage and its state.</summary>
        Status = Abi.VerisenseQueryStatus,
        /// <summary>The same status, the battery measured afresh: what a host that shows the battery while connected asks for.</summary>
        Status2 = Abi.VerisenseQueryStatus2,
        /// <summary>The device's clock.</summary>
        Time = Abi.VerisenseQueryTime,
        /// <summary>The clock set, by <see cref="VerisenseSession.SetTime"/>: ACKed, with no payload.</summary>
        SetTime = Abi.VerisenseQuerySetTime,
        /// <summary>
        /// The BLE link's ATT MTU, data length, connection interval and PHYs. Not sent before firmware
        /// v1.04.023, nor where the firmware is not known; over USB the device refuses it.
        /// </summary>
        BleLinkParameters = Abi.VerisenseQueryBleLinkParameters,
        /// <summary>
        /// Asks the device to speed the BLE link up: answered with the parameters as they still are and
        /// what was asked for, so read them again for what the link then has. Sent as
        /// <see cref="BleLinkParameters"/> is.
        /// </summary>
        BleLinkOptimisation = Abi.VerisenseQueryBleLinkOptimisation,
        /// <summary>Which properties the device has news of (C ABI 53, as those below).</summary>
        PendingEvents = Abi.VerisenseQueryPendingEvents,
        /// <summary>The event log. Reading it empties it on the device.</summary>
        EventLog = Abi.VerisenseQueryEventLog,
        /// <summary>The state of the buffers the device records into.</summary>
        RecordBufferDetails = Abi.VerisenseQueryRecordBufferDetails,
        /// <summary>The device's clock and the wake-ups scheduled on it.</summary>
        RwcSchedule = Abi.VerisenseQueryRwcSchedule,
        /// <summary>The flash's banks and what each holds: up to 50 KB, waited for 30 s.</summary>
        FlashLookupTable = Abi.VerisenseQueryFlashLookupTable,
        /// <summary>
        /// The production configuration read again: the session's own is then this one. One that is erased is
        /// complete too, the message saying so.
        /// </summary>
        ProductionConfig = Abi.VerisenseQueryProductionConfig,
        /// <summary>The operational configuration read again, its bytes the payload; as the production one.</summary>
        OperationalConfig = Abi.VerisenseQueryOperationalConfig,
    }

    /// <summary>A Verisense session's operation (C ABI 23), as its <see cref="VerisenseEventKind.OperationResult"/> names it.</summary>
    public enum VerisenseOperation
    {
        ReadCalibration = Abi.VerisenseOperationReadCalibration,
        WriteCalibration = Abi.VerisenseOperationWriteCalibration,
        StartPpgLedTest = Abi.VerisenseOperationStartPpgLedTest,
        StopPpgLedTest = Abi.VerisenseOperationStopPpgLedTest,
        /// <summary>A debug command: <see cref="VerisenseEvent.DebugCommand"/> says which.</summary>
        DebugCommand = Abi.VerisenseOperationDebugCommand,
        FactoryTestReport = Abi.VerisenseOperationFactoryTestReport,
        /// <summary>The production configuration written (C ABI 53, as those below).</summary>
        WriteProductionConfig = Abi.VerisenseOperationWriteProductionConfig,
        /// <summary>A single hardware test, complete if it passed: <see cref="VerisenseEvent.HardwareTest"/> says which.</summary>
        HardwareTest = Abi.VerisenseOperationHardwareTest,
        EnterDfuMode = Abi.VerisenseOperationEnterDfuMode,
        ThroughputTest = Abi.VerisenseOperationThroughputTest,
        UploadHubFirmware = Abi.VerisenseOperationUploadHubFirmware,
    }

    /// <summary>The link a Verisense session runs over (C ABI 53).</summary>
    public enum VerisenseLink
    {
        Ble = Abi.VerisenseLinkBle,
        Usb = Abi.VerisenseLinkUsb,
    }

    /// <summary>
    /// The firmware's single hardware tests (C ABI 53), each the firmware's own number, for
    /// <see cref="VerisenseSession.RunHardwareTest"/>. <see cref="LongTermFlash"/>, and so
    /// <see cref="All"/>, erases a block of the logged data.
    /// </summary>
    public enum VerisenseHardwareTest
    {
        ShortTermFlash1 = Abi.VerisenseHardwareTestShortTermFlash1,
        ShortTermFlash2 = Abi.VerisenseHardwareTestShortTermFlash2,
        /// <summary>The flash the logged data is kept in. It erases a block of it, with whatever was logged there.</summary>
        LongTermFlash = Abi.VerisenseHardwareTestLongTermFlash,
        Eeprom = Abi.VerisenseHardwareTestEeprom,
        /// <summary>The LIS2DW12.</summary>
        Accel1 = Abi.VerisenseHardwareTestAccel1,
        BatteryVoltage = Abi.VerisenseHardwareTestBatteryVoltage,
        /// <summary>Fails on a unit not plugged in.</summary>
        UsbPower = Abi.VerisenseHardwareTestUsbPower,
        /// <summary>The LSM6DS3.</summary>
        GyroAccel2 = Abi.VerisenseHardwareTestGyroAccel2,
        /// <summary>The MAX86xxx.</summary>
        Ppg = Abi.VerisenseHardwareTestPpg,
        /// <summary>The MAX30002.</summary>
        Bioz = Abi.VerisenseHardwareTestBioz,
        /// <summary>Each in turn, to the first that fails. <see cref="LongTermFlash"/> is among them, so it erases a block of the logged data.</summary>
        All = Abi.VerisenseHardwareTestAll,
    }

    /// <summary>
    /// Why the MAX86xxx PPG LED test did not pass (C ABI 23). The firmware NACKs the test alike when
    /// the MAX86xxx does not answer, on a board without one and when it does not know the test, so the
    /// board decides which this is.
    /// </summary>
    public enum PpgLedTestFailure
    {
        /// <summary>Refused on a board with a MAX86xxx: a PPG bus fault. Its LEDs are not known to be dead.</summary>
        PpgComms = Abi.VerisensePpgLedTestPpgComms,
        /// <summary>Refused on a board without a MAX86xxx: the test never ran. Not a fault.</summary>
        NotSupported = Abi.VerisensePpgLedTestNotSupported,
        /// <summary>No reply in 3 s: the link's problem, no verdict on the PPG.</summary>
        NoResponse = Abi.VerisensePpgLedTestNoResponse,
        /// <summary>Refused on a board not known, or the link lost: no verdict on the PPG.</summary>
        Unknown = Abi.VerisensePpgLedTestUnknown,
    }

    /// <summary>A Verisense's debug commands (C ABI 23), each the firmware's own debug mode.</summary>
    public enum VerisenseDebugCommand
    {
        /// <summary>Refused by the firmware: its handler is disabled.</summary>
        EraseFlashLookupTable = Abi.VerisenseDebugEraseFlashLookupTable,
        /// <summary>Refused by the firmware: its handler is disabled.</summary>
        EraseLongTermFlash = Abi.VerisenseDebugEraseLongTermFlash,
        /// <summary>Refused by the firmware: it has no handler.</summary>
        EraseShortTermFlash1 = Abi.VerisenseDebugEraseShortTermFlash1,
        /// <summary>Refused by the firmware: it has no handler.</summary>
        EraseShortTermFlash2 = Abi.VerisenseDebugEraseShortTermFlash2,
        /// <summary>Erases the operational configuration (C ABI 53): the device records nothing until one is written.</summary>
        EraseOperationalConfig = Abi.VerisenseDebugEraseOperationalConfig,
        /// <summary>
        /// Erases the production configuration (C ABI 53): the unit has no ID, board version, Bluetooth name
        /// or passkey until one is written. It resets when the link next closes.
        /// </summary>
        EraseProductionConfig = Abi.VerisenseDebugEraseProductionConfig,
        /// <summary>Erases the pending events (C ABI 53).</summary>
        ClearPendingEvents = Abi.VerisenseDebugClearPendingEvents,
        /// <summary>Erases all the logged data, for good (C ABI 53): ACKed once it is done, waited for 60 s.</summary>
        EraseLoggedData = Abi.VerisenseDebugEraseLoggedData,
        /// <summary>Erases all the logged data, answered with the test lookup table; only firmware built with the table runs it.</summary>
        LoadTestLookupTable = Abi.VerisenseDebugLoadTestLookupTable,
        /// <summary>The status LED at arg0 lit, the others off; 0xFF all off.</summary>
        LedTest = Abi.VerisenseDebugLedTest,
        /// <summary>Answered with the bank indexes whose payload fails its CRC (<see cref="VerisenseEventKind.PayloadCrcErrors"/>), waited for 5 minutes: the device reads every logged payload back first.</summary>
        CheckPayloadCrcErrors = Abi.VerisenseDebugCheckPayloadCrcErrors,
        /// <summary>Run once the link closes.</summary>
        PowerProfiler = Abi.VerisenseDebugPowerProfiler,
        /// <summary>ACKed at once; the device resets when the link next closes.</summary>
        SystemReset = Abi.VerisenseDebugSystemReset,
        /// <summary>arg0 loops of its stages, each arg1 ms long.</summary>
        IcPowerConsumptionTest = Abi.VerisenseDebugIcPowerConsumptionTest,
        /// <summary>Every BLE bond deleted: every bonded host must pair again.</summary>
        DeleteAllBonds = Abi.VerisenseDebugDeleteAllBonds,
        /// <summary>
        /// Takes the block of the logged data's flash that holds bank arg0 (0 to 65535) out of use, for good, and
        /// erases what is logged in it (C ABI 53): for a block that reads back wrongly. Refused for a bank the
        /// flash does not have.
        /// </summary>
        RetireFlashBlock = Abi.VerisenseDebugRetireFlashBlock,
    }

    /// <summary>The library's names of a Verisense session's operations, debug commands and PPG LED test failures (C ABI 23), its queries (C ABI 51) and its hardware tests (C ABI 53), the same in every binding.</summary>
    public static class VerisenseOperationNames
    {
        /// <summary>The operation's name: "read_calibration", ..., "upload_hub_firmware"; "debug_command" for any debug command, "hardware_test" for any hardware test.</summary>
        public static string Name(this VerisenseOperation operation) => operation switch
        {
            VerisenseOperation.ReadCalibration => "read_calibration",
            VerisenseOperation.WriteCalibration => "write_calibration",
            VerisenseOperation.StartPpgLedTest => "start_ppg_led_test",
            VerisenseOperation.StopPpgLedTest => "stop_ppg_led_test",
            VerisenseOperation.DebugCommand => "debug_command",
            VerisenseOperation.FactoryTestReport => "factory_test_report",
            VerisenseOperation.WriteProductionConfig => "write_production_config",
            VerisenseOperation.HardwareTest => "hardware_test",
            VerisenseOperation.EnterDfuMode => "enter_dfu_mode",
            VerisenseOperation.ThroughputTest => "throughput_test",
            VerisenseOperation.UploadHubFirmware => "upload_hub_firmware",
            _ => throw new ArgumentOutOfRangeException(nameof(operation)),
        };

        /// <summary>The query's name: "status", ..., "operational_config".</summary>
        public static string Name(this VerisenseQuery query) => query switch
        {
            VerisenseQuery.Status => "status",
            VerisenseQuery.Status2 => "status2",
            VerisenseQuery.Time => "time",
            VerisenseQuery.SetTime => "set_time",
            VerisenseQuery.BleLinkParameters => "ble_link_parameters",
            VerisenseQuery.BleLinkOptimisation => "ble_link_optimisation",
            VerisenseQuery.PendingEvents => "pending_events",
            VerisenseQuery.EventLog => "event_log",
            VerisenseQuery.RecordBufferDetails => "record_buffer_details",
            VerisenseQuery.RwcSchedule => "rwc_schedule",
            VerisenseQuery.FlashLookupTable => "flash_lookup_table",
            VerisenseQuery.ProductionConfig => "production_config",
            VerisenseQuery.OperationalConfig => "operational_config",
            _ => throw new ArgumentOutOfRangeException(nameof(query)),
        };

        /// <summary>The hardware test's name: "short_term_flash_1", ..., "all".</summary>
        public static string Name(this VerisenseHardwareTest test) => test switch
        {
            VerisenseHardwareTest.ShortTermFlash1 => "short_term_flash_1",
            VerisenseHardwareTest.ShortTermFlash2 => "short_term_flash_2",
            VerisenseHardwareTest.LongTermFlash => "long_term_flash",
            VerisenseHardwareTest.Eeprom => "eeprom",
            VerisenseHardwareTest.Accel1 => "accel1",
            VerisenseHardwareTest.BatteryVoltage => "battery_voltage",
            VerisenseHardwareTest.UsbPower => "usb_power",
            VerisenseHardwareTest.GyroAccel2 => "gyro_accel2",
            VerisenseHardwareTest.Ppg => "ppg",
            VerisenseHardwareTest.Bioz => "bioz",
            VerisenseHardwareTest.All => "all",
            _ => throw new ArgumentOutOfRangeException(nameof(test)),
        };

        /// <summary>The debug command's name: "led_test", "check_payload_crc_errors", ...</summary>
        public static string Name(this VerisenseDebugCommand command) => command switch
        {
            VerisenseDebugCommand.EraseFlashLookupTable => "erase_flash_lookup_table",
            VerisenseDebugCommand.EraseLongTermFlash => "erase_long_term_flash",
            VerisenseDebugCommand.EraseShortTermFlash1 => "erase_short_term_flash_1",
            VerisenseDebugCommand.EraseShortTermFlash2 => "erase_short_term_flash_2",
            VerisenseDebugCommand.EraseOperationalConfig => "erase_operational_config",
            VerisenseDebugCommand.EraseProductionConfig => "erase_production_config",
            VerisenseDebugCommand.ClearPendingEvents => "clear_pending_events",
            VerisenseDebugCommand.EraseLoggedData => "erase_logged_data",
            VerisenseDebugCommand.LoadTestLookupTable => "load_test_lookup_table",
            VerisenseDebugCommand.LedTest => "led_test",
            VerisenseDebugCommand.CheckPayloadCrcErrors => "check_payload_crc_errors",
            VerisenseDebugCommand.PowerProfiler => "power_profiler",
            VerisenseDebugCommand.SystemReset => "system_reset",
            VerisenseDebugCommand.IcPowerConsumptionTest => "ic_power_consumption_test",
            VerisenseDebugCommand.DeleteAllBonds => "delete_all_bonds",
            VerisenseDebugCommand.RetireFlashBlock => "retire_flash_block",
            _ => throw new ArgumentOutOfRangeException(nameof(command)),
        };

        /// <summary>The failure's name: "ppg-comms", "not-supported", "no-response" or "unknown".</summary>
        public static string Name(this PpgLedTestFailure failure) => failure switch
        {
            PpgLedTestFailure.PpgComms => "ppg-comms",
            PpgLedTestFailure.NotSupported => "not-supported",
            PpgLedTestFailure.NoResponse => "no-response",
            PpgLedTestFailure.Unknown => "unknown",
            _ => throw new ArgumentOutOfRangeException(nameof(failure)),
        };
    }

    /// <summary>The request a Verisense session's <see cref="VerisenseEventKind.Result"/> ends.</summary>
    public enum VerisenseRequest
    {
        StartStreaming = Abi.VerisenseSessionStartStreaming,
        StopStreaming = Abi.VerisenseSessionStopStreaming,
        WriteOperationalConfig = Abi.VerisenseSessionWriteOperationalConfig,
    }

    /// <summary>Why a Verisense session failed, as <see cref="VerisenseConnectRetry"/> weighs it.</summary>
    public enum VerisenseCause
    {
        /// <summary>A reply did not come in its time.</summary>
        Timeout = Abi.VerisenseCauseTimeout,
        LinkLost = Abi.VerisenseCauseLinkLost,
        /// <summary>A reply of another property than the request's.</summary>
        UnexpectedReply = Abi.VerisenseCauseUnexpectedReply,
        /// <summary>An answer the session cannot go on from (or a call out of place).</summary>
        Refused = Abi.VerisenseCauseRefused,
    }

    /// <summary>
    /// What a throughput test measured (C ABI 53): the bytes, the chunks as the link gave them, the time
    /// from the first chunk to the last, and the rate.
    /// </summary>
    public sealed record VerisenseThroughput(long Bytes, int Chunks, long ElapsedMs, double BytesPerSecond);

    /// <summary>One Verisense session event. <see cref="Kind"/> says which properties it has.</summary>
    public sealed record VerisenseEvent(VerisenseEventKind Kind)
    {
        public State? State { get; init; }
        public VerisenseCause? Cause { get; init; }
        public VerisenseRequest? Request { get; init; }
        public bool Complete { get; init; }
        public int Index { get; init; }
        public int Payloads { get; init; }
        public byte[] Data { get; init; } = Array.Empty<byte>();
        public string Text { get; init; } = "";
        /// <summary>A calibration read's block count; null where the bytes do not read as a blob (the result says why).</summary>
        public int? Blocks { get; init; }
        /// <summary>Why the PPG LED test did not pass.</summary>
        public PpgLedTestFailure? PpgLedTestFailure { get; init; }
        /// <summary>With a PPG LED test failure, whether the board has a MAX86xxx; null where the board is not known.</summary>
        public bool? HasMax86xxx { get; init; }
        /// <summary>The debug command a reply answers, or an operation's result ends; null for any other operation.</summary>
        public VerisenseDebugCommand? DebugCommand { get; init; }
        /// <summary>The hardware test an operation's result ends (C ABI 53); null for any other operation.</summary>
        public VerisenseHardwareTest? HardwareTest { get; init; }
        /// <summary>
        /// The banks whose payload fails its CRC, none if every one passes; at most
        /// <see cref="VerisenseSession.PayloadCrcCheckMost"/>, the firmware's limit, so a full list may leave some out.
        /// </summary>
        public IReadOnlyList<int> BankIndexes { get; init; } = Array.Empty<int>();
        /// <summary>How the factory test report's run ended.</summary>
        public FactoryTestOutcome? Outcome { get; init; }
        /// <summary>The operation an operation result ends.</summary>
        public VerisenseOperation? Operation { get; init; }
        /// <summary>What a throughput test measured.</summary>
        public VerisenseThroughput? Throughput { get; init; }
        /// <summary>The page of its firmware the algorithm hub has taken, from 1.</summary>
        public int Page { get; init; }
        /// <summary>The pages of the algorithm hub's firmware.</summary>
        public int Pages { get; init; }
        /// <summary>The query a query result ends.</summary>
        public VerisenseQuery? Query { get; init; }
        /// <summary>Whether the device answered a query with a payload; false for a clock set, which it only ACKs, and for a query not complete.</summary>
        public bool Answered { get; init; }
    }

    /// <summary>What a Verisense session call produced: the writes to make, in order, then the events.</summary>
    public sealed record VerisenseOutput(IReadOnlyList<VerisenseWrite> Writes, IReadOnlyList<VerisenseEvent> Events);

    /// <summary>
    /// A Verisense over one link (its BLE link, or a USB serial port), as the library runs it: the
    /// bootstrap (the production configuration read, then the operational one), streaming, the
    /// operational configuration's write (with the firmware's comms interlock and the Bluetooth-off
    /// guard), the logged data's transfer, and the operations (C ABI 23): the calibration blob read and
    /// written, the MAX86xxx PPG LED test, the debug commands and the factory test report's run; those for
    /// production and service (C ABI 53): the production configuration written, a single hardware test,
    /// DFU mode, the link's throughput and the algorithm hub's firmware; and the queries (C ABI 51): the
    /// device's status, its clock read and set, its BLE link's parameters, and from C ABI 53 its pending
    /// events and debug reads.
    /// </summary>
    /// <remarks>
    /// No I/O and no timers of its own: each call takes the monotonic time and returns the writes to
    /// make and the events; the host calls <see cref="Tick"/> at <see cref="NextDeadline"/>. Its states
    /// are the protocol's: CONNECTING for the bootstrap, TRANSFERRING for the transfer. A call out of
    /// place fails it. Not thread-safe; dispose of it when done.
    /// </remarks>
    public sealed class VerisenseSession : IDisposable
    {
        private readonly VerisenseSessionHandle _s;

        public VerisenseSession()
        {
            Library.EnsureLoaded();
            _s = Native.shimmer_host_core_verisense_session_new();
            if (_s.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a Verisense session");
        }

        /// <summary>The link is open: the bootstrap.</summary>
        public VerisenseOutput Connect(long monotonicMs) => Drain(Native.shimmer_host_core_verisense_session_connect(Handle, (ulong)monotonicMs));

        /// <summary>Bytes from the link, each notification as it arrived.</summary>
        public VerisenseOutput Receive(byte[] data, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_receive(Handle, data, (uint)data.Length, (ulong)monotonicMs));

        /// <summary>The deadline has come.</summary>
        public VerisenseOutput Tick(long monotonicMs) => Drain(Native.shimmer_host_core_verisense_session_tick(Handle, (ulong)monotonicMs));

        /// <summary>The link went, not at the session's asking.</summary>
        public VerisenseOutput LinkLost(long monotonicMs) => Drain(Native.shimmer_host_core_verisense_session_link_lost(Handle, (ulong)monotonicMs));

        /// <summary>Starts the stream, from READY: its ACK makes it STREAMING.</summary>
        public VerisenseOutput StartStreaming(long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_start_streaming(Handle, (ulong)monotonicMs));

        /// <summary>Stops the stream: written with response, READY at once, its ACK not waited for.</summary>
        public VerisenseOutput StopStreaming(long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_stop_streaming(Handle, (ulong)monotonicMs));

        /// <summary>Writes an operational configuration, from READY; what the interlock and guard changed is in the result's text.</summary>
        public VerisenseOutput WriteOperationalConfig(byte[] config, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_write_operational_config(Handle, config, (uint)config.Length, (ulong)monotonicMs));

        /// <summary>Transfers the logged data, from READY: each data response handed over as it passes its CRC.</summary>
        public VerisenseOutput Sync(long monotonicMs) => Drain(Native.shimmer_host_core_verisense_session_sync(Handle, (ulong)monotonicMs));

        // C ABI 23: the operations. Each from READY, one at a time, ending with one OperationResult, the
        // state left as it was; another call while one runs, or one out of READY, fails the session.

        /// <summary>The most bank indexes a payload CRC check's reply holds: the firmware's limit.</summary>
        public const int PayloadCrcCheckMost = Abi.VerisensePayloadCrcCheckMost;

        /// <summary>The factory test report's quiet period by default, in ms.</summary>
        public const long ReportQuietMs = Abi.VerisenseReportQuietMs;

        /// <summary>The shortest quiet period the factory test report takes, in ms: a shorter one is taken as this.</summary>
        public const long ReportQuietMinMs = Abi.VerisenseReportQuietMinMs;

        /// <summary>
        /// Reads the calibration blob (firmware v2.00.004 on; earlier firmware NACKs it), the whole blob
        /// waited for 8 s: a <see cref="VerisenseEventKind.Calibration"/>, then the result.
        /// </summary>
        public VerisenseOutput ReadCalibration(long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_read_calibration(Handle, (ulong)monotonicMs));

        /// <summary>
        /// Writes a calibration blob, its bytes as <see cref="VerisenseCalibration.Bytes"/> or a
        /// <see cref="VerisenseEventKind.Calibration"/> gives them, in chunks of 128 bytes, each once the
        /// device has ACKed the one before. A NACK or a chunk unanswered ends it, the device then holding a
        /// part-written blob until it is written again or restarts. Not sent, the result saying why, unless
        /// the device reports v2.00.006 or later, the first firmware that supports it, and for a blob that does not read as one, is not version 2, or is over the
        /// firmware's 1280 bytes.
        /// </summary>
        public VerisenseOutput WriteCalibration(byte[] blob, long monotonicMs)
        {
            if (blob == null) throw new ArgumentNullException(nameof(blob));
            return Drain(Native.shimmer_host_core_verisense_session_write_calibration(Handle, blob, (uint)blob.Length, (ulong)monotonicMs));
        }

        /// <summary>
        /// Lights the MAX86xxx PPG's LEDs (<paramref name="start"/>) or turns them off, complete on the
        /// device's ACK; otherwise a <see cref="VerisenseEventKind.PpgLedTestFailed"/> comes first, saying
        /// what the board makes of it.
        /// </summary>
        public VerisenseOutput Max86xxxLedTest(bool start, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_max86xxx_led_test(Handle, start ? 1u : 0u, (ulong)monotonicMs));

        /// <summary>
        /// Sends a debug command that takes no arguments, waited for 3 s
        /// (<see cref="VerisenseDebugCommand.EraseLoggedData"/> for 60 s, and
        /// <see cref="VerisenseDebugCommand.CheckPayloadCrcErrors"/> for 5 minutes): complete on its ACK, or for the
        /// two the device answers, on its reply, a <see cref="VerisenseEventKind.DebugReply"/> first. A NACK
        /// ends it, saying why the firmware refuses it.
        /// </summary>
        public VerisenseOutput DebugCommand(VerisenseDebugCommand command, long monotonicMs) => DebugCommand(command, 0, 0, monotonicMs);

        /// <summary>
        /// Sends a debug command with its arguments: for <see cref="VerisenseDebugCommand.LedTest"/>
        /// <paramref name="arg0"/> the LED (0 to 255, 0xFF all off); for
        /// <see cref="VerisenseDebugCommand.IcPowerConsumptionTest"/> the loops and the stage interval in ms
        /// (0 to 65535 each); for <see cref="VerisenseDebugCommand.RetireFlashBlock"/> <paramref name="arg0"/>
        /// a bank (0 to 65535). The others ignore them.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A command that is not one, or an argument out of its range.</exception>
        public VerisenseOutput DebugCommand(VerisenseDebugCommand command, int arg0, int arg1, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_debug_command(Handle, (uint)(int)command, Unsigned(arg0), Unsigned(arg1), (ulong)monotonicMs));

        /// <summary>
        /// Runs the factory test report with the default quiet period, <see cref="ReportQuietMs"/>.
        /// </summary>
        public VerisenseOutput RunFactoryTestReport(int hardwareMajor, int hardwareMinor, int hardwareInternal, int suite, long monotonicMs) =>
            RunFactoryTestReport(hardwareMajor, hardwareMinor, hardwareInternal, suite, ReportQuietMs, monotonicMs);

        /// <summary>
        /// Runs the factory test report (test mode 0xFE) with the board's hardware version, the device's
        /// own as its production configuration reports it (the firmware takes the board from the request),
        /// and the suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states; another is not sent, the
        /// result saying why). The text comes as <see cref="VerisenseEventKind.FactoryTestReportText"/>;
        /// <see cref="VerisenseEventKind.FactoryTestReport"/>, then the result, end it. It is given up once
        /// the link has been quiet for <paramref name="quietMs"/> (at least <see cref="ReportQuietMinMs"/>),
        /// counted from the last bytes received, so a long report that keeps printing runs to its end; the
        /// device is then told to stop.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A hardware major or minor over 255, an internal version over 65535, or a suite over 255.</exception>
        public VerisenseOutput RunFactoryTestReport(int hardwareMajor, int hardwareMinor, int hardwareInternal, int suite, long quietMs, long monotonicMs)
        {
            if (quietMs < 0) throw new ArgumentOutOfRangeException(nameof(quietMs));
            return Drain(Native.shimmer_host_core_verisense_session_run_factory_test_report(Handle, Unsigned(hardwareMajor), Unsigned(hardwareMinor),
                Unsigned(hardwareInternal), Unsigned(suite), (ulong)quietMs, (ulong)monotonicMs));
        }

        // C ABI 53: the operations for production and service, for a bench or a service tool. Several
        // change or erase what the unit holds: ask the user first.

        /// <summary>The longest a throughput test runs, in ms.</summary>
        public const int ThroughputMaxDurationMs = Abi.VerisenseThroughputMaxDurationMs;

        /// <summary>
        /// Stops the factory test report under way: the device told to stop, then, once it is free
        /// again (it ends the tests it is in first, which can take half a minute), a
        /// <see cref="VerisenseEventKind.FactoryTestReport"/> with the report as far as it came
        /// (<see cref="FactoryTestOutcome.Incomplete"/>) and the result, not complete. Nothing is done where
        /// no report is under way, as one can end of itself just before a host stops it.
        /// </summary>
        public VerisenseOutput StopFactoryTestReport(long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_stop_factory_test_report(Handle, (ulong)monotonicMs));

        /// <summary>
        /// Writes the production configuration, the unit's identity, 11 to 56 bytes
        /// (<see cref="VerisenseUtilities.BuildProductionConfig"/> builds one), its ACK waited for 3 s. The
        /// device resets when the link next closes, and reports its own firmware version whatever is
        /// written. A configuration read from a device gives a passkey that is set as six zero bytes, so one
        /// written back would leave a unit that nobody can pair with: it is not sent, the result saying why,
        /// until its passkey is six digits, or 0xFF for none.
        /// </summary>
        public VerisenseOutput WriteProductionConfig(byte[] config, long monotonicMs)
        {
            if (config == null) throw new ArgumentNullException(nameof(config));
            return Drain(Native.shimmer_host_core_verisense_session_write_production_config(Handle, config, (uint)config.Length, (ulong)monotonicMs));
        }

        /// <summary>
        /// Runs one of the firmware's single hardware tests for the board whose hardware version is given,
        /// the device's own: complete if it passed, answered once the test is over and waited for 30 s. A NACK
        /// is a failure or a refusal, which the firmware answers alike while a sensor records or streams.
        /// <see cref="VerisenseHardwareTest.LongTermFlash"/>, and so <see cref="VerisenseHardwareTest.All"/>,
        /// erases a block of the logged data. The factory test report tests more, and says what it found.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A test that is not one, a hardware major or minor over 255, or an internal version over 65535.</exception>
        public VerisenseOutput RunHardwareTest(VerisenseHardwareTest test, int hardwareMajor, int hardwareMinor, int hardwareInternal, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_run_hardware_test(Handle, Unsigned((int)test), Unsigned(hardwareMajor), Unsigned(hardwareMinor),
                Unsigned(hardwareInternal), (ulong)monotonicMs));

        /// <summary>
        /// Asks the device to take a firmware update, over the link the session runs on: complete on its
        /// ACK. Over BLE its DFU service is there from the next connection; over USB it restarts in its
        /// bootloader about 300 ms later, as another USB device, and this link goes. The update is then a
        /// <see cref="VerisenseDfu"/>'s.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A link that is not one.</exception>
        public VerisenseOutput EnterDfuMode(VerisenseLink link, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_enter_dfu_mode(Handle, Unsigned((int)link), (ulong)monotonicMs));

        /// <summary>
        /// Has the device send dummy data for <paramref name="durationMs"/>, 1 to
        /// <see cref="ThroughputMaxDurationMs"/>, and counts it: a <see cref="VerisenseEventKind.Throughput"/>,
        /// then the result, once the link has been quiet for a second after the time asked for. 0 or a longer
        /// time is not sent, the result saying so.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A duration under 0 or over 65535.</exception>
        public VerisenseOutput RunThroughputTest(int durationMs, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_run_throughput_test(Handle, Unsigned(durationMs), (ulong)monotonicMs));

        /// <summary>
        /// Gives a Pulse+'s algorithm hub a new application, <paramref name="image"/> a .msbl file, over the
        /// link the session runs on: a <see cref="VerisenseEventKind.HubFirmwareProgress"/> as it takes each
        /// page, a <see cref="VerisenseEventKind.HubFirmwareVersion"/> once it runs, then the result. A page
        /// refused, or not answered in 30 s, is sent again, up to 5 times. The hub's application is erased at
        /// the start, so an upload that does not finish leaves the unit without PPG and heart rate until one
        /// does. Not sent, the result saying why: a file that is not the hub's, a board known to have no hub,
        /// and over USB unless the device reports firmware v2.02.001 or later. Its writes are made with
        /// response, in order.
        /// </summary>
        /// <exception cref="ShimmerLibraryException">A link that is not one.</exception>
        public VerisenseOutput UploadHubFirmware(byte[] image, VerisenseLink link, long monotonicMs)
        {
            if (image == null) throw new ArgumentNullException(nameof(image));
            return Drain(Native.shimmer_host_core_verisense_session_upload_hub_firmware(Handle, image, (uint)image.Length, Unsigned((int)link), (ulong)monotonicMs));
        }

        // C ABI 51: the queries. Each from READY, one at a time with the operations, ending with one
        // QueryResult, the state left as it was.

        /// <summary>
        /// Asks the device for what it answers at once: one <see cref="VerisenseEventKind.QueryResult"/>,
        /// on its reply, on a NACK, or with nothing for 3 s (30 s for <see cref="VerisenseQuery.FlashLookupTable"/>).
        /// </summary>
        /// <exception cref="ArgumentException"><see cref="VerisenseQuery.SetTime"/>, which takes a time: <see cref="SetTime"/>.</exception>
        /// <exception cref="ShimmerLibraryException">A query that is not one.</exception>
        public VerisenseOutput Query(VerisenseQuery query, long monotonicMs)
        {
            if (query == VerisenseQuery.SetTime) throw new ArgumentException("a clock is set with SetTime, which takes the time", nameof(query));
            return Drain(Native.shimmer_host_core_verisense_session_query(Handle, Unsigned((int)query), 0, (ulong)monotonicMs));
        }

        /// <summary>
        /// Sets the device's clock to <paramref name="timeMs"/>: milliseconds since 1970 on the clock the
        /// host means the device to keep, which its files are named and stamped by. One
        /// <see cref="VerisenseEventKind.QueryResult"/>, on its ACK, a NACK, or with nothing for 3 s; a time
        /// before 1970 is not sent, the result saying so.
        /// </summary>
        public VerisenseOutput SetTime(long timeMs, long monotonicMs) =>
            Drain(Native.shimmer_host_core_verisense_session_query(Handle, Abi.VerisenseQuerySetTime, timeMs, (ulong)monotonicMs));

        /// <summary>A number for the library to range-check: a negative one is out of every range.</summary>
        private static uint Unsigned(int value) => value < 0 ? uint.MaxValue : (uint)value;

        public State State
        {
            get
            {
                var code = Native.shimmer_host_core_verisense_session_state(Handle);
                Library.Check(code, "VerisenseSession");
                return (State)code;
            }
        }

        /// <summary>When to <see cref="Tick"/>, on the monotonic clock; null for no deadline.</summary>
        public long? NextDeadline
        {
            get
            {
                var d = Native.shimmer_host_core_verisense_session_next_deadline(Handle);
                return d < 0 ? (long?)null : d;
            }
        }

        /// <summary>The production configuration the device reported, as named fields (as a payload's); null before the bootstrap read it, or where it is erased.</summary>
        public ReportFields? Production
        {
            get
            {
                var s = Handle;
                var count = Native.shimmer_host_core_verisense_session_production_field_count(s);
                if (count == 0) return null;
                var fields = new List<KeyValuePair<string, object>>((int)count);
                for (uint i = 0; i < count; i++)
                {
                    var key = Utf8.Read(Native.shimmer_host_core_verisense_session_production_field_key(s, i)) ?? "";
                    var text = Utf8.Read(Native.shimmer_host_core_verisense_session_production_field_text(s, i));
                    object value = text ?? (object)Native.shimmer_host_core_verisense_session_production_field_number(s, i);
                    fields.Add(new KeyValuePair<string, object>(key, value));
                }
                return new ReportFields(fields);
            }
        }

        /// <summary>The operational configuration as last read or written; null before, or where it is erased.</summary>
        public unsafe byte[]? Operational
        {
            get
            {
                var p = Native.shimmer_host_core_verisense_session_operational(Handle, out var len);
                return p == null ? null : Utf8.Bytes(p, len);
            }
        }

        public void Dispose() => _s.Dispose();

        private VerisenseSessionHandle Handle
        {
            get
            {
                if (_s.IsClosed) throw new ObjectDisposedException(nameof(VerisenseSession));
                return _s;
            }
        }

        private unsafe VerisenseOutput Drain(int code)
        {
            Library.Check(code, "VerisenseSession");
            var s = _s;
            var writes = new List<VerisenseWrite>();
            while (true)
            {
                var p = Native.shimmer_host_core_verisense_session_next_write(s, out var len);
                if (p == null) break;
                var data = Utf8.Bytes(p, len);
                writes.Add(new VerisenseWrite(data, Native.shimmer_host_core_verisense_session_write_with_response(s) == 1));
            }
            var events = new List<VerisenseEvent>();
            while (true)
            {
                var kind = Native.shimmer_host_core_verisense_session_next_event(s);
                if (kind == Abi.EventNone) break;
                var v = Utf8.Doubles(Native.shimmer_host_core_verisense_session_event_values(s, out var count), count);
                var text = Utf8.Read(Native.shimmer_host_core_verisense_session_event_text(s)) ?? "";
                var bytes = Utf8.Bytes(Native.shimmer_host_core_verisense_session_event_bytes(s, out var blen), blen);
                events.Add(kind switch
                {
                    Abi.EventStateChanged => new VerisenseEvent(VerisenseEventKind.StateChanged)
                    {
                        State = (State)Native.shimmer_host_core_verisense_session_event_state(s),
                    },
                    Abi.EventError => new VerisenseEvent(VerisenseEventKind.Error) { Cause = (VerisenseCause)(int)v[0], Text = text },
                    Abi.EventDiscarded => new VerisenseEvent(VerisenseEventKind.Discarded) { Text = text },
                    Abi.EventVerisenseReady => new VerisenseEvent(VerisenseEventKind.Ready),
                    Abi.EventVerisenseResult => new VerisenseEvent(VerisenseEventKind.Result)
                    {
                        Request = (VerisenseRequest)(int)v[0],
                        Complete = v[1] == 1,
                        Text = text,
                    },
                    Abi.EventVerisenseStream => new VerisenseEvent(VerisenseEventKind.Stream) { Data = bytes },
                    Abi.EventVerisenseSyncData => new VerisenseEvent(VerisenseEventKind.SyncData) { Index = (int)v[0], Data = bytes },
                    Abi.EventVerisenseSyncResult => new VerisenseEvent(VerisenseEventKind.SyncResult)
                    {
                        Complete = v[0] == 1,
                        Payloads = (int)v[1],
                        Text = text,
                    },
                    Abi.EventVerisenseCalibration => new VerisenseEvent(VerisenseEventKind.Calibration)
                    {
                        Blocks = v[0] < 0 ? (int?)null : (int)v[0],
                        Data = bytes,
                    },
                    Abi.EventVerisensePpgLedTestFailed => new VerisenseEvent(VerisenseEventKind.PpgLedTestFailed)
                    {
                        PpgLedTestFailure = (PpgLedTestFailure)(int)v[0],
                        HasMax86xxx = v[1] < 0 ? (bool?)null : v[1] == 1,
                    },
                    Abi.EventVerisenseDebugReply => new VerisenseEvent(VerisenseEventKind.DebugReply)
                    {
                        DebugCommand = (VerisenseDebugCommand)(int)v[0],
                        Data = bytes,
                    },
                    Abi.EventVerisensePayloadCrcErrors => new VerisenseEvent(VerisenseEventKind.PayloadCrcErrors)
                    {
                        BankIndexes = Array.ConvertAll(v, bank => (int)bank),
                    },
                    Abi.EventVerisenseFactoryTestReportText => new VerisenseEvent(VerisenseEventKind.FactoryTestReportText) { Text = text },
                    Abi.EventVerisenseFactoryTestReport => new VerisenseEvent(VerisenseEventKind.FactoryTestReport)
                    {
                        Outcome = (FactoryTestOutcome)(int)v[0],
                        Text = text,
                    },
                    Abi.EventVerisenseOperationResult => new VerisenseEvent(VerisenseEventKind.OperationResult)
                    {
                        Operation = (VerisenseOperation)(int)v[0],
                        Complete = v[1] == 1,
                        // The third value is the operation's own: a debug command, a hardware test, or -1.
                        DebugCommand = v[0] == Abi.VerisenseOperationDebugCommand ? (VerisenseDebugCommand)(int)v[2] : (VerisenseDebugCommand?)null,
                        HardwareTest = v[0] == Abi.VerisenseOperationHardwareTest ? (VerisenseHardwareTest)(int)v[2] : (VerisenseHardwareTest?)null,
                        Text = text,
                    },
                    Abi.EventVerisenseThroughput => new VerisenseEvent(VerisenseEventKind.Throughput)
                    {
                        Throughput = new VerisenseThroughput((long)v[0], (int)v[1], (long)v[2], v[3]),
                    },
                    Abi.EventVerisenseHubFirmwareProgress => new VerisenseEvent(VerisenseEventKind.HubFirmwareProgress)
                    {
                        Page = (int)v[0],
                        Pages = (int)v[1],
                    },
                    Abi.EventVerisenseHubFirmwareVersion => new VerisenseEvent(VerisenseEventKind.HubFirmwareVersion) { Text = text },
                    Abi.EventVerisenseQueryResult => new VerisenseEvent(VerisenseEventKind.QueryResult)
                    {
                        Query = (VerisenseQuery)(int)v[0],
                        Complete = v[1] == 1,
                        Answered = v[2] == 1,
                        Data = bytes,
                        Text = text,
                    },
                    _ => throw new ShimmerLibraryException($"unknown Verisense event {kind} from the shimmer-host-core library"),
                });
            }
            return new VerisenseOutput(writes, events);
        }
    }

    /// <summary>What <see cref="VerisenseConnectRetry.Failed"/> says to do.</summary>
    /// <param name="Again">Try again.</param>
    /// <param name="Cancelled">The host's own disconnect came while the attempt ran: no more.</param>
    /// <param name="Retry">With <paramref name="Again"/>, the retry about to be made, from 1.</param>
    /// <param name="Reason">With <paramref name="Again"/>, why: "request-timeout", "gatt-disconnected" or "unexpected-response-property".</param>
    public sealed record VerisenseRetry(bool Again, bool Cancelled, int Retry, string? Reason);

    /// <summary>
    /// Whether a host tries a Verisense connection again, across the sessions of each attempt: after a
    /// timeout, a lost link or an unexpected reply during the bootstrap, the retries given; never once
    /// the host itself has disconnected while an attempt ran. Not thread-safe; dispose of it when done.
    /// </summary>
    public sealed class VerisenseConnectRetry : IDisposable
    {
        /// <summary>The retries hosts make by default.</summary>
        public const int DefaultRetries = Abi.VerisenseConnectRetries;

        private readonly VerisenseConnectRetryHandle _r;

        public VerisenseConnectRetry(int retries = DefaultRetries)
        {
            if (retries < 0) throw new ArgumentOutOfRangeException(nameof(retries));
            Library.EnsureLoaded();
            _r = Native.shimmer_host_core_verisense_connect_retry_new((uint)retries);
            if (_r.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a connection's retries");
        }

        /// <summary>A fresh round of attempts: what came before is forgotten.</summary>
        public void Begin() => Library.Check(Native.shimmer_host_core_verisense_connect_retry_begin(Handle), "VerisenseConnectRetry");

        /// <summary>The host disconnected: the attempt under way is the last.</summary>
        public void Cancel() => Library.Check(Native.shimmer_host_core_verisense_connect_retry_cancel(Handle), "VerisenseConnectRetry");

        /// <summary>The attempt failed, the session's ERROR saying why, or (null) for anything else: the link did not open, Bluetooth is off.</summary>
        public VerisenseRetry Failed(VerisenseCause? cause)
        {
            var r = Handle;
            var code = Native.shimmer_host_core_verisense_connect_retry_failed(r, cause == null ? -1 : (int)cause.Value);
            Library.Check(code, "VerisenseConnectRetry");
            return code == Abi.VerisenseRetryAgain
                ? new VerisenseRetry(true, false, (int)Native.shimmer_host_core_verisense_connect_retry_again(r),
                    Utf8.Read(Native.shimmer_host_core_verisense_connect_retry_reason(r)))
                : new VerisenseRetry(false, code == Abi.VerisenseRetryCancelled, 0, null);
        }

        public void Dispose() => _r.Dispose();

        private VerisenseConnectRetryHandle Handle
        {
            get
            {
                if (_r.IsClosed) throw new ObjectDisposedException(nameof(VerisenseConnectRetry));
                return _r;
            }
        }
    }
}
