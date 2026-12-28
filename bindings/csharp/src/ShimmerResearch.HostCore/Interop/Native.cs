// The C ABI (include/shimmer_host_core.h), declared for P/Invoke with its exact signatures.
//
// Every declaration here is blittable: handles are SafeHandles (or IntPtr for a Verisense block,
// which its stream or files own), lengths, counts and indices uint, inputs byte arrays (pinned for
// the call), strings in UTF-8, NUL-terminated byte arrays (Utf8.Z), and strings out IntPtr (read
// with Utf8.Read before the next call that replaces them).

using System;
using System.Runtime.InteropServices;

namespace ShimmerResearch.HostCore.Interop
{
    /// <summary>The C ABI's constants, as the header defines them.</summary>
    public static class Abi
    {
        /// <summary>The ABI version this binding declares (SHIMMER_HOST_CORE_ABI_VERSION).</summary>
        public const uint Version = 51;

        public const int Ok = 0;
        public const int ErrorArgument = -1;
        public const int ErrorInternal = -2;
        public const int ErrorRefused = -3;

        public const int EventNone = 0;
        public const int EventStateChanged = 1;
        public const int EventInitialised = 2;
        public const int EventSample = 3;
        public const int EventError = 4;
        public const int EventDiscarded = 5;
        public const int EventLinkLost = 6;
        public const int EventDataRateProgress = 7;
        public const int EventDataRateResult = 8;
        public const int EventConfigurationResult = 9;
        public const int EventBattery = 10;
        public const int EventStatus = 11;
        public const int EventRealTimeClock = 12;
        public const int EventLoggingResult = 13;
        public const int EventFactoryTestResult = 14;
        public const int EventCommandResult = 15;
        public const int EventSdResult = 16;
        public const int EventSdData = 17;
        public const int EventNamesResult = 18;
        public const int EventFactoryTestReportText = 42;
        public const int EventExpansionBoardMemory = 19;
        public const int EventDockResult = 20;
        public const int EventOccupancy = 21;
        public const int EventActiveSlot = 22;
        public const int EventSmartDockRestarted = 23;
        public const int EventSmartDockResult = 24;
        public const int EventEventStreamResult = 30;
        public const int EventEventRecord = 31;
        public const int EventEventChannelStatus = 32;
        public const int EventAudioSupport = 33;
        public const int EventAudioStatus = 34;

        public const int DeviceHardwareVersion = 1;

        public const int DockRequestReadBattery = 0;
        public const int DockRequestReadRealTimeClock = 1;
        public const int DockRequestSetRealTimeClock = 2;
        public const int DockRequestReadConfiguration = 3;
        public const int DockRequestWriteConfiguration = 4;
        public const int DockRequestReadExpansionBoardMemory = 5;
        public const int DockRequestWriteExpansionBoardMemory = 6;
        public const int DockRequestReadBluetoothModuleVersion = 7;
        public const int DockRequestReadClockSetTime = 8;
        public const int DockRequestWriteExpansionBoardId = 9;
        public const int DockRequestEnterBootloader = 10;

        public const int DockComplete = 0;
        public const int DockBadCommand = 1;
        public const int DockBadArgument = 2;
        public const int DockBadCrc = 3;
        public const int DockUnanswered = 4;
        public const int DockDamagedReply = 5;
        public const int DockMalformedReply = 6;
        public const int DockUnfinished = 7;

        public const int DockExpansionBoardMemorySize = 2032;
        public const int NameRecordOffset = 1936;
        public const int NameRecordSize = 80;

        public const int SmartDockRequestReadOccupancy = 0;
        public const int SmartDockRequestReadActiveSlot = 1;
        public const int SmartDockRequestSelectSlot = 2;
        public const int SmartDockRequestDisconnectAllSlots = 3;

        public const int SmartDockComplete = 0;
        public const int SmartDockRefused = 1;
        public const int SmartDockUnanswered = 2;
        public const int SmartDockMalformedReply = 3;
        public const int SmartDockOtherSlot = 4;
        public const int SmartDockUnfinished = 5;

        public const int SlotWithoutSdCard = 0;
        public const int SlotWithSdCard = 1;

        public const int If820StepNone = 0;
        public const int If820StepOpen = 1;
        public const int If820StepReconnect = 2;
        public const int If820StepDrop = 3;
        public const int If820StepWrite = 4;
        public const int If820StepProgress = 5;
        public const int If820StepStatus = 6;
        public const int If820StepFinished = 7;

        public const int EventVerisenseReady = 25;
        public const int EventVerisenseResult = 26;
        public const int EventVerisenseStream = 27;
        public const int EventVerisenseSyncData = 28;
        public const int EventVerisenseSyncResult = 29;

        public const int VerisenseRequestWriteDfuMode = 26;

        public const int VerisenseSessionStartStreaming = 0;
        public const int VerisenseSessionStopStreaming = 1;
        public const int VerisenseSessionWriteOperationalConfig = 2;

        public const int VerisenseCauseTimeout = 0;
        public const int VerisenseCauseLinkLost = 1;
        public const int VerisenseCauseUnexpectedReply = 2;
        public const int VerisenseCauseRefused = 3;

        public const int VerisenseRetryGiveUp = 0;
        public const int VerisenseRetryAgain = 1;
        public const int VerisenseRetryCancelled = 2;
        public const int VerisenseConnectRetries = 2;

        public const int VerisenseDfuStepNone = 0;
        public const int VerisenseDfuStepWrite = 1;
        public const int VerisenseDfuStepProgress = 2;
        public const int VerisenseDfuStepStatus = 3;
        public const int VerisenseDfuStepLog = 4;
        public const int VerisenseDfuStepFinished = 5;

        public const int VerisenseDfuChannelSerial = 0;
        public const int VerisenseDfuChannelControlPoint = 1;
        public const int VerisenseDfuChannelPacket = 2;
        public const int VerisenseDfuChannelButtonless = 3;

        public const int VerisenseDfuObjectInit = 0;
        public const int VerisenseDfuObjectFirmware = 1;

        public const int VerisenseDfuSerial = 0;
        public const int VerisenseDfuBle = 1;
        public const int VerisenseDfuBlePacketGapMs = 10;

        public const int VerisenseDfuStageEnterDfuMode = 0;
        public const int VerisenseDfuStageTransfer = 1;
        public const int VerisenseDfuAttempts = 3;
        public const int VerisenseDfuRetryDelayMs = 2000;

        public const int VerisenseCalibrationLsm6dsvAccel = 37;
        public const int VerisenseCalibrationLsm6dsvGyro = 38;
        public const int VerisenseCalibrationLis2dw12Accel = 39;
        public const int VerisenseCalibrationLsm6ds3Accel = 40;
        public const int VerisenseCalibrationLsm6ds3Gyro = 41;
        public const int VerisenseCalibrationLis2mdlMag = 42;

        public const int VerisenseReceivedNone = 0;
        public const int VerisenseReceivedMessage = 1;
        public const int VerisenseReceivedDropped = 2;

        /// <summary>sd_companion_path's extension for none: a folder, or a kind whose files have none.</summary>
        public const int SdCompanionNoExtension = -1;

        public const int EventVerisenseCalibration = 35;
        public const int EventVerisensePpgLedTestFailed = 36;
        public const int EventVerisenseDebugReply = 37;
        public const int EventVerisensePayloadCrcErrors = 38;
        public const int EventVerisenseFactoryTestReportText = 39;
        public const int EventVerisenseFactoryTestReport = 40;
        public const int EventVerisenseOperationResult = 41;

        public const int VerisenseOperationReadCalibration = 0;
        public const int VerisenseOperationWriteCalibration = 1;
        public const int VerisenseOperationStartPpgLedTest = 2;
        public const int VerisenseOperationStopPpgLedTest = 3;
        public const int VerisenseOperationDebugCommand = 4;
        public const int VerisenseOperationFactoryTestReport = 5;

        public const int VerisensePpgLedTestPpgComms = 0;
        public const int VerisensePpgLedTestNotSupported = 1;
        public const int VerisensePpgLedTestNoResponse = 2;
        public const int VerisensePpgLedTestUnknown = 3;

        public const int VerisenseDebugEraseFlashLookupTable = 0x02;
        public const int VerisenseDebugEraseLongTermFlash = 0x04;
        public const int VerisenseDebugEraseShortTermFlash1 = 0x05;
        public const int VerisenseDebugEraseShortTermFlash2 = 0x06;
        public const int VerisenseDebugLoadTestLookupTable = 0x0C;
        public const int VerisenseDebugLedTest = 0x0D;
        public const int VerisenseDebugCheckPayloadCrcErrors = 0x0F;
        public const int VerisenseDebugPowerProfiler = 0x11;
        public const int VerisenseDebugSystemReset = 0x13;
        public const int VerisenseDebugIcPowerConsumptionTest = 0x14;
        public const int VerisenseDebugDeleteAllBonds = 0x15;

        /// <summary>The most bank indexes a payload CRC check's reply holds: the firmware's limit.</summary>
        public const int VerisensePayloadCrcCheckMost = 4;
        /// <summary>The factory test report's quiet period by default, and the shortest it takes.</summary>
        public const long VerisenseReportQuietMs = 120000;
        public const long VerisenseReportQuietMinMs = 1000;

        public const int ButtonModeLegacy = 0;
        public const int ButtonModeDisabled = 1;
        public const int ButtonModeSinglePress = 2;
        public const int ButtonModeDoublePress = 3;
        public const int ButtonModeDoubleRecorded = 4;
        public const int ButtonModeRecorded = 5;

        public const int ButtonLoggingAsBefore = 0;
        public const int ButtonLoggingNone = 1;
        public const int ButtonLoggingSinglePress = 2;
        public const int ButtonLoggingDoublePress = 3;

        public const int BoardRecordsPresses = 1;
        public const int BoardTtlInput = 2;

        public const int ButtonPressTogglesLogging = 1;
        public const int ButtonDoublePress = 2;
        public const int ButtonRecordsPresses = 4;
        public const int ButtonUndockStartsLogging = 8;
        public const int ButtonLoggingDisabled = 16;
        public const int ButtonDisabled = 32;

        public const int ImuShimmer3 = 1;
        public const int ImuShimmer3NewImu = 2;
        public const int ImuShimmer3R = 3;

        public const string VerisenseBinaryFilesFolder = "BinaryFiles";
        public const string VerisenseCalibrationParametersFolder = "CalibrationParameters";
        public const string VerisenseSensorCalibrationFolder = "SensorCalibration";

        // The recorded sensor (ABI 25): what it answers (recorded_answers)
        public const int RecordedLogAndStream = 1;
        public const int RecordedDock = 2;
        public const int RecordedSmartDock = 3;
        public const int RecordedVerisense = 4;

        // recorded_next_action
        public const int RecordedActionNone = 0;
        public const int RecordedActionSend = 1;
        public const int RecordedActionCancel = 2;
        public const int RecordedActionLost = 3;
        public const int RecordedActionDropAfter = 4;
        public const int RecordedActionUpdateOpened = 5;
        public const int RecordedActionUpdateWritten = 6;
        public const int RecordedActionUpdateStatus = 7;

        // recorded_set_option
        /// <summary>The least time before a reply; 2 ms by default.</summary>
        public const int RecordedMinReplyMs = 1;
        /// <summary>A data write longer than this is never written; 0 for none.</summary>
        public const int RecordedUpdateStallAbove = 2;
        /// <summary>Each data byte takes this long to write.</summary>
        public const int RecordedUpdateByteDelayMs = 3;
        /// <summary>1: the old version for one more link.</summary>
        public const int RecordedUpdateLateRestart = 4;
        /// <summary>1: every VERIFY refused.</summary>
        public const int RecordedUpdateRefuseVerify = 5;

        // Reconnecting after a lost link (ABI 33): reconnector_next_action, each with 3 values
        public const int ReconnectActionNone = 0;
        /// <summary>[attempt, 0, -1]</summary>
        public const int ReconnectActionStartAttempt = 1;
        /// <summary>[attempt, ReconnectAbandoned*, -1]</summary>
        public const int ReconnectActionAbandonAttempt = 2;
        /// <summary>[attempt, 1 timed out or 0, next try in ms or -1]</summary>
        public const int ReconnectActionAttemptFailed = 3;
        /// <summary>[attempt, 0, -1]</summary>
        public const int ReconnectActionCloseLateLink = 4;
        /// <summary>[0, ReconnectOutcome*, -1]</summary>
        public const int ReconnectActionFinished = 5;

        public const int ReconnectAbandonedTimeout = 1;
        public const int ReconnectAbandonedCancelled = 2;

        public const int ReconnectOutcomeConnected = 1;
        public const int ReconnectOutcomeCancelled = 2;
        public const int ReconnectOutcomeGaveUp = 3;

        // plan_stream_resume
        public const int StreamResumeNone = 0;
        public const int StreamResumeStartStreaming = 1;
        public const int StreamResumeStartStreamingAndLogging = 2;

        // The clock drift (ABI 50): what clock_drift_add says a reading showed
        /// <summary>One more reading in the series.</summary>
        public const int ClockDriftReading = 1;
        /// <summary>The host's clock was set: the series starts again.</summary>
        public const int ClockDriftHostStep = 2;
        /// <summary>The device's clock stepped: counted, and kept.</summary>
        public const int ClockDriftDeviceStep = 3;

        // The NeuroLynQ Span (ABI 41): its seven events
        /// <summary>[channel, group, address, window_ticks]</summary>
        public const int EventSpanSettings = 43;
        /// <summary>86 values, dBm from 2400 MHz in 1 MHz steps; NaN: not measured</summary>
        public const int EventSpectrum = 44;
        /// <summary>The frame's seven values, then [gsr_range, gsr_adc, heart_rate]; neurolynq_span_event_bytes</summary>
        public const int EventNodeData = 45;
        /// <summary>The frame's seven values, then [status, battery_adc, charger, used_kib]; neurolynq_span_event_bytes</summary>
        public const int EventNodeStatus = 46;
        /// <summary>[destination, source, am, rssi_raw, rssi_dbm, monotonic_ms, wall_ms]; neurolynq_span_event_bytes</summary>
        public const int EventRadioFrame = 47;
        /// <summary>No values</summary>
        public const int EventPowerOnReset = 48;
        /// <summary>[request, outcome], and the text</summary>
        public const int EventSpanResult = 49;

        // A SPAN_RESULT's request, its first value
        public const int SpanRequestReadSettings = 0;
        public const int SpanRequestWriteSettings = 1;
        public const int SpanRequestSpectrumScan = 2;
        public const int SpanRequestSend = 3;
        public const int SpanRequestRequestData = 4;
        public const int SpanRequestRequestStatus = 5;
        public const int SpanRequestStartRecording = 6;
        public const int SpanRequestStopRecording = 7;
        public const int SpanRequestStopAll = 8;
        public const int SpanRequestTestCommand = 9;
        public const int SpanRequestSync = 10;

        // Its outcome, the second; 0 to 7 as a DOCK_RESULT's
        public const int SpanComplete = 0;
        public const int SpanBadCommand = 1;
        public const int SpanBadArgument = 2;
        public const int SpanBadCrc = 3;
        public const int SpanUnanswered = 4;
        public const int SpanDamagedReply = 5;
        public const int SpanMalformedReply = 6;
        public const int SpanUnfinished = 7;
        public const int SpanNotSent = 8;
        public const int SpanNotApplied = 9;

        // neurolynq_span_settings's items
        public const int SpanSettingChannel = 0;
        public const int SpanSettingGroup = 1;
        public const int SpanSettingAddress = 2;
        public const int SpanSettingWindowTicks = 3;
    }

    /// <summary>A protocol (ShimmerLogAndStream *), freed with shimmer_host_core_logandstream_free.</summary>
    public sealed class ProtocolHandle : SafeHandle
    {
        public ProtocolHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_logandstream_free(handle); return true; }
    }

    /// <summary>An SD data file's reader (ShimmerLogAndStreamSdDataFile *).</summary>
    public sealed class SdDataFileHandle : SafeHandle
    {
        public SdDataFileHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_logandstream_sd_data_file_free(handle); return true; }
    }

    /// <summary>An SD session's reader (ShimmerLogAndStreamSdSession *).</summary>
    public sealed class SdSessionHandle : SafeHandle
    {
        public SdSessionHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_logandstream_sd_session_free(handle); return true; }
    }

    /// <summary>A factory test report, read (ShimmerFactoryTestReport *).</summary>
    public sealed class FactoryTestReportHandle : SafeHandle
    {
        public FactoryTestReportHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_factory_test_report_free(handle); return true; }
    }

    /// <summary>A file written beside a data file, read (ShimmerFileRecords *).</summary>
    public sealed class FileRecordsHandle : SafeHandle
    {
        public FileRecordsHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_file_records_free(handle); return true; }
    }

    /// <summary>An LSL stream's description (ShimmerStreamDescription *), ABI 51.</summary>
    public sealed class StreamDescriptionHandle : SafeHandle
    {
        public StreamDescriptionHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_stream_description_free(handle); return true; }
    }

    /// <summary>An LSL stream's clock (ShimmerStreamClock *), ABI 51.</summary>
    public sealed class StreamClockHandle : SafeHandle
    {
        public StreamClockHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_stream_clock_free(handle); return true; }
    }

    /// <summary>An open LSL outlet (ShimmerLslOutlet *), ABI 51.</summary>
    public sealed class LslOutletHandle : SafeHandle
    {
        public LslOutletHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_lsl_outlet_free(handle); return true; }
    }

    /// <summary>A Verisense on one link (ShimmerVerisenseSession *).</summary>
    public sealed class VerisenseSessionHandle : SafeHandle
    {
        public VerisenseSessionHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_session_free(handle); return true; }
    }

    /// <summary>A Verisense connection's retries (ShimmerVerisenseConnectRetry *).</summary>
    public sealed class VerisenseConnectRetryHandle : SafeHandle
    {
        public VerisenseConnectRetryHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_connect_retry_free(handle); return true; }
    }

    /// <summary>A Verisense's firmware update attempt, or buttonless entry (ShimmerVerisenseDfu *).</summary>
    public sealed class VerisenseDfuHandle : SafeHandle
    {
        public VerisenseDfuHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_dfu_free(handle); return true; }
    }

    /// <summary>A run of Verisense firmware update attempts (ShimmerVerisenseDfuAttempts *).</summary>
    public sealed class VerisenseDfuAttemptsHandle : SafeHandle
    {
        public VerisenseDfuAttemptsHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_dfu_attempts_free(handle); return true; }
    }

    /// <summary>A Verisense's calibration blob (ShimmerVerisenseCalibration *).</summary>
    public sealed class VerisenseCalibrationHandle : SafeHandle
    {
        public VerisenseCalibrationHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_calibration_free(handle); return true; }
    }

    /// <summary>A calibration dump apart from a device (ShimmerLogAndStreamCalibrationCodec *).</summary>
    public sealed class CalibrationCodecHandle : SafeHandle
    {
        public CalibrationCodecHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_logandstream_calibration_codec_free(handle); return true; }
    }

    /// <summary>A configuration under edit (ShimmerLogAndStreamConfiguration *).</summary>
    public sealed class ConfigurationHandle : SafeHandle
    {
        public ConfigurationHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_logandstream_config_free(handle); return true; }
    }

    /// <summary>A Bluetooth module update (ShimmerIf820Update *).</summary>
    public sealed class If820UpdateHandle : SafeHandle
    {
        public If820UpdateHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_if820_update_free(handle); return true; }
    }

    /// <summary>A dock protocol (ShimmerLogAndStreamDock *).</summary>
    public sealed class DockHandle : SafeHandle
    {
        public DockHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_logandstream_dock_free(handle); return true; }
    }

    /// <summary>A base's command port (ShimmerSmartDock *).</summary>
    public sealed class SmartDockHandle : SafeHandle
    {
        public SmartDockHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_smartdock_free(handle); return true; }
    }

    /// <summary>A NeuroLynQ Span's port (ShimmerNeuroLynqSpan *).</summary>
    public sealed class SpanHandle : SafeHandle
    {
        public SpanHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_neurolynq_span_free(handle); return true; }
    }

    /// <summary>A Verisense's messages (ShimmerVerisenseMessages *).</summary>
    public sealed class VerisenseMessagesHandle : SafeHandle
    {
        public VerisenseMessagesHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_free(handle); return true; }
    }

    /// <summary>A Verisense's operational configuration under edit (ShimmerVerisenseConfig *).</summary>
    public sealed class VerisenseConfigHandle : SafeHandle
    {
        public VerisenseConfigHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_config_free(handle); return true; }
    }

    /// <summary>A Verisense's stream of data payloads (ShimmerVerisenseStream *).</summary>
    public sealed class VerisenseStreamHandle : SafeHandle
    {
        public VerisenseStreamHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_stream_free(handle); return true; }
    }

    /// <summary>The files a Verisense logs, read (ShimmerVerisenseFiles *).</summary>
    public sealed class VerisenseFilesHandle : SafeHandle
    {
        public VerisenseFilesHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_verisense_files_free(handle); return true; }
    }

    /// <summary>A device answering from recordings, across its links (ShimmerRecordedSensor *).</summary>
    public sealed class RecordedSensorHandle : SafeHandle
    {
        public RecordedSensorHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_recorded_free(handle); return true; }
    }

    /// <summary>A reconnect after a lost link (ShimmerReconnector *).</summary>
    public sealed class ReconnectorHandle : SafeHandle
    {
        public ReconnectorHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_reconnector_free(handle); return true; }
    }

    /// <summary>A clock-drift monitor (ShimmerClockDrift *).</summary>
    public sealed class ClockDriftHandle : SafeHandle
    {
        public ClockDriftHandle() : base(IntPtr.Zero, true) { }
        public override bool IsInvalid => handle == IntPtr.Zero;
        protected override bool ReleaseHandle() { Native.shimmer_host_core_clock_drift_free(handle); return true; }
    }

    /// <summary>
    /// The C ABI's functions. The library is <c>shimmer_host_core</c>: shimmer_host_core.dll,
    /// libshimmer_host_core.dylib or libshimmer_host_core.so, found as <see cref="Library"/> says.
    /// </summary>
    public static unsafe class Native
    {
        public const string Lib = "shimmer_host_core";

        // The library
        [DllImport(Lib)] public static extern uint shimmer_host_core_abi_version();
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_version();

        // A protocol's life
        [DllImport(Lib)] public static extern ProtocolHandle shimmer_host_core_logandstream_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_logandstream_free(IntPtr protocol);

        // Input
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_connect(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_receive(ProtocolHandle p, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_tick(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_start_streaming(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_stop_streaming(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_start_data_rate_test(ProtocolHandle p, uint durationMs, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_sampling_rate(ProtocolHandle p, double rateHz, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_battery(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_status(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_configuration(ProtocolHandle p, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_exg_registers(ProtocolHandle p, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_calibration(ProtocolHandle p, uint sensorId, uint range, double[] offset, double[] sensitivity, double[] alignment, ulong monotonicMs, ulong wallMs);
        // The bytes the firmware rewrites on a write (ABI 34)
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_rewritten_range_count(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_rewritten_range_start(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_rewritten_range_length(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_rewritten_range_mask(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_real_time_clock(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_real_time_clock(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_real_time_clock_at(ProtocolHandle p, ulong atMs, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_auto_clock(ProtocolHandle p, int on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_auto_clock(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_keep_alive(ProtocolHandle p, int on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_keep_alive(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_stream_keep_alive(ProtocolHandle p, int on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_stream_keep_alive(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_first_stream_quiet(ProtocolHandle p, int on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_first_stream_quiet(ProtocolHandle p);
        // Whether a stream gets the RealTime channel, each sample's time on the device's clock (ABI 32):
        // on 0 no (the default), anything else yes; it sends nothing. The query gives 1, 0, or -1 for a null handle
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_sensor_clock_time(ProtocolHandle p, int on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sensor_clock_time(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_start_logging(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_stop_logging(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_start_streaming_and_logging(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_stop_streaming_and_logging(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_start_factory_test(ProtocolHandle p, uint suite, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_bluetooth_module_version(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_toggle_led(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_update_sd_log_config(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        // The last small commands, and a Shimmer3 before LogAndStream v0.5.4 (ABI 21)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_crc_mode(ProtocolHandle p, uint mode, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_crc_mode(ProtocolHandle p);
        [DllImport(Lib)] public static extern ulong shimmer_host_core_logandstream_crc_failures(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_handshake_crc_mode(ProtocolHandle p, uint mode);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_handshake_crc_mode(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_update_calibration_dump(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_configuration(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_inquire(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_calibration_dump(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        // The bytes the protocol last read, and the calibration dump's write (ABI 26)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_calibration_dump(ProtocolHandle p, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_calibration_dump(ProtocolHandle p, out uint len);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_inquiry_response(ProtocolHandle p, out uint len);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_inquiry_channel_ids(ProtocolHandle p, out uint len);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_status_bytes(ProtocolHandle p, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_status_pushed(ProtocolHandle p);
        // The running device's own setting commands (ABI 35)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_running_settings(ProtocolHandle p, double rateHz, byte[]? sensors, uint sensorsLen, int gsrRange, int internalExpPower, ulong monotonicMs, ulong wallMs);
        // The SR number (ABI 24)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_expansion_board(ProtocolHandle p, uint boardId, uint revision, uint specialRevision, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_configuration_memory(ProtocolHandle p, uint offset, uint length, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_configuration_memory(ProtocolHandle p, uint offset, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_expansion_board_memory(ProtocolHandle p, uint offset, uint length, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_expansion_board_memory(ProtocolHandle p, uint offset, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_memory_read(ProtocolHandle p, out uint len);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_memory_read_values(ProtocolHandle p, out uint count);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_configure(ProtocolHandle p, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern ConfigurationHandle shimmer_host_core_logandstream_config_new_from_older_device(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_free_space(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_list_directory(ProtocolHandle p, byte[] path, uint start, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_file_info(ProtocolHandle p, byte[] path, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_delete(ProtocolHandle p, byte[] path, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_download(ProtocolHandle p, byte[] path, ulong offset, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_abort(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_names(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_write_names(ProtocolHandle p, byte[] btClassic, byte[] ble, byte[] usbProduct, byte[] usbManufacturer, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_restore_stock_names(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_reboot_on_disconnect(ProtocolHandle p, uint arm, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_link_lost(ProtocolHandle p, byte[]? reason, ulong monotonicMs, ulong wallMs);

        // Queries
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_state(ProtocolHandle p);
        [DllImport(Lib)] public static extern long shimmer_host_core_logandstream_next_deadline(ProtocolHandle p);
        [DllImport(Lib)] public static extern double shimmer_host_core_logandstream_sampling_rate(ProtocolHandle p);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_channel_count(ProtocolHandle p);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_channel_name(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_channel_units(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_channel_format(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_configuration(ProtocolHandle p, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_device(ProtocolHandle p, int item);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_mac_address(ProtocolHandle p);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_calibration_count(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_sensor_id(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_range(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_calibration_sensor_key(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_calibration_range_label(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_calibration_values(ProtocolHandle p, uint i, out uint count);
        // What to tell a person about the device's calibrations (ABI 30): the count found afresh, then
        // each warning's key and message, null out of range; the strings last as long as the library
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_calibration_warning_count(ProtocolHandle p);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_calibration_warning_key(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_calibration_warning(ProtocolHandle p, uint i);
        // How the stream's RealTime values were placed (ABI 32): 5 values (the source, 0 not placed yet;
        // the first sample's ms since 1970; its uncertainty; the wraps added back; the wrap margin), valid
        // until the next call; null for a null handle
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_timeline_values(ProtocolHandle p, out uint count);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_entry_count(ProtocolHandle p);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_entry_name(ProtocolHandle p, uint i);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_sd_entry_values(ProtocolHandle p, uint i, out uint count);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_backup_path(ProtocolHandle p, byte[] cardPath, byte[] importStamp);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_names(ProtocolHandle p, uint field);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_names_valid(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_names_platform(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_name_limit(ProtocolHandle p, uint field);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_name_problem(ProtocolHandle p, uint field, byte[] text);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_name_preview(ProtocolHandle p, uint field, byte[] text);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_stock_name(ProtocolHandle p, uint field);

        // Output
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_next_write(ProtocolHandle p, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_next_event(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_event_state(ProtocolHandle p);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_event_text(ProtocolHandle p);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_event_values(ProtocolHandle p, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_event_packet(ProtocolHandle p, out uint len);

        // Editing a configuration (ABI 7)
        [DllImport(Lib)] public static extern ConfigurationHandle shimmer_host_core_logandstream_config_new_from_device(ProtocolHandle p);
        [DllImport(Lib)] public static extern ConfigurationHandle shimmer_host_core_logandstream_config_new(uint hardware, uint firmwareMajor, uint firmwareMinor, uint firmwareInternal, uint boardId, uint boardRevision, uint boardSpecial, byte[] data, uint len);
        [DllImport(Lib)] public static extern void shimmer_host_core_logandstream_config_free(IntPtr config);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_config_bytes(ConfigurationHandle c, out uint len);
        [DllImport(Lib)] public static extern double shimmer_host_core_logandstream_config_sampling_rate(ConfigurationHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_sampling_rate(ConfigurationHandle c, double rateHz);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_setting_count(ConfigurationHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_setting_key(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_setting_label(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_setting_is_text(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_setting_read_only(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_setting_option_count(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern long shimmer_host_core_logandstream_config_setting_option_value(ConfigurationHandle c, uint i, uint j);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_setting_option_label(ConfigurationHandle c, uint i, uint j);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_get(ConfigurationHandle c, byte[] key, out long value);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set(ConfigurationHandle c, byte[] key, long value);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_get_text(ConfigurationHandle c, byte[] key);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_text(ConfigurationHandle c, byte[] key, byte[] text);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_sensor_count(ConfigurationHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_sensor_key(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_sensor_enabled(ConfigurationHandle c, byte[] key);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_sensor_enabled(ConfigurationHandle c, byte[] key, int on);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_note_count(ConfigurationHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_note(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_problem_count(ConfigurationHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_problem(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_message(ConfigurationHandle c);
        // Host views of a configuration (ABI 34)
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_sensor_unavailable(ConfigurationHandle c, byte[] key);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_exg_mode_count(ConfigurationHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_exg_mode_label(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_exg_mode_sensor(ConfigurationHandle c, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_exg_mode(ConfigurationHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_exg_mode(ConfigurationHandle c, int i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_exg_registers(ConfigurationHandle c, uint chip, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_apply_calibration_dump(ConfigurationHandle c, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_calibration_for_range(ConfigurationHandle c, uint sensorId, uint range, double[] offset, double[] sensitivity, double[] alignment, long calibTimeMs);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_config_calibration_dump(ConfigurationHandle c, out uint len);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_config_rate_row_count(ConfigurationHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_rate_row(ConfigurationHandle c, uint i, out IntPtr sensor, out double hz, out int covers);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_setting_gate(ConfigurationHandle c, byte[] key);

        // SD data files (ABI 3)
        [DllImport(Lib)] public static extern SdDataFileHandle shimmer_host_core_logandstream_sd_data_file_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_logandstream_sd_data_file_free(IntPtr file);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_data_file_receive(SdDataFileHandle f, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_data_file_finish(SdDataFileHandle f);
        [DllImport(Lib)] public static extern double shimmer_host_core_logandstream_sd_data_file_sampling_rate(SdDataFileHandle f);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_data_file_records(SdDataFileHandle f);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_data_file_dropped_records(SdDataFileHandle f);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_data_file_channel_count(SdDataFileHandle f);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_data_file_channel_name(SdDataFileHandle f, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_data_file_channel_units(SdDataFileHandle f, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_data_file_channel_format(SdDataFileHandle f, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_data_file_next_event(SdDataFileHandle f);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_data_file_event_text(SdDataFileHandle f);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_sd_data_file_event_values(SdDataFileHandle f, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_sd_data_file_event_packet(SdDataFileHandle f, out uint len);

        // SD sessions (ABI 19)
        [DllImport(Lib)] public static extern SdSessionHandle shimmer_host_core_logandstream_sd_session_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_logandstream_sd_session_free(IntPtr session);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_choose_files(SdSessionHandle s, byte[] names);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_session_file_name(SdSessionHandle s, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_session_refusal(SdSessionHandle s);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_start_file(SdSessionHandle s, byte[] name);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_receive(SdSessionHandle s, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_finish_file(SdSessionHandle s);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_finish(SdSessionHandle s);
        [DllImport(Lib)] public static extern double shimmer_host_core_logandstream_sd_session_sampling_rate(SdSessionHandle s);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_session_records(SdSessionHandle s);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_session_dropped_records(SdSessionHandle s);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_session_channel_count(SdSessionHandle s);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_session_channel_name(SdSessionHandle s, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_session_channel_units(SdSessionHandle s, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_channel_format(SdSessionHandle s, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_next_event(SdSessionHandle s);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_session_event_text(SdSessionHandle s);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_sd_session_event_values(SdSessionHandle s, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_sd_session_event_packet(SdSessionHandle s, out uint len);

        // The factory test report (ABI 19)
        [DllImport(Lib)] public static extern FactoryTestReportHandle shimmer_host_core_logandstream_factory_test_report_parse(byte[] text);
        [DllImport(Lib)] public static extern void shimmer_host_core_factory_test_report_free(IntPtr report);
        [DllImport(Lib)] public static extern uint shimmer_host_core_factory_test_report_record_count(FactoryTestReportHandle r);
        [DllImport(Lib)] public static extern uint shimmer_host_core_factory_test_report_field_count(FactoryTestReportHandle r, uint record);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_factory_test_report_field_key(FactoryTestReportHandle r, uint record, uint i);
        [DllImport(Lib)] public static extern double shimmer_host_core_factory_test_report_field_number(FactoryTestReportHandle r, uint record, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_factory_test_report_field_text(FactoryTestReportHandle r, uint record, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_factory_test_report_failed_count(FactoryTestReportHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_factory_test_report_failed_number(FactoryTestReportHandle r, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_factory_test_report_failed_test(FactoryTestReportHandle r, uint i);

        // A Verisense's messages (ABI 11)
        [DllImport(Lib)] public static extern VerisenseMessagesHandle shimmer_host_core_verisense_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_free(IntPtr messages);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_request(VerisenseMessagesHandle m, int request, long timeMs, byte[]? data, uint len);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_request_bytes(VerisenseMessagesHandle m, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_receive(VerisenseMessagesHandle m, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_reset(VerisenseMessagesHandle m);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_next_received(VerisenseMessagesHandle m);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_received_header(VerisenseMessagesHandle m);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_received_payload(VerisenseMessagesHandle m, out uint len);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_received_dropped(VerisenseMessagesHandle m);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_parse_payload(VerisenseMessagesHandle m, int kind, byte[] data, uint len);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_payload_record_count(VerisenseMessagesHandle m);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_payload_field_count(VerisenseMessagesHandle m, uint record);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_payload_field_key(VerisenseMessagesHandle m, uint record, uint i);
        [DllImport(Lib)] public static extern double shimmer_host_core_verisense_payload_field_number(VerisenseMessagesHandle m, uint record, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_payload_field_text(VerisenseMessagesHandle m, uint record, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_refusal(VerisenseMessagesHandle m);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_crc_check(byte[] data, uint len);

        // A Verisense's operational configuration (ABI 11)
        [DllImport(Lib)] public static extern VerisenseConfigHandle shimmer_host_core_verisense_config_new(uint hardwareMajor, uint hardwareMinor, uint firmwareMajor, uint firmwareMinor, uint firmwareInternal, byte[] data, uint len);
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_config_free(IntPtr config);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_config_bytes(VerisenseConfigHandle c, out uint len);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_config_setting_count(VerisenseConfigHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_setting_key(VerisenseConfigHandle c, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_setting_label(VerisenseConfigHandle c, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_config_setting_option_count(VerisenseConfigHandle c, uint i);
        [DllImport(Lib)] public static extern long shimmer_host_core_verisense_config_setting_option_value(VerisenseConfigHandle c, uint i, uint j);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_setting_option_label(VerisenseConfigHandle c, uint i, uint j);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_config_get(VerisenseConfigHandle c, byte[] key, out long value);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_config_set(VerisenseConfigHandle c, byte[] key, long value);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_config_sensor_count(VerisenseConfigHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_sensor_key(VerisenseConfigHandle c, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_config_sensor_enabled(VerisenseConfigHandle c, byte[] key);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_config_set_sensor_enabled(VerisenseConfigHandle c, byte[] key, int on);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_config_note_count(VerisenseConfigHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_note(VerisenseConfigHandle c, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_refusal(VerisenseConfigHandle c);
        // A Verisense's algorithm hub (ABI 29)
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(VerisenseConfigHandle c);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_config_issue_count(VerisenseConfigHandle c);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_issue_key(VerisenseConfigHandle c, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_config_issue(VerisenseConfigHandle c, uint i);

        // A Verisense's streamed data (ABI 12)
        [DllImport(Lib)] public static extern VerisenseStreamHandle shimmer_host_core_verisense_stream_new(VerisenseConfigHandle config);
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_stream_free(IntPtr stream);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_stream_decode(VerisenseStreamHandle s, byte[] data, uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_stream_block(VerisenseStreamHandle s);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_stream_refusal(VerisenseStreamHandle s);

        // The files a Verisense logs (ABI 12)
        [DllImport(Lib)] public static extern VerisenseFilesHandle shimmer_host_core_verisense_files_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_files_free(IntPtr files);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_files_read(VerisenseFilesHandle f, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_files_recover_rtc(VerisenseFilesHandle f);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_files_count(VerisenseFilesHandle f);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_files_payload_count(VerisenseFilesHandle f, uint file);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_files_payload_field_count(VerisenseFilesHandle f, uint file, uint payload);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_files_payload_field_key(VerisenseFilesHandle f, uint file, uint payload, uint i);
        [DllImport(Lib)] public static extern double shimmer_host_core_verisense_files_payload_field_number(VerisenseFilesHandle f, uint file, uint payload, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_files_payload_field_text(VerisenseFilesHandle f, uint file, uint payload, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_files_block_count(VerisenseFilesHandle f, uint file, uint payload);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_files_block(VerisenseFilesHandle f, uint file, uint payload, uint block);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_files_problem_count(VerisenseFilesHandle f, uint file);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_files_problem_field_count(VerisenseFilesHandle f, uint file, uint problem);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_files_problem_field_key(VerisenseFilesHandle f, uint file, uint problem, uint i);
        [DllImport(Lib)] public static extern double shimmer_host_core_verisense_files_problem_field_number(VerisenseFilesHandle f, uint file, uint problem, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_files_problem_field_text(VerisenseFilesHandle f, uint file, uint problem, uint i);

        // A Verisense's data block (ABI 12), owned by its stream or files
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_block_field_count(IntPtr block);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_block_field_key(IntPtr block, uint i);
        [DllImport(Lib)] public static extern double shimmer_host_core_verisense_block_field_number(IntPtr block, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_block_field_text(IntPtr block, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_block_channel_count(IntPtr block);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_block_channel_name(IntPtr block, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_block_channel_units(IntPtr block, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_block_channel_has_raw(IntPtr block, uint i);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_block_times(IntPtr block, out uint count);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_block_calibrated(IntPtr block, out uint count);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_block_raw(IntPtr block, out uint count);

        // A Verisense on one link (ABI 20)
        [DllImport(Lib)] public static extern VerisenseSessionHandle shimmer_host_core_verisense_session_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_session_free(IntPtr session);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_connect(VerisenseSessionHandle s, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_receive(VerisenseSessionHandle s, byte[] data, uint len, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_tick(VerisenseSessionHandle s, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_link_lost(VerisenseSessionHandle s, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_start_streaming(VerisenseSessionHandle s, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_stop_streaming(VerisenseSessionHandle s, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_write_operational_config(VerisenseSessionHandle s, byte[] data, uint len, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_sync(VerisenseSessionHandle s, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_state(VerisenseSessionHandle s);
        [DllImport(Lib)] public static extern long shimmer_host_core_verisense_session_next_deadline(VerisenseSessionHandle s);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_session_production_field_count(VerisenseSessionHandle s);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_session_production_field_key(VerisenseSessionHandle s, uint i);
        [DllImport(Lib)] public static extern double shimmer_host_core_verisense_session_production_field_number(VerisenseSessionHandle s, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_session_production_field_text(VerisenseSessionHandle s, uint i);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_session_operational(VerisenseSessionHandle s, out uint len);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_session_next_write(VerisenseSessionHandle s, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_write_with_response(VerisenseSessionHandle s);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_next_event(VerisenseSessionHandle s);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_event_state(VerisenseSessionHandle s);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_session_event_text(VerisenseSessionHandle s);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_session_event_values(VerisenseSessionHandle s, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_session_event_bytes(VerisenseSessionHandle s, out uint len);
        [DllImport(Lib)] public static extern VerisenseConnectRetryHandle shimmer_host_core_verisense_connect_retry_new(uint retries);
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_connect_retry_free(IntPtr retry);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_connect_retry_begin(VerisenseConnectRetryHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_connect_retry_cancel(VerisenseConnectRetryHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_connect_retry_failed(VerisenseConnectRetryHandle r, int cause);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_connect_retry_again(VerisenseConnectRetryHandle r);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_connect_retry_reason(VerisenseConnectRetryHandle r);

        // A Verisense's firmware update (ABI 20)
        [DllImport(Lib)] public static extern VerisenseDfuHandle shimmer_host_core_verisense_dfu_new(int transport, uint writeSize, uint packetGapMs, byte[] init, uint initLen, byte[] image, uint imageLen, uint pingId, uint objectAttempts, uint requestTimeoutMs);
        [DllImport(Lib)] public static extern VerisenseDfuHandle shimmer_host_core_verisense_dfu_new_buttonless();
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_dfu_free(IntPtr dfu);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_dfu_start(VerisenseDfuHandle d, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_dfu_received(VerisenseDfuHandle d, byte[] data, uint len, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_dfu_written(VerisenseDfuHandle d, uint id, uint ok, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_dfu_link_lost(VerisenseDfuHandle d, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_dfu_cancel(VerisenseDfuHandle d, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_dfu_tick(VerisenseDfuHandle d, ulong monotonicMs);
        [DllImport(Lib)] public static extern long shimmer_host_core_verisense_dfu_next_deadline(VerisenseDfuHandle d);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_dfu_write_size(VerisenseDfuHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_dfu_next_step(VerisenseDfuHandle d);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_dfu_step_values(VerisenseDfuHandle d, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_dfu_step_bytes(VerisenseDfuHandle d, out uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_dfu_step_text(VerisenseDfuHandle d);
        [DllImport(Lib)] public static extern VerisenseDfuAttemptsHandle shimmer_host_core_verisense_dfu_attempts_new(int stage, uint total);
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_dfu_attempts_free(IntPtr attempts);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_dfu_attempts_total(VerisenseDfuAttemptsHandle a);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_dfu_attempts_attempt(VerisenseDfuAttemptsHandle a);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_dfu_attempts_failed(VerisenseDfuAttemptsHandle a, uint complete, uint cancelled, uint transient);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_dfu_attempts_status(VerisenseDfuAttemptsHandle a);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_usb_dfu_refused(int header);

        // A Verisense's calibration blob (ABI 20)
        [DllImport(Lib)] public static extern VerisenseCalibrationHandle shimmer_host_core_verisense_calibration_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_verisense_calibration_free(IntPtr calibration);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_calibration_parse(VerisenseCalibrationHandle c, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_calibration_seed(VerisenseCalibrationHandle c, uint hardwareMajor, uint hardwareMinor, uint firmwareMajor, uint firmwareMinor, uint firmwareInternal);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_calibration_refusal(VerisenseCalibrationHandle c);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_calibration_bytes(VerisenseCalibrationHandle c, out uint len);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_calibration_values(VerisenseCalibrationHandle c, out uint count);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_calibration_block_count(VerisenseCalibrationHandle c);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_calibration_block_values(VerisenseCalibrationHandle c, uint i, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_verisense_calibration_block_data(VerisenseCalibrationHandle c, uint i, out uint len);
        [DllImport(Lib)] public static extern double* shimmer_host_core_verisense_calibration_imu(VerisenseCalibrationHandle c, uint sensorId, uint range, out uint count);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_calibration_crc(byte[] data, uint len);
        [DllImport(Lib)] public static extern uint shimmer_host_core_verisense_calibration_sensor_count(uint hardwareMajor, uint hardwareMinor);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_calibration_sensor(uint hardwareMajor, uint hardwareMinor, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_calibration_firmware_has_blob(uint firmwareMajor, uint firmwareMinor, uint firmwareInternal);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_stream_set_calibration(VerisenseStreamHandle s, IntPtr calibration);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_files_set_calibration(VerisenseFilesHandle f, IntPtr calibration);

        // The Verisense factory test report (ABI 20), read with the factory_test_report_ calls
        [DllImport(Lib)] public static extern FactoryTestReportHandle shimmer_host_core_verisense_factory_test_report_parse(byte[] text);

        // The LSL stream's description, clock and outlet (ABI 51)
        [DllImport(Lib)] public static extern StreamDescriptionHandle shimmer_host_core_logandstream_stream_describe(ProtocolHandle p, byte[]? name, byte[]? streamType);
        [DllImport(Lib)] public static extern void shimmer_host_core_stream_description_free(IntPtr d);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_name(StreamDescriptionHandle d);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_type(StreamDescriptionHandle d);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_source_id(StreamDescriptionHandle d);
        [DllImport(Lib)] public static extern double shimmer_host_core_stream_description_nominal_rate(StreamDescriptionHandle d);
        [DllImport(Lib)] public static extern uint shimmer_host_core_stream_description_channel_count(StreamDescriptionHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_stream_description_channel_index(StreamDescriptionHandle d, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_channel_label(StreamDescriptionHandle d, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_channel_unit(StreamDescriptionHandle d, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_channel_type(StreamDescriptionHandle d, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_stream_description_acquisition_count(StreamDescriptionHandle d);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_acquisition_key(StreamDescriptionHandle d, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_stream_description_acquisition_value(StreamDescriptionHandle d, uint i);
        [DllImport(Lib)] public static extern StreamClockHandle shimmer_host_core_stream_clock_new();
        [DllImport(Lib)] public static extern StreamClockHandle shimmer_host_core_stream_clock_new_with_params(double windowS, double blockS, double minBaselineS, double fitSpanS, double maxDrift, double slew, double warmupS);
        [DllImport(Lib)] public static extern void shimmer_host_core_stream_clock_free(IntPtr c);
        [DllImport(Lib)] public static extern double shimmer_host_core_stream_clock_stamp(StreamClockHandle c, double deviceS, double arrivalS);
        [DllImport(Lib)] public static extern double shimmer_host_core_stream_clock_offset(StreamClockHandle c);
        [DllImport(Lib)] public static extern double shimmer_host_core_stream_clock_drift_ppm(StreamClockHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_stream_clock_warmed_up(StreamClockHandle c);
        [DllImport(Lib)] public static extern void shimmer_host_core_stream_clock_reset(StreamClockHandle c);
        // The user's LSL clock offset (ABI 51)
        [DllImport(Lib)] public static extern int shimmer_host_core_stream_clock_set_latency(StreamClockHandle c, double seconds);
        [DllImport(Lib)] public static extern double shimmer_host_core_stream_clock_latency(StreamClockHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_lsl_outlet_available();
        [DllImport(Lib)] public static extern LslOutletHandle shimmer_host_core_lsl_outlet_open(StreamDescriptionHandle d);
        [DllImport(Lib)] public static extern void shimmer_host_core_lsl_outlet_free(IntPtr o);
        [DllImport(Lib)] public static extern int shimmer_host_core_lsl_outlet_push(LslOutletHandle o, double[] values, uint count, double timestampS);
        [DllImport(Lib)] public static extern int shimmer_host_core_lsl_outlet_has_consumers(LslOutletHandle o);
        [DllImport(Lib)] public static extern double shimmer_host_core_lsl_local_clock();

        // The Bluetooth module's update (ABI 16)
        [DllImport(Lib)] public static extern If820UpdateHandle shimmer_host_core_if820_update_new(byte[] image, uint len, uint firstChunk);
        [DllImport(Lib)] public static extern void shimmer_host_core_if820_update_free(IntPtr update);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_start(If820UpdateHandle u, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_opened(If820UpdateHandle u, uint attempt, uint secure, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_open_failed(If820UpdateHandle u, uint attempt, byte[] why, uint transient, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_written(If820UpdateHandle u, uint id, uint ok, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_status(If820UpdateHandle u, uint status, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_link_lost(If820UpdateHandle u, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_cancel(If820UpdateHandle u, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_tick(If820UpdateHandle u, ulong monotonicMs);
        [DllImport(Lib)] public static extern long shimmer_host_core_if820_update_next_deadline(If820UpdateHandle u);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_next_step(If820UpdateHandle u);
        [DllImport(Lib)] public static extern double* shimmer_host_core_if820_update_step_values(If820UpdateHandle u, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_if820_update_step_bytes(If820UpdateHandle u, out uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_if820_update_step_text(If820UpdateHandle u);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_if820_unsupported(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_unsupported_reason(ProtocolHandle p);
        [DllImport(Lib)] public static extern uint shimmer_host_core_if820_crc32(byte[] data, uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_if820_module_version(ProtocolHandle p, byte[] banner);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_available(byte[] banner, byte[] latest);
        // A test build's image, and the module's label (ABI 48)
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_unsupported_reason_for(ProtocolHandle p, int testBuild);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_if820_unsupported_for(ProtocolHandle p, int testBuild);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_if820_module_build(ProtocolHandle p, byte[] banner);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_offered(byte[] banner, byte[] version, byte[]? build, byte[] replaces);
        [DllImport(Lib)] public static extern int shimmer_host_core_if820_update_installed(byte[] banner, byte[] version, byte[]? build);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_bluetooth_module_label(ProtocolHandle p, byte[] text);

        // The dock protocol (ABI 17)
        [DllImport(Lib)] public static extern DockHandle shimmer_host_core_logandstream_dock_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_logandstream_dock_free(IntPtr dock);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_connect(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_receive(DockHandle d, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_tick(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_link_lost(DockHandle d, byte[]? reason, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_read_battery(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_read_real_time_clock(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_set_real_time_clock(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_read_configuration(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_write_configuration(DockHandle d, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        // Whether a configuration write sets the device's clock first (ABI 31): on 0 leaves it alone,
        // any other value sets it (the default), sending nothing; the getter 1 or 0, -1 for a null handle
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_set_clock_with_configuration(DockHandle d, int on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_clock_with_configuration(DockHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_read_expansion_board_memory(DockHandle d, uint offset, uint length, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_write_expansion_board_memory(DockHandle d, uint offset, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_read_bluetooth_module_version(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_bluetooth_module_label(DockHandle d, byte[] text);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_start_factory_test(DockHandle d, uint suite, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_read_clock_set_time(DockHandle d, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern double shimmer_host_core_logandstream_dock_clock_set_time(DockHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_write_expansion_board_id(DockHandle d, uint offset, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_enter_bootloader(DockHandle d, uint seconds, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_write_expansion_board(DockHandle d, uint boardId, uint revision, uint specialRevision, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_state(DockHandle d);
        [DllImport(Lib)] public static extern long shimmer_host_core_logandstream_dock_next_deadline(DockHandle d);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_mac_address(DockHandle d);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_dock_configuration(DockHandle d, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_device(DockHandle d, int item);
        [DllImport(Lib)] public static extern ConfigurationHandle shimmer_host_core_logandstream_config_new_from_dock(DockHandle d);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_dock_next_write(DockHandle d, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_next_event(DockHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_event_state(DockHandle d);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_event_text(DockHandle d);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_dock_event_values(DockHandle d, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_dock_event_bytes(DockHandle d, out uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_names_unsupported(DockHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_read_names(DockHandle d, byte[] data, uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_names(DockHandle d, uint field);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_names_problem(DockHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_names_platform(DockHandle d);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_dock_build_names(DockHandle d, byte[] btClassic, byte[] ble, byte[] usbProduct, byte[] usbManufacturer, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_name_limit(DockHandle d, uint field);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_name_problem(DockHandle d, uint field, byte[] text);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_name_preview(DockHandle d, uint field, byte[] text);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_stock_name(DockHandle d, uint field);
        // The docked device's calibrations, their warnings and the bytes its firmware rewrites (ABI 36),
        // as a protocol's calls give a connection's
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_dock_calibration_count(DockHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_calibration_sensor_id(DockHandle d, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_calibration_range(DockHandle d, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_calibration_sensor_key(DockHandle d, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_calibration_range_label(DockHandle d, uint i);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_dock_calibration_values(DockHandle d, uint i, out uint count);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_dock_calibration_warning_count(DockHandle d);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_calibration_warning_key(DockHandle d, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_dock_calibration_warning(DockHandle d, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_dock_config_rewritten_range_count(DockHandle d);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_config_rewritten_range_start(DockHandle d, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_config_rewritten_range_length(DockHandle d, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_dock_config_rewritten_range_mask(DockHandle d, uint i);

        // A multi-slot dock's own protocol (ABI 18)
        [DllImport(Lib)] public static extern SmartDockHandle shimmer_host_core_smartdock_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_smartdock_free(IntPtr b);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_connect(SmartDockHandle b, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_receive(SmartDockHandle b, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_tick(SmartDockHandle b, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_link_lost(SmartDockHandle b, byte[]? reason, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_read_occupancy(SmartDockHandle b, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_read_active_slot(SmartDockHandle b, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_select_slot(SmartDockHandle b, uint slot, int access, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_disconnect_all_slots(SmartDockHandle b, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_state(SmartDockHandle b);
        [DllImport(Lib)] public static extern long shimmer_host_core_smartdock_next_deadline(SmartDockHandle b);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_base(SmartDockHandle b, int item);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_slot_count(SmartDockHandle b);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_smartdock_next_write(SmartDockHandle b, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_next_event(SmartDockHandle b);
        [DllImport(Lib)] public static extern int shimmer_host_core_smartdock_event_state(SmartDockHandle b);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_smartdock_event_text(SmartDockHandle b);
        [DllImport(Lib)] public static extern double* shimmer_host_core_smartdock_event_values(SmartDockHandle b, out uint count);

        // The event channel and audio recording (ABI 22)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_probe_event_channel(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_set_event_stream(ProtocolHandle p, uint enabled, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_event_channel_status(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_probe_audio(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_read_audio_status(ProtocolHandle p, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_event_channel(ProtocolHandle p);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_audio(ProtocolHandle p);

        // Configuration bytes 232 and 233 (ABI 22)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_event_channel(ConfigurationHandle c, uint on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_set_audio(ConfigurationHandle c, uint on);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_apply_firmware_rules(ProtocolHandle p, ConfigurationHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_audio_mode_records_speech(uint value);

        // What a configuration's device does with bytes 232 and 233, its default names, and whether
        // its bytes were ever written (ABI 45)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_board_support(ConfigurationHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_button_log_mode_behaviour(ConfigurationHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sound_level_supported_by_readback(uint written, uint readBack);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_config_default_text(ConfigurationHandle c, byte[] key);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_config_blank(ConfigurationHandle c);

        // Calibrations apart from a device (ABI 46)
        [DllImport(Lib)] public static extern CalibrationCodecHandle shimmer_host_core_logandstream_calibration_codec_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_logandstream_calibration_codec_free(IntPtr codec);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_codec_parse_dump(CalibrationCodecHandle c, byte[] data, uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_codec_start_dump(CalibrationCodecHandle c, uint hardwareVersion, uint firmwareIdentifier, uint firmwareMajor, uint firmwareMinor, uint firmwareInternal);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_calibration_codec_dump_header(CalibrationCodecHandle c, out uint count);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_calibration_codec_record_count(CalibrationCodecHandle c);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_codec_record_sensor_id(CalibrationCodecHandle c, uint i);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_codec_record_range(CalibrationCodecHandle c, uint i);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_calibration_codec_record_time(CalibrationCodecHandle c, uint i, out uint len);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_calibration_codec_record_bytes(CalibrationCodecHandle c, uint i, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_codec_add_record(CalibrationCodecHandle c, uint sensorId, uint range, byte[] time, uint timeLen, byte[] data, uint len);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_calibration_codec_dump(CalibrationCodecHandle c, out uint len);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_calibration_codec_parse_record(CalibrationCodecHandle c, byte[] data, uint len, double sensitivityScale, out uint count);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_logandstream_calibration_codec_record(CalibrationCodecHandle c, double[] offset, double[] sensitivity, double[] alignment, double sensitivityScale, out uint len);
        [DllImport(Lib)] public static extern double* shimmer_host_core_logandstream_calibration_codec_default(CalibrationCodecHandle c, int imu, uint sensorId, uint range, out uint count);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_default_calibration_ranges(int imu, uint sensorId);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_default_calibration_range(int imu, uint sensorId, uint range);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_calibration_sensitivity_scale(uint sensorId);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_calibration_unit(uint sensorId);

        // The files written beside a data file (ABI 22)
        [DllImport(Lib)] public static extern FileRecordsHandle shimmer_host_core_logandstream_event_file_parse(byte[] data, uint len);
        [DllImport(Lib)] public static extern FileRecordsHandle shimmer_host_core_logandstream_audio_wav_header_parse(byte[] data, uint len, ulong fileLength);
        [DllImport(Lib)] public static extern FileRecordsHandle shimmer_host_core_logandstream_audio_fingerprint_file_parse(byte[] data, uint len);
        [DllImport(Lib)] public static extern void shimmer_host_core_file_records_free(IntPtr records);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_file_records_refusal(FileRecordsHandle r);
        [DllImport(Lib)] public static extern uint shimmer_host_core_file_records_record_count(FileRecordsHandle r);
        [DllImport(Lib)] public static extern uint shimmer_host_core_file_records_field_count(FileRecordsHandle r, uint record);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_file_records_field_key(FileRecordsHandle r, uint record, uint i);
        [DllImport(Lib)] public static extern double shimmer_host_core_file_records_field_number(FileRecordsHandle r, uint record, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_file_records_field_text(FileRecordsHandle r, uint record, uint i);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_companion_kind_count();
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_companion_kind_name(uint kind);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_companion_extension_count(uint kind);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_companion_extension(uint kind, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_companion_path(ProtocolHandle p, byte[] dataPath, uint kind, int extension);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_data_path_for_companion(ProtocolHandle p, byte[] path);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_data_file_button_log_mode(SdDataFileHandle f);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_data_file_audio_mode(SdDataFileHandle f);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_button_log_mode(SdSessionHandle s);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sd_session_audio_mode(SdSessionHandle s);
        // What to tell a person about an SD data file header's calibrations (ABI 30), as for a
        // connection; the count 0 until the header is read
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(SdDataFileHandle f);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(SdDataFileHandle f, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sd_data_file_calibration_warning(SdDataFileHandle f, uint i);

        // A Verisense session's operations (ABI 23)
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_read_calibration(VerisenseSessionHandle s, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_write_calibration(VerisenseSessionHandle s, byte[] data, uint len, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_max86xxx_led_test(VerisenseSessionHandle s, uint start, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_debug_command(VerisenseSessionHandle s, uint command, uint arg0, uint arg1, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_verisense_session_run_factory_test_report(VerisenseSessionHandle s, uint hardwareMajor, uint hardwareMinor, uint hardwareInternal, uint suite, ulong quietMs, ulong monotonicMs);

        // The button mode in two parts (ABI 23)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_button_mode_records_presses(uint raw);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_button_mode_logging(uint raw);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_join_button_mode(uint recordsPresses, int logging);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_can_record_presses_with(int logging);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_with_press_recording(uint raw, uint userButtonEnable);
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_button_logging_option_count();
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_button_logging_option_value(uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_button_logging_option_label(uint i);
        // The boards a host offers for the SR number (ABI 24): -1 and null out of range
        [DllImport(Lib)] public static extern uint shimmer_host_core_logandstream_sr_board_count(uint hardware);
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_sr_board_id(uint hardware, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sr_board_name(uint hardware, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_logandstream_sr_board_label(uint hardware, uint i);

        // A Verisense host's utilities (ABI 23), each text valid until the handle's next utility call
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_pairing_pin(VerisenseMessagesHandle m, byte[] uniqueId);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_default_passkey(byte[] passkeyId);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_advertised_name_part(VerisenseMessagesHandle m, byte[] name, uint part);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_build_advertised_name(VerisenseMessagesHandle m, byte[] prefix, byte[] passkeyId, byte[] uniqueId);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_mac_id_from_name(VerisenseMessagesHandle m, byte[] name);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_device_file_tag(VerisenseMessagesHandle m, byte[] idOrName);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_binary_file_name(VerisenseMessagesHandle m, long uploadTimeMs, uint firstPayloadIndex);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_calibration_file_name(VerisenseMessagesHandle m, long readTimeMs, uint calibrationCrc);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_parsed_csv_file_name(VerisenseMessagesHandle m, long startTimeMs, byte[] dataSource, uint firstPayloadIndex);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_sensor_folder(VerisenseMessagesHandle m, byte[] trialId, byte[] participantId, byte[] sensorUniqueId, uint i);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_duplicate_file_name(VerisenseMessagesHandle m, byte[] fileName, uint duplicateIndex);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_next_available_file_name(VerisenseMessagesHandle m, byte[] fileName, byte[] existing, uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_charger_status_text(uint hardwareMajor, uint hardwareMinor, uint hardwareInternal, uint statusValue);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_verisense_firmware_version_text(VerisenseMessagesHandle m, uint major, uint minor, uint internalVersion);

        // The recorded sensor (ABI 25): the device, its links, its hooks and its update channel; after
        // each call, its actions (recorded_next_action), each read before the next
        [DllImport(Lib)] public static extern RecordedSensorHandle shimmer_host_core_recorded_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_recorded_free(IntPtr sensor);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_add_trace(RecordedSensorHandle r, byte[] text);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_answers(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_set_option(RecordedSensorHandle r, int option, ulong value);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_set_version_after_update(RecordedSensorHandle r, byte[] text);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_open(RecordedSensorHandle r, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_is_open(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_write(RecordedSensorHandle r, byte[] data, uint len, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_sent(RecordedSensorHandle r, uint id);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_close(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_drop(RecordedSensorHandle r, byte[]? reason);
        [DllImport(Lib)] public static extern uint shimmer_host_core_recorded_hold(RecordedSensorHandle r, byte[] prefix, uint len);
        [DllImport(Lib)] public static extern uint shimmer_host_core_recorded_held(RecordedSensorHandle r, uint hold);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_release(RecordedSensorHandle r, uint hold, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_fail_next(RecordedSensorHandle r, byte[] prefix, uint prefixLen, byte[] reply, uint replyLen);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_push(RecordedSensorHandle r, byte[] data, uint len, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_update_open(RecordedSensorHandle r, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_update_reconnect(RecordedSensorHandle r, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_update_write(RecordedSensorHandle r, int toData, byte[] data, uint len, ulong monotonicMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_update_close(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_next_action(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern uint shimmer_host_core_recorded_action_id(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern ulong shimmer_host_core_recorded_action_after_ms(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_recorded_action_bytes(RecordedSensorHandle r, out uint len);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_recorded_action_text(RecordedSensorHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_recorded_action_status(RecordedSensorHandle r);

        // Reconnecting after a lost link (ABI 33): the host's monotonic time to every call; after each
        // input call, its actions (reconnector_next_action), each one's values read before the next
        [DllImport(Lib)] public static extern ReconnectorHandle shimmer_host_core_reconnector_new(ulong nowMs);
        // max_attempts and max_duration_ms negative for no limit
        [DllImport(Lib)] public static extern ReconnectorHandle shimmer_host_core_reconnector_new_with_policy(ulong initialDelayMs, ulong retryDelayMs, double backoffFactor, ulong maxDelayMs, ulong attemptTimeoutMs, ulong settleMs, long maxAttempts, long maxDurationMs, ulong nowMs);
        [DllImport(Lib)] public static extern void shimmer_host_core_reconnector_free(IntPtr reconnector);
        // -1 if nothing is due
        [DllImport(Lib)] public static extern long shimmer_host_core_reconnector_next_deadline(ReconnectorHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_reconnector_tick(ReconnectorHandle r, ulong nowMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_reconnector_attempt_succeeded(ReconnectorHandle r, uint attempt, ulong nowMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_reconnector_attempt_failed(ReconnectorHandle r, uint attempt, ulong nowMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_reconnector_cancel(ReconnectorHandle r);
        [DllImport(Lib)] public static extern int shimmer_host_core_reconnector_next_action(ReconnectorHandle r);
        // The current action's 3 values; valid until the next next_action
        [DllImport(Lib)] public static extern double* shimmer_host_core_reconnector_action_values(ReconnectorHandle r, out uint count);
        // Before, 0 or not; after, 1, 0, or -1 unknown (both -1: no status)
        [DllImport(Lib)] public static extern int shimmer_host_core_logandstream_plan_stream_resume(int streamingBefore, int sdLoggingBefore, int streamingAfter, int sdLoggingAfter);

        // The clock drift (ABI 50): a monitor given each reading of the device's clock, with the
        // host's wall and monotonic clocks; no I/O and no clock of its own
        [DllImport(Lib)] public static extern ClockDriftHandle shimmer_host_core_clock_drift_new();
        // Both thresholds in seconds
        [DllImport(Lib)] public static extern ClockDriftHandle shimmer_host_core_clock_drift_new_with_thresholds(double deviceStepS, double hostStepS);
        [DllImport(Lib)] public static extern void shimmer_host_core_clock_drift_free(IntPtr monitor);
        // ClockDrift*; ErrorArgument for a null handle
        [DllImport(Lib)] public static extern int shimmer_host_core_clock_drift_add(ClockDriftHandle m, double hostS, double deviceS, double roundTripMs, double monotonicMs);
        // The step the last reading showed, in seconds; 0 for none
        [DllImport(Lib)] public static extern double shimmer_host_core_clock_drift_last_step_s(ClockDriftHandle m);
        [DllImport(Lib)] public static extern int shimmer_host_core_clock_drift_rebaseline(ClockDriftHandle m);
        [DllImport(Lib)] public static extern int shimmer_host_core_clock_drift_reset(ClockDriftHandle m);
        // NaN until two readings at different times
        [DllImport(Lib)] public static extern double shimmer_host_core_clock_drift_ppm(ClockDriftHandle m);
        [DllImport(Lib)] public static extern double shimmer_host_core_clock_drift_elapsed_minutes(ClockDriftHandle m);
        [DllImport(Lib)] public static extern uint shimmer_host_core_clock_drift_device_steps(ClockDriftHandle m);
        [DllImport(Lib)] public static extern uint shimmer_host_core_clock_drift_host_steps(ClockDriftHandle m);
        [DllImport(Lib)] public static extern uint shimmer_host_core_clock_drift_reading_count(ClockDriftHandle m);
        // [host_s, device_s, round_trip_ms, monotonic_ms, offset_s]; valid until the next clock_drift_reading; null past the last
        [DllImport(Lib)] public static extern double* shimmer_host_core_clock_drift_reading(ClockDriftHandle m, uint index, out uint count);
        // Row 0 the names, then a row per reading; valid until the next call that gives text; null past the last
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_clock_drift_csv_row(ClockDriftHandle m, uint index);
        // "# name: value"; valid until the next call that gives text
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_clock_drift_csv_metadata_row(ClockDriftHandle m, byte[] name, byte[] value);

        // The NeuroLynQ Span (ABI 41): fed and drained as a protocol is; after each call, every write,
        // then every event
        [DllImport(Lib)] public static extern SpanHandle shimmer_host_core_neurolynq_span_new();
        [DllImport(Lib)] public static extern void shimmer_host_core_neurolynq_span_free(IntPtr s);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_connect(SpanHandle s, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_receive(SpanHandle s, byte[] data, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_tick(SpanHandle s, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_link_lost(SpanHandle s, byte[]? reason, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_read_settings(SpanHandle s, ulong monotonicMs, ulong wallMs);
        // channel up to 255, the others up to 65535 (ErrorArgument past them)
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_write_settings(SpanHandle s, uint channel, uint group, uint address, uint windowTicks, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_spectrum_scan(SpanHandle s, ulong monotonicMs, ulong wallMs);
        // destination: a node's address, or 0xFFFF every node (ErrorArgument past 0xFFFF)
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_send(SpanHandle s, uint destination, byte[] payload, uint len, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_request_data(SpanHandle s, uint destination, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_request_status(SpanHandle s, uint destination, ulong monotonicMs, ulong wallMs);
        // session 1 to 65535 (0 ends NOT_SENT; ErrorArgument past 65535)
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_start_recording(SpanHandle s, uint destination, uint session, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_stop_recording(SpanHandle s, uint destination, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_stop_all(SpanHandle s, uint destination, ulong monotonicMs, ulong wallMs);
        // sub 1 to 5, another ends NOT_SENT; led follows SET_LED (5) only; either past 255 is ErrorArgument
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_test_command(SpanHandle s, uint destination, uint sub, uint led, ulong monotonicMs, ulong wallMs);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_sync(SpanHandle s, uint destination, ulong monotonicMs, ulong wallMs);
        // The window the nodes hold, in ticks, and the highest node address, for a broadcast's sweep; sends nothing
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_set_sweep(SpanHandle s, uint windowTicks, uint highestAddress);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_state(SpanHandle s);
        // Monotonic ms, or -1: none
        [DllImport(Lib)] public static extern long shimmer_host_core_neurolynq_span_next_deadline(SpanHandle s);
        // A SHIMMER_DEVICE_ item, HARDWARE_VERSION to FIRMWARE_INTERNAL; -1 until a Span has answered READ VER
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_version(SpanHandle s, int item);
        // A SHIMMER_NEUROLYNQ_SPAN_SETTING_ item as last read; -1 before
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_settings(SpanHandle s, int item);
        [DllImport(Lib)] public static extern byte* shimmer_host_core_neurolynq_span_next_write(SpanHandle s, out uint len);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_next_event(SpanHandle s);
        [DllImport(Lib)] public static extern int shimmer_host_core_neurolynq_span_event_state(SpanHandle s);
        [DllImport(Lib)] public static extern IntPtr shimmer_host_core_neurolynq_span_event_text(SpanHandle s);
        [DllImport(Lib)] public static extern double* shimmer_host_core_neurolynq_span_event_values(SpanHandle s, out uint count);
        // NODE_DATA's, NODE_STATUS's or RADIO_FRAME's radio payload after its AM id; NULL otherwise
        [DllImport(Lib)] public static extern byte* shimmer_host_core_neurolynq_span_event_bytes(SpanHandle s, out uint len);
    }
}
