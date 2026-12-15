// Shimmer Capture's state and commands (bindings/CAPTURE.md), with no UI: the devices found and
// connected, their figures, the Reception chart's points and the event log. The window shows it and
// sends it commands; the no-hardware check drives a device the same way.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Ble;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    public sealed class CaptureModel
    {
        public static readonly double[] SamplingRates = { 51.2, 102.4, 128, 204.8, 256, 512, 1024 };
        public static readonly int[] DataRateSeconds = { 5, 10, 30 };
        /// <summary>How often the clock drift reads the device's clock.</summary>
        public static readonly double[] DriftSeconds = { 1, 10, 30, 60 };
        /// <summary>The Reception chart's length: ten minutes at a point a second.</summary>
        public const int ReceptionPoints = 600;
        public const int LogLimit = 5000;

        private readonly object _gate = new object();
        private readonly List<Device> _devices = new List<Device>();
        private readonly List<LogEntry> _log = new List<LogEntry>();
        private readonly Dictionary<Guid, List<ReceptionPoint>> _reception = new Dictionary<Guid, List<ReceptionPoint>>();
        private readonly Dictionary<string, SdCard> _sdCards = new Dictionary<string, SdCard>();
        private List<Target> _found = new List<Target> { Target.Recorded };
        private readonly double _epoch = Device.Now();
        /// <summary>The recorded sensor: one device across the app's connections to it, made at the first.</summary>
        private RecordedDevice? _recorded;
        /// <summary>The reconnects under way, by the device's id in the list.</summary>
        private readonly Dictionary<string, Reconnection> _reconnecting = new Dictionary<string, Reconnection>();
        private readonly string? _settingsFile;
        private bool _autoReconnect = true;
        private int _refuseRecorded;
        private int _stallRecorded;
        private int _stalledOpensEnded;

        /// <param name="recordingFolder">Where recordings, reports and downloads go; Shimmer Capture in Documents if null.</param>
        /// <param name="settingsFile">Where the app remembers its settings; null to remember nothing (a test).</param>
        public CaptureModel(string? recordingFolder = null, string? settingsFile = null)
        {
            RecordingFolder = recordingFolder ?? DefaultFolder();
            _settingsFile = settingsFile;
            try { if (settingsFile != null && File.Exists(settingsFile)) _autoReconnect = Reconnecting.SettingOn(File.ReadAllText(settingsFile)); }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { /* the default */ }
            Say(LogLevel.Info, $"{RuntimeInformation.OSDescription}, .NET {Environment.Version}, shimmer-host-core {Library.Version} (ABI {Library.AbiVersion})");
            ListClassic();
        }

        /// <summary>A line was logged, from any thread.</summary>
        public event Action<LogEntry>? Logged;

        /// <summary>Where recordings, reports and downloads go.</summary>
        public string RecordingFolder { get; set; }

        public string FindStatus { get; private set; } = "";

        /// <summary>The platform's BLE scan, where the app has one (Windows); null where it has none.</summary>
        public static Func<TimeSpan, Task<IReadOnlyList<BleDevice>>>? BleScan { get; set; }

        public bool Scanning { get; private set; }

        /// <summary>The device chosen, in the list or by its row: the device panel, the commands and the plot are its. It need not be connected.</summary>
        public string? Chosen { get; set; } = Target.Recorded.Id;

        /// <summary>Where the app remembers its settings: Shimmer Capture in the user's application data.</summary>
        public static string DefaultSettingsFile() =>
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Shimmer Capture", "reconnect.txt");

        /// <summary>Shimmer Capture in the user's Documents folder.</summary>
        public static string DefaultFolder() =>
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "Shimmer Capture");

        /// <summary>The devices to list: those found, and those connected that are no longer found.</summary>
        public IReadOnlyList<Target> Targets
        {
            get
            {
                lock (_gate) return _found.Concat(_devices.Select(d => d.Target).Where(t => _found.All(f => f.Id != t.Id))).Distinct().ToList();
            }
        }

        public IReadOnlyList<Device> Devices { get { lock (_gate) return _devices.ToList(); } }

        public IReadOnlyList<LogEntry> Log { get { lock (_gate) return _log.ToList(); } }

        public Target? ChosenTarget => Targets.FirstOrDefault(t => t.Id == Chosen);

        /// <summary>The chosen device's session, if it has one.</summary>
        public Device? Selected => DeviceFor(Chosen);

        public Device? DeviceFor(string? id) { lock (_gate) return _devices.FirstOrDefault(d => d.Target.Id == id); }

        public IReadOnlyList<ReceptionPoint> Reception(Device d) { lock (_gate) return _reception.TryGetValue(d.Id, out var p) ? p.ToList() : new List<ReceptionPoint>(); }

        /// <summary>The device's SD card view, kept across its reconnections to resume a download.</summary>
        public SdCard SdCardFor(Device device)
        {
            lock (_gate)
            {
                if (!_sdCards.TryGetValue(device.Target.Id, out var card)) _sdCards[device.Target.Id] = card = new SdCard(device);
                card.Attach(device);
                return card;
            }
        }

        // --- Finding devices -------------------------------------------------------------------------

        /// <summary>Scans BLE for 8 s: the Shimmers advertising, strongest first, listed in place of the last scan's.</summary>
        public async Task ScanBleAsync()
        {
            var scan = BleScan;
            if (scan == null || Scanning) return;
            Scanning = true;
            FindStatus = "Scanning BLE for 8 s...";
            try
            {
                var found = await scan(TimeSpan.FromSeconds(8)).ConfigureAwait(false);
                var ble = found.Select(d => new Target(d.Name, Transport.Ble, d.Address)).ToList();
                lock (_gate) _found = _found.Where(t => t.Transport != Transport.Ble).Concat(ble).ToList();
                FindStatus = $"BLE: {ble.Count} Shimmer(s) found.";
            }
            catch (Exception e)
            {
                FindStatus = $"BLE scan failed: {e.Message}";
                Say(LogLevel.Error, FindStatus);
            }
            finally
            {
                Scanning = false;
            }
        }

        /// <summary>The serial ports of paired devices: Bluetooth Classic.</summary>
        public void ListClassic()
        {
            string[] ports;
            try { ports = SerialLink.PortNames(); }
            catch (Exception e) { ports = Array.Empty<string>(); Say(LogLevel.Warning, $"the serial ports cannot be listed: {e.Message}"); }
            // macOS lists each port twice, /dev/tty.* and /dev/cu.*: a host opens the cu one.
            var classic = ports.Where(p => !p.StartsWith("/dev/tty.", StringComparison.Ordinal))
                .Where(p => !p.Contains("Bluetooth-Incoming-Port") && !p.Contains("debug-console"))
                .Select(p => new Target(Path.GetFileName(p).Replace("cu.", ""), Transport.Classic, p)).ToList();
            lock (_gate) _found = new[] { Target.Recorded }.Concat(_found.Where(t => t.Transport == Transport.Ble)).Concat(classic).ToList();
            FindStatus = classic.Count == 0 ? "Classic: no serial ports. Pair a Shimmer with this computer first." : $"Classic: {classic.Count} serial port(s).";
        }

        // --- Devices ---------------------------------------------------------------------------------

        /// <summary>
        /// Connects a device found; it gets a row of its own, and is chosen. A device is connected once:
        /// one already connected, or connecting, is only chosen, since a second link to it would put two
        /// protocols on one device; one whose session ended is connected again in its row's place. The
        /// recorded sensor is one device across its connections: what was written to it stays.
        /// </summary>
        public Device Connect(Target target)
        {
            Device device;
            ILink? link;
            lock (_gate)
            {
                Chosen = target.Id;
                var live = _devices.FirstOrDefault(d => d.Target.Id == target.Id && !d.Figures().Ended);
                if (live != null)
                {
                    Append(new LogEntry(DateTimeOffset.Now, target.Name, LogLevel.Info, "already connected"));
                    return live;
                }
                // The connect buttons are held while the device reconnects: Cancel ends that first.
                var shown = _devices.FirstOrDefault(d => d.Target.Id == target.Id);
                if (shown != null && _reconnecting.ContainsKey(target.Id))
                {
                    SayFor(target, LogLevel.Info, "reconnecting: Cancel stops it");
                    return shown;
                }
                device = Open(target, out link);
            }
            _ = Task.Run(async () =>
            {
                try { await device.ConnectAsync(link).ConfigureAwait(false); }
                catch (Exception e) { Say(LogLevel.Error, $"{target.Name}: did not connect: {e.Message}"); }
            });
            return device;
        }

        /// <summary>A new device for the target, in its row's place, and its link where the model makes it (the recorded sensor's). Under the lock.</summary>
        private Device Open(Target target, out ILink? link)
        {
            link = null;
            foreach (var old in _devices.Where(d => d.Target.Id == target.Id).ToList()) Drop(old);
            var device = new Device(target);
            device.Log += Append;
            device.Dropped += OnDropped;
            _devices.Add(device);
            if (target.Transport == Transport.Recorded)
            {
                if (_stallRecorded > 0)
                {
                    _stallRecorded--;
                    link = new StalledLink(target.Name, () => Interlocked.Increment(ref _stalledOpensEnded));
                }
                else if (_refuseRecorded > 0)
                {
                    _refuseRecorded--;
                    link = new RefusedLink(target.Name);
                }
                else
                {
                    // Its traces unreadable: the connect, through the target's own link, says why.
                    try { link = (_recorded ??= Target.CreateRecordedDevice(target.Name)).Link(); }
                    catch (Exception) { link = null; }
                }
            }
            return device;
        }

        /// <summary>Disconnects a device; while it reconnects, this is the reconnect's Cancel.</summary>
        public Task DisconnectAsync(Device device)
        {
            if (CancelReconnect(device.Target.Id)) return Task.CompletedTask;
            return device.DisconnectAsync();
        }

        public void StartAll() { foreach (var d in Devices.Where(d => d.Figures().Ready)) _ = d.StartStreamingAsync(); }

        public void StopAll() { foreach (var d in Devices.Where(d => d.Figures().Streaming)) _ = d.StopStreamingAsync(); }

        public void DisconnectAll()
        {
            List<string> reconnecting;
            lock (_gate) reconnecting = _reconnecting.Keys.ToList();
            foreach (var id in reconnecting) CancelReconnect(id);
            foreach (var d in Devices.Where(d => !d.Figures().Ended)) _ = d.DisconnectAsync();
        }

        // --- Reconnecting automatically (bindings/CAPTURE.md) ----------------------------------------
        //
        // The library plans it (AutoReconnect, over the binding's Reconnector): when to try, when a try
        // has run too long, when to give up. The model supplies a try, which is the connect the buttons
        // run, on the device or port it kept, and puts back what was running from the library's plan.

        /// <summary>One reconnect under way: its run, the tries' devices, and what the banner says.</summary>
        private sealed class Reconnection
        {
            public Reconnection(Target target, DropInfo before) { Target = target; Before = before; }
            public Target Target { get; }
            public DropInfo Before { get; }
            public AutoReconnect? Run { get; set; }
            public string Banner { get; set; } = "";
            public bool Cancelled { get; set; }
            public Dictionary<int, Device> Tries { get; } = new Dictionary<int, Device>();
            public HashSet<int> Abandoned { get; } = new HashSet<int>();
            /// <summary>Each try's own cancellation, which ends a connect still pending.</summary>
            public Dictionary<int, CancellationTokenSource> Pending { get; } = new Dictionary<int, CancellationTokenSource>();
        }

        /// <summary>The setting, on by default, which the app remembers: Reconnect automatically if the link drops.</summary>
        public bool ReconnectAutomatically
        {
            get { lock (_gate) return _autoReconnect; }
            set
            {
                lock (_gate) _autoReconnect = value;
                if (_settingsFile == null) return;
                try
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(_settingsFile))!);
                    File.WriteAllText(_settingsFile, Reconnecting.SettingText(value));
                }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
                {
                    Say(LogLevel.Warning, $"the setting was not remembered: {e.Message}");
                }
            }
        }

        /// <summary>The tries' policy; the library's own if null. A test shortens the waits.</summary>
        public ReconnectPolicy? ReconnectPolicy { get; set; }

        /// <summary>The reconnect's clock and timers; the platform's if null.</summary>
        public IReconnectClock? ReconnectClock { get; set; }

        /// <summary>Whether the device with this id in the list is being reconnected.</summary>
        public bool IsReconnecting(string? id) { lock (_gate) return id != null && _reconnecting.ContainsKey(id); }

        /// <summary>What the banner says of the device's reconnect: "The link dropped. Reconnecting over BLE (try 2)…"; null when none runs.</summary>
        public string? ReconnectBanner(string? id) { lock (_gate) return id != null && _reconnecting.TryGetValue(id, out var r) ? r.Banner : null; }

        /// <summary>Cancel: ends the device's reconnect for good, and the link a cancelled try makes after that is closed. False if none runs.</summary>
        public bool CancelReconnect(string? id)
        {
            Reconnection? r;
            lock (_gate)
            {
                if (id == null || !_reconnecting.TryGetValue(id, out r)) return false;
                r.Cancelled = true;
            }
            // Outside the lock: the run calls back under its own.
            r.Run?.Cancel();
            return true;
        }

        /// <summary>For a test with the recorded sensor: drops its link, as a sensor going out of range would. False if none is open.</summary>
        public bool DropRecorded(string reason = "out of range")
        {
            RecordedDevice? recorded;
            lock (_gate) recorded = _recorded;
            return recorded != null && recorded.Drop(reason);
        }

        /// <summary>For a test with the recorded sensor: its next <paramref name="tries"/> connects are refused.</summary>
        public void RefuseRecorded(int tries) { lock (_gate) _refuseRecorded = Math.Max(0, tries); }

        /// <summary>For a test with the recorded sensor: its next <paramref name="tries"/> connects never settle, and closing the link does not end them, as a BLE connect to a sensor out of range.</summary>
        public void StallRecorded(int tries) { lock (_gate) _stallRecorded = Math.Max(0, tries); }

        /// <summary>How many of those connects have been ended.</summary>
        public int StalledOpensEnded => Volatile.Read(ref _stalledOpensEnded);

        private void OnDropped(Device device, DropInfo before)
        {
            var target = device.Target;
            var label = Reconnecting.Label(target.Transport);
            Reconnection r;
            lock (_gate)
            {
                // One of a reconnect's own tries lost its link again: the try fails and the reconnect goes on.
                if (_reconnecting.ContainsKey(target.Id)) return;
                // Not the device in the row any more, or not a drop to reconnect.
                if (!_devices.Contains(device) || !Reconnecting.Applies(_autoReconnect, target.Transport, before)) return;
                r = new Reconnection(target, before) { Banner = Reconnecting.Banner(label) };
                _reconnecting[target.Id] = r;
            }
            SayFor(target, LogLevel.Warning, Reconnecting.Started(label, before.Reason));
            var run = new AutoReconnect(
                attempt => TryAsync(r, label, attempt),
                (attempt, why, late) => Abandon(r, attempt, why, late),
                (attempt, error, timedOut, next) =>
                {
                    SayFor(target, LogLevel.Info, Reconnecting.TryFailed(attempt, error, timedOut, next));
                    if (next != null) lock (_gate) r.Banner = Reconnecting.BannerFailed(attempt, timedOut, next.Value);
                },
                ReconnectPolicy, ReconnectClock);
            bool cancelled;
            lock (_gate)
            {
                r.Run = run;
                cancelled = r.Cancelled;
            }
            // Cancel pressed before the run was made.
            if (cancelled) run.Cancel();
            _ = run.Done.ContinueWith(t => _ = FinishAsync(r, t.Result), TaskScheduler.Default);
        }

        /// <summary>One try: the connect the buttons run, on the device or port the app kept. Fails unless the sensor is connected and answered its handshake.</summary>
        private async Task TryAsync(Reconnection r, string label, int attempt)
        {
            Device device;
            ILink? link;
            var pending = new CancellationTokenSource();
            lock (_gate)
            {
                if (r.Cancelled) throw new InvalidOperationException("the reconnect was cancelled");
                r.Banner = Reconnecting.BannerTry(label, attempt);
                device = Open(r.Target, out link);
                r.Tries[attempt] = device;
                r.Pending[attempt] = pending;
            }
            try
            {
                await device.ConnectAsync(link, pending.Token).ConfigureAwait(false);
            }
            finally
            {
                lock (_gate) r.Pending.Remove(attempt);
                pending.Dispose();
            }
            bool abandoned;
            lock (_gate) abandoned = r.Abandoned.Contains(attempt);
            if (abandoned) throw new InvalidOperationException("the try was abandoned");
            if (!device.Ready) throw new InvalidOperationException("the sensor did not come back");
        }

        /// <summary>Releases a try the reconnect has given up on, or closes the link that came back after. A connect still pending is ended by the try's own cancellation: closing a BLE link that has not connected yet does not end it.</summary>
        private void Abandon(Reconnection r, int attempt, AbandonReason why, bool late)
        {
            Device? device;
            lock (_gate)
            {
                r.Abandoned.Add(attempt);
                r.Tries.TryGetValue(attempt, out device);
                // Under the lock, as the try disposes of it under the lock once its connect has returned.
                if (r.Pending.TryGetValue(attempt, out var pending)) pending.Cancel();
            }
            SayFor(r.Target, LogLevel.Info, $"reconnect try {attempt} " +
                (late ? "connected after it was given up on; closing that link" : why == AbandonReason.Timeout ? "took too long; releasing it" : "cancelled; releasing it"));
            if (device != null) _ = Task.Run(() => device.DisconnectAsync());
        }

        private async Task FinishAsync(Reconnection r, ReconnectResult result)
        {
            Device? device;
            lock (_gate)
            {
                _reconnecting.Remove(r.Target.Id);
                device = _devices.FirstOrDefault(d => d.Target.Id == r.Target.Id);
            }
            if (result.Outcome == ReconnectOutcome.Cancelled)
            {
                SayFor(r.Target, LogLevel.Info, "automatic reconnect cancelled");
                if (device != null && !device.Figures().Ended) await device.DisconnectAsync().ConfigureAwait(false);
                return;
            }
            if (result.Outcome != ReconnectOutcome.Connected || device == null)
            {
                SayFor(r.Target, LogLevel.Error, Reconnecting.GaveUp(result));
                return;
            }
            SayFor(r.Target, LogLevel.Info, Reconnecting.Reconnected(result));
            try { await ResumeAsync(device, r.Before).ConfigureAwait(false); }
            catch (Exception e) { SayFor(r.Target, LogLevel.Error, $"resuming after the reconnect failed: {e.Message}"); }
        }

        /// <summary>
        /// Puts back what was running when the link dropped, as the library plans it
        /// (<see cref="Reconnector.PlanStreamResume(bool, bool, DeviceStatus?)"/>) from what the sensor
        /// says now; what was sent. A recording that was open goes on in a new file once the stream is back.
        /// </summary>
        public async Task<StreamResumeAction> ResumeAsync(Device device, DropInfo before)
        {
            var status = await device.ReadStatusAsync().ConfigureAwait(false) ? device.Figures().Status : null;
            if (status == null) device.Note(LogLevel.Warning, "could not read the sensor's status, so what it still does is not known");
            if (status == null && before.Streaming && before.SdLogging)
                device.Note(LogLevel.Warning, "could not read whether the SD log is still running, so only the stream is restarted");
            var action = Reconnector.PlanStreamResume(before.Streaming, before.SdLogging, status);
            var note = Reconnecting.ResumeNote(before, action);
            if (note != null) device.Note(action == StreamResumeAction.None ? LogLevel.Warning : LogLevel.Info, note);
            if (action == StreamResumeAction.None) return action;
            // The log first, where it ended with the link: then the stream, as it was.
            if (action == StreamResumeAction.StartStreamingAndLogging && !await device.StartLoggingAsync().ConfigureAwait(false))
                device.Note(LogLevel.Warning, "reconnected, but the SD log did not restart");
            if (!await device.StartStreamingAsync().ConfigureAwait(false))
            {
                device.Note(LogLevel.Warning, "reconnected, but the stream did not restart");
                return action;
            }
            // The status read at the reconnect said the sensor was not yet streaming: read it again now.
            await device.ReadStatusAsync().ConfigureAwait(false);
            device.Note(LogLevel.Info, "reconnected and streaming again");
            if (before.Recording && device.Figures().Streaming)
            {
                // The file closed with the link, whole: the recording goes on in a new one. A recording
                // is named for the second it starts in, so the new one waits for a second of its own.
                await Task.Delay(1020 - DateTime.Now.Millisecond).ConfigureAwait(false);
                StartRecording(device);
            }
            return action;
        }

        /// <summary>A link that refuses to open: the recorded sensor's, for a test's refused tries.</summary>
        private sealed class RefusedLink : ILink
        {
            public RefusedLink(string name) { Name = name; }
            public string Name { get; }
            public string Description => "Recorded";
            public Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, System.Threading.CancellationToken cancellationToken = default) =>
                Task.FromException(new IOException("the recorded sensor refused the link, as a test asked"));
            public Task WriteAsync(byte[] bytes) => Task.FromException(new IOException("the link is closed"));
            public Task CloseAsync() => Task.CompletedTask;
            public IUpdateChannel? ModuleUpdate() => null;
        }

        /// <summary>A link whose open never settles, which only cancelling it ends: the recorded sensor's, for a test's try that overruns.</summary>
        private sealed class StalledLink : ILink
        {
            private readonly Action _ended;
            public StalledLink(string name, Action ended) { Name = name; _ended = ended; }
            public string Name { get; }
            public string Description => "Recorded";
            public async Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, System.Threading.CancellationToken cancellationToken = default)
            {
                try { await Task.Delay(Timeout.Infinite, cancellationToken).ConfigureAwait(false); }
                finally { _ended(); }
            }
            public Task WriteAsync(byte[] bytes) => Task.FromException(new IOException("the link is closed"));
            public Task CloseAsync() => Task.CompletedTask;
            public IUpdateChannel? ModuleUpdate() => null;
        }

        /// <summary>Drops the rows of devices no longer connected.</summary>
        public void RemoveEnded()
        {
            lock (_gate) foreach (var d in _devices.Where(d => d.Figures().Ended).ToList()) Drop(d);
        }

        public void StartRecording(Device d)
        {
            try { d.StartRecording(RecordingFolder); }
            catch (Exception e) { Say(LogLevel.Error, $"{d.Target.Name}: cannot record: {e.Message}"); }
        }

        /// <summary>Ends each connected device's reception window: a point a second for the Reception chart.</summary>
        public void EndWindows()
        {
            var at = Device.Now() - _epoch;
            foreach (var d in Devices)
            {
                if (!d.Figures().Connected) continue;
                var point = d.EndWindow(at);
                lock (_gate)
                {
                    if (!_reception.TryGetValue(d.Id, out var points)) _reception[d.Id] = points = new List<ReceptionPoint>();
                    points.Add(point);
                    if (points.Count > ReceptionPoints) points.RemoveRange(0, points.Count - ReceptionPoints);
                }
            }
        }

        // --- The log -----------------------------------------------------------------------------------

        public string LogText(LogLevel minimum = LogLevel.Info) =>
            string.Join("\n", Log.Where(e => e.Level >= minimum).Select(e => e.Line)) + "\n";

        /// <summary>The devices' figures, the platform and the library's version, for a bug report.</summary>
        public string Summary()
        {
            var lines = new List<string> { $"Shimmer Capture (C#), {RuntimeInformation.OSDescription}, shimmer-host-core {Library.Version} (ABI {Library.AbiVersion})" };
            foreach (var d in Devices)
            {
                var f = d.Figures();
                lines.Add($"{f.Name}: {f.Link}, {(f.State == null ? "-" : Text.StateName(f.State.Value))}, {Text.Number(f.RateHz, 1)} Hz; " +
                    $"{f.Samples} samples, {f.Missing} missing, reception {Text.Number(f.Reception, 2)} %, PRR {Text.Number(f.Prr, 1)} %, " +
                    $"delay {Text.Number(f.DelayMs, 0)}/{Text.Number(f.WorstDelayMs, 0)} ms, battery {Text.Number(f.Battery, 0)} %, " +
                    $"link lost {f.LinkLost}, errors {f.Errors}" + (f.DataRate == null ? "" : $", data rate {f.DataRate}") +
                    (f.Hardware == null ? "" : $"; {f.Hardware}"));
            }
            return string.Join("\n", lines);
        }

        public void Say(LogLevel level, string text) => Append(new LogEntry(DateTimeOffset.Now, "", level, text));

        /// <summary>A line of a device's that the model says for it: its reconnect's.</summary>
        private void SayFor(Target target, LogLevel level, string text) => Append(new LogEntry(DateTimeOffset.Now, target.Name, level, text));

        private void Append(LogEntry entry)
        {
            lock (_gate)
            {
                _log.Add(entry);
                if (_log.Count > LogLimit) _log.RemoveRange(0, _log.Count - LogLimit);
            }
            Logged?.Invoke(entry);
        }

        private void Drop(Device d)
        {
            _devices.Remove(d);
            _reception.Remove(d.Id);
            d.Log -= Append;
            d.Dropped -= OnDropped;
        }
    }
}
