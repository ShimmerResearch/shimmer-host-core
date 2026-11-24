// Shimmer Capture's state and commands (bindings/CAPTURE.md), with no UI: the devices found and
// connected, their figures, the Reception chart's points and the event log. The window shows it and
// sends it commands; the no-hardware check drives a device the same way.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using ShimmerResearch.LogAndStream;
using ShimmerResearch.LogAndStream.Ble;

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

        public CaptureModel(string? recordingFolder = null)
        {
            RecordingFolder = recordingFolder ?? DefaultFolder();
            Say(LogLevel.Info, $"{RuntimeInformation.OSDescription}, .NET {Environment.Version}, shimmer-logandstream {Library.Version} (ABI {Library.AbiVersion})");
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
            ILink? link = null;
            lock (_gate)
            {
                Chosen = target.Id;
                var live = _devices.FirstOrDefault(d => d.Target.Id == target.Id && !d.Figures().Ended);
                if (live != null)
                {
                    Append(new LogEntry(DateTimeOffset.Now, target.Name, LogLevel.Info, "already connected"));
                    return live;
                }
                foreach (var old in _devices.Where(d => d.Target.Id == target.Id).ToList()) Drop(old);
                device = new Device(target);
                device.Log += Append;
                _devices.Add(device);
                if (target.Transport == Transport.Recorded)
                {
                    // Its traces unreadable: the connect, through the target's own link, says why.
                    try { link = (_recorded ??= Target.CreateRecordedDevice(target.Name)).Link(); }
                    catch (Exception) { link = null; }
                }
            }
            _ = Task.Run(async () =>
            {
                try { await device.ConnectAsync(link).ConfigureAwait(false); }
                catch (Exception e) { Say(LogLevel.Error, $"{target.Name}: did not connect: {e.Message}"); }
            });
            return device;
        }

        public Task DisconnectAsync(Device device) => device.DisconnectAsync();

        public void StartAll() { foreach (var d in Devices.Where(d => d.Figures().Ready)) _ = d.StartStreamingAsync(); }

        public void StopAll() { foreach (var d in Devices.Where(d => d.Figures().Streaming)) _ = d.StopStreamingAsync(); }

        public void DisconnectAll() { foreach (var d in Devices.Where(d => !d.Figures().Ended)) _ = d.DisconnectAsync(); }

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
            var lines = new List<string> { $"Shimmer Capture (C#), {RuntimeInformation.OSDescription}, shimmer-logandstream {Library.Version} (ABI {Library.AbiVersion})" };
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
        }
    }
}
