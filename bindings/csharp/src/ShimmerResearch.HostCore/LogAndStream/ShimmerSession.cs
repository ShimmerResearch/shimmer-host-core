using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.HostCore.If820;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>A session command that could not finish: the link was lost, the protocol failed, it took too long, or the session is closed.</summary>
    public class ShimmerSessionException : Exception
    {
        public ShimmerSessionException(string message, Exception? inner = null) : base(message, inner) { }
    }

    /// <summary>
    /// A listing that did not complete (<see cref="ShimmerSession.SdListAllAsync"/>), with its result: the
    /// message, and the firmware's FatFs status, by which a folder the card does not have (FR_NO_FILE 4,
    /// FR_NO_PATH 5) is told from a listing that failed.
    /// </summary>
    public sealed class SdListingException : ShimmerSessionException
    {
        public SdListingException(string path, SdResult result, int listed) : base(result.Message)
        {
            Path = path;
            Result = result;
            Listed = listed;
        }

        /// <summary>The path that was listed.</summary>
        public string Path { get; }
        /// <summary>The listing's result: not complete, with its status and message.</summary>
        public SdResult Result { get; }
        /// <summary>How many entries were listed before it failed: 0 when the first page did.</summary>
        public int Listed { get; }
        /// <summary>The firmware's FatFs status, null where the result has none.</summary>
        public int? Status => Result.Status;
    }

    /// <summary>What a configuration write did.</summary>
    /// <param name="Complete">Every change was written.</param>
    /// <param name="SamplingRate">The sampling rate afterwards, in Hz.</param>
    public sealed record ConfigurationResult(bool Complete, double SamplingRate, string Message);

    /// <summary>How a logging start or stop ended.</summary>
    /// <param name="Complete">The device acknowledged the command. An acknowledged start does not say the device logs: its status does.</param>
    public sealed record LoggingResult(bool Complete, string Message);

    /// <summary>How a red LED toggle, an SD configuration file update or the reboot on disconnect ended.</summary>
    /// <param name="Complete">The device acknowledged the command.</param>
    public sealed record CommandResult(bool Complete, string Message);

    /// <summary>How a data-rate test ended: its figures and its message.</summary>
    public sealed record DataRateResult(DataRate Figures, string Message);

    /// <summary>
    /// One device on one link, through the protocol (bindings/HOST.md's session): the handshake,
    /// streaming, configuration, the tests, the battery, the status, the clock, SD logging, the SD
    /// card, the names and the Bluetooth module's update, each a task that completes when it is done.
    /// </summary>
    /// <remarks>
    /// <para>It drives the protocol as every host does: each chunk from the link to Receive, each of the
    /// protocol's writes to the link one at a time in order, and Tick when the protocol's next deadline
    /// is due, with the monotonic clock for the timeouts and the wall clock for the device's.</para>
    /// <code>
    /// await using var session = new ShimmerSession(new SerialLink("COM5"));
    /// session.Sample += values => ...;                 // in the order of session.Channels
    /// await session.OpenAsync();                       // the link, then the handshake: READY
    /// await session.StartStreamingAsync();
    /// await session.StopStreamingAsync();
    /// </code>
    /// <para>It fails one way: a command that cannot finish throws <see cref="ShimmerSessionException"/>,
    /// saying why. Once the link is lost or the protocol has failed, every command fails, and
    /// <see cref="Ended"/> has said why; close the session.</para>
    /// <para>It is safe to call from any thread. Its events are raised inside the session, on whichever
    /// thread the link delivered on: handle them quickly, and do not block in them.</para>
    /// </remarks>
    public sealed class ShimmerSession : IAsyncDisposable
    {
        private const int HandshakeMs = 30000;
        private const int StepMs = 10000;
        /// <summary>The free space is given 20 s by the protocol.</summary>
        private const int SdFreeSpaceMs = 30000;
        /// <summary>A factory test's longest suite's time twice, for a report given up and the rest of it swallowed, and the quiet that ends that.</summary>
        private const int FactoryTestMs = 250000;

        private sealed class Waiter
        {
            public Func<Event?, bool> Check = _ => false;
            public Action<Exception> Fail = _ => { };
        }

        private readonly object _gate = new object();
        private readonly LogAndStreamProtocol _protocol = new LogAndStreamProtocol();
        private readonly List<Waiter> _waiters = new List<Waiter>();
        private readonly Timer _timer;
        private Task _writing = Task.CompletedTask;
        /// <summary>The Bluetooth module's update under way: it cancels it.</summary>
        private Action? _updating;
        /// <summary>The session ended while the update ran: closed once it has ended.</summary>
        private bool _closeAfterUpdate;
        private Waiter? _lastWaiter;
        private string? _ended;
        private bool _started;
        private bool _closed;

        /// <summary>
        /// The monotonic clock, in milliseconds, that a module update (<see cref="UpdateModuleAsync"/>)
        /// keeps its timeouts by: <see cref="Library.MonotonicMs"/>. A test stops it to hold those
        /// timeouts off, so that what it checks follows from the update's events alone, however slowly
        /// the machine runs.
        /// </summary>
        internal Func<long> UpdateClock { get; set; } = Library.MonotonicMs;

        /// <summary>A session over <paramref name="link"/>, which <see cref="OpenAsync"/> opens.</summary>
        public ShimmerSession(ILink link)
        {
            Link = link ?? throw new ArgumentNullException(nameof(link));
            _protocol.KeepAlive = !(link is IKeepAliveLink k) || k.KeepAlive;
            _timer = new Timer(_ => OnTimer(), null, Timeout.Infinite, Timeout.Infinite);
        }

        /// <summary>Every event, as it happens, before the session acts on it.</summary>
        public event Action<Event>? EventReceived;

        /// <summary>Each sample: one value per channel, in the order of <see cref="Channels"/>.</summary>
        public event Action<IReadOnlyList<double>>? Sample;

        /// <summary>Each event channel record, once the event stream is on (<see cref="SetEventStreamAsync"/>), in any state.</summary>
        public event Action<EventRecord>? EventRecordReceived;

        /// <summary>The session ended without <see cref="CloseAsync"/>: the link was lost, or the protocol failed. Raised once, with why.</summary>
        public event Action<string>? Ended;

        public ILink Link { get; }

        // --- What it can be asked at any time ------------------------------------------------------

        public State State { get { lock (_gate) return _closed ? State.Disconnected : _protocol.State; } }

        /// <summary>Why the session ended, if it did without a close; null while it runs.</summary>
        public string? EndReason { get { lock (_gate) return _ended; } }

        /// <summary>The handshake's summary, e.g. "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.022, 51.2 Hz, packet size 23".</summary>
        public string? Identity { get; private set; }

        /// <summary>The latest battery reading: the handshake's, a read's, or the protocol's minute poll's.</summary>
        public Battery? Battery { get; private set; }

        /// <summary>The latest status, read or pushed.</summary>
        public DeviceStatus? Status { get; private set; }

        public IReadOnlyList<Channel> Channels { get { lock (_gate) return _protocol.Channels; } }

        public double SamplingRate { get { lock (_gate) return _protocol.SamplingRate; } }

        /// <summary>The configuration bytes the device holds.</summary>
        public byte[] ConfigurationBytes { get { lock (_gate) return _protocol.ConfigurationBytes; } }

        /// <summary>The calibration dump the device holds, null until it is read (<see cref="LogAndStreamProtocol.CalibrationDump"/>).</summary>
        public byte[]? CalibrationDump { get { lock (_gate) return _protocol.CalibrationDump; } }

        /// <summary>The configuration bytes the firmware rewrites on a write (<see cref="LogAndStreamProtocol.ConfigRewrittenRanges"/>).</summary>
        public IReadOnlyList<RewrittenRange> ConfigRewrittenRanges { get { lock (_gate) return _protocol.ConfigRewrittenRanges; } }

        public DeviceIdentity? DeviceIdentity { get { lock (_gate) return _protocol.DeviceIdentity; } }

        public string? MacAddress { get { lock (_gate) return _protocol.MacAddress; } }

        /// <summary>The device's calibrations: each sensor and range, the calibration in force and the defaults.</summary>
        public IReadOnlyList<Calibration> Calibrations { get { lock (_gate) return _protocol.Calibrations; } }

        /// <summary>
        /// What to tell a person about the device's calibrations, found afresh from what the handshake
        /// read (<see cref="LogAndStreamProtocol.CalibrationWarnings"/>); empty before it. Show each once
        /// a connection: the calibration stays in force.
        /// </summary>
        public IReadOnlyList<CalibrationWarning> CalibrationWarnings { get { lock (_gate) return _protocol.CalibrationWarnings; } }

        /// <summary>The name record last read or read back; null before.</summary>
        public NameRecord? NameRecord { get { lock (_gate) return _protocol.NameRecord; } }

        /// <summary>The platform that wrote the name record last read, valid or not (<see cref="LogAndStreamProtocol.NamesPlatform"/>, C ABI 47); null before one is read.</summary>
        public NamePlatform? NamesPlatform { get { lock (_gate) return _protocol.NamesPlatform; } }

        /// <summary>Why this device's Bluetooth module may not be updated; null if it may.</summary>
        public string? If820Unsupported { get { lock (_gate) return _protocol.If820Unsupported; } }

        /// <summary><see cref="If820Unsupported"/>'s reason as a code a host acts on (<see cref="LogAndStreamProtocol.If820UnsupportedReason"/>, C ABI 47).</summary>
        public Unsupported If820UnsupportedReason { get { lock (_gate) return _protocol.If820UnsupportedReason; } }

        /// <summary>The library's label for the Bluetooth module's own text, as <see cref="ReadBluetoothModuleVersionAsync"/> gives it (<see cref="LogAndStreamProtocol.BluetoothModuleLabel"/>, C ABI 48); null for an empty text.</summary>
        public string? BluetoothModuleLabel(string text) { lock (_gate) return _protocol.BluetoothModuleLabel(text); }

        /// <summary>Whether the firmware has the event channel, as <see cref="ProbeEventChannelAsync"/> found; null until it has been asked.</summary>
        public bool? EventChannel { get { lock (_gate) return _protocol.EventChannel; } }

        /// <summary>Whether the firmware records audio, as <see cref="ProbeAudioAsync"/> found; null until it has been asked.</summary>
        public bool? Audio { get { lock (_gate) return _protocol.Audio; } }

        /// <summary>Where a channel is in a sample's values.</summary>
        public int ChannelIndex(string name, Format format = Format.Calibrated) { lock (_gate) return _protocol.ChannelIndex(name, format); }

        /// <summary>
        /// The configuration the device holds, to edit; write its bytes with <see cref="WriteConfigurationAsync"/>,
        /// and dispose of it when done. It has the event channel's settings and audio recording's only
        /// where the device had said it has them: take it afresh after the probes.
        /// </summary>
        public Configuration? EditConfiguration() { lock (_gate) return _protocol.EditConfiguration(); }

        /// <summary>
        /// Makes on <paramref name="configuration"/> the checks this device's firmware will make when it
        /// takes it (<see cref="Configuration.ApplyFirmwareRules"/>), before it is written; returns how
        /// many bytes they changed.
        /// </summary>
        public int ApplyFirmwareRules(Configuration configuration)
        {
            if (configuration == null) throw new ArgumentNullException(nameof(configuration));
            lock (_gate) return configuration.ApplyFirmwareRules(_protocol);
        }

        public int NameLimit(NameField field) { lock (_gate) return _protocol.NameLimit(field); }

        public string? NameProblem(NameField field, string text) { lock (_gate) return _protocol.NameProblem(field, text); }

        public string NamePreview(NameField field, string text) { lock (_gate) return _protocol.NamePreview(field, text); }

        public string StockName(NameField field) { lock (_gate) return _protocol.StockName(field); }

        /// <summary>Where a file downloaded from <paramref name="cardPath"/> goes for Consensys to import it.</summary>
        public string SdBackupPath(string cardPath, string importStamp) { lock (_gate) return _protocol.SdBackupPath(cardPath, importStamp); }

        /// <summary>A data path's companion of a kind, the event file's or an audio file's (<see cref="LogAndStreamProtocol.SdCompanionPath"/>); null if it has none.</summary>
        public string? SdCompanionPath(string dataPath, int kind, int? extension = null) { lock (_gate) return _protocol.SdCompanionPath(dataPath, kind, extension); }

        /// <summary>The data path a companion path belongs with; null when it is under no kind's root.</summary>
        public string? SdDataPathForCompanion(string path) { lock (_gate) return _protocol.SdDataPathForCompanion(path); }

        /// <summary>An IF820's version from its banner (<see cref="ReadBluetoothModuleVersionAsync"/>'s text); null for another module.</summary>
        public string? If820ModuleVersion(string banner) { lock (_gate) return _protocol.If820ModuleVersion(banner); }

        // --- Opening, and the commands -------------------------------------------------------------

        /// <summary>
        /// Opens the link, then runs the handshake: completes once the device is READY. Fails if the link
        /// does not open (saying why; the session can then only be closed), if the protocol fails, or if
        /// the device is not READY within 30 s of the link opening.
        /// </summary>
        public async Task OpenAsync(CancellationToken cancellationToken = default)
        {
            lock (_gate)
            {
                if (_ended != null) throw new ShimmerSessionException(_ended);
                if (_closed) throw new ShimmerSessionException("the session is closed");
                if (_started) throw new ShimmerSessionException("the session is opened already");
                _started = true;
            }
            try
            {
                await Link.OpenAsync(OnBytes, OnLost, cancellationToken).ConfigureAwait(false);
            }
            catch (Exception e)
            {
                string reason;
                lock (_gate) reason = _ended ??= $"the link did not open: {e.Message}";
                throw new ShimmerSessionException(reason, e);
            }
            await Step(() => WaitForState(State.Ready, HandshakeMs, "the handshake"), () => _protocol.Connect()).ConfigureAwait(false);
        }

        /// <summary>Completes once the device is streaming.</summary>
        public Task StartStreamingAsync() =>
            Step(() => WaitForState(State.Streaming, StepMs, "the stream to start"), () => _protocol.StartStreaming());

        /// <summary>Completes once the device is READY again.</summary>
        public Task StopStreamingAsync() =>
            Step(() => WaitForState(State.Ready, StepMs, "the stream to stop"), () => _protocol.StopStreaming());

        /// <summary>Sets the sampling rate, as the Java driver does; completes with what was written.</summary>
        public Task<ConfigurationResult> SetSamplingRateAsync(double rateHz) => ConfigurationWrite(() => _protocol.SetSamplingRate(rateHz));

        /// <summary>Writes configuration bytes the host built (<see cref="EditConfiguration"/>'s); completes with what was written.</summary>
        public Task<ConfigurationResult> WriteConfigurationAsync(byte[] data) => ConfigurationWrite(() => _protocol.WriteConfiguration(data));

        /// <summary>Writes the ExG chips' registers, 20 bytes; completes with what was written.</summary>
        public Task<ConfigurationResult> WriteExgRegistersAsync(byte[] registers) => ConfigurationWrite(() => _protocol.WriteExgRegisters(registers));

        /// <summary>Writes a whole calibration dump; completes with what was written.</summary>
        public Task<ConfigurationResult> WriteCalibrationDumpAsync(byte[] dump) => ConfigurationWrite(() => _protocol.WriteCalibrationDump(dump));

        /// <summary>Writes one sensor's calibration at one range; completes with what was written.</summary>
        public Task<ConfigurationResult> WriteCalibrationAsync(uint sensorId, uint range, IReadOnlyList<double> offset,
            IReadOnlyList<double> sensitivity, IReadOnlyList<double> alignment) =>
            ConfigurationWrite(() => _protocol.WriteCalibration(sensorId, range, offset, sensitivity, alignment));

        /// <summary>Reads the device's clock; completes with it, in milliseconds since the Unix epoch.</summary>
        public Task<long> ReadRealTimeClockAsync() =>
            Step(() => WaitForEvent(EventType.RealTimeClock, StepMs, "the device's clock", e => e.RealTimeClockMs!.Value),
                () => _protocol.ReadRealTimeClock());

        /// <summary>
        /// Whether the library sets the device's clock on its own, at the handshake and before a
        /// logging start (<see cref="LogAndStreamProtocol.AutoClock"/>, C ABI 27); true unless turned
        /// off. Set it before <see cref="OpenAsync"/> for the handshake to leave the clock alone.
        /// </summary>
        public bool AutoClock
        {
            get { lock (_gate) return _protocol.AutoClock; }
            set { lock (_gate) _protocol.AutoClock = value; }
        }

        /// <summary>
        /// Whether the library keeps a quiet READY link awake with a status read
        /// (<see cref="LogAndStreamProtocol.KeepAlive"/>, C ABI 38): the link's own
        /// <see cref="IKeepAliveLink.KeepAlive"/> to begin with (off for a BLE link), else on.
        /// </summary>
        public bool KeepAlive
        {
            get { lock (_gate) return _protocol.KeepAlive; }
            set { lock (_gate) _protocol.KeepAlive = value; }
        }

        /// <summary>
        /// Whether a stream gets the RealTime channel, each sample's time on the device's clock in ms
        /// since the Unix epoch (<see cref="LogAndStreamProtocol.SensorClockTime"/>, C ABI 32); false
        /// unless turned on. Set it before <see cref="OpenAsync"/>, and read the device's clock
        /// (<see cref="ReadRealTimeClockAsync"/>) after it and before a stream for that read to anchor
        /// the stream; <see cref="Timeline"/> then says how it was placed.
        /// </summary>
        public bool SensorClockTime
        {
            get { lock (_gate) return _protocol.SensorClockTime; }
            set { lock (_gate) _protocol.SensorClockTime = value; }
        }

        /// <summary>
        /// How the stream's RealTime values were placed (<see cref="LogAndStreamProtocol.Timeline"/>,
        /// C ABI 32); null before a stream's first sample, and for a stream without the channel.
        /// </summary>
        public Timeline? Timeline { get { lock (_gate) return _protocol.Timeline; } }

        /// <summary>
        /// The checksum mode the handshake turns on, 0, 1 (the default) or 2
        /// (<see cref="LogAndStreamProtocol.HandshakeCrcMode"/>, C ABI 28). Set it before
        /// <see cref="OpenAsync"/>, in place of a checksum mode set after it.
        /// </summary>
        public int HandshakeCrcMode
        {
            get { lock (_gate) return _protocol.HandshakeCrcMode; }
            set { lock (_gate) _protocol.HandshakeCrcMode = value; }
        }

        /// <summary>
        /// Sets the device's clock to now, or to <paramref name="atMs"/>, milliseconds since the Unix
        /// epoch (<see cref="LogAndStreamProtocol.SetRealTimeClockAt"/>, C ABI 27); completes once the
        /// command is written. Its ACK is the protocol's: one that never comes fails it, and ends the
        /// session.
        /// </summary>
        /// <exception cref="ArgumentOutOfRangeException">A time before the epoch; nothing is sent.</exception>
        public async Task SetRealTimeClockAsync(long? atMs = null)
        {
            if (atMs < 0)
                throw new ArgumentOutOfRangeException(nameof(atMs), atMs, "a time is milliseconds since the Unix epoch, from 0");
            await Step(() => Task.FromResult(true),
                () => atMs == null ? _protocol.SetRealTimeClock() : _protocol.SetRealTimeClockAt(atMs.Value)).ConfigureAwait(false);
            Task writing;
            lock (_gate) writing = _writing;
            await writing.ConfigureAwait(false);
        }

        /// <summary>Starts logging to the device's SD card; completes with its result. The device then logs on its own, and the session stays READY.</summary>
        public Task<LoggingResult> StartLoggingAsync() => LoggingCall(() => _protocol.StartLogging());

        /// <summary>Stops logging to the device's SD card; completes with its result.</summary>
        public Task<LoggingResult> StopLoggingAsync() => LoggingCall(() => _protocol.StopLogging());

        /// <summary>
        /// The firmware's factory test with a suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED
        /// operating states); completes with its result once the session is READY again. The everything
        /// and chips suites write a test file to the device's SD card, and delete it.
        /// </summary>
        /// <param name="suite">The suite.</param>
        /// <param name="onText">Each part of the report as it comes (C ABI 27), in order; joined, the
        /// result's report.</param>
        public Task<FactoryTestResult> FactoryTestAsync(uint suite, Action<string>? onText = null)
        {
            FactoryTestResult? result = null;
            return Step(() => Wait<FactoryTestResult>(FactoryTestMs, "the factory test", (e, resolve) =>
            {
                if (e?.Type == EventType.FactoryTestReportText) onText?.Invoke(e.Message ?? "");
                if (e?.Type == EventType.FactoryTestResult) result = FactoryTestResult.Of(e);
                if (result == null || _protocol.State == State.FactoryTesting) return false;
                resolve(result);
                return true;
            }), () => _protocol.StartFactoryTest(suite));
        }

        /// <summary>Reads the Bluetooth module's version; completes with the module's own text.</summary>
        public Task<string> ReadBluetoothModuleVersionAsync() =>
            Step(() => WaitForEvent(EventType.CommandResult, StepMs, "the Bluetooth module's version", e => e.Message ?? ""),
                () => _protocol.ReadBluetoothModuleVersion());

        /// <summary>Flips the red LED, also while streaming; completes with its result. The status says whether it is on.</summary>
        public Task<CommandResult> ToggleLedAsync() => Command(() => _protocol.ToggleLed(), "the red LED toggle");

        /// <summary>Has the device rewrite its SD configuration file; completes with its result.</summary>
        public Task<CommandResult> UpdateSdLogConfigAsync() => Command(() => _protocol.UpdateSdLogConfig(), "the SD configuration file update");

        /// <summary>
        /// The SD card's free and total space: the result's figures, in KiB. Every SD call completes with
        /// its result, complete or not: its message says why not.
        /// </summary>
        public Task<SdResult> SdFreeSpaceAsync() => SdCall(() => _protocol.SdFreeSpace(), SdFreeSpaceMs, "the SD free space");

        /// <summary>Up to 16 entries of a directory from the <paramref name="start"/>th.</summary>
        public Task<SdResult> SdListDirectoryAsync(string path, uint start = 0) =>
            SdCall(() => _protocol.SdListDirectory(path, start), StepMs, $"the SD listing of {path}");

        /// <summary>Every entry of a directory, asked for 16 at a time until none follow.</summary>
        /// <exception cref="SdListingException">A listing that is not complete, with its result and the firmware's status.</exception>
        public async Task<IReadOnlyList<SdEntry>> SdListAllAsync(string path)
        {
            var entries = new List<SdEntry>();
            while (true)
            {
                var r = await SdListDirectoryAsync(path, (uint)entries.Count).ConfigureAwait(false);
                if (!r.Complete) throw new SdListingException(path, r, entries.Count);
                entries.AddRange(r.Entries);
                if (r.Figures.Count < 2 || r.Figures[1] != 1 || r.Entries.Count == 0) return entries;
            }
        }

        /// <summary>A file's or directory's size and date.</summary>
        public Task<SdResult> SdFileInfoAsync(string path) => SdCall(() => _protocol.SdFileInfo(path), StepMs, $"the SD file {path}");

        /// <summary>Deletes a file or an empty directory inside data/, or events/ and audio/ on firmware that writes them.</summary>
        public Task<SdResult> SdDeleteAsync(string path) => SdCall(() => _protocol.SdDelete(path), StepMs, $"the SD delete of {path}");

        /// <summary>
        /// Downloads a file from <paramref name="offset"/> to its end: <paramref name="onData"/> gets each
        /// verified run of bytes, in order, with its offset in the file; completes with the result once
        /// READY again. The protocol ends every download itself, so this has no time limit of its own.
        /// <see cref="SdAbort"/> stops it.
        /// </summary>
        public Task<SdResult> SdDownloadAsync(string path, ulong offset = 0, Action<long, byte[]>? onData = null)
        {
            SdResult? result = null;
            return Step(() => Wait<SdResult>(null, $"the SD download of {path}", (e, resolve) =>
            {
                if (e?.Type == EventType.SdData) onData?.Invoke(e.SdOffset!.Value, e.Packet!);
                if (e?.Type == EventType.SdResult) result = SdResult.Of(e);
                if (result == null || _protocol.State == State.Transferring) return false;
                resolve(result);
                return true;
            }), () => _protocol.SdDownload(path, offset));
        }

        /// <summary>Stops the download under way, if one is: its task completes with a result that is not complete.</summary>
        public void SdAbort()
        {
            lock (_gate)
            {
                if (_ended == null && !_closed) Guard(() => Apply(_protocol.SdAbort()));
            }
        }

        /// <summary>Reads the device's name record; completes with its result, the record then <see cref="NameRecord"/>.</summary>
        public Task<NamesResult> ReadNamesAsync() =>
            Step(() => WaitForEvent(EventType.NamesResult, StepMs, "the names read", e => NamesResult.Of(e)!), () => _protocol.ReadNames());

        /// <summary>Writes the device's names and reads them back.</summary>
        public Task<NamesResult> WriteNamesAsync(Names names) =>
            Step(() => WaitForEvent(EventType.NamesResult, StepMs, "the names write", e => NamesResult.Of(e)!), () => _protocol.WriteNames(names));

        /// <summary>Writes this hardware's stock names, and reads them back.</summary>
        public Task<NamesResult> RestoreStockNamesAsync() =>
            Step(() => WaitForEvent(EventType.NamesResult, StepMs, "the names write", e => NamesResult.Of(e)!), () => _protocol.RestoreStockNames());

        /// <summary>Arms or disarms the reboot on disconnect.</summary>
        public Task<CommandResult> SetRebootOnDisconnectAsync(bool arm) =>
            Command(() => _protocol.SetRebootOnDisconnect(arm), "the reboot on disconnect");

        /// <summary>The firmware's data-rate test for <paramref name="durationMs"/>; completes with its result.</summary>
        public Task<DataRateResult> DataRateTestAsync(uint durationMs) =>
            Step(() => WaitForEvent(EventType.DataRateResult, (int)durationMs + StepMs, "the data-rate test",
                e => new DataRateResult(DataRate.Of(e)!, e.Message ?? "")), () => _protocol.StartDataRateTest(durationMs));

        /// <summary>Reads the battery now, also while streaming.</summary>
        public Task<Battery> ReadBatteryAsync() =>
            Step(() => WaitForEvent(EventType.Battery, StepMs, "the battery", e => e.Battery!), () => _protocol.ReadBattery());

        /// <summary>Reads the device's status now, also while streaming.</summary>
        public Task<DeviceStatus> ReadStatusAsync() =>
            Step(() => WaitForEvent(EventType.Status, StepMs, "the status", e => DeviceStatus.Of(e)!), () => _protocol.ReadStatus());

        /// <summary>
        /// Asks whether the firmware has the event channel, changing nothing; completes with its result,
        /// complete if it has. <see cref="EventChannel"/> then answers, and a configuration taken
        /// afterwards (<see cref="EditConfiguration"/>) has its settings.
        /// </summary>
        public Task<EventStreamResult> ProbeEventChannelAsync() =>
            Step(() => WaitForEvent(EventType.EventStreamResult, StepMs, "the event channel probe", e => EventStreamResult.Of(e)!),
                () => _protocol.ProbeEventChannel());

        /// <summary>
        /// Opts this link in to the event channel's records, or out; completes with its result. Once in,
        /// each record is an <see cref="EventRecordReceived"/> (and an EventRecord among
        /// <see cref="EventReceived"/>'s), the inputs' state first, in any state, until it is opted out
        /// or the link drops.
        /// </summary>
        public Task<EventStreamResult> SetEventStreamAsync(bool enabled) =>
            Step(() => WaitForEvent(EventType.EventStreamResult, StepMs, "the event stream", e => EventStreamResult.Of(e)!),
                () => _protocol.SetEventStream(enabled));

        /// <summary>
        /// Reads the event channel's status; completes with it. Fails, with the library's reason, where
        /// the device has not said it has the event channel (<see cref="ProbeEventChannelAsync"/>): it is
        /// then not sent.
        /// </summary>
        public Task<EventChannelStatus> ReadEventChannelStatusAsync() =>
            Step(() => WaitForEvent(EventType.EventChannelStatus, StepMs, "the event channel's status", e => EventChannelStatus.Of(e)!),
                () => _protocol.ReadEventChannelStatus());

        /// <summary>
        /// Asks whether the firmware records audio; completes with what it found. Most firmware answers
        /// by its version, and nothing is sent; one release is asked, and waits a second for its answer.
        /// <see cref="Audio"/> then answers, and a configuration taken afterwards has its settings.
        /// </summary>
        public Task<AudioSupport> ProbeAudioAsync() =>
            Step(() => WaitForEvent(EventType.AudioSupport, StepMs, "the audio probe", e => AudioSupport.Of(e)!), () => _protocol.ProbeAudio());

        /// <summary>
        /// Reads the audio recorder's status; completes with it. Fails, with the library's reason, where
        /// the device has not said it records audio (<see cref="ProbeAudioAsync"/>): it is then not sent.
        /// </summary>
        public Task<AudioStatus> ReadAudioStatusAsync() =>
            Step(() => WaitForEvent(EventType.AudioStatus, StepMs, "the audio recorder's status", e => AudioStatus.Of(e)!),
                () => _protocol.ReadAudioStatus());

        /// <summary>
        /// Updates the Bluetooth module of a Shimmer3R on LogAndStream v1.01.022 or later with
        /// <paramref name="image"/>, over the link's update channel, as bindings/HOST.md describes:
        /// completes with the update's result, complete or not.
        /// </summary>
        /// <remarks>
        /// Refused before anything is sent unless the session is READY with nothing under way, the device
        /// may be updated, and the link has an update channel. While it runs every other command fails.
        /// Cancelling it before VERIFY sends ABORT, and the module keeps its firmware; after VERIFY it
        /// runs to its end. Once the update has dropped the link, or the module has taken the image (it
        /// restarts), the session is over: open a new one to see the new module.
        /// </remarks>
        public Task<ModuleUpdateResult> UpdateModuleAsync(byte[] image, ModuleUpdateOptions? options = null, CancellationToken cancellationToken = default)
        {
            options ??= new ModuleUpdateOptions();
            If820Update update;
            IUpdateChannel channel;
            var done = new TaskCompletionSource<ModuleUpdateResult>(TaskCreationOptions.RunContinuationsAsynchronously);
            lock (_gate)
            {
                if (_ended != null) return Task.FromException<ModuleUpdateResult>(new ShimmerSessionException(_ended));
                if (_closed) return Task.FromException<ModuleUpdateResult>(new ShimmerSessionException("the session is closed"));
                if (_updating != null) return Task.FromException<ModuleUpdateResult>(new ShimmerSessionException("the Bluetooth module's update is running"));
                if (_protocol.State != State.Ready || _waiters.Count > 0)
                    return Task.FromException<ModuleUpdateResult>(new ShimmerSessionException(
                        $"the update needs the device READY with nothing under way (the protocol is {StateName(_protocol.State)})"));
                var unsupported = _protocol.If820Unsupported;
                if (unsupported != null) return Task.FromException<ModuleUpdateResult>(new ShimmerSessionException(unsupported));
                var found = Link.ModuleUpdate();
                if (found == null)
                    return Task.FromException<ModuleUpdateResult>(new ShimmerSessionException($"this link ({Link.Description}) has no Bluetooth module update channel"));
                channel = found;
                try
                {
                    update = new If820Update(image, options.FirstChunk);
                }
                catch (Exception e)
                {
                    return Task.FromException<ModuleUpdateResult>(e);
                }
                // The protocol rests: nothing of its own goes out beside the update's writes.
                _timer.Change(Timeout.Infinite, Timeout.Infinite);
            }

            var now = UpdateClock;
            var finished = false;
            Timer? deadlineTimer = null;
            CancellationTokenRegistration registration = default;

            void Finish(ModuleUpdateResult result)
            {
                finished = true;
                deadlineTimer?.Dispose();
                registration.Dispose();
                _ = channel.CloseAsync();
                update.Dispose();
                _updating = null;
                if (_closeAfterUpdate) _ = CloseAsync();
                else Schedule();
                done.TrySetResult(result);
            }

            // The update's next steps, unless it has ended: a channel's late news reaches nothing.
            void Feed(Func<IReadOnlyList<UpdateStep>> next)
            {
                lock (_gate)
                {
                    if (finished) return;
                    IReadOnlyList<UpdateStep> steps;
                    try
                    {
                        steps = next();
                    }
                    catch (Exception e)
                    {
                        Finish(new ModuleUpdateResult(false, false, false, null, $"the update failed: {e.Message}", 0, 0, 0, null, 0));
                        return;
                    }
                    foreach (var s in steps)
                    {
                        switch (s.Kind)
                        {
                            case UpdateStepKind.Open:
                            case UpdateStepKind.Reconnect:
                            {
                                var attempt = s.Attempt;
                                var opening = s.Kind == UpdateStepKind.Open ? channel.OpenAsync(OnStatus, OnLost) : channel.ReconnectAsync();
                                opening.ContinueWith(t =>
                                {
                                    if (t.Status == TaskStatus.RanToCompletion) Feed(() => update.Opened(attempt, t.Result, now()));
                                    else
                                    {
                                        var error = t.Exception?.GetBaseException();
                                        var transient = !(error is UpdateChannelException u) || u.Transient;
                                        Feed(() => update.OpenFailed(attempt, error?.Message ?? "cancelled", transient, now()));
                                    }
                                }, TaskScheduler.Default);
                                break;
                            }
                            case UpdateStepKind.Drop:
                                channel.Drop();
                                break;
                            case UpdateStepKind.Write:
                            {
                                var id = s.Id;
                                channel.WriteAsync(s.ToData, s.Data).ContinueWith(
                                    t => Feed(() => update.Written(id, t.Status == TaskStatus.RanToCompletion, now())),
                                    TaskScheduler.Default);
                                break;
                            }
                            case UpdateStepKind.Progress:
                                options.OnProgress?.Invoke(s.Sent, s.Total);
                                break;
                            case UpdateStepKind.Status:
                                options.OnStatus?.Invoke(s.Text);
                                break;
                            case UpdateStepKind.Finished:
                                Finish(s.Result!);
                                return;
                        }
                    }
                    var deadline = update.NextDeadline;
                    deadlineTimer?.Dispose();
                    deadlineTimer = deadline == null
                        ? null
                        : new Timer(_ => Feed(() => update.Tick(now())), null,
                            Math.Max(0, deadline.Value - now()), Timeout.Infinite);
                }
            }

            void OnStatus(int status) => Feed(() => update.Status(status, now()));
            void OnLost() => Feed(() => update.LinkLost(now()));
            void OnCancel() => Feed(() => update.Cancel(now()));

            lock (_gate)
            {
                _updating = OnCancel;
                Feed(() => update.Start(now()));
                if (!finished) registration = cancellationToken.Register(OnCancel);
            }
            return done.Task;
        }

        /// <summary>
        /// Ends the session: stops a stream first, then tells the protocol the link is lost and closes the
        /// link. Anything still awaited fails; a module update under way is cancelled. Closing again does
        /// nothing.
        /// </summary>
        public async Task CloseAsync()
        {
            Action? updating;
            lock (_gate) updating = _updating;
            updating?.Invoke();
            var stopping = false;
            lock (_gate) stopping = _ended == null && !_closed && _updating == null && _protocol.State == State.Streaming;
            if (stopping)
            {
                try { await StopStreamingAsync().ConfigureAwait(false); }
                catch (ShimmerSessionException) { /* closing anyway */ }
            }
            Task writing;
            lock (_gate)
            {
                if (_closed) return;
                _closed = true;
                _timer.Dispose();
                FailWaiters(new ShimmerSessionException("the session was closed"));
                writing = _writing;
            }
            await writing.ConfigureAwait(false);
            lock (_gate)
            {
                // The protocol hears that its link is gone, as HOST.md's close says; nothing more reaches it.
                try { if (_protocol.State != State.Disconnected && _protocol.State != State.Failed) _protocol.LinkLost("closed"); }
                catch (ShimmerLibraryException) { /* closing anyway */ }
            }
            await Link.CloseAsync().ConfigureAwait(false);
            lock (_gate) _protocol.Dispose();
        }

        public async ValueTask DisposeAsync() => await CloseAsync().ConfigureAwait(false);

        // --- Internals -----------------------------------------------------------------------------

        private void OnBytes(byte[] bytes)
        {
            lock (_gate)
            {
                if (!_closed) Guard(() => Apply(_protocol.Receive(bytes)));
            }
        }

        private void OnLost(string reason)
        {
            lock (_gate)
            {
                if (!_closed) Guard(() => Apply(_protocol.LinkLost(reason)));
            }
        }

        private void OnTimer()
        {
            lock (_gate)
            {
                if (!_closed && _updating == null) Guard(() => Apply(_protocol.Tick()));
            }
        }

        /// <summary>A call into the protocol that the core refused ends the session, rather than escaping a link's callback.</summary>
        private void Guard(Action call)
        {
            try { call(); }
            catch (ShimmerLibraryException e) { End($"the library refused a call: {e.Message}"); }
        }

        /// <summary>
        /// The refusal of a call the library did not send: it wrote nothing, and its Discarded says why
        /// (the session's state cannot take it, or the device lacks what it needs). No reply will come.
        /// </summary>
        private static ShimmerSessionException? Refusal(Output output)
        {
            var notSent = output.Writes.Count == 0 ? output.Events.FirstOrDefault(e => e.Type == EventType.Discarded) : null;
            return notSent == null ? null : new ShimmerSessionException(notSent.Message ?? "the call was not sent");
        }

        private Task<ConfigurationResult> ConfigurationWrite(Func<Output> call) =>
            Step(() => WaitForEvent(EventType.ConfigurationResult, StepMs * 2, "the configuration write",
                e => new ConfigurationResult(e.Values![0] != 0, e.Values[1], e.Message ?? "")), call);

        /// <summary>
        /// Asks the device for its channels again (<see cref="LogAndStreamProtocol.Inquire"/>, C ABI
        /// 27); completes with the inquiry reply it gave (<see cref="LogAndStreamProtocol.InquiryResponse"/>)
        /// once READY again, with <see cref="Channels"/> as it gives them. Fails with the result's
        /// message if it did not finish.
        /// </summary>
        public Task<byte[]> InquireAsync() =>
            ReadAgain(() => _protocol.Inquire(), 0x01, StepMs, "the inquiry", () => _protocol.InquiryResponse);

        /// <summary>
        /// Reads the device's whole configuration memory again (<see cref="LogAndStreamProtocol.ReadConfiguration"/>,
        /// C ABI 34) and replaces the held copy. Completes with the library's result.
        /// </summary>
        public Task<CommandResult> ReadConfigurationAsync() =>
            Command(() => _protocol.ReadConfiguration(), "the configuration read");

        /// <summary>
        /// Reads the device's calibration dump again (<see cref="LogAndStreamProtocol.ReadCalibrationDump"/>,
        /// C ABI 27); completes with it once READY again, the calibrations in use taken from it. Fails
        /// with the result's message when no whole dump was read: its length reads more than a dump
        /// holds (an erased calibration memory), the firmware has none, or it did not finish.
        /// </summary>
        public Task<byte[]> ReadCalibrationDumpAsync() =>
            ReadAgain(() => _protocol.ReadCalibrationDump(), 0x9A, StepMs * 2, "the calibration dump read", () => _protocol.CalibrationDump);

        private async Task<byte[]> ReadAgain(Func<Output> call, int opcode, int ms, string what, Func<byte[]?> held)
        {
            var (bytes, message) = await Step(() => Wait<(byte[]? Bytes, string Message)>(ms, what, (e, resolve) =>
            {
                if (e?.Type != EventType.CommandResult || (int)e.Values![1] != opcode) return false;
                resolve((e.Values[0] != 0 ? held() : null, e.Message ?? ""));
                return true;
            }), call).ConfigureAwait(false);
            return bytes ?? throw new ShimmerSessionException(message);
        }

        private Task<CommandResult> Command(Func<Output> call, string what) =>
            Step(() => WaitForEvent(EventType.CommandResult, StepMs, what, e => new CommandResult(e.Values![0] != 0, e.Message ?? "")), call);

        private Task<SdResult> SdCall(Func<Output> call, int ms, string what) =>
            Step(() => WaitForEvent(EventType.SdResult, ms, what, e => SdResult.Of(e)!), call);

        private Task<LoggingResult> LoggingCall(Func<Output> call) =>
            Step(() => WaitForEvent(EventType.LoggingResult, StepMs, "SD logging", e => new LoggingResult(e.Values![0] != 0, e.Message ?? "")), call);

        /// <summary>
        /// Waits for a step's result, armed before the call that starts it, so that no reply can be missed.
        /// A call the library refused fails at once with its reason (<see cref="Refusal"/>), and the
        /// session goes on.
        /// </summary>
        private Task<T> Step<T>(Func<Task<T>> waitFor, Func<Output> call)
        {
            lock (_gate)
            {
                if (_ended != null) return Task.FromException<T>(new ShimmerSessionException(_ended));
                if (_closed) return Task.FromException<T>(new ShimmerSessionException("the session is closed"));
                if (_updating != null) return Task.FromException<T>(new ShimmerSessionException("the Bluetooth module's update is running"));
                _lastWaiter = null;
                var result = waitFor();
                var waiter = _lastWaiter;
                try
                {
                    var output = call();
                    var refused = Refusal(output);
                    if (refused != null && waiter != null && _waiters.Remove(waiter)) waiter.Fail(refused);
                    Apply(output);
                    if (refused != null && waiter == null) return Task.FromException<T>(refused);
                }
                catch (Exception e)
                {
                    if (waiter != null && _waiters.Remove(waiter)) waiter.Fail(e);
                    if (waiter == null) return Task.FromException<T>(e);
                }
                return result;
            }
        }

        /// <summary>One call's output: its writes queued, its events handled, the next tick scheduled.</summary>
        private void Apply(Output output)
        {
            foreach (var w in output.Writes) _writing = WriteAfter(_writing, w);
            foreach (var e in output.Events) OnEvent(e);
            foreach (var w in _waiters.ToList()) if (w.Check(null)) _waiters.Remove(w);
            if (!_closed && _protocol.State == State.Failed) End("the protocol failed");
            Schedule();
        }

        private async Task WriteAfter(Task before, byte[] bytes)
        {
            await before.ConfigureAwait(false);
            try
            {
                await Link.WriteAsync(bytes).ConfigureAwait(false);
            }
            catch (Exception e)
            {
                lock (_gate) End($"a write failed: {e.Message}");
            }
        }

        private void OnEvent(Event e)
        {
            EventReceived?.Invoke(e);
            switch (e.Type)
            {
                case EventType.Sample:
                    Sample?.Invoke(e.Values!);
                    break;
                case EventType.Initialised:
                    Identity = e.Message;
                    break;
                case EventType.Battery:
                    Battery = e.Battery;
                    break;
                case EventType.Status:
                    Status = DeviceStatus.Of(e);
                    break;
                case EventType.EventRecord:
                    EventRecordReceived?.Invoke(EventRecord.Of(e)!);
                    break;
                case EventType.Error:
                case EventType.LinkLost:
                    End(e.Message ?? e.Type.ToString());
                    return;
            }
            foreach (var w in _waiters.ToList()) if (w.Check(e)) _waiters.Remove(w);
        }

        private void Schedule()
        {
            if (_closed || _updating != null) return;
            var deadline = _protocol.NextDeadline;
            if (deadline == null)
            {
                _timer.Change(Timeout.Infinite, Timeout.Infinite);
                return;
            }
            _timer.Change(Math.Max(0, deadline.Value - Library.MonotonicMs()), Timeout.Infinite);
        }

        /// <summary>The session cannot go on: every wait fails, the link closes, and <see cref="Ended"/> hears why.</summary>
        private void End(string reason)
        {
            if (_ended != null || _closed) return;
            _ended = reason;
            FailWaiters(new ShimmerSessionException(reason));
            Ended?.Invoke(reason);
            // An update runs on: it may have dropped the link itself, and reconnects on its own. The link
            // is closed once it has ended.
            if (_updating != null) _closeAfterUpdate = true;
            else _ = Task.Run(CloseAsync);
        }

        private void FailWaiters(Exception error)
        {
            var waiters = _waiters.ToList();
            _waiters.Clear();
            foreach (var w in waiters) w.Fail(error);
        }

        private Task<bool> WaitForState(State state, int ms, string what) =>
            Wait<bool>(ms, what, (e, resolve) =>
            {
                if (e != null || _protocol.State != state) return false;
                resolve(true);
                return true;
            });

        private Task<T> WaitForEvent<T>(EventType type, int ms, string what, Func<Event, T> take) =>
            Wait<T>(ms, what, (e, resolve) =>
            {
                if (e?.Type != type) return false;
                resolve(take(e));
                return true;
            });

        /// <summary>Waits for <paramref name="settle"/> to settle it, failing after <paramref name="ms"/>, or never for null. Called under the lock.</summary>
        private Task<T> Wait<T>(int? ms, string what, Func<Event?, Action<T>, bool> settle)
        {
            var done = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
            var waiter = new Waiter();
            Timer? timeout = null;
            waiter.Check = e => settle(e, value =>
            {
                timeout?.Dispose();
                done.TrySetResult(value);
            });
            waiter.Fail = error =>
            {
                timeout?.Dispose();
                done.TrySetException(error);
            };
            if (ms != null)
            {
                timeout = new Timer(_ =>
                {
                    lock (_gate)
                    {
                        if (!_waiters.Remove(waiter)) return;
                        waiter.Fail(new ShimmerSessionException(
                            $"{what} did not finish within {ms.Value / 1000.0} s (the protocol is {StateName(_closed ? State.Disconnected : _protocol.State)})"));
                    }
                }, null, ms.Value, Timeout.Infinite);
            }
            _waiters.Add(waiter);
            _lastWaiter = waiter;
            return done.Task;
        }

        private static string StateName(State s) => s == State.FactoryTesting ? "FACTORY_TESTING" : s.ToString().ToUpperInvariant();
    }
}
