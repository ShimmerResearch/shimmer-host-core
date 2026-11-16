// Shimmer Capture's check with no hardware (bindings/CAPTURE.md): every command driven against the
// recorded sensor, failing on any error; and the figures, files and panels as the spec defines them.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerCapture;
using ShimmerResearch.LogAndStream;
using Xunit;
using Xunit.Abstractions;

namespace ShimmerCapture.Tests
{
    public class CheckTests
    {
        private readonly ITestOutputHelper _out;

        public CheckTests(ITestOutputHelper output) { _out = output; }

        internal static string Repository
        {
            get
            {
                var dir = AppContext.BaseDirectory;
                while (dir != null && !File.Exists(Path.Combine(dir, "Cargo.toml"))) dir = Path.GetDirectoryName(dir);
                return dir ?? throw new DirectoryNotFoundException("the repository's root");
            }
        }

        [Fact]
        public async Task EveryCommandWorksAgainstTheRecordedSensor()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid());
            var lines = new List<string>();
            var problems = await CaptureCheck.RunAsync(Target.Recorded, folder, say: line => { lock (lines) lines.Add(line); });
            foreach (var line in lines) _out.WriteLine(line);
            Assert.True(problems.Count == 0, string.Join("\n", problems));
            // The event markers and audio view's step, after the stream's stop and before any other
            // configuration write: its Write sends the one chunk the trace recorded, read back as written.
            var steps = lines.Where(l => l.StartsWith("ok   ", StringComparison.Ordinal)).Select(l => l.Substring(5)).ToList();
            int At(string start) => steps.FindIndex(s => s.StartsWith(start, StringComparison.Ordinal));
            var view = new[]
            {
                At("stop"),
                At("event markers and audio: the firmware has the event markers yes, audio recording yes"),
                At("event markers and audio: every press recorded, the TTL input recorded and the audio fingerprint (2 bytes), checked (the firmware's checks changed 0 byte(s)), written and read back: "),
                At("event markers on: event stream on: acknowledged"),
                At("event status: inputs 0x03, streaming"),
                At("audio status: mode 1, Off"),
                At("event markers off: event stream off: acknowledged"),
                At("write the sampling rate: "),
            };
            Assert.True(view[0] >= 0 && view.Zip(view.Skip(1), (a, b) => b == a + 1).All(next => next), string.Join(", ", view));
            Assert.EndsWith("written and read back: configuration: 1 configuration chunk(s) written and read back", steps[view[2]]);
            Assert.EndsWith("[0 Initial state, 1 Button pressed, 2 Button released], 0 lost on the link", steps[view[3]]);
            var files = Directory.GetFileSystemEntries(folder).Select(Path.GetFileName).OrderBy(n => n, StringComparer.Ordinal).ToList();
            Assert.Equal(4, files.Count);
            Assert.Contains("sd", files);
            Assert.Contains(files, n => n!.StartsWith("Shimmer3R_2F31_", StringComparison.Ordinal) && n.EndsWith(".csv", StringComparison.Ordinal));
            Assert.Contains(files, n => n!.StartsWith("shimmer-factory-test-Shimmer3R__recorded_-", StringComparison.Ordinal) && n.EndsWith(".txt", StringComparison.Ordinal));
            Assert.Contains(files, n => n!.StartsWith("shimmer-clock-drift-Shimmer3R__recorded_-", StringComparison.Ordinal) && n.EndsWith(".csv", StringComparison.Ordinal));
        }

        [Fact]
        public async Task TheRecordingReadsBackItsOwnRate()
        {
            // The recording answers what was recorded: a write completes and reads back 51.2 Hz.
            var device = new Device(Target.Recorded);
            await device.ConnectAsync();
            Assert.True(await device.SetSamplingRateAsync(256));
            Assert.Equal(51.2, device.Figures().RateHz);
            await device.DisconnectAsync();
        }

        [Fact]
        public async Task ADeviceIsConnectedOnceAndConnectsAgainInItsRow()
        {
            // A second Connect on a device connected only chooses it: a second link to it would put two
            // protocols on one device. Once its session has ended, Connect makes a new one in its place.
            var model = new CaptureModel(Path.GetTempPath());
            var first = model.Connect(Target.Recorded);
            Assert.Same(first, model.Connect(Target.Recorded));
            Assert.Single(model.Devices);
            Assert.True(await first.WaitAsync(30, f => f.Ready));
            Assert.Same(first, model.Connect(Target.Recorded));
            await first.DisconnectAsync();
            var again = model.Connect(Target.Recorded);
            Assert.NotSame(first, again);
            Assert.Equal(new[] { again.Id }, model.Devices.Select(d => d.Id));
            Assert.Equal(Target.Recorded.Id, model.Chosen);
            Assert.Same(again, model.Selected);
            Assert.True(await again.WaitAsync(30, f => f.Ready));
            await again.DisconnectAsync();
            model.RemoveEnded();
            Assert.Empty(model.Devices);
            Assert.Equal(Target.Recorded.Id, model.Chosen);
            Assert.Null(model.Selected);
        }

        [Fact]
        public async Task ALinkThatDropsIsCountedAndEndsTheDevice()
        {
            using var sensor = Target.CreateRecorded();
            var device = new Device(Target.Recorded);
            await device.ConnectAsync(sensor);
            sensor.Drop("out of range");
            Assert.True(await device.WaitAsync(5, f => f.Ended));
            var figures = device.Figures();
            Assert.Equal(1, figures.LinkLost);
            Assert.Equal(State.Disconnected, figures.State);
        }

        [Fact]
        public async Task TheModuleUpdateIsRefusedWhereItCannotRunAndHoldsEveryOtherCommand()
        {
            var image = Enumerable.Repeat((byte)0x5A, 3000).ToArray();
            // The recorded unit as it was recorded, on v1.01.016: refused before anything is sent. (The
            // second trace answers the event markers' probe, which that firmware is sent.)
            var old = new Device(Target.Recorded);
            await old.ConnectAsync(new RecordedSensor(new[] { "shimmer3r_session", "events_and_audio_view" }
                .Select(t => File.ReadAllText(Path.Combine(Target.TracesDirectory, t + ".trace")))));
            Assert.Equal(((bool?)true, (bool?)false), (old.Figures().EventChannel, old.Figures().Audio));
            await Assert.ThrowsAsync<ShimmerSessionException>(() => old.UpdateModuleAsync(image));
            Assert.Equal("the module update needs LogAndStream v1.01.022 or later on the sensor", old.ModuleUpdateBlocked());
            await old.DisconnectAsync();

            // On v1.01.026: while it runs, a stream is refused; a cancel before VERIFY ends it, and the
            // device goes on, READY.
            var device = new Device(Target.Recorded);
            await device.ConnectAsync();
            Assert.Null(device.ModuleUpdateBlocked());
            var running = device.UpdateModuleAsync(image);
            Assert.True(await device.WaitAsync(5, f => f.ModuleSent > 0));
            Assert.False(await device.StartStreamingAsync());
            device.CancelModuleUpdate();
            var r = await running;
            Assert.True(r.Cancelled && !r.Complete, r.Message);
            Assert.True(device.Figures().Ready);
            await device.DisconnectAsync();
        }

        [Fact]
        public void TheRecordedSensorsTracesAreBesideTheApp()
        {
            Assert.Equal("events_and_audio_view", Target.RecordedTraces[0]);
            Assert.Equal(RecordedSensor.CaptureTraces, Target.RecordedTraces.Skip(1));
            foreach (var name in Target.RecordedTraces)
                Assert.Equal(File.ReadAllBytes(Path.Combine(Repository, "conformance", "traces", name + ".trace")),
                    File.ReadAllBytes(Path.Combine(Target.TracesDirectory, name + ".trace")));
        }
    }

    public class EventMarkersAndAudioTests
    {
        private static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

        /// <summary>The trace's edit of the configuration taken after the probes: every press recorded, the TTL input recorded, the audio fingerprint.</summary>
        private static void MakeTheRecordedEdit(Configuration c)
        {
            c.Set("button_mode", 5);
            c.Set("ttl_input", 1);
            c.Set("audio_mode", 1);
        }

        private static Task<bool> NotAsked(string question) => throw new InvalidOperationException("asked: " + question);

        [Fact]
        public async Task TheViewRunsAsTheRecordedSensorHoldsIt()
        {
            using var sensor = Target.CreateRecorded();
            var device = new Device(Target.Recorded);
            await device.ConnectAsync(sensor);

            // The probes, asked once at READY: the version answers for audio, with nothing sent, and the
            // device for the event markers.
            var f = device.Figures();
            Assert.Equal("Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, 51.2 Hz, packet size 23", f.Hardware);
            Assert.Equal(((bool?)true, (bool?)true), (f.EventChannel, f.Audio));
            Assert.Equal("b70300", Hex(sensor.Writes.Last()));
            Assert.Single(sensor.Writes, w => w[0] == 0xB7);
            Assert.DoesNotContain(sensor.Writes, w => w[0] == 0xBC);
            // The probe is the event stream turned off, which a link starts as: the markers are off.
            Assert.Equal((bool?)false, f.EventStream);

            // The configuration taken after them has both bytes' settings. The edit, checked (nothing for
            // the firmware to correct) and written: the one write the trace recorded, byte for byte.
            using (var c = device.EditConfiguration()!)
            {
                foreach (var key in new[] { "button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level" })
                    Assert.Contains(c.Settings, s => s.Key == key);
                MakeTheRecordedEdit(c);
                Assert.Equal(2, Configure.ChangedBytes(c.Bytes, device.DeviceConfiguration()));
                Assert.True(await device.WriteConfigurationAsync(c, NotAsked));
            }
            f = device.Figures();
            Assert.Equal(((int?)0, (bool?)true, 1), (f.FirmwareChecksChanged, f.ConfigurationComplete, f.ConfigurationWrites));
            var recorded = File.ReadLines(Path.Combine(Target.TracesDirectory, "events_and_audio_view.trace"))
                .Single(l => l.StartsWith("write\t8c", StringComparison.Ordinal)).Split('\t')[1];
            Assert.Equal(recorded, Hex(sensor.Writes.Single(w => w[0] == 0x8C)));
            var held = device.DeviceConfiguration();
            Assert.Equal((0x25, 0x01), ((int)held[232], (int)held[233]));

            // Event markers on: the inputs' state with the ACK, then a press and, 250 ms later, its release.
            Assert.True(await device.SetEventStreamAsync(true));
            Assert.True(await device.WaitAsync(5, x => x.Markers >= 3));
            var markers = device.Markers();
            Assert.Equal(new[] { (2, "Button released"), (1, "Button pressed"), (0, "Initial state") }, markers.Select(m => (m.Sequence, m.What)));
            Assert.Equal(0.25, markers[0].Seconds - markers[1].Seconds, 6);
            Assert.True(markers[2].Seconds < markers[1].Seconds);
            f = device.Figures();
            Assert.Equal(((bool?)true, 3, 0), (f.EventStream, f.Markers, f.MarkersLost));
            Assert.StartsWith("event stream on: acknowledged", f.EventStreamResult);

            Assert.True(await device.ReadEventStatusAsync());
            Assert.True(await device.ReadAudioStatusAsync());
            f = device.Figures();
            Assert.StartsWith("inputs 0x03, streaming, TTL armed, state 0x00, next seq 3", f.EventStatus);
            Assert.StartsWith("mode 1, Off, fault: None", f.AudioStatus);

            Assert.True(await device.SetEventStreamAsync(false));
            f = device.Figures();
            Assert.Equal((bool?)false, f.EventStream);
            Assert.StartsWith("event stream off: acknowledged", f.EventStreamResult);
            // Clear empties the list and the lost count; the markers stay off.
            device.ClearMarkers();
            Assert.Empty(device.Markers());
            Assert.Equal((0, 0, 0), (device.Figures().Markers, device.Figures().MarkersLost, device.Figures().Errors));
            await device.DisconnectAsync();
        }

        [Fact]
        public async Task WriteAsksBeforeRawAudioAndWritesNothingOnANo()
        {
            using var sensor = Target.CreateRecorded();
            var device = new Device(Target.Recorded);
            await device.ConnectAsync(sensor);
            var writes = sensor.Writes.Count;

            // The library says which modes keep raw audio, of the setting as it reads it: the recorded
            // unit's own byte, never written (0xFF), reads as off.
            using (var c = device.EditConfiguration()!)
            {
                Assert.Equal(0xFF, device.DeviceConfiguration()[233]);
                Assert.False(Configure.KeepsRawAudio(c));
                foreach (var (mode, keeps) in new[] { (1L, false), (2L, true), (3L, true), (0L, false) })
                {
                    c.Set("audio_mode", mode);
                    Assert.Equal(keeps, Configure.KeepsRawAudio(c));
                }
            }

            // The fingerprint and raw audio, then raw audio alone: each asked, and on a no nothing is written.
            var questions = new List<string>();
            foreach (var mode in new long[] { 2, 3 })
            {
                using var c = device.EditConfiguration()!;
                c.Set("audio_mode", mode);
                Assert.False(await device.WriteConfigurationAsync(c, question => { questions.Add(question); return Task.FromResult(false); }));
            }
            Assert.Equal(new[] { Configure.SpeechQuestion, Configure.SpeechQuestion }, questions);
            Assert.Equal(writes, sensor.Writes.Count);
            var f = device.Figures();
            Assert.Equal((0, 0), (f.ConfigurationWrites, f.Errors));
            Assert.StartsWith("not written: its Audio Recording keeps raw audio", f.ConfigurationResult);

            // The fingerprint keeps no raw audio: written without a question.
            using (var c = device.EditConfiguration()!)
            {
                MakeTheRecordedEdit(c);
                Assert.True(await device.WriteConfigurationAsync(c, NotAsked));
            }
            Assert.Equal(1, device.Figures().ConfigurationWrites);

            // Raw audio, and the answer yes: written.
            using (var c = device.EditConfiguration()!)
            {
                c.Set("audio_mode", 3);
                Assert.True(await device.WriteConfigurationAsync(c, question => { questions.Add(question); return Task.FromResult(true); }));
            }
            Assert.Equal((3, 2), (questions.Count, device.Figures().ConfigurationWrites));
            await device.DisconnectAsync();
        }

        [Fact]
        public void AGapInTheMarkersSequenceNumbersIsRecordsTheLinkLost()
        {
            static EventRecord Record(int sequence, long ticks = 0) =>
                new EventRecord(EventRecord.KindEdge, 0, sequence, ticks, EventRecord.ChannelButton, 1, 0, $"record {sequence}");

            var markers = new EventMarkers();
            markers.Opened();
            markers.Add(Record(0, 32768));
            markers.Add(Record(1, 49152));
            Assert.Equal(0, markers.Lost);
            markers.Add(Record(4)); // 2 and 3 never came
            Assert.Equal(2, markers.Lost);
            Assert.Equal(new[] { 4, 1, 0 }, markers.NewestFirst().Select(m => m.Sequence));
            // The time is the device's ticks, 32768 a second, as seconds.
            Assert.Equal(new Marker(1, 1.5, "record 1"), markers.NewestFirst()[1]);
            // Clear empties the list and the count; a gap after it is counted afresh.
            markers.Clear();
            Assert.Equal((0, 0), (markers.Count, markers.Lost));
            markers.Add(Record(6)); // 5 never came
            Assert.Equal((1, 1), (markers.Count, markers.Lost));
            markers.Clear();

            // The markers turned on again: the link counts from 0 once more, and a first record of 1 is one lost.
            markers.Opened();
            markers.Add(Record(1));
            Assert.Equal(1, markers.Lost);

            // The sequence numbers are 16 bits: 65535 is followed by 0.
            var wrapping = new EventMarkers();
            foreach (var sequence in new[] { 65534, 65535, 0, 1 }) wrapping.Add(Record(sequence));
            Assert.Equal(0, wrapping.Lost);
            wrapping.Add(Record(3));
            Assert.Equal(1, wrapping.Lost);
            // A gap across the wrap: after 65534, a record 1 says 65535 and 0 never came.
            var across = new EventMarkers();
            across.Add(Record(65534));
            across.Add(Record(1));
            Assert.Equal(2, across.Lost);

            // The last 200 are listed, the newest first.
            var many = new EventMarkers();
            for (var sequence = 0; sequence < 250; sequence++) many.Add(Record(sequence));
            Assert.Equal((EventMarkers.Limit, 249, 50), (many.Count, many.NewestFirst()[0].Sequence, many.NewestFirst()[EventMarkers.Limit - 1].Sequence));
            many.Clear();
            Assert.Equal((0, 0), (many.Count, many.Lost));
            Assert.Empty(many.NewestFirst());
        }

        [Fact]
        public void WhatAProbeFoundIsYesNoOrNotAskedYet()
        {
            Assert.Equal(new[] { "yes", "no", "not asked yet" }, new bool?[] { true, false, null }.Select(Text.Asked));
            Assert.Equal(new[] { "yes", "no", "-" }, new bool?[] { true, false, null }.Select(Text.Flag));
        }
    }

    public class FigureTests
    {
        [Fact]
        public void MissingSamplesAreTheGapsInTheDevicesTimestamps()
        {
            var stats = new ReceptionStats(100);
            foreach (var (device, arrival) in new[] { (0.0, 1000.0), (10, 1012), (20, 1020), (50, 1055), (60, 1070) })
                stats.Sample(device, arrival, 0);
            Assert.Equal(5, stats.Samples);
            Assert.Equal(2, stats.Missing);
            Assert.Equal(100 * 5.0 / 7, stats.Reception);
            // Arrival less device time: 1000, 1002, 1000, 1005, 1010; less the least, 1000.
            Assert.Equal(10, stats.DelayMs);
            Assert.Equal(10, stats.WorstDelayMs);
        }

        [Fact]
        public void ValuesAreWrittenAsJavaScriptWritesThem()
        {
            Assert.Equal("1420786", Files.CsvNumber(1_420_786));
            Assert.Equal("0", Files.CsvNumber(-0.0));
            Assert.Equal("9.62", Files.CsvNumber(9.62));
            Assert.Equal("0.30000000000000004", Files.CsvNumber(0.1 + 0.2));
            Assert.Equal("NaN", Files.CsvNumber(double.NaN));
            Assert.Equal("-Infinity", Files.CsvNumber(double.NegativeInfinity));
            Assert.Equal("0.000015", Files.CsvNumber(0.000015));
            Assert.Equal("-1.5e-7", Files.CsvNumber(-1.5e-7));
            Assert.Equal("5e-324", Files.CsvNumber(5e-324));
            Assert.Equal("10000000000000000", Files.CsvNumber(1e16));
            Assert.Equal("1.5e+21", Files.CsvNumber(1.5e21));
            Assert.Equal("123456.789", Files.CsvNumber(123_456.789));
        }

        [Fact]
        public void TheClockDriftIsTheSlopeOfTheOffsets()
        {
            // A device clock 20 ppm fast: 20 ms more every 1000 s, read every 100 s.
            var drift = new ClockDrift();
            for (var i = 0; i < 10; i++)
            {
                var host = 1_790_000_000_000.0 + i * 100_000;
                Assert.Null(drift.Add(new ClockReading(host + 5_000 + i * 2, host - 10, host + 10), 1_000_000));
            }
            Assert.True(Math.Abs(drift.Slope - 20e-6) < 1e-12);
            Assert.Equal(20, drift.Samples[0].Reading.RoundTripMs);
            Assert.Equal(900, drift.Seconds);
            // This host's clock set by NTP: a new fit, and none until it has 3 samples.
            Assert.Equal(3000, drift.Add(new ClockReading(2e12, 2e12, 2e12), 1_003_000));
            Assert.True(drift.Fit == 1 && drift.Current.Count == 1 && double.IsNaN(drift.Slope));
            Assert.Equal(12, drift.Csv().Split(new[] { '\n' }, StringSplitOptions.RemoveEmptyEntries).Length);
        }

        [Fact]
        public void ClockDifferencesReadAsSecondsThenDays()
        {
            Assert.Equal("+1.234 s", ClockDrift.Difference(1234));
            Assert.Equal("-31 d 14:16:14.931", ClockDrift.Difference(-2_729_774_931));
        }

        [Fact]
        public void TheSensorsAreNamedAsTheSpecNamesThem()
        {
            // bindings/CAPTURE.md's table of sensors: | `key` | Name |
            var named = new Dictionary<string, string>();
            foreach (var line in File.ReadAllLines(Path.Combine(CheckTests.Repository, "bindings", "CAPTURE.md")))
            {
                var cells = line.Split('|').Select(c => c.Trim()).Where(c => c.Length > 0).ToArray();
                if (cells.Length == 2 && cells[0].Length > 2 && cells[0].StartsWith("`") && cells[0].EndsWith("`"))
                    named[cells[0].Trim('`')] = cells[1];
            }
            Assert.Equal(named.OrderBy(kv => kv.Key), Configure.SensorNames.OrderBy(kv => kv.Key));
            Assert.Equal("SD Log Recording Only", Configure.PlainLabel("<html>SD Log Recording<br>Only</html>"));
        }

        [Fact]
        public void StatesAreNamedAsTheLibraryNamesThem()
        {
            Assert.Equal("FACTORY_TESTING", Text.StateName(State.FactoryTesting));
            Assert.Equal("STREAMING", Text.StateName(State.Streaming));
        }

        [Fact]
        public void ARecordingIsNamedAsShimmerCaptureWebNamesIt()
        {
            var started = DateTimeOffset.FromUnixTimeSeconds(1_793_000_000);
            Assert.Equal("Shimmer3R_2F31_20261026_073320.csv", Files.RecordingFileName("Shimmer3R", "E747AA7D2F31", started, TimeZoneInfo.Utc));
            Assert.Equal("Shimmer3_0000_20261026_073320.csv", Files.RecordingFileName("Shimmer3", null, started, TimeZoneInfo.Utc));
            Assert.StartsWith("shimmer-clock-drift-Shimmer3__recorded_-", Files.DeviceFileName("shimmer-clock-drift", "Shimmer3 (recorded)", started, "csv"));
            Assert.Equal("\"a, \"\"b\"\"\"", Files.CsvCell("a, \"b\""));
            Assert.Equal("Degrees Celsius", Files.CsvCell("Degrees Celsius"));
        }

        [Fact]
        public void ChannelsGoToThePanelsTheSpecNames()
        {
            var cases = new (string, PlotPanel?)[]
            {
                ("Accel_LN_X", PlotPanel.LowNoiseAccel), ("Accel_WR_Z", PlotPanel.WideRangeAccel), ("Gyro_Y", PlotPanel.Gyro), ("Mag_X", PlotPanel.Mag),
                ("Battery", PlotPanel.Battery), ("Pressure_BMP390", PlotPanel.Pressure), ("Temperature_BMP390", PlotPanel.Temperature),
                ("Skin_Temperature", PlotPanel.Temperature), ("Int_Exp_A12", PlotPanel.Adc), ("Ext_Exp_A7", PlotPanel.Adc),
                ("ExG1_CH1_24BIT", PlotPanel.Exg), ("ECG_LL-RA_24BIT", PlotPanel.Exg), ("ExG1_Status2", PlotPanel.Other), ("GSR_Skin_Conductance", PlotPanel.Gsr),
                ("PPG_A13", PlotPanel.Ppg), ("PPG1_A13", PlotPanel.Ppg), ("Batt_Percentage", PlotPanel.Other), ("Sound_Level", PlotPanel.SoundLevel), ("Timestamp", null),
                ("System_Timestamp_Plot", null), ("Packet_Reception_Rate_Trial", null),
            };
            foreach (var (name, panel) in cases) Assert.True(Plot.PanelFor(name) == panel, name);
        }
    }
}
