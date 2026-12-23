// One device in Shimmer Capture: its session (the binding's ShimmerSession over a link), and the
// latest of everything it reported, for the device table, the plot and the files.
//
// The session is the binding's host: this adds only what the app shows and writes. Its events arrive
// on the link's thread; the device keeps what they say behind its own lock, and never calls the
// session while holding it.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Ble;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    public enum Transport { Ble, Classic, Recorded }

    /// <summary>A device to connect: its name, and where to find it.</summary>
    /// <param name="Address">BLE: the device's address; Classic: the serial port; recorded: empty.</param>
    public sealed record Target(string Name, Transport Transport, string Address)
    {
        public string Id => $"{Transport} {Address}";

        public static readonly Target Recorded = new Target("Shimmer3R (recorded)", Transport.Recorded, "");

        /// <summary>The platform's BLE central, where the app has one (Windows); null where it has none.</summary>
        public static IBleCentral? Ble { get; set; }

        /// <summary>Where the recorded sensor's traces are: beside the app.</summary>
        public static string TracesDirectory { get; set; } = Path.Combine(AppContext.BaseDirectory, "Traces");

        /// <summary>
        /// The traces bindings/CAPTURE.md has the recorded sensor answer from, in order: the event markers
        /// and audio view's first, which makes it a Shimmer3R on LogAndStream v1.01.026, then the
        /// binding's list.
        /// </summary>
        public static readonly IReadOnlyList<string> RecordedTraces =
            new[] { "events_and_audio_view" }.Concat(RecordedSensor.CaptureTraces).ToList();

        /// <summary>The recorded sensor, answering from <see cref="RecordedTraces"/>: a device of its own, and its first link.</summary>
        public static RecordedSensor CreateRecorded(string name = "Shimmer3R (recorded)") =>
            new RecordedSensor(RecordedTraces.Select(t => File.ReadAllText(Path.Combine(TracesDirectory, t + ".trace"))), name);

        /// <summary>The recorded device, answering from <see cref="RecordedTraces"/>, which the app keeps across its connections (a link each, <see cref="RecordedDevice.Link"/>).</summary>
        public static RecordedDevice CreateRecordedDevice(string name = "Shimmer3R (recorded)") =>
            new RecordedDevice(RecordedTraces.Select(t => File.ReadAllText(Path.Combine(TracesDirectory, t + ".trace"))), name);

        /// <summary>A link to the device: for the recorded sensor, a device of its own (the app's own is <see cref="CaptureModel"/>'s).</summary>
        public ILink CreateLink() => Transport switch
        {
            Transport.Recorded => CreateRecorded(Name),
            Transport.Classic => new SerialLink(Address, Name),
            _ => Ble == null
                ? throw new NotSupportedException("BLE is in the C# binding on Windows only: use Bluetooth Classic, or the recorded sensor")
                : new BleLink(Ble, Address, Name),
        };
    }

    public sealed class Device
    {
        /// <summary>The app's clock, in seconds: arrival times and the figures' windows.</summary>
        public static double Now() => Library.MonotonicMs() / 1000.0;

        private static double WallMs() => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

        private readonly object _gate = new object();
        private readonly DeviceFigures _f = new DeviceFigures();
        private readonly EventMarkers _markers = new EventMarkers();
        /// <summary>The event markers on the plot, in time order: at most <see cref="Plot.MarkerLimit"/>.</summary>
        private readonly List<PlotMarker> _plotMarkers = new List<PlotMarker>();
        /// <summary>The latest sample of this stream: its raw Timestamp and where it is on the plot; null before the first.</summary>
        private (long Ticks, double Time)? _latest;
        private OpenedFile? _opened;
        private ShimmerSession? _session;
        private ShimmerSession? _warnedFor;
        private ReceptionStats _stats = new ReceptionStats();
        private IReadOnlyList<Channel> _channels = Array.Empty<Channel>();
        private (int? Timestamp, int? Arrival, int? Prr, int? Battery, int? Ticks) _index;
        private SampleRing _ring = new SampleRing(1);
        private Recording? _recording;
        private (long Bytes, long ElapsedMs)? _steadyFrom;
        private Timer? _driftTimer;
        private CancellationTokenSource? _moduleCancel;
        private int _busy;
        private int _clockBusy;
        private bool _disconnecting;
        /// <summary>The handshake finished: from then a link that ends unasked is a drop.</summary>
        private bool _connected;
        /// <summary>What was running when the link was lost, taken before the events that end it.</summary>
        private DropInfo? _drop;
        /// <summary>The Bluetooth module's update is what drops this session's link, or its restart does.</summary>
        private bool _moduleDrops;

        public Device(Target target)
        {
            Target = target;
            _f.Name = target.Name;
            _f.Link = target.Transport.ToString();
        }

        public Target Target { get; }

        /// <summary>Unique to this device's row: a reconnection makes a new device.</summary>
        public Guid Id { get; } = Guid.NewGuid();

        /// <summary>What the device logs, from any thread.</summary>
        public event Action<LogEntry>? Log;

        /// <summary>
        /// The link dropped without the user asking, once the handshake had finished: what was running
        /// then, for an automatic reconnect to put back (bindings/CAPTURE.md). From the link's thread.
        /// </summary>
        public event Action<Device, DropInfo>? Dropped;

        /// <summary>The binding's session; null before Connect.</summary>
        public ShimmerSession? Session { get { lock (_gate) return _session; } }

        // --- Connecting --------------------------------------------------------------------------

        /// <summary>Opens the link and runs the handshake; throws if either fails, the link closed again.</summary>
        public async Task ConnectAsync(ILink? link = null, System.Threading.CancellationToken cancellationToken = default)
        {
            link ??= Target.CreateLink();
            var session = new ShimmerSession(link);
            session.EventReceived += Apply;
            session.Ended += OnEnded;
            lock (_gate)
            {
                _session = session;
                _f.Connecting = true;
                _f.Ended = false;
                _f.LastError = null;
                _f.Link = link.Description;
                _disconnecting = false;
            }
            Say(LogLevel.Info, $"connecting over {link.Description}");
            try
            {
                await session.OpenAsync(cancellationToken).ConfigureAwait(false);
            }
            catch (Exception e)
            {
                lock (_gate)
                {
                    _f.Connecting = false;
                    _f.Ended = true;
                    _f.LastError = e.Message;
                }
                Say(LogLevel.Error, $"did not connect: {e.Message}");
                await session.CloseAsync().ConfigureAwait(false);
                throw;
            }
            lock (_gate)
            {
                _f.Connecting = false;
                _connected = true;
            }
            await ProbeAsync(session).ConfigureAwait(false);
        }

        /// <summary>
        /// Asks once, at READY, whether the firmware records audio, then whether it has the event markers
        /// (bindings/CAPTURE.md): neither changes the device. The configuration taken afterwards has each
        /// one's settings where the device said yes.
        /// </summary>
        private async Task ProbeAsync(ShimmerSession session)
        {
            Interlocked.Increment(ref _busy);
            try
            {
                await session.ProbeAudioAsync().ConfigureAwait(false);
                await session.ProbeEventChannelAsync().ConfigureAwait(false);
            }
            catch (ShimmerSessionException e)
            {
                bool closing;
                lock (_gate)
                {
                    closing = _disconnecting;
                    if (!closing)
                    {
                        _f.Errors++;
                        _f.LastError = e.Message;
                    }
                }
                if (!closing) Say(LogLevel.Error, $"event markers and audio: {e.Message}");
            }
            finally
            {
                Interlocked.Decrement(ref _busy);
            }
        }

        /// <summary>Stops a stream, then closes the session and its link. A module update under way is cancelled first.</summary>
        public async Task DisconnectAsync()
        {
            ShimmerSession? session;
            lock (_gate)
            {
                _disconnecting = true;
                session = _session;
            }
            _moduleCancel?.Cancel();
            if (session != null) await session.CloseAsync().ConfigureAwait(false);
            lock (_gate)
            {
                CloseRecording("disconnected");
                EndDrift("disconnected");
                _f.Ended = true;
                _f.Connecting = false;
                _f.State = State.Disconnected;
            }
            Say(LogLevel.Info, "disconnected");
        }

        // --- Commands ------------------------------------------------------------------------------
        // Each completes when the device has answered. One that cannot finish is logged as an error and
        // counted; the session says why.

        public Task<bool> ReadBatteryAsync() => Run("read battery", s => s.ReadBatteryAsync());

        public Task<bool> ReadStatusAsync() => Run("read status", s => s.ReadStatusAsync());

        public Task<bool> StartStreamingAsync()
        {
            lock (_gate)
            {
                _stats = new ReceptionStats(_f.RateHz, Now());
                _ring.Clear();
                _plotMarkers.Clear();
                _latest = null;
            }
            return Run("start", s => s.StartStreamingAsync());
        }

        public Task<bool> StopStreamingAsync() => Run("stop", s => s.StopStreamingAsync());

        public Task<bool> SetSamplingRateAsync(double hz)
        {
            lock (_gate) _f.ConfigurationResult = $"writing {hz} Hz";
            return Run("write the sampling rate", s => s.SetSamplingRateAsync(hz));
        }

        /// <summary>The device's configuration to edit, from what the handshake read; null before. Nothing reaches the device until <see cref="WriteConfigurationAsync"/>.</summary>
        public Configuration? EditConfiguration() => Ready ? Session?.EditConfiguration() : null;

        /// <summary>The device's calibrations, each sensor and range, as the library last read them.</summary>
        public IReadOnlyList<Calibration> Calibrations() => Session?.Calibrations ?? Array.Empty<Calibration>();

        /// <summary>The configuration the device holds.</summary>
        public byte[] DeviceConfiguration() => Session?.ConfigurationBytes ?? Array.Empty<byte>();

        /// <summary>The device's hardware, firmware and expansion board, from the handshake; null before.</summary>
        public DeviceIdentity? Identity() => Session?.DeviceIdentity;

        /// <summary>What to tell a person about the device's calibrations, from the handshake (the library's); empty before.</summary>
        public IReadOnlyList<CalibrationWarning> CalibrationWarnings() => Session?.CalibrationWarnings ?? Array.Empty<CalibrationWarning>();

        /// <summary>
        /// Writes an edit of the device's configuration: the firmware's own checks made on it first (what
        /// the device would correct when it takes it, so that what is written is what reads back), then
        /// the ExG registers if they changed, which the chips take from their own command, then the
        /// configuration, read back. Where the edit's Audio Recording keeps raw audio and the device's own
        /// configuration does not already, <paramref name="confirmSpeech"/> is asked first, with the
        /// question to put, and nothing is written on a no.
        /// </summary>
        /// <returns>False if nothing was written: the answer was no, or the write could not finish.</returns>
        public async Task<bool> WriteConfigurationAsync(Configuration edit, Func<string, Task<bool>> confirmSpeech)
        {
            var session = Session;
            if (session == null)
            {
                Say(LogLevel.Warning, "write the configuration: not connected");
                return false;
            }
            int corrected;
            byte[] bytes;
            bool asks;
            try
            {
                corrected = session.ApplyFirmwareRules(edit);
                bytes = edit.Bytes;
                using var own = session.EditConfiguration();
                asks = Configure.KeepsRawAudio(edit) && (own == null || !Configure.KeepsRawAudio(own));
            }
            catch (Exception e) when (e is ShimmerLibraryException || e is ObjectDisposedException)
            {
                lock (_gate)
                {
                    _f.Errors++;
                    _f.LastError = e.Message;
                }
                Say(LogLevel.Error, $"write the configuration: {e.Message}");
                return false;
            }
            lock (_gate) _f.FirmwareChecksChanged = corrected;
            Say(LogLevel.Info, $"the firmware's checks changed {corrected} byte(s) of the edit");
            if (asks && !await confirmSpeech(Configure.SpeechQuestion))
            {
                lock (_gate) _f.ConfigurationResult = "not written: its Audio Recording keeps raw audio, and the answer was no";
                Say(LogLevel.Info, "the configuration was not written: its Audio Recording keeps raw audio, and the answer was no");
                return false;
            }
            lock (_gate)
            {
                _f.ConfigurationResult = "writing the configuration";
                // One verdict at a time: this write's read-back, in place of an earlier read's.
                _f.ReadBack = null;
                _f.ConfigurationRead = null;
            }
            ConfigurationResult? result = null;
            var ran = await Run("write the configuration", async s =>
            {
                var held = s.ConfigurationBytes;
                if (bytes.Length >= 30 && held.Length >= 30 && !bytes.Skip(10).Take(20).SequenceEqual(held.Skip(10).Take(20)))
                {
                    var exg = await s.WriteExgRegistersAsync(bytes.Skip(10).Take(20).ToArray()).ConfigureAwait(false);
                    if (!exg.Complete) return exg;
                }
                return result = await s.WriteConfigurationAsync(bytes).ConfigureAwait(false);
            }).ConfigureAwait(false);
            // The write read the configuration back, as the handshake reads it: what it holds now
            // against what was written, apart from the bytes the firmware rewrites.
            if (ran && result is { Complete: true })
            {
                var verdict = Configure.ReadBackVerdict(bytes, session.ConfigurationBytes, session.ConfigRewrittenRanges);
                lock (_gate) _f.ReadBack = verdict;
                Say(verdict.Tone == Tone.Ok ? LogLevel.Info : LogLevel.Error, verdict.Text);
            }
            return ran;
        }

        /// <summary>
        /// Read from device: reads the configuration again from the sensor, which replaces the copy the
        /// library holds, and says which bytes differ from the copy held before. Nothing is written.
        /// Null, logged, if the read could not finish.
        /// </summary>
        public async Task<Verdict?> ReadConfigurationAsync()
        {
            var session = Session;
            var held = session?.ConfigurationBytes ?? Array.Empty<byte>();
            CommandResult? result = null;
            if (!await Run("read the configuration", async s => result = await s.ReadConfigurationAsync().ConfigureAwait(false)).ConfigureAwait(false)
                || session == null || result == null)
                return null;
            if (!result.Complete)
            {
                Say(LogLevel.Warning, $"read the configuration: {result.Message}");
                return null;
            }
            var verdict = Configure.ReadVerdict(held, session.ConfigurationBytes);
            lock (_gate)
            {
                _f.ConfigurationRead = verdict;
                _f.ReadBack = null;
                _f.RateHz = session.SamplingRate;
            }
            Say(verdict.Tone == Tone.Ok ? LogLevel.Info : LogLevel.Warning, verdict.Text);
            return verdict;
        }

        /// <summary><c>Shimmer3R_2F31_config_20261103_142501.bin</c>: the name Save .bin gives this device's configuration image.</summary>
        public string ConfigurationImageName(DateTimeOffset? at = null)
        {
            lock (_gate) return Files.ConfigurationImageName(Platform(), _f.MacAddress, at ?? DateTimeOffset.Now);
        }

        /// <summary>Save .bin: writes a configuration's bytes, the edit's as it stands, to <paramref name="path"/>.</summary>
        public void SaveConfigurationImage(string path, byte[] image)
        {
            File.WriteAllBytes(path, image);
            Say(LogLevel.Info, $"saved the configuration image, {image.Length} bytes, to {Path.GetFileName(path)}");
        }

        /// <summary>
        /// Load .bin: a configuration image from this host, to edit in place of the edit; nothing reaches
        /// the device until <see cref="WriteConfigurationAsync"/>. A file of another length than the
        /// device's configuration is refused, saying so.
        /// </summary>
        /// <exception cref="InvalidOperationException">Not connected, or the file is not a configuration image for this sensor.</exception>
        public Configuration LoadConfigurationImage(string path)
        {
            var identity = Identity();
            var held = DeviceConfiguration();
            if (identity == null || held.Length == 0) throw new InvalidOperationException("not connected");
            var problem = Configure.ImageProblem(new FileInfo(path).Length, held.Length);
            if (problem != null)
            {
                Say(LogLevel.Warning, $"{Path.GetFileName(path)} not loaded: {problem}");
                throw new InvalidOperationException(problem);
            }
            var bytes = File.ReadAllBytes(path);
            Configuration loaded;
            try { loaded = new Configuration(bytes, identity); }
            catch (ArgumentException e) { throw new InvalidOperationException(e.Message, e); }
            // As the device's own edit has them: the settings of what the probes found.
            bool? markers, audio;
            lock (_gate) { markers = _f.EventChannel; audio = _f.Audio; }
            if (markers == true) loaded.SetEventChannel(true);
            if (audio == true) loaded.SetAudio(true);
            Say(LogLevel.Info, $"loaded the configuration image {Path.GetFileName(path)} in place of the edit: " +
                $"{Configure.ChangedBytes(bytes, held)} byte(s) differ from the device's; nothing is written until Write");
            return loaded;
        }

        /// <summary>The platform in a file's name: Shimmer3R or Shimmer3, from the handshake's summary. Under the lock.</summary>
        private string Platform() => (_f.Hardware ?? "").StartsWith("Shimmer3R", StringComparison.Ordinal) ? "Shimmer3R" : "Shimmer3";

        /// <summary>Writes one sensor's calibration at one range, as the Java driver writes one; read back.</summary>
        public Task<bool> WriteCalibrationAsync(Calibration c, CalibrationValues values)
        {
            lock (_gate) _f.ConfigurationResult = "writing the calibration";
            return Run("write the calibration",
                s => s.WriteCalibrationAsync((uint)c.SensorId, (uint)c.Range, values.Offset, values.Sensitivity, values.Alignment));
        }

        public Task<bool> DataRateTestAsync(int seconds)
        {
            lock (_gate)
            {
                _f.DataRate = "starting";
                _f.DataRateMessage = null;
                _f.DataRateSteadyKiBs = null;
                _steadyFrom = null;
            }
            return Run("data-rate test", s => s.DataRateTestAsync((uint)(seconds * 1000)));
        }

        /// <summary>The firmware's factory self-test with one of its suites. The device answers nothing else until its report ends.</summary>
        public Task<bool> FactoryTestAsync(int suite)
        {
            Say(LogLevel.Info, $"factory test: {Text.FactoryTestSuites[suite]}; the device answers nothing else until it ends");
            return Run("factory test", s => s.FactoryTestAsync((uint)suite));
        }

        /// <summary>Saves the last factory test's report as a text file in <paramref name="folder"/>; its path.</summary>
        public string SaveFactoryReport(string folder)
        {
            FactoryTestResult? r;
            DateTimeOffset? at;
            lock (_gate) { r = _f.FactoryTest; at = _f.FactoryTestAt; }
            if (r == null || at == null) throw new InvalidOperationException("no factory test has run");
            Directory.CreateDirectory(folder);
            var path = Path.Combine(folder, Files.DeviceFileName("shimmer-factory-test", Target.Name, at.Value, "txt"));
            File.WriteAllText(path, r.Report);
            Say(LogLevel.Info, $"saved the factory test's report to {Path.GetFileName(path)}");
            return path;
        }

        /// <summary>Tells the device to log to its SD card (its clock set first, unless it logs already), then reads the status, which alone says whether it logs.</summary>
        public async Task<bool> StartLoggingAsync() =>
            await Run("start logging", s => s.StartLoggingAsync()).ConfigureAwait(false) && await ReadStatusAsync().ConfigureAwait(false);

        /// <summary>Tells the device to stop logging to its SD card, then reads the status.</summary>
        public async Task<bool> StopLoggingAsync() =>
            await Run("stop logging", s => s.StopLoggingAsync()).ConfigureAwait(false) && await ReadStatusAsync().ConfigureAwait(false);

        /// <summary>Has the device rewrite its SD card's configuration file, if its configuration changed since.</summary>
        public Task<bool> UpdateSdLogConfigAsync() => Run("update the SD configuration file", s => s.UpdateSdLogConfigAsync());

        /// <summary>Reads the device's clock (in the figures), with this host's at the middle of the round trip.</summary>
        public Task<bool> ReadClockAsync() => ReadClock(false);

        /// <summary>Sets the device's clock from this host's, then reads it back.</summary>
        public async Task<bool> SetClockAsync()
        {
            if (!await Run("set the clock", s => s.SetRealTimeClockAsync()).ConfigureAwait(false)) return false;
            Say(LogLevel.Info, "the clock set from this computer's");
            return await ReadClock(false).ConfigureAwait(false);
        }

        /// <summary>Flips the firmware's red-LED override, then reads the status, which says whether it is on.</summary>
        public async Task<bool> ToggleLedAsync() =>
            await Run("toggle the red LED", s => s.ToggleLedAsync()).ConfigureAwait(false) && await ReadStatusAsync().ConfigureAwait(false);

        /// <summary>Reads the Bluetooth module's own version text (in the figures, with the library's label for it).</summary>
        public Task<bool> ReadBluetoothModuleAsync() => Run("read the Bluetooth module", s => s.ReadBluetoothModuleVersionAsync());

        // --- Event markers and audio recording (bindings/CAPTURE.md) -----------------------------------

        /// <summary>
        /// Turns the event markers on or off on this connection. On, the device sends every button and TTL
        /// record, in any state, the inputs' state first, until they are turned off or the link drops.
        /// </summary>
        public Task<bool> SetEventStreamAsync(bool on) => Run(on ? "event markers on" : "event markers off", s => s.SetEventStreamAsync(on));

        /// <summary>Reads the event channel's status (in the figures, in the library's words).</summary>
        public Task<bool> ReadEventStatusAsync() => Run("read event status", s => s.ReadEventChannelStatusAsync());

        /// <summary>Reads the audio recorder's status (in the figures, in the library's words).</summary>
        public Task<bool> ReadAudioStatusAsync() => Run("read audio status", s => s.ReadAudioStatusAsync());

        /// <summary>The event markers listed, the newest first: at most the last <see cref="EventMarkers.Limit"/>.</summary>
        public IReadOnlyList<Marker> Markers() { lock (_gate) return _markers.NewestFirst(); }

        /// <summary>Empties the list of event markers, and the count of records the link lost.</summary>
        public void ClearMarkers() { lock (_gate) _markers.Clear(); }

        /// <summary>The event file the list shows, by its name; null for the live records.</summary>
        public string? MarkersFile() { lock (_gate) return _markers.File; }

        /// <summary>
        /// Saves every event marker in the list since it was last emptied as CSV in <paramref name="folder"/>,
        /// named for the list's source and the time in UTC; its path.
        /// </summary>
        public string SaveMarkers(string folder, DateTimeOffset? at = null)
        {
            string csv, name;
            int rows;
            lock (_gate)
            {
                if (_markers.All.Count == 0) throw new InvalidOperationException("no event markers listed");
                csv = _markers.Csv();
                rows = _markers.All.Count;
                name = Files.EventsCsvName(_markers.Source, at ?? DateTimeOffset.UtcNow);
            }
            Directory.CreateDirectory(folder);
            var path = Path.Combine(folder, name);
            File.WriteAllText(path, csv);
            Say(LogLevel.Info, $"saved {rows} event marker(s) to {name}");
            return path;
        }

        /// <summary>
        /// Opens a file from this host, read by the library by its kind (bindings/CAPTURE.md): an event
        /// file's records replace the list of event markers; a WAV's or a fingerprint file's header is
        /// shown. A file the library refuses leaves the list as it was.
        /// </summary>
        public OpenedFile OpenFile(string path)
        {
            var opened = OpenedFile.Read(path);
            lock (_gate)
            {
                _opened = opened;
                if (opened.Records != null && opened.Kind == CompanionFile.Events) _markers.Load(opened.Name, opened.Records);
            }
            Say(opened.Records == null ? LogLevel.Warning : LogLevel.Info,
                opened.Records == null ? $"{opened.Name} not read: {opened.Refusal}" :
                opened.Kind == CompanionFile.Events ? $"event file {opened.Name}: {opened.Records.Records.Count} records listed" : $"read {opened.Name}");
            return opened;
        }

        /// <summary>The file last opened from this host; null before one.</summary>
        public OpenedFile? Opened() { lock (_gate) return _opened; }

        /// <summary>The event markers on the plot within its last <paramref name="seconds"/>, x seconds from the window's start, as <see cref="PlotData"/> has it.</summary>
        public IReadOnlyList<PlotMarker> PlotMarkers(double seconds)
        {
            lock (_gate)
            {
                var samples = _ring.Recent(seconds, 1);
                if (samples.Count == 0) return Array.Empty<PlotMarker>();
                var t0 = samples[0].Time;
                return _plotMarkers.Where(m => m.Time >= t0 && m.Time - t0 <= seconds).Select(m => m with { Time = m.Time - t0 }).ToList();
            }
        }

        /// <summary>Reads the device's clock every <paramref name="seconds"/> while it is READY and nothing else runs, and fits its drift; a new measurement each time.</summary>
        public void StartDrift(double seconds)
        {
            lock (_gate)
            {
                _driftTimer?.Dispose();
                _f.Drift = new ClockDrift();
                _f.MeasuringDrift = true;
                _driftTimer = new Timer(_ =>
                {
                    bool due;
                    lock (_gate) due = _f.MeasuringDrift && _f.Ready && _busy == 0 && _clockBusy == 0;
                    if (due) _ = ReadClock(true);
                }, null, 0, (int)(seconds * 1000));
            }
            Say(LogLevel.Info, $"clock drift: measuring every {seconds} s");
        }

        public void StopDrift()
        {
            lock (_gate) EndDrift("stopped");
        }

        /// <summary>Saves the clock drift's samples as CSV in <paramref name="folder"/>; its path.</summary>
        public string SaveDrift(string folder)
        {
            ClockDrift? drift;
            lock (_gate) drift = _f.Drift?.Copy();
            if (drift == null || drift.Samples.Count == 0) throw new InvalidOperationException("no clock drift measured");
            Directory.CreateDirectory(folder);
            var path = Path.Combine(folder, Files.DeviceFileName("shimmer-clock-drift", Target.Name, drift.StartedAt, "csv"));
            File.WriteAllText(path, drift.Csv());
            Say(LogLevel.Info, $"saved {drift.Samples.Count} clock-drift samples to {Path.GetFileName(path)}");
            return path;
        }

        /// <summary>Records the stream to a new CSV file in <paramref name="folder"/>, until it is stopped or the stream ends.</summary>
        public void StartRecording(string folder)
        {
            string name;
            lock (_gate)
            {
                if (!_f.Streaming || _channels.Count == 0) throw new InvalidOperationException("not streaming");
                _recording?.Dispose();
                _recording = new Recording(folder, Platform(), _f.MacAddress, _channels);
                _f.Recording = _recording.Path;
                _f.RecordedRows = 0;
                name = Path.GetFileName(_recording.Path);
            }
            Say(LogLevel.Info, $"recording to {name}");
        }

        public void StopRecording()
        {
            lock (_gate) CloseRecording("stopped");
        }

        // --- The Bluetooth module's update (bindings/CAPTURE.md, bindings/HOST.md) ---------------------

        /// <summary>Why this device's module cannot be updated now; null if it can.</summary>
        public string? ModuleUpdateBlocked()
        {
            var s = Session;
            lock (_gate)
            {
                if (s == null || !_f.Ready) return "not connected";
                if (_f.UpdatingModule) return "the Bluetooth module's update is running";
            }
            if (s.Link.ModuleUpdate() == null) return "only over BLE";
            // The library's reason, which says so where a firmware update would mend it.
            return s.If820Unsupported is { } why ? Text.ModuleRefusalLine(why, s.If820UnsupportedReason) : null;
        }

        /// <summary>
        /// Updates the Bluetooth module with <paramref name="image"/> over the link's update channel; the
        /// result, complete or not. Throws if refused before anything is sent. Once the update has dropped
        /// the link, or the module has taken the image (it restarts), the session has ended: connect again.
        /// </summary>
        public async Task<ModuleUpdateResult> UpdateModuleAsync(byte[] image)
        {
            var s = Session ?? throw new InvalidOperationException("not connected");
            var cancel = new CancellationTokenSource();
            lock (_gate)
            {
                _moduleCancel = cancel;
                _moduleDrops = true;
                _f.UpdatingModule = true;
                _f.ModuleSent = 0;
                _f.ModuleTotal = image.Length;
                _f.ModuleStatus = null;
            }
            Say(LogLevel.Info, $"updating the Bluetooth module with {image.Length} bytes");
            try
            {
                var r = await s.UpdateModuleAsync(image, new ModuleUpdateOptions
                {
                    OnProgress = (sent, total) => { lock (_gate) { _f.ModuleSent = sent; _f.ModuleTotal = total; } },
                    OnStatus = text => { lock (_gate) _f.ModuleStatus = text; Say(LogLevel.Info, text); },
                }, cancel.Token).ConfigureAwait(false);
                lock (_gate)
                {
                    _f.ModuleResult = r;
                    _f.ModuleStatus = r.Message;
                }
                Say(r.Complete ? LogLevel.Info : LogLevel.Warning, $"the module's update: {r.Message}");
                // An update that left the module as it was and the session running drops nothing.
                if (!r.Complete && s.EndReason == null) lock (_gate) _moduleDrops = false;
                return r;
            }
            catch (Exception)
            {
                // Refused before anything was sent.
                lock (_gate) _moduleDrops = false;
                throw;
            }
            finally
            {
                lock (_gate)
                {
                    _f.UpdatingModule = false;
                    _moduleCancel = null;
                }
            }
        }

        /// <summary>Cancels the module's update: before VERIFY the module keeps its firmware; after, it runs on.</summary>
        public void CancelModuleUpdate() => _moduleCancel?.Cancel();

        // --- What the window reads -----------------------------------------------------------------

        public bool Ready { get { lock (_gate) return _f.Ready; } }

        public DeviceFigures Figures()
        {
            lock (_gate)
            {
                var o = _f.Copy();
                o.Samples = _stats.Samples;
                o.Missing = _stats.Missing;
                o.Reception = _stats.Reception;
                o.DelayMs = _stats.DelayMs;
                o.WorstDelayMs = _stats.WorstDelayMs;
                o.SinceLastMs = _stats.LastReceived == null ? (double?)null : (Now() - _stats.LastReceived.Value) * 1000;
                o.Stalled = _f.Streaming && (o.SinceLastMs ?? 0) > 1000;
                o.RecordedRows = _recording?.Rows ?? _f.RecordedRows;
                o.RecordingNow = _recording != null;
                o.Drift = _f.Drift?.Copy();
                o.Busy = _busy > 0;
                o.Markers = _markers.Count;
                o.MarkersLost = _markers.Lost;
                return o;
            }
        }

        /// <summary>Ends the reception window, a point a second for the Reception chart; also sets Rx /s.</summary>
        public ReceptionPoint EndWindow(double at)
        {
            lock (_gate)
            {
                var point = _stats.EndWindow(Now(), at);
                _f.RxPerSecond = point.Rate;
                return point;
            }
        }

        /// <summary>The plot's panels over the last <paramref name="seconds"/>, calibrated or raw values.</summary>
        public IReadOnlyList<PanelData> PlotData(double seconds, bool raw, int pointsPerLine = 1500)
        {
            lock (_gate)
            {
                var samples = _ring.Recent(seconds, pointsPerLine);
                if (samples.Count == 0) return Array.Empty<PanelData>();
                var t0 = samples[0].Time;
                var panels = new Dictionary<PlotPanel, List<PlotLine>>();
                for (var i = 0; i < _channels.Count; i++)
                {
                    var c = _channels[i];
                    if ((c.Format == Format.Raw) != raw) continue;
                    var panel = Plot.PanelFor(c.Name);
                    if (panel == null) continue;
                    if (!panels.TryGetValue(panel.Value, out var lines)) panels[panel.Value] = lines = new List<PlotLine>();
                    var index = i;
                    lines.Add(new PlotLine(c.Name, c.Units, samples.Select(s => (s.Time - t0, s.Values[index])).ToList()));
                }
                return panels.OrderBy(kv => kv.Key).Select(kv => new PanelData(kv.Key, kv.Value)).ToList();
            }
        }

        /// <summary>Empties the plot: its samples and its event markers.</summary>
        public void ClearPlot()
        {
            lock (_gate)
            {
                _ring.Clear();
                _plotMarkers.Clear();
            }
        }

        /// <summary>Logs a line as this device's: for what the window does with it (the SD card's files, the names).</summary>
        public void Note(LogLevel level, string text) => Say(level, text);

        /// <summary>Waits until <paramref name="condition"/> holds of the figures, or <paramref name="seconds"/> pass; whether it held.</summary>
        public async Task<bool> WaitAsync(double seconds, Func<DeviceFigures, bool> condition)
        {
            var end = Now() + seconds;
            while (Now() < end)
            {
                if (condition(Figures())) return true;
                await Task.Delay(20).ConfigureAwait(false);
            }
            return condition(Figures());
        }

        // --- Internals -----------------------------------------------------------------------------

        /// <summary>A command on the session: false, logged and counted, if it could not finish.</summary>
        private async Task<bool> Run<T>(string what, Func<ShimmerSession, Task<T>> body)
        {
            var s = Session;
            if (s == null)
            {
                Say(LogLevel.Warning, $"{what}: not connected");
                return false;
            }
            Interlocked.Increment(ref _busy);
            try
            {
                await body(s).ConfigureAwait(false);
                return true;
            }
            catch (Exception e) when (e is ShimmerSessionException || e is ShimmerLibraryException || e is ArgumentException)
            {
                lock (_gate)
                {
                    _f.Errors++;
                    _f.LastError = e.Message;
                }
                Say(LogLevel.Error, $"{what}: {e.Message}");
                return false;
            }
            finally
            {
                Interlocked.Decrement(ref _busy);
            }
        }

        private Task<bool> Run(string what, Func<ShimmerSession, Task> body) =>
            Run(what, async s => { await body(s).ConfigureAwait(false); return true; });

        private async Task<bool> ReadClock(bool forDrift)
        {
            if (Interlocked.Exchange(ref _clockBusy, 1) == 1) return false;
            try
            {
                var s = Session;
                if (s == null) return false;
                var sent = WallMs();
                long deviceMs;
                try
                {
                    deviceMs = await s.ReadRealTimeClockAsync().ConfigureAwait(false);
                }
                catch (ShimmerSessionException e)
                {
                    lock (_gate) { _f.Errors++; _f.LastError = e.Message; }
                    Say(LogLevel.Error, $"read the clock: {e.Message}");
                    return false;
                }
                var back = WallMs();
                var reading = new ClockReading(deviceMs, sent, back);
                string? said = null;
                lock (_gate)
                {
                    _f.Clock = reading;
                    if (forDrift && _f.MeasuringDrift && _f.Drift != null)
                    {
                        var step = _f.Drift.Add(reading, back - Library.MonotonicMs());
                        if (step != null) said = $"this computer's clock stepped by {ClockDrift.Difference(step.Value)}: the drift's fit starts again";
                    }
                }
                if (said != null) Say(LogLevel.Warning, said);
                if (!forDrift)
                    Say(LogLevel.Info, $"the clock: {ClockDrift.Difference(reading.OffsetMs)} from this computer's (round trip {Text.Number(reading.RoundTripMs, 0)} ms)");
                return true;
            }
            finally
            {
                Interlocked.Exchange(ref _clockBusy, 0);
            }
        }

        private void OnEnded(string why)
        {
            DropInfo? drop = null;
            lock (_gate)
            {
                if (_disconnecting) return;
                // A connect that never finished has no session to come back to: it is not a drop.
                if (_connected) drop = (_drop ?? Before(why)) with { Reason = why, ModuleUpdate = _moduleDrops };
                _f.Ended = true;
                CloseRecording("the link was lost");
                EndDrift("the session ended");
            }
            Say(LogLevel.Warning, $"the session ended: {why}");
            if (drop != null) Dropped?.Invoke(this, drop);
        }

        /// <summary>What is running now, for a drop: under the lock, before the state leaves STREAMING and the recording closes.</summary>
        private DropInfo Before(string reason) =>
            new DropInfo(reason, _f.State == State.Streaming, _f.Status?.SdLogging == true, _recording != null, _moduleDrops);

        /// <summary>Every event the session reports, on the link's thread, the session's lock held.</summary>
        private void Apply(Event e)
        {
            var logs = new List<(LogLevel, string)>();
            lock (_gate)
            {
                var s = _session;
                switch (e.Type)
                {
                    case EventType.StateChanged:
                        var was = _f.State;
                        // A link lost: what was running, before the state and the recording say otherwise.
                        if (!_disconnecting && _drop == null && (e.State == State.Disconnected || e.State == State.Failed)) _drop = Before(e.Message ?? "the link was lost");
                        _f.State = e.State;
                        if (was == State.Streaming && e.State != State.Streaming) CloseRecording("the stream stopped");
                        break;
                    case EventType.Initialised:
                        if (s == null) break;
                        _f.Hardware = e.Message;
                        _f.RateHz = s.SamplingRate;
                        _channels = s.Channels;
                        int? Calibrated(string name) { try { return s.ChannelIndex(name); } catch (KeyNotFoundException) { return null; } }
                        _index = (Calibrated("Timestamp"), Calibrated("System_Timestamp"), Calibrated("Packet_Reception_Rate_Trial"), Calibrated("Batt_Percentage"),
                            Files.RecordingColumns(_channels).Ticks);
                        _ring = new SampleRing((int)Math.Min(65536, (double.IsNaN(_f.RateHz) ? 128 : _f.RateHz) * 31));
                        _f.MacAddress = s.MacAddress;
                        logs.Add((LogLevel.Info, e.Message ?? ""));
                        // The library's calibration warning, once per connection; the values stay as stored.
                        if (!ReferenceEquals(_warnedFor, s) && Configure.StaleWarning(s.CalibrationWarnings) is { } stale)
                        {
                            _warnedFor = s;
                            logs.Add((LogLevel.Warning, stale.Message));
                        }
                        break;
                    case EventType.Sample:
                    {
                        var v = e.Values!;
                        double Value(int? i) => i == null ? double.NaN : v[i.Value];
                        _stats.Sample(Value(_index.Timestamp), Value(_index.Arrival), Now());
                        if (_index.Prr != null) _f.Prr = v[_index.Prr.Value];
                        if (_index.Battery != null) _f.Battery = v[_index.Battery.Value];
                        _recording?.Append(v, WallMs());
                        // Plotted on the device's own clock, which is monotonic; arrival times step back
                        // within a chunk of the link.
                        var deviceMs = Value(_index.Timestamp);
                        var time = double.IsNaN(deviceMs) ? Now() : deviceMs / 1000;
                        _ring.Append(time, v);
                        var ticks = Value(_index.Ticks);
                        if (!double.IsNaN(ticks)) _latest = ((long)ticks, time);
                        break;
                    }
                    case EventType.Error:
                        _f.Errors++;
                        _f.LastError = e.Message;
                        logs.Add((LogLevel.Error, e.Message ?? ""));
                        break;
                    case EventType.Discarded:
                        logs.Add((LogLevel.Warning, e.Message ?? ""));
                        break;
                    case EventType.LinkLost:
                        if (!_disconnecting) _f.LinkLost++;
                        if (!_disconnecting && _drop == null) _drop = Before(e.Message ?? "the link was lost");
                        logs.Add((LogLevel.Warning, $"the link was lost: {e.Message}"));
                        break;
                    case EventType.DataRateProgress:
                    case EventType.DataRateResult:
                    {
                        var r = DataRate.Of(e)!;
                        if (_steadyFrom == null && r.ElapsedMs >= 1000) _steadyFrom = (r.Bytes, r.ElapsedMs);
                        var figures = Text.Number(r.KibPerS, 2) + " KiB/s";
                        if (r.MissingPackets > 0 || r.DroppedBytes > 0) figures += $", {r.MissingPackets} missing, {r.DroppedBytes} B dropped";
                        if (e.Type == EventType.DataRateResult)
                        {
                            _f.DataRate = figures;
                            _f.DataRateMessage = e.Message;
                            if (_steadyFrom is { } from && r.ElapsedMs > from.ElapsedMs)
                                _f.DataRateSteadyKiBs = (double)(r.Bytes - from.Bytes) / (r.ElapsedMs - from.ElapsedMs) * 1000 / 1024;
                            logs.Add((r.Complete && r.MissingPackets == 0 && r.DroppedBytes == 0 ? LogLevel.Info : LogLevel.Warning,
                                $"data-rate test: {e.Message ?? figures}"));
                        }
                        else
                        {
                            _f.DataRate = figures + " ...";
                        }
                        break;
                    }
                    case EventType.ConfigurationResult:
                    {
                        var complete = e.Values![0] == 1;
                        _f.ConfigurationResult = e.Message;
                        _f.ConfigurationComplete = complete;
                        if (s != null) _f.RateHz = s.SamplingRate;
                        _f.ConfigurationWrites++;
                        logs.Add((complete ? LogLevel.Info : LogLevel.Warning, e.Message ?? "a configuration write ended"));
                        break;
                    }
                    case EventType.Battery:
                        _f.BatteryDetail = e.Battery;
                        if (double.IsNaN(_f.Battery) || _index.Battery == null) _f.Battery = e.Battery!.Percent;
                        logs.Add((LogLevel.Info, $"battery: {e.Message}"));
                        break;
                    case EventType.Status:
                        _f.Status = DeviceStatus.Of(e);
                        _f.StatusText = e.Message;
                        logs.Add((LogLevel.Info, $"status: {e.Message}"));
                        break;
                    case EventType.FactoryTestResult:
                    {
                        var r = FactoryTestResult.Of(e)!;
                        _f.FactoryTest = r;
                        _f.FactoryTestAt = DateTimeOffset.Now;
                        var passed = r.Outcome == FactoryTestOutcome.Complete && r.Verdict != FactoryTestVerdict.Fail;
                        logs.Add((passed ? LogLevel.Info : r.Outcome == FactoryTestOutcome.Refused ? LogLevel.Warning : LogLevel.Error,
                            $"factory test, {Text.FactoryTestSummary(r)}"));
                        break;
                    }
                    case EventType.CommandResult:
                    {
                        var complete = e.Values![0] == 1;
                        var level = complete ? LogLevel.Info : LogLevel.Warning;
                        switch ((int)e.Values[1])
                        {
                            case 0xA1:
                                if (complete)
                                {
                                    // Shown by the library's label; the log has the module's own text after it.
                                    var text = (e.Message ?? "").Trim();
                                    var label = s != null ? s.BluetoothModuleLabel(text) : text.Length == 0 ? null : text;
                                    _f.BluetoothModule = text;
                                    _f.BluetoothModuleLabel = Text.BluetoothModuleShown(label);
                                    logs.Add((level, Text.BluetoothModuleLogLine(label, text)));
                                }
                                else
                                {
                                    logs.Add((level, "Bluetooth module: " + e.Message));
                                }
                                break;
                            default:
                                logs.Add((level, e.Message ?? "a command ended"));
                                break;
                        }
                        break;
                    }
                    case EventType.LoggingResult:
                        logs.Add((e.Values![0] == 1 ? LogLevel.Info : LogLevel.Warning, e.Message ?? "SD logging"));
                        break;
                    case EventType.SdResult:
                    {
                        var r = SdResult.Of(e)!;
                        // A listing says itself in the view; each other result is logged.
                        if (r.Command != (int)SdCommand.ListDirectory || !r.Complete) logs.Add((r.Complete ? LogLevel.Info : LogLevel.Warning, r.Message));
                        break;
                    }
                    case EventType.NamesResult:
                        logs.Add((NamesResult.Of(e)!.Complete ? LogLevel.Info : LogLevel.Warning, e.Message ?? "names"));
                        break;
                    case EventType.AudioSupport:
                    {
                        var supported = AudioSupport.Of(e)!.Supported;
                        // What the device has decides its settings: a window takes the configuration afresh.
                        if (supported != _f.Audio) _f.Probes++;
                        _f.Audio = supported;
                        logs.Add((LogLevel.Info, e.Message ?? "audio recording"));
                        break;
                    }
                    case EventType.EventStreamResult:
                    {
                        var r = EventStreamResult.Of(e)!;
                        var has = s?.EventChannel;
                        if (has != _f.EventChannel) _f.Probes++;
                        _f.EventChannel = has;
                        _f.EventStreamResult = r.Message;
                        if (r.Complete)
                        {
                            _f.EventStream = r.Enabled;
                            // The link's sequence numbers start again at each opt-in.
                            if (r.Enabled) _markers.Opened();
                        }
                        logs.Add((r.Complete ? LogLevel.Info : LogLevel.Warning, r.Message));
                        break;
                    }
                    case EventType.EventRecord:
                    {
                        // Listed in the view, not logged: a TTL input can send many.
                        var r = EventRecord.Of(e)!;
                        _markers.Add(r);
                        // On the plot, an edge or a loss of edges while streaming, placed by its distance
                        // from the latest sample; none before the stream's first sample.
                        if (_f.Streaming && _latest is { } latest && Plot.Drawn(r.Kind))
                        {
                            var at = Plot.MarkerSeconds(r.Ticks, latest.Ticks, latest.Time);
                            var i = _plotMarkers.Count;
                            while (i > 0 && _plotMarkers[i - 1].Time > at) i--;
                            _plotMarkers.Insert(i, new PlotMarker(at, r.Description, r.Channel));
                            if (_plotMarkers.Count > Plot.MarkerLimit) _plotMarkers.RemoveRange(0, _plotMarkers.Count - Plot.MarkerLimit);
                        }
                        break;
                    }
                    case EventType.EventChannelStatus:
                    {
                        var channels = EventChannelStatus.Of(e)!;
                        _f.EventStatus = channels.Summary;
                        logs.Add((LogLevel.Info, $"event status: {channels.Summary}"));
                        break;
                    }
                    case EventType.AudioStatus:
                    {
                        var audio = AudioStatus.Of(e)!;
                        _f.AudioStatus = audio.Summary;
                        logs.Add((LogLevel.Info, $"audio status: {audio.Summary}"));
                        break;
                    }
                }
            }
            foreach (var (level, text) in logs) Say(level, text);
        }

        private void EndDrift(string why)
        {
            if (!_f.MeasuringDrift) return;
            _driftTimer?.Dispose();
            _driftTimer = null;
            _f.MeasuringDrift = false;
            var n = _f.Drift?.Samples.Count ?? 0;
            Task.Run(() => Say(LogLevel.Info, $"clock drift: {why} after {n} samples"));
        }

        private void CloseRecording(string why)
        {
            var r = _recording;
            if (r == null) return;
            r.Dispose();
            _f.RecordedRows = r.Rows;
            _recording = null;
            Task.Run(() => Say(LogLevel.Info, $"saved {r.Rows} samples to {Path.GetFileName(r.Path)} ({why})"));
        }

        private void Say(LogLevel level, string text) => Log?.Invoke(new LogEntry(DateTimeOffset.Now, Target.Name, level, text));
    }
}
