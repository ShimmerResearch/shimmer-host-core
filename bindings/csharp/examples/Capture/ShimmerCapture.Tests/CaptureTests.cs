// Shimmer Capture's check with no hardware (bindings/CAPTURE.md): every command driven against the
// recorded sensor, failing on any error; and the figures, files and panels as the spec defines them.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerCapture;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;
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

        /// <summary>A conformance trace's file by its name, from whichever family's folder holds it.</summary>
        internal static string ConformanceTrace(string name) =>
            Directory.GetFiles(Path.Combine(Repository, "conformance", "traces"), name + ".trace",
                SearchOption.AllDirectories).Single();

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
            // The Bluetooth module by the library's label, its own text after it in the log only; the
            // platform that wrote the names; and the image the update is given, by its name, its size and
            // its CRC-32.
            Assert.Contains("Bluetooth module: IF820 v1.4.16.16", steps);
            Assert.Equal(At("names: Shimmer3R, Shimmer3R, Shimmer, Shimmer Research Ltd.") + 1, At("names: Written by: Shimmer3R"));
            Assert.Contains(lines, l => l.EndsWith("Bluetooth module: IF820 v1.4.16.16 (CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1)", StringComparison.Ordinal));
            Assert.DoesNotContain(steps, s => s.Contains("CYW20820"));
            Assert.Equal(At("the module's image chosen: if820.bin, 1.3 KB, CRC-32 5d8caf24") + 1, At("update the Bluetooth module: "));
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
            // The inquiry stays as recorded: a write completes, and reads back in the configuration, but
            // the rate stays 51.2 Hz.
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
        public async Task TheAppKeepsTheRecordedSensorAsOneDeviceAcrossItsConnections()
        {
            // CAPTURE.md: the red LED toggled on one connection is still on at the next.
            var model = new CaptureModel(Path.GetTempPath());
            var first = model.Connect(Target.Recorded);
            Assert.True(await first.WaitAsync(30, f => f.Ready));
            Assert.True(await first.ReadStatusAsync());
            Assert.False(first.Figures().Status?.RedLedOn);
            Assert.True(await first.ToggleLedAsync());
            await first.DisconnectAsync();
            var again = model.Connect(Target.Recorded);
            Assert.True(await again.WaitAsync(30, f => f.Ready));
            Assert.True(await again.ReadStatusAsync());
            Assert.True(again.Figures().Status?.RedLedOn);
            await again.DisconnectAsync();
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
            // A firmware update would mend it, and the reason says so.
            Assert.Equal("the module update needs LogAndStream v1.01.022 or later on the sensor: update the firmware first", old.ModuleUpdateBlocked());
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
                Assert.Equal(File.ReadAllBytes(ConformanceTrace(name)),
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
            // One of the app's own, beside the handshake's log-start NACK opt-in (b70401).
            Assert.Single(sensor.Writes, w => w[0] == 0xB7 && w[1] != 0x04);
            Assert.DoesNotContain(sensor.Writes, w => w[0] == 0xBC);
            // The probe is the event stream turned off, which a link starts as: the markers are off.
            Assert.Equal((bool?)false, f.EventStream);

            // The configuration taken after them has both bytes' settings. The edit, checked (nothing for
            // the firmware to correct) and written: the one write the trace recorded, byte for byte.
            using (var c = device.EditConfiguration()!)
            {
                foreach (var key in new[] { "button_mode", "ttl_input", "audio_mode", "sound_level" })
                    Assert.Contains(c.Settings, s => s.Key == key);
                // Its button mode is "As before": the log triggers are held, with why, until the mode leaves it.
                Assert.DoesNotContain(c.Settings, s => s.Key == "log_triggers");
                Assert.Contains(Configure.HeldSettings(c), h => h.Key == "log_triggers" && h.Why.Contains("As before"));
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

        [Fact]
        public void AMarkerIsPlacedByItsDistanceFromTheLatestSample()
        {
            // bindings/CAPTURE.md's table: a record's ticks, the latest sample's raw Timestamp, where it
            // is drawn with that sample at 12.5 s.
            var cases = new (long Ticks, long Timestamp, double Seconds)[]
            {
                (1000000, 967232, 13.5),
                (83616, 100000, 12.0),
                (16777472, 16776960, 12.515625), // the timestamp wrapped since
                (16776960, 256, 12.484375), // before the wrap
                (1250999896491, 6782174, 12.600006103515625), // 0x0123456789AB
                (8388608, 0, -243.5), // half the 24 bits away
            };
            foreach (var (ticks, timestamp, seconds) in cases)
                Assert.True(Plot.MarkerSeconds(ticks, timestamp, 12.5) == seconds, $"{ticks} against {timestamp}: {Plot.MarkerSeconds(ticks, timestamp, 12.5)}, not {seconds}");

            // Edges and losses of edges are drawn; the inputs' state and heartbeats are only listed.
            Assert.Equal(new[] { true, false, false, true }, new[] { 1, 2, 3, 4 }.Select(Plot.Drawn));
            // A label closer than 40 pixels to the last one drawn is left out; its line is drawn.
            Assert.Equal(new[] { true, false, true, false, true }, Plot.Labelled(new[] { 0.0, 39, 40, 79, 81 }));
        }

        [Fact]
        public void AMarkersTimeIsItsTicksAndTheFilesOffset()
        {
            // bindings/CAPTURE.md's table: unix_ms and time_utc of a live record and of a file's.
            var cases = new (long Ticks, long Offset, string UnixMs, string TimeUtc)[]
            {
                (58812707639296, 0, "1794821400125.000", "2026-11-16T09:30:00.125Z"),
                (58812707639297, 0, "1794821400125.031", "2026-11-16T09:30:00.125Z"),
                (58812707639296, -117964800, "1794817800125.000", "2026-11-16T08:30:00.125Z"),
            };
            foreach (var (ticks, offset, unixMs, timeUtc) in cases)
            {
                var cells = Files.EventsCsvRow("live", new EventRecord(1, 0, 0, ticks, 0, 1, 0, "Button pressed"), offset).Split(',');
                Assert.Equal((unixMs, timeUtc), (cells[9], cells[10]));
            }
        }

        [Fact]
        public void TheMarkersAreSavedAsCsvAsShimmerCaptureWebSavesThem()
        {
            // Named for the source and the time in UTC, : and . made -.
            var at = new DateTimeOffset(2026, 11, 16, 17, 30, 0, 125, TimeSpan.FromHours(8));
            Assert.Equal("events_live_2026-11-16T09-30-00-125Z.csv", Files.EventsCsvName("live", at));
            Assert.Equal("events_file_2026-11-16T09-30-00-125Z.csv", Files.EventsCsvName("file", at));

            // Every record since the list was emptied, the oldest first, not only the 200 listed.
            var markers = new EventMarkers();
            markers.Opened();
            markers.Add(new EventRecord(EventRecord.KindEdge, 0, 0, 58812707639296, EventRecord.ChannelButton, 1, 0, "Button pressed"));
            markers.Add(new EventRecord(EventRecord.KindEdgesLost, 0x81, 1, 58812707639297, EventRecord.ChannelNone, 2, 3, "Edges lost, 3"));
            for (var sequence = 2; sequence < 250; sequence++)
                markers.Add(new EventRecord(EventRecord.KindHeartbeat, 0, sequence, 58812707639298, EventRecord.ChannelNone, 0, 0, "Heartbeat"));
            var csv = markers.Csv();
            Assert.EndsWith("\r\n", csv);
            var lines = csv.Split("\r\n");
            Assert.Equal(1 + 250 + 1, lines.Length);
            Assert.Equal("source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped", lines[0]);
            Assert.Equal("live,0,1,Button pressed,0,1,0,0x00,58812707639296,1794821400125.000,2026-11-16T09:30:00.125Z,0", lines[1]);
            // No channel is an empty cell; the library's words are a cell as the recording's are.
            Assert.Equal("live,1,4,\"Edges lost, 3\",,0,1,0x81,58812707639297,1794821400125.031,2026-11-16T09:30:00.125Z,3", lines[2]);
            Assert.StartsWith("live,249,3,Heartbeat,,", lines[250]);
            Assert.DoesNotContain(csv.Replace("\r\n", ""), c => c == '\n' || c == '\r');

            // An event file's: the source file, its records' times with its rtc_offset_ticks.
            markers.Load("000", FileRecords.ParseEventFile(TraceBytes("file_records_event_files")));
            lines = markers.Csv().Split("\r\n");
            Assert.Equal(1 + 17 + 1, lines.Length);
            Assert.Equal("file,0,1,Button pressed,0,1,0,0x00,58764666458276,1793355299630.005,2026-10-30T10:14:59.630Z,0", lines[1]);
            Assert.StartsWith("file,16,3,End of file,,0,0,0x80,", lines[17]);
        }

        [Fact]
        public async Task TheMarkersAreSavedWhereARecordingIs()
        {
            using var sensor = Target.CreateRecorded();
            var device = new Device(Target.Recorded);
            await device.ConnectAsync(sensor);
            Assert.Throws<InvalidOperationException>(() => device.SaveMarkers(Path.GetTempPath()));
            Assert.True(await device.SetEventStreamAsync(true));
            Assert.True(await device.WaitAsync(5, x => x.Markers >= 3));
            var folder = Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid());
            var at = new DateTimeOffset(2026, 11, 16, 9, 30, 0, 125, TimeSpan.Zero);
            var path = device.SaveMarkers(folder, at);
            Assert.Equal(Path.Combine(folder, "events_live_2026-11-16T09-30-00-125Z.csv"), path);
            var lines = File.ReadAllText(path).Split("\r\n");
            Assert.Equal(new[] { "Initial state", "Button pressed", "Button released" }, lines.Skip(1).Take(3).Select(l => l.Split(',')[3]));
            Assert.All(lines.Skip(1).Take(3), l => Assert.StartsWith("live,", l));
            Assert.True(await device.SetEventStreamAsync(false));
            await device.DisconnectAsync();
        }

        /// <summary>The bytes of a call in a file-records trace (conformance/traces), its last field's hex decoded as the binding's conformance replay decodes it.</summary>
        internal static byte[] TraceBytes(string trace, int call = 0)
        {
            var fields = File.ReadLines(CheckTests.ConformanceTrace(trace))
                .Where(l => l.StartsWith("call\t", StringComparison.Ordinal)).ElementAt(call).Split('\t');
            return Convert.FromHexString(fields[fields.Length - 1]);
        }

        private static string Write(string folder, string name, byte[] bytes)
        {
            Directory.CreateDirectory(folder);
            var path = Path.Combine(folder, name);
            File.WriteAllBytes(path, bytes);
            return path;
        }

        [Fact]
        public void AFileIsOpenedByItsExtensionAndSummarised()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid());
            var device = new Device(Target.Recorded);

            // Which it is goes by the extension, in any case: .WAV, .AFP, anything else an event file.
            Assert.Equal(new[] { CompanionFile.Wav, CompanionFile.Wav, CompanionFile.Fingerprint, CompanionFile.Fingerprint, CompanionFile.Events, CompanionFile.Events },
                new[] { "000.WAV", "000.wav", "000.AFP", "x.Afp", "000", "000.bin" }.Select(OpenedFile.KindOf));

            // An event file: its header's fields, and its records in place of the list.
            var events = device.OpenFile(Write(folder, "000", TraceBytes("file_records_event_files")));
            Assert.Null(events.Refusal);
            var lines = events.Summary();
            Assert.Equal("000", lines[0]);
            Assert.Equal(new[] { "version: 1", "header_length: 64", "record_length: 16", "hardware_version: 10", "file_open_ticks: 58764666478592" }, lines.Skip(1).Take(5));
            Assert.Equal("complete: 1", lines[lines.Count - 1]);
            Assert.Equal(17, device.Markers().Count);
            Assert.Equal("000", device.MarkersFile());
            Assert.Equal((16, "End of file"), (device.Markers()[0].Sequence, device.Markers()[0].What));

            // A WAV, by its header with the file's length: its fields, text as it is.
            var wav = device.OpenFile(Write(folder, "000.wav", TraceBytes("file_records_audio_wav_headers")));
            Assert.Equal(CompanionFile.Wav, wav.Kind);
            lines = wav.Summary();
            Assert.Equal("000.wav", lines[0]);
            Assert.Contains("format_version: 1", lines);
            Assert.Contains("mac: CF9B9E3615BC", lines);
            Assert.Contains("gain: -8", lines);
            Assert.DoesNotContain(lines, l => l.StartsWith("CHUNK", StringComparison.Ordinal));

            // A fingerprint file: its header's fields, then its CHUNK and LANDMARK records counted.
            var afp = device.OpenFile(Write(folder, "000.Afp", TraceBytes("file_records_audio_fingerprint_files")));
            Assert.Equal(CompanionFile.Fingerprint, afp.Kind);
            lines = afp.Summary();
            Assert.Contains("layout_version: 1", lines);
            Assert.Equal(new[] { "CHUNK records: 2", "LANDMARK records: 3" }, lines.Skip(lines.Count - 2));
            Assert.Equal(device.Opened(), afp);

            // Neither changes the list: it still shows the event file.
            Assert.Equal((17, "000"), (device.Markers().Count, device.MarkersFile()));
        }

        [Fact]
        public void AFileTheLibraryRefusesLeavesTheListAsItWas()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid());
            var device = new Device(Target.Recorded);
            device.OpenFile(Write(folder, "000", TraceBytes("file_records_event_files")));

            // No event file: "0001020304050607", which the trace has refused.
            var refused = device.OpenFile(Write(folder, "001", TraceBytes("file_records_event_files", 5)));
            Assert.Null(refused.Records);
            Assert.StartsWith("not an event file", refused.Refusal);
            Assert.Equal(new[] { "001", refused.Refusal }, refused.Summary());
            Assert.Equal((17, "000"), (device.Markers().Count, device.MarkersFile()));

            // A WAV header too short, and a fingerprint file that is a WAV.
            var wav = device.OpenFile(Write(folder, "001.WAV", new byte[100]));
            Assert.StartsWith("an audio WAV's header is 512 bytes", wav.Refusal);
            var afp = device.OpenFile(Write(folder, "001.AFP", TraceBytes("file_records_audio_wav_headers")));
            Assert.StartsWith("not a fingerprint file", afp.Refusal);
            Assert.Equal((17, "000"), (device.Markers().Count, device.MarkersFile()));
        }

        [Fact]
        public void AnEventFilesRecordsReplaceTheListUntilALiveRecord()
        {
            var markers = new EventMarkers();
            markers.Opened();
            markers.Add(new EventRecord(EventRecord.KindInputsState, 0, 0, 1000, EventRecord.ChannelNone, 0, 0, "Initial state"));
            markers.Add(new EventRecord(EventRecord.KindEdge, 0, 2, 2000, EventRecord.ChannelButton, 1, 0, "Button pressed"));
            Assert.Equal((2, 1, "live"), (markers.Count, markers.Lost, markers.Source));

            // The file's records replace the list, which says it shows that file; the lost count goes.
            markers.Load("003", FileRecords.ParseEventFile(TraceBytes("file_records_event_files")));
            Assert.Equal((17, 0, "file", "003"), (markers.Count, markers.Lost, markers.Source, markers.File));
            Assert.Equal(Enumerable.Range(0, 17).Reverse(), markers.NewestFirst().Select(m => m.Sequence));
            Assert.Equal(17, markers.All.Count);

            // A live record after it empties the list and starts it afresh.
            markers.Add(new EventRecord(EventRecord.KindEdge, 0, 3, 3000, EventRecord.ChannelButton, 0, 0, "Button released"));
            Assert.Equal((1, "live", (string?)null), (markers.Count, markers.Source, markers.File));
            Assert.Equal(new[] { 3 }, markers.All.Select(r => r.Sequence));
            Assert.Equal(0, markers.Lost);
        }
    }

    public class SdCardTests
    {
        private const string Trial = "data/DefaultTrial_1790927000";
        private const string Session = Trial + "/Shimmer_2F31-000";

        /// <summary>The SD card's listings, downloads and deletes the recorded sensor was sent from the <paramref name="from"/>th write, each with its path.</summary>
        private static List<string> SdCalls(RecordedSensor sensor, int from) =>
            sensor.Writes.Skip(from).Select(w =>
            {
                var call = w[0] switch { 0xCC => "list", 0xC4 => "download", 0xCA => "delete", _ => null };
                var path = System.Text.RegularExpressions.Regex.Match(System.Text.Encoding.Latin1.GetString(w), "(data|events|audio)/[ -~]*$");
                return call == null || !path.Success ? null : $"{call} {path.Value}";
            }).Where(c => c != null).Select(c => c!).ToList();

        /// <summary>
        /// bindings/CAPTURE.md: a file is made only inside the folder chosen. A path from a device that
        /// is not what it says, which would leave it, is refused and nothing is made: by the library's
        /// word on the path, and by the app's own check of where the file would lie.
        /// </summary>
        [Fact]
        public async Task ACardPathThatWouldLeaveTheChosenFolderMakesNothing()
        {
            var root = Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid());
            var chosen = Path.Combine(root, "chosen");
            Directory.CreateDirectory(chosen);
            try
            {
                using var sensor = Target.CreateRecorded();
                var device = new Device(Target.Recorded);
                await device.ConnectAsync(sensor);
                foreach (var consensys in new[] { false, true })
                {
                    // A rooted path leaves the folder only in the card's own layout: Consensys's puts every
                    // card path under <stamp>/<MAC>/, rooted or not (bindings/CAPTURE.md), as Python's
                    // test of the same rule has it.
                    var paths = new List<string> { "../escaped", "data/../../escaped", @"..\escaped", "data//000" };
                    if (!consensys) paths.Add(Path.Combine(root, "rooted"));
                    foreach (var hostile in paths)
                    {
                        var card = new SdCard(device)
                        {
                            Run = new SdRun(null, chosen, "stamp", consensys, new[] { new SdFile(hostile, 4) }),
                        };
                        var problem = await card.ResumeAsync();
                        Assert.NotNull(problem);
                        Assert.Contains("outside", problem);
                    }
                }
                await device.DisconnectAsync();
                Assert.Equal(new[] { chosen }, Directory.GetFileSystemEntries(root));
                Assert.Empty(Directory.GetFileSystemEntries(chosen));

                // The app's own check, whatever the library says, in the platform's terms: a backslash
                // separates only on Windows, and elsewhere is a character of the name.
                var outside = new List<string> { "../escaped", "a/../../escaped", "", Path.Combine(root, "rooted"), "/" };
                if (OperatingSystem.IsWindows()) outside.Add(@"..\x");
                foreach (var hostile in outside)
                {
                    Assert.Null(SdCard.Inside(chosen, hostile));
                }
                Assert.Equal(Path.Combine(chosen, "data", "000"), SdCard.Inside(chosen, "data/000"));
                Assert.Equal(Path.Combine(chosen, "000"), SdCard.Inside(chosen, "data/../000"));
            }
            finally
            {
                Directory.Delete(root, true);
            }
        }

        /// <summary>
        /// The recorded sensor's card with Consensys backup layout on, as sd_card_browsed and
        /// sd_card_companions hold it: down to a session, both its files downloaded, the session's
        /// folders under events/ and audio/ listed first; then the files and their folders deleted.
        /// </summary>
        private static async Task<(Device Device, SdCard Card)> DownloadAndDeleteTheBrowsedSession(RecordedSensor sensor, string into)
        {
            var device = new Device(Target.Recorded);
            await device.ConnectAsync(sensor);
            Assert.Equal(((bool?)true, (bool?)true), (device.Figures().EventChannel, device.Figures().Audio));
            var card = new SdCard(device);
            Assert.Null(await card.OpenAsync());
            foreach (var path in new[] { "data", Trial, Session }) Assert.Null(await card.OpenFolderAsync(path));
            foreach (var e in card.Entries) card.Selected.Add(SdCard.Child(Session, e.Name));
            Assert.True(card.Consensys);

            var from = sensor.Writes.Count;
            Assert.Null(await card.DownloadAsync(into));
            Assert.Equal(new[]
            {
                "list events/DefaultTrial_1790927000/Shimmer_2F31-000", "list audio/DefaultTrial_1790927000/Shimmer_2F31-000",
                $"download {Session}/000", $"download {Session}/001",
            }, SdCalls(sensor, from));
            var run = card.Run!;
            Assert.Equal(new[] { $"{Session}/000", $"{Session}/001" }, run.Verified);
            // The session's two event files stay on the card; the card has no audio for it.
            Assert.Equal(2, run.CompanionsLeft);
            Assert.EndsWith("2 file(s) written beside them left on the card (Consensys backup layout).", run.Summary);

            from = sensor.Writes.Count;
            Assert.Null(await card.DeleteVerifiedAsync());
            Assert.Equal(new[] { $"delete {Session}/000", $"delete {Session}/001", $"delete {Session}", $"delete {Trial}" }, SdCalls(sensor, from));
            Assert.Equal(("data", 18), (card.At, card.Entries.Count));
            return (device, card);
        }

        [Fact]
        public async Task WithConsensysBackupLayoutTheFilesWrittenBesideASessionStayAndAreCounted()
        {
            using var sensor = Target.CreateRecorded();
            var (device, _) = await DownloadAndDeleteTheBrowsedSession(sensor, Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid()));
            Assert.True(device.Figures().Errors == 0, device.Figures().LastError);
            await device.DisconnectAsync();
        }

        [Fact]
        public async Task WithoutItEachDataFileBringsTheFilesWrittenBesideIt()
        {
            using var sensor = Target.CreateRecorded();
            var into = Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid());
            var (device, card) = await DownloadAndDeleteTheBrowsedSession(sensor, into);

            const string trial = "data/Trial_00";
            const string session = trial + "/Shimmer_2F31-000";
            card.Consensys = false;
            foreach (var path in new[] { trial, session }) Assert.Null(await card.OpenFolderAsync(path));
            Assert.Equal(new[] { "000", "001" }, card.Entries.Select(e => e.Name));
            foreach (var e in card.Entries) card.Selected.Add(SdCard.Child(session, e.Name));

            // The session's folders under events/ and audio/ listed first; then each data file, its
            // event file, its WAV and its fingerprint file, not the card's order (000.AFP, 000.WAV).
            var from = sensor.Writes.Count;
            Assert.Null(await card.DownloadAsync(into));
            Assert.Equal(new[] { "list events/Trial_00/Shimmer_2F31-000", "list audio/Trial_00/Shimmer_2F31-000" }
                .Concat(CaptureCheck.SessionWithCompanions.Select(p => "download " + p)), SdCalls(sensor, from));
            var run = card.Run!;
            Assert.Equal(CaptureCheck.SessionWithCompanions, run.Verified);
            Assert.Equal(0, run.CompanionsLeft);
            // Each at its path on the card, and read by the library's reader for its kind.
            Assert.Equal(CaptureCheck.SessionWithCompanionsRead,
                CaptureCheck.SessionWithCompanions.Select(p => CaptureCheck.Read(Path.Combine(into, p.Replace('/', Path.DirectorySeparatorChar)))));

            // The eight deleted in that order, then the session's folders under data/, events/ and
            // audio/, then the trial's under data/: events/Trial_00 was never listed, so it stays.
            from = sensor.Writes.Count;
            Assert.Null(await card.DeleteVerifiedAsync());
            Assert.Equal(CaptureCheck.SessionWithCompanions.Select(p => "delete " + p)
                .Concat(new[] { $"delete {session}", "delete events/Trial_00/Shimmer_2F31-000", "delete audio/Trial_00/Shimmer_2F31-000", $"delete {trial}" }),
                SdCalls(sensor, from));
            Assert.Equal(("data", 17), (card.At, card.Entries.Count));
            Assert.DoesNotContain(card.Entries, e => e.Name == "Trial_00");
            card.Consensys = true;
            Assert.True(device.Figures().Errors == 0, device.Figures().LastError);
            await device.DisconnectAsync();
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
