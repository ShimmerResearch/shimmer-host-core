// ShimmerSession, the host over a link, against RecordedSensor answering from recorded sessions
// (conformance/traces): the handshake, a stream, a stop, every command, a dropped link, a link that
// does not open, bytes a byte at a time, the Bluetooth module's update; the recorded device (the
// core's, C ABI 25) keeping its state across links, and its test hooks; SerialLink over a stream
// carrying the recorded sensor's bytes; each link to bindings/HOST.md's rules.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class SessionTests
    {

        private static string Trace(string name) => File.ReadAllText(TraceReplayTests.TracePath(name));

        private static RecordedSensor Sensor(params string[] traces) =>
            new RecordedSensor((traces.Length == 0 ? new[] { "shimmer3r_session", "status_read_on_demand_while_ready" } : traces).Select(Trace));

        private static async Task<T> Within<T>(Task<T> task, int ms = 15000)
        {
            if (await Task.WhenAny(task, Task.Delay(ms)) != task) throw new TimeoutException($"not done within {ms} ms");
            return await task;
        }

        private static Task Within(Task task, int ms = 15000) => Within(task.ContinueWith(t => { t.GetAwaiter().GetResult(); return true; }), ms);

        [Fact]
        public async Task TheHandshakeAgainstTheRecordedShimmer3RThenAStreamAndAStop()
        {
            using var link = Sensor();
            await using var s = new ShimmerSession(link);
            var samples = 0;
            s.Sample += _ => Interlocked.Increment(ref samples);
            await Within(s.OpenAsync());
            Assert.Equal(State.Ready, s.State);
            Assert.StartsWith("Shimmer3R ", s.Identity);
            Assert.True(s.SamplingRate > 0);
            Assert.NotNull(s.Battery);
            await Within(s.StartStreamingAsync());
            await Task.Delay(1500);
            Assert.True(samples > 30, $"{samples} samples in 1.5 s at {s.SamplingRate} Hz");
            await Within(s.StopStreamingAsync());
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task ReadsTheBatteryAndTheStatusOnRequest()
        {
            using var link = Sensor();
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            var battery = await Within(s.ReadBatteryAsync());
            Assert.InRange(battery.Volts, 3, 4.5);
            var status = await Within(s.ReadStatusAsync());
            Assert.Equal(status, s.Status);
        }

        [Fact]
        public async Task ReadsTheDevicesClockAndSetsIt()
        {
            using var link = Sensor("shimmer3r_session", "clock_read_and_set");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            // The device keeps its clock, which the handshake set and which runs: read as now, not as
            // recorded (2026-10-02 12:00:00 UTC), as the old replay read it.
            var read = await Within(s.ReadRealTimeClockAsync());
            Assert.InRange(read - DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(), -3000, 1000);
            await Within(s.SetRealTimeClockAsync());
            Assert.Equal(0x8F, link.Writes.Last()[0]); // SET_RWC
            await Task.Delay(50);
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task StartsAndStopsSdLoggingAndStaysReady()
        {
            using var link = Sensor("shimmer3r_session", "logging_started", "logging_stopped");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            var started = await Within(s.StartLoggingAsync());
            Assert.True(started.Complete, started.Message);
            Assert.StartsWith("SD logging start: acknowledged", started.Message);
            Assert.Equal(new byte[] { 0x8F, 0x92 }, link.Writes.Skip(link.Writes.Count - 2).Select(w => w[0])); // the clock set, then the start
            Assert.Equal(State.Ready, s.State);
            Assert.Equal(new LoggingResult(true, "SD logging stop: acknowledged"), await Within(s.StopLoggingAsync()));
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task TheRecordedSensorSendsAStreamInWholePacketsSoAStopAfterAllOfItIsAcknowledged()
        {
            // A start answered with an ACK and 20 five-byte packets, then 3 bytes of a 21st, as a
            // recording cut inside a packet ends. A trace with no header line is a protocol trace.
            string Packet(int n) => $"00{n:x2}aabbcc";
            var stream = string.Concat(Enumerable.Range(0, 20).Select(Packet)) + "00ffaa";
            var recorded = string.Join("\n", "write\t07", "call\treceive\t10\t0\tff", $"call\treceive\t20\t0\t{stream}");
            using var sensor = new RecordedSensor(new[] { recorded });
            var received = new List<byte>();
            await sensor.OpenAsync(b => { lock (received) received.AddRange(b); }, _ => { });
            // Waits for the bytes, however slow the machine, then a little longer for any that should not come.
            async Task Received(int count)
            {
                for (var waited = 0; waited < 5000; waited += 20)
                {
                    lock (received) if (received.Count >= count) break;
                    await Task.Delay(20);
                }
                await Task.Delay(60);
            }
            await sensor.WriteAsync(new byte[] { 0x07 });
            await Received(1 + 20 * 5);
            lock (received) Assert.Equal(1 + 20 * 5, received.Count); // the ACK and 20 whole packets
            await sensor.WriteAsync(new byte[] { 0x20 });
            await Received(1 + 20 * 5 + 1);
            // The STOP's ACK, not the rest of a packet. A bare ff: this link never turned the link checksum
            // on, where the old replay sent ff f4, the ACK under the recorded handshake's 1-byte checksum.
            lock (received) Assert.Equal(new byte[] { 0xCC, 0xFF }, received.Skip(received.Count - 2));
            lock (received) Assert.Equal(1 + 20 * 5 + 1, received.Count);
        }

        [Fact]
        public async Task TheRecordedSensorAnswersWritesInTheOrderTheyWereMade()
        {
            // GET_SHIMMER_VERSION twice, then GET_FW_VERSION, all made before a reply has come: answered in
            // that order, as a device answers, though GET_FW_VERSION's reply was recorded sooner after its
            // write (DEV-1741). The later two come from reporting the sends before them.
            using var sensor = new RecordedSensor(new[] { Trace("shimmer3r_session") });
            var received = new List<byte>();
            var all = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            const string expected = "ff250a" + "ff250a" + "ff2f030001000110";
            await sensor.OpenAsync(b =>
            {
                lock (received)
                {
                    received.AddRange(b);
                    if (received.Count >= expected.Length / 2) all.TrySetResult(true);
                }
            }, _ => { });
            foreach (var write in new byte[] { 0x3F, 0x3F, 0x2E }) await sensor.WriteAsync(new[] { write });
            await Task.WhenAny(all.Task, Task.Delay(5000));
            lock (received) Assert.Equal(expected, Convert.ToHexString(received.ToArray()).ToLowerInvariant());
        }

        [Fact]
        public async Task RunsTheFactoryTestCompletesWithItsReportAndIsReadyAgain()
        {
            // The chips suite, its report in 20-byte reads, then a status the device pushed.
            using var link = Sensor("factory_test_split_with_a_status_after_it");
            await using var s = new ShimmerSession(link);
            var states = new List<State>();
            s.EventReceived += e => { if (e.Type == EventType.StateChanged) states.Add(e.State!.Value); };
            await Within(s.OpenAsync());
            var result = await Within(s.FactoryTestAsync(2));
            Assert.Equal(0xA8, link.Writes.Last()[0]); // SET_FACTORY_TEST
            Assert.Equal((true, FactoryTestOutcome.Complete, 2, FactoryTestVerdict.Pass, 0L),
                (result.Complete, result.Outcome, result.Suite, result.Verdict, result.FailureMask));
            Assert.Matches(@"^//\*+ TEST START \*+//\r\n", result.Report);
            Assert.Matches(@"\r\nOverall Result = PASS\r\n//\*+ TEST END \*+//\r\n$", result.Report);
            Assert.Contains(State.FactoryTesting, states);
            Assert.Equal(State.Ready, s.State);
            await Task.Delay(50);
            Assert.True(s.Status?.SdPresent, "the status pushed after the report");
        }

        [Fact]
        public async Task ReadsTheBluetoothModulesVersionAndTheMacAddressAndTogglesTheRedLed()
        {
            using var link = Sensor("bt_version_read", "red_led_toggled");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            Assert.Equal("E747AA7D2F31", s.MacAddress);
            Assert.Equal("CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1", await Within(s.ReadBluetoothModuleVersionAsync()));
            Assert.Equal(new CommandResult(true, "red LED toggle: acknowledged; the device's status says whether it is on"), await Within(s.ToggleLedAsync()));
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task AShimmer3HoldingThePre2025LowNoiseAccelDefaultIsWarnedOfAndOneWithoutItIsNot()
        {
            using (var link = Sensor("calibration_warning_stale_ln_accel_default"))
            {
                await using var s = new ShimmerSession(link);
                Assert.Empty(s.CalibrationWarnings);
                await Within(s.OpenAsync());
                var warning = Assert.Single(s.CalibrationWarnings);
                Assert.Equal(CalibrationWarning.StaleLowNoiseAccelDefault, warning.Key);
                // Only a warning: the calibration stays in force.
                Assert.Contains(s.Calibrations, c => c.Sensor == "accel_ln" && c.Own && c.InForce.Offset.All(o => o == 2253));
            }
            using (var link = Sensor("calibration_warning_none"))
            {
                await using var s = new ShimmerSession(link);
                await Within(s.OpenAsync());
                Assert.Empty(s.CalibrationWarnings);
            }
        }

        [Fact]
        public async Task TheSensorsClockTimeSetBeforeOpeningGivesTheRealTimeChannelAndAStreamWithNoClockReadIsPlacedByTheHost()
        {
            // C ABI 32: no clock read anchors the stream, so the first packet's arrival on the host's clock places it.
            using var link = Sensor();
            await using var s = new ShimmerSession(link);
            Assert.False(s.SensorClockTime);
            s.SensorClockTime = true;
            Assert.True(s.SensorClockTime);
            await Within(s.OpenAsync());
            Assert.Equal(new Channel("RealTime", Format.Calibrated, "ms"), s.Channels[s.Channels.Count - 1]);
            Assert.Null(s.Timeline);
            await Within(s.StartStreamingAsync());
            await Task.Delay(500);
            await Within(s.StopStreamingAsync());
            Assert.Equal(TimelineSource.Host, s.Timeline?.Source);
        }

        [Fact]
        public async Task AListingTheCardRefusesThrowsWithItsResultAndTheFirmwaresStatus()
        {
            const string session = "DefaultTrial_1790927000/Shimmer_2F31-000";
            using var link = Sensor("sd_card_companions");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            Assert.Equal(2, (await Within(s.SdListAllAsync($"events/{session}"))).Count);
            // The card has no audio folder for this session: FatFs FR_NO_PATH, not a listing that failed.
            var e = await Assert.ThrowsAsync<SdListingException>(() => Within(s.SdListAllAsync($"audio/{session}")));
            Assert.IsAssignableFrom<ShimmerSessionException>(e); // still a session exception, with the listing's message
            Assert.Equal(e.Result.Message, e.Message);
            Assert.StartsWith($"SD listing of audio/{session}: refused", e.Message);
            Assert.Equal(5, e.Status);
            Assert.False(e.Result.Complete);
            Assert.Equal($"audio/{session}", e.Path);
            Assert.Equal(0, e.Listed);
        }

        [Fact]
        public async Task ReadsTheSdCardsFreeSpaceListsADirectoryWholeAndDownloadsAFileInOrder()
        {
            using var link = Sensor("sd_free_space", "sd_list_directory_paged", "sd_download_two_windows");
            await using var s = new ShimmerSession(link);
            var states = new List<State>();
            s.EventReceived += e => { if (e.Type == EventType.StateChanged) states.Add(e.State!.Value); };
            await Within(s.OpenAsync());
            var free = await Within(s.SdFreeSpaceAsync());
            Assert.Equal((int)SdCommand.FreeSpace, free.Command);
            Assert.Equal(new double[] { 15558144, 15558656 }, free.Figures);
            var entries = await Within(s.SdListAllAsync("data"));
            Assert.Equal(19, entries.Count);
            Assert.Equal("DefaultTrial_1790927000", entries[0].Name);
            Assert.Equal("Trial_16", entries.Last().Name);

            const string path = "data/DefaultTrial_1790927000/Shimmer_2F31-000/002";
            var chunks = new List<(long Offset, byte[] Bytes)>();
            var result = await Within(s.SdDownloadAsync(path, 0, (offset, bytes) => chunks.Add((offset, bytes))));
            Assert.True(result.Complete);
            Assert.Equal(new double[] { 132072, 2, 0, 0 }, result.Figures);
            long at = 0;
            foreach (var (offset, bytes) in chunks)
            {
                Assert.Equal(at, offset); // in order, with no gap
                for (var i = 0; i < bytes.Length; i++) Assert.Equal((byte)((at + i) * 7 % 251), bytes[i]);
                at += bytes.Length;
            }
            Assert.Equal(132072, at);
            Assert.Contains(State.Transferring, states);
            Assert.Equal(State.Ready, s.State);
            Assert.Equal($"2026-11-03_14.25.01/e747aa7d2f31/{path}", s.SdBackupPath(path, "2026-11-03_14.25.01"));
        }

        [Fact]
        public async Task ReadsWritesAndRestoresTheNamesAndArmsTheRebootOnDisconnect()
        {
            using var link = Sensor("shimmer3r_session", "names_view");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            Assert.Null(s.NamesPlatform);
            var read = await Within(s.ReadNamesAsync());
            Assert.True(read.Complete, read.Message);
            Assert.Equal(NamePlatform.Shimmer3R, s.NamesPlatform);
            Assert.Equal(s.StockName(NameField.BtClassic), s.NameRecord!.Names.BtClassic);
            var acme = new Names("Acme", "AcmeBLE", "Acme", "Acme Health Ltd.");
            Assert.Equal("Acme-2F31-BT", s.NamePreview(NameField.BtClassic, acme.BtClassic));
            var written = await Within(s.WriteNamesAsync(acme));
            Assert.True(written.Complete, written.Message);
            Assert.Equal(acme, s.NameRecord!.Names);
            Assert.True((await Within(s.SetRebootOnDisconnectAsync(true))).Complete);
            var restored = await Within(s.RestoreStockNamesAsync());
            Assert.True(restored.Complete, restored.Message);
        }

        [Fact]
        public async Task ProbesTheEventChannelReadsItsStatusAndHearsItsRecords()
        {
            using var link = Sensor("event_channel_status_read", "event_channel_opted_in_and_out");
            await using var s = new ShimmerSession(link);
            var records = new List<EventRecord>();
            s.EventRecordReceived += r => { lock (records) records.Add(r); };
            await Within(s.OpenAsync());
            Assert.Null(s.EventChannel);
            // Before the device has said it has the event channel the library does not send the read.
            var writes = link.Writes.Count;
            var refused = await Assert.ThrowsAsync<ShimmerSessionException>(() => Within(s.ReadEventChannelStatusAsync()));
            Assert.Equal("read_event_channel_status() not sent; the device has not said whether it has the event channel (probe_event_channel)", refused.Message);
            Assert.Equal(writes, link.Writes.Count);
            Assert.Equal(State.Ready, s.State);

            var probe = await Within(s.ProbeEventChannelAsync());
            Assert.Equal((true, false), (probe.Complete, probe.Enabled));
            Assert.True(s.EventChannel);
            using (var c = s.EditConfiguration()!)
            {
                Assert.Contains(c.Settings, setting => setting.Key == "button_mode");
                c.Set("button_mode", 5);
                c.Set("log_triggers", 1);
                c.Set("button_start", 1);
                Assert.Equal(1, s.ApplyFirmwareRules(c));
                Assert.Equal(0, c.Get("button_start"));
            }
            var status = await Within(s.ReadEventChannelStatusAsync());
            Assert.Equal((3, true, 4, 2), (status.InputsEnabled, status.Streaming, status.NextSequence, status.LinkLost));
            Assert.StartsWith("inputs 0x03, streaming", status.Summary);

            var on = await Within(s.SetEventStreamAsync(true));
            Assert.Equal((true, true), (on.Complete, on.Enabled));
            await Task.Delay(100);
            lock (records) Assert.Equal("Initial state", Assert.Single(records).Description);
            var off = await Within(s.SetEventStreamAsync(false));
            Assert.Equal((true, false), (off.Complete, off.Enabled));
            Assert.Equal(State.Ready, s.State);
            Assert.Equal("events/T_1/S-000/001", s.SdCompanionPath("data/T_1/S-000/001", 0));
            Assert.Equal("data/T_1/S-000/001", s.SdDataPathForCompanion("audio/T_1/S-000/001.WAV"));
        }

        [Fact]
        public async Task ProbesAudioAndReadsTheRecordersStatus()
        {
            using var link = Sensor("audio_status_read");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            Assert.Null(s.Audio);
            var refused = await Assert.ThrowsAsync<ShimmerSessionException>(() => Within(s.ReadAudioStatusAsync()));
            Assert.Equal("read_audio_status() not sent; the device has not said whether it records audio (probe_audio)", refused.Message);
            Assert.Equal(new AudioSupport(true, "audio recording: answered GET_AUDIO_STATUS; the firmware records audio"), await Within(s.ProbeAudioAsync()));
            Assert.True(s.Audio);
            using (var c = s.EditConfiguration()!) Assert.Contains(c.Settings, setting => setting.Key == "audio_mode");
            var status = await Within(s.ReadAudioStatusAsync());
            Assert.Equal((2, 2, 4, 240L), (status.Mode, status.State, status.Fault, status.Seconds));
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task RunsTheEventMarkersAndAudioViewAgainstTheTraceRecordedForIt()
        {
            using var link = Sensor("events_and_audio_view");
            await using var s = new ShimmerSession(link);
            var records = new List<EventRecord>();
            s.EventRecordReceived += r => { lock (records) records.Add(r); };
            await Within(s.OpenAsync());
            // The two probes: the version answers for audio, with nothing sent, and the device for the event channel.
            var writes = link.Writes.Count;
            Assert.True((await Within(s.ProbeAudioAsync())).Supported);
            Assert.Equal(writes, link.Writes.Count);
            Assert.True((await Within(s.ProbeEventChannelAsync())).Complete);
            Assert.Equal(((bool?)true, (bool?)true), (s.EventChannel, s.Audio));

            // The configuration taken afresh, edited, checked and written.
            using (var c = s.EditConfiguration()!)
            {
                c.Set("button_mode", 5);
                c.Set("ttl_input", 1);
                c.Set("audio_mode", 1);
                Assert.False(Configuration.AudioModeRecordsSpeech(c.Get("audio_mode")));
                Assert.Equal(0, s.ApplyFirmwareRules(c));
                var written = await Within(s.WriteConfigurationAsync(c.Bytes));
                Assert.True(written.Complete, written.Message);
            }
            using (var c = s.EditConfiguration()!)
                Assert.Equal((5L, 1L, 1L), (c.Get("button_mode"), c.Get("ttl_input"), c.Get("audio_mode")));

            // Event markers on: the inputs' state with the ACK, then a press and its release.
            var on = await Within(s.SetEventStreamAsync(true));
            Assert.Equal((true, true), (on.Complete, on.Enabled));
            for (var waited = 0; waited < 5000; waited += 50)
            {
                lock (records) if (records.Count >= 3) break;
                await Task.Delay(50);
            }
            lock (records)
            {
                Assert.Equal(new[] { "Initial state", "Button pressed", "Button released" }, records.Select(r => r.Description));
                Assert.Equal(new[] { 0, 1, 2 }, records.Select(r => r.Sequence));
                Assert.Equal(new[] { false, true, false }, records.Select(r => r.ButtonHeld));
                Assert.True(records[1].Ticks < records[2].Ticks);
            }
            var status = await Within(s.ReadEventChannelStatusAsync());
            Assert.Equal((3, true, 3), (status.InputsEnabled, status.Streaming, status.NextSequence));
            var recorder = await Within(s.ReadAudioStatusAsync());
            Assert.Equal((1, 0, 0), (recorder.Mode, recorder.State, recorder.Fault));
            var off = await Within(s.SetEventStreamAsync(false));
            Assert.Equal((true, false), (off.Complete, off.Enabled));
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task EditsTheConfigurationAndWritesIt()
        {
            using var link = Sensor(RecordedSensor.CaptureTraces.ToArray());
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            using var c = s.EditConfiguration()!;
            c.SetSensorEnabled("gyro", true);
            var result = await Within(s.WriteConfigurationAsync(c.Bytes));
            Assert.True(result.Complete, result.Message);
            Assert.Equal(51.2, result.SamplingRate);
            var rate = await Within(s.SetSamplingRateAsync(102.4));
            Assert.True(rate.Complete, rate.Message);
            var test = await Within(s.DataRateTestAsync(1000));
            Assert.True(test.Figures.Bytes > 0, test.Message);
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task ALinkThatDropsMidStreamEndsTheSessionAndWhatWasAwaitedFails()
        {
            using var link = Sensor();
            var s = new ShimmerSession(link);
            // Ended is raised on the link's thread just after what was awaited fails, and that failure
            // may reach this test first: awaited, not read at once.
            var ended = new TaskCompletionSource<string>(TaskCreationOptions.RunContinuationsAsynchronously);
            s.Ended += why => ended.TrySetResult(why);
            await Within(s.OpenAsync());
            await Within(s.StartStreamingAsync());
            var stopping = s.StopStreamingAsync();
            link.Drop("out of range");
            var e = await Assert.ThrowsAsync<ShimmerSessionException>(() => Within(stopping));
            Assert.Contains("out of range", e.Message);
            Assert.Equal("out of range", await Within(ended.Task));
            Assert.Contains("out of range", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.ReadBatteryAsync())).Message);
            await s.CloseAsync();
        }

        [Fact]
        public async Task AClosedSessionRefusesFurtherStepsAndClosesTwice()
        {
            using var link = Sensor();
            var s = new ShimmerSession(link);
            await s.CloseAsync();
            await s.CloseAsync();
            Assert.Contains("closed", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.OpenAsync())).Message);
            Assert.Contains("closed", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.ReadBatteryAsync())).Message);
        }

        [Fact]
        public async Task OpeningOpensTheLinkOnceAndALinkThatDoesNotOpenFailsItThenEveryStep()
        {
            using var link = Sensor();
            await using (var s = new ShimmerSession(link))
            {
                await Within(s.OpenAsync());
                Assert.Contains("opened already", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.OpenAsync())).Message);
                Assert.Contains("opened once", (await Assert.ThrowsAsync<InvalidOperationException>(() => link.OpenAsync(_ => { }, _ => { }))).Message);
            }
            await using var failed = new ShimmerSession(new RefusingLink());
            Assert.Contains("out of range", (await Assert.ThrowsAsync<ShimmerSessionException>(() => failed.OpenAsync())).Message);
            Assert.Equal("the link did not open: the device is out of range",
                (await Assert.ThrowsAsync<ShimmerSessionException>(() => failed.ReadBatteryAsync())).Message);
        }

        [Fact]
        public async Task TheHandshakeAndAStreamOverALinkThatDeliversAByteAtATime()
        {
            using var inner = Sensor();
            await using var s = new ShimmerSession(new BytewiseLink(inner));
            var samples = 0;
            s.Sample += _ => Interlocked.Increment(ref samples);
            await Within(s.OpenAsync());
            Assert.Equal(State.Ready, s.State);
            await Within(s.StartStreamingAsync());
            await Task.Delay(1000);
            Assert.True(samples > 20, $"{samples} samples in 1 s at {s.SamplingRate} Hz");
            await Within(s.StopStreamingAsync());
        }

        [Fact]
        public async Task CloseStopsAStreamFirstThenClosesTheLink()
        {
            using var link = Sensor();
            var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            await Within(s.StartStreamingAsync());
            await Within(s.CloseAsync());
            Assert.Equal(0x20, link.Writes.Last()[0]); // STOP_STREAMING
            Assert.Equal(State.Disconnected, s.State);
        }

        // --- The Bluetooth module's update ---------------------------------------------------------

        private static byte[] Image(int n) => Enumerable.Range(0, n).Select(i => (byte)((i * 7 + 3) & 0xFF)).ToArray();

        [Fact]
        public async Task TheModuleIsUpdatedOverTheRecordedSensorsChannelAndTheSessionThenEnds()
        {
            using var link = Sensor(RecordedSensor.CaptureTraces.ToArray());
            await using var s = new ShimmerSession(link);
            string? ended = null;
            s.Ended += why => ended = why;
            await Within(s.OpenAsync());
            Assert.Null(s.If820Unsupported);
            Assert.Equal(Unsupported.None, s.If820UnsupportedReason);
            Assert.Equal("IF820 v1.4.18.18", s.BluetoothModuleLabel("CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50"));
            Assert.Null(s.BluetoothModuleLabel(""));
            long sent = 0, total = 0;
            var statuses = new List<string>();
            var r = await Within(s.UpdateModuleAsync(Image(1300), new ModuleUpdateOptions
            {
                OnProgress = (a, b) => { sent = a; total = b; },
                OnStatus = statuses.Add,
            }));
            Assert.True(r.Complete, r.Message);
            Assert.Equal((1300L, 512, If820Service.Plain), (r.Bytes, r.Chunk, r.Service));
            Assert.Equal((1300L, 1300L), (sent, total));
            Assert.NotEmpty(statuses);
            await Task.Delay(200);
            Assert.Equal("the Bluetooth module restarted on its new firmware", ended);
            await Assert.ThrowsAsync<ShimmerSessionException>(() => s.ReadBatteryAsync());
        }

        [Fact]
        public async Task TheSessionRefusesTheUpdateBeforeAnythingIsSent()
        {
            using var capture = Sensor(RecordedSensor.CaptureTraces.ToArray());
            await using (var idle = new ShimmerSession(capture))
                Assert.Contains("READY", (await Assert.ThrowsAsync<ShimmerSessionException>(() => idle.UpdateModuleAsync(Image(10)))).Message);

            // Not a Shimmer3R on v1.01.022: the recorded unit as it is, on v1.01.016.
            using var old = Sensor("shimmer3r_session");
            await using (var s = new ShimmerSession(old))
            {
                await Within(s.OpenAsync());
                Assert.Contains("needs LogAndStream v1.01.022 or later", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.UpdateModuleAsync(Image(10)))).Message);
            }

            // A link without an update channel.
            using var inner = Sensor(RecordedSensor.CaptureTraces.ToArray());
            await using (var s = new ShimmerSession(new BytewiseLink(inner)))
            {
                await Within(s.OpenAsync());
                Assert.Contains("has no Bluetooth module update channel", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.UpdateModuleAsync(Image(10)))).Message);
            }
        }

        [Fact]
        public async Task WhileItRunsEveryOtherCommandIsRefusedAndACancelBeforeVerifyKeepsTheFirmware()
        {
            using var sensor = Sensor(RecordedSensor.CaptureTraces.ToArray());
            var link = new HeldUpdateLink(sensor);
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            // The update's clock stopped: no timeout of its own falls due, however slowly this runs, so
            // the cancel ends as its events say (a write still under way is given 500 ms to settle,
            // after which the update would drop the link, and with it the session).
            var stopped = Library.MonotonicMs();
            s.UpdateClock = () => stopped;
            using var cancel = new CancellationTokenSource();
            var running = s.UpdateModuleAsync(Image(20000), null, cancel.Token);
            Assert.Contains("update is running", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.UpdateModuleAsync(Image(10)))).Message);
            Assert.Contains("update is running", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.StartStreamingAsync())).Message);
            Assert.Contains("update is running", (await Assert.ThrowsAsync<ShimmerSessionException>(() => s.ReadBatteryAsync())).Message);
            // Cancelled with the image's first write under way, before VERIFY, which it cannot reach
            // until that write is released.
            await Within(link.Held);
            cancel.Cancel();
            link.Release();
            var r = await Within(running);
            Assert.True(r.Cancelled, r.Message);
            Assert.False(r.Complete);
            Assert.Equal(new byte[] { 1, 2, 7 }, link.Commands); // PREPARE, DOWNLOAD, ABORT: no VERIFY
            // And afterwards, the session goes on.
            await Within(s.ReadBatteryAsync());
        }

        [Fact]
        public async Task AfterTheUpdateANewLinkReadsTheVersionItInstalledAndLateOneLinkLaterWithLateRestart()
        {
            const string updated = "CYW20820 app=v01.04.18.18, stack=0x00000000, protocol=0x0104, hardware=0xf1";
            foreach (var late in new[] { false, true })
            {
                using var link = Sensor(RecordedSensor.CaptureTraces.ToArray());
                link.SetVersionAfterUpdate(updated);
                link.SetUpdateOptions(new RecordedUpdateOptions { LateRestart = late });
                string before;
                await using (var s = new ShimmerSession(link))
                {
                    await Within(s.OpenAsync());
                    before = await Within(s.ReadBluetoothModuleVersionAsync());
                    Assert.NotEqual(updated, before);
                    var r = await Within(s.UpdateModuleAsync(Image(1300)));
                    Assert.True(r.Complete, r.Message);
                    for (var waited = 0; waited < 2000 && s.EndReason == null; waited += 20) await Task.Delay(20);
                    Assert.Equal("the Bluetooth module restarted on its new firmware", s.EndReason);
                }
                // The module's restart dropped the link: connect again to the same device.
                if (late)
                {
                    await using var first = new ShimmerSession(link.Reconnect());
                    await Within(first.OpenAsync());
                    Assert.Equal(before, await Within(first.ReadBluetoothModuleVersionAsync()));
                }
                await using var again = new ShimmerSession(link.Reconnect());
                await Within(again.OpenAsync());
                Assert.Equal(updated, await Within(again.ReadBluetoothModuleVersionAsync()));
            }
        }

        [Fact]
        public async Task AModuleThatRefusesVerifyKeepsItsFirmwareAndAStalledWriteIsDroppedAndTheUpdateFinishesAt63Bytes()
        {
            using (var link = Sensor(RecordedSensor.CaptureTraces.ToArray()))
            {
                link.SetUpdateOptions(new RecordedUpdateOptions { RefuseVerify = true });
                await using var s = new ShimmerSession(link);
                await Within(s.OpenAsync());
                var r = await Within(s.UpdateModuleAsync(Image(300)));
                Assert.False(r.Complete, r.Message);
                Assert.Null(s.EndReason);
            }

            using (var link = Sensor(RecordedSensor.CaptureTraces.ToArray()))
            {
                link.SetUpdateOptions(new RecordedUpdateOptions { StallAbove = 63 });
                await using var s = new ShimmerSession(link);
                await Within(s.OpenAsync());
                var r = await Within(s.UpdateModuleAsync(Image(300)), 40000);
                Assert.True(r.Complete, r.Message);
                Assert.Equal(63, r.Chunk);
            }
        }

        // --- The recorded device: what it keeps across links, and its test hooks ---------------------

        [Fact]
        public async Task TheDeviceKeepsItsRedLedAndItsConfigurationAcrossLinks()
        {
            using var link = Sensor("shimmer3r_session", "status_read_on_demand_while_ready", "red_led_toggled", "config_bytes_written");
            byte written;
            await using (var s = new ShimmerSession(link))
            {
                await Within(s.OpenAsync());
                Assert.False((await Within(s.ReadStatusAsync())).RedLedOn);
                Assert.True((await Within(s.ToggleLedAsync())).Complete);
                Assert.True((await Within(s.ReadStatusAsync())).RedLedOn, "the toggled LED, in the status");
                // A configuration written reads back as written: a byte the recordings never wrote.
                var config = s.ConfigurationBytes;
                config[3] ^= 0x04;
                var result = await Within(s.WriteConfigurationAsync(config));
                Assert.True(result.Complete, result.Message);
                Assert.Equal(config[3], s.ConfigurationBytes[3]);
                written = config[3];
            }
            // A new link to the same device: its LED still on, its configuration as written.
            using var second = link.Reconnect();
            Assert.Same(link.Device, second.Device);
            await using var again = new ShimmerSession(second);
            await Within(again.OpenAsync());
            Assert.True((await Within(again.ReadStatusAsync())).RedLedOn);
            Assert.Equal(written, again.ConfigurationBytes[3]);
        }

        [Fact]
        public async Task AHeldBatteryReadWaitsForItsReleaseAndADropEndsTheSession()
        {
            using var link = Sensor();
            var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            var hold = link.HoldReplies(0x95); // GET_VBATT
            var battery = s.ReadBatteryAsync();
            await Task.Delay(200);
            Assert.Equal(1, hold.Held);
            Assert.False(battery.IsCompleted, "held");
            hold.Release();
            Assert.Equal(0, hold.Held);
            Assert.InRange((await Within(battery)).Volts, 3, 4.5);

            Assert.True(link.Device.Drop("switched off"));
            for (var waited = 0; waited < 2000 && s.EndReason == null; waited += 20) await Task.Delay(20);
            Assert.Equal("switched off", s.EndReason);
            Assert.False(link.Device.Drop(), "none open");
            await Assert.ThrowsAsync<IOException>(() => link.WriteAsync(new byte[] { 0x95 }));
            await s.CloseAsync();
        }

        [Fact]
        public void WhatTheDeviceAnswersIsWhatItsTracesAreAndAVerisensesCannotBeMixedWithAShimmers()
        {
            using (var dock = new RecordedDevice(new[] { Trace("dock_capture_view") }))
                Assert.Equal(RecordedProtocol.Dock, dock.Protocol);
            using (var smartDock = new RecordedDevice(new[] { Trace("smart_dock_capture_view") }))
                Assert.Equal(RecordedProtocol.SmartDock, smartDock.Protocol);
            using (var verisense = new RecordedDevice(new[] { Trace("verisense_session_bootstrap") }))
                Assert.Equal((RecordedProtocol.Verisense, "Verisense (recorded)"), (verisense.Protocol, verisense.Name));
            Assert.Throws<ArgumentException>(() => new RecordedDevice(new[] { Trace("verisense_session_bootstrap"), Trace("shimmer3r_session") }));
            Assert.Throws<ArgumentException>(() => new RecordedSensor(new[] { "not a trace" }));
        }

        [Fact]
        public async Task AHoldSetBeforeAConnectionHoldsItsWritesAndOneOnALinkSinceClosedIsNotAnswered()
        {
            using var device = new RecordedDevice(new[] { Trace("shimmer3r_session") });
            Assert.Equal((RecordedProtocol.LogAndStream, "Shimmer3R (recorded)"), (device.Protocol, device.Name));
            var hold = device.HoldReplies(0x95);
            var first = device.Link();
            var firstReceived = new List<byte>();
            await first.OpenAsync(b => { lock (firstReceived) firstReceived.AddRange(b); }, _ => { });
            await first.WriteAsync(new byte[] { 0x95 });
            await first.CloseAsync();
            var second = device.Link();
            var received = new List<byte>();
            await second.OpenAsync(b => { lock (received) received.AddRange(b); }, _ => { });
            await second.WriteAsync(new byte[] { 0x95 });
            Assert.Equal(2, hold.Held);
            hold.Release();
            for (var waited = 0; waited < 2000; waited += 20)
            {
                lock (received) if (received.Count >= 6) break;
                await Task.Delay(20);
            }
            await Task.Delay(50);
            lock (firstReceived) Assert.Empty(firstReceived);
            // The battery as recorded, framed for this link: no link checksum, since it never asked for one.
            lock (received) Assert.Equal(new byte[] { 0xFF, 0x8A, 0x94, 0x30, 0x0B, 0x40 }, received);
            Assert.Equal(new[] { 0x95, 0x95 }, device.Writes.Select(w => (int)w[0]));
            Assert.Single(second.Writes);
            await second.CloseAsync();
            Assert.Contains("opened once", (await Assert.ThrowsAsync<InvalidOperationException>(() => first.OpenAsync(_ => { }, _ => { }))).Message);
        }

        [Fact]
        public async Task FailNextAnswersTheNextWriteOnceWithItsReplyThenTheRecordingAnswers()
        {
            using var link = Sensor("shimmer3r_session", "logging_started", "logging_stopped");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            // START_LOGGING_ONLY refused (NACK): the reply given without the link's checksum, which the
            // device adds for the handshake's 1-byte mode.
            link.FailNext(0x92, new byte[] { 0xFE });
            var refused = await Within(s.StartLoggingAsync());
            Assert.False(refused.Complete, refused.Message);
            Assert.Contains("refused (NACK)", refused.Message);
            Assert.Equal(State.Ready, s.State);
            // Once: the next start is answered as recorded.
            var started = await Within(s.StartLoggingAsync());
            Assert.True(started.Complete, started.Message);
            Assert.Equal(new LoggingResult(true, "SD logging stop: acknowledged"), await Within(s.StopLoggingAsync()));
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task AStatusTheDevicePushesUnaskedReachesTheSession()
        {
            using var link = Sensor();
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            Assert.False(s.Status?.RedLedOn);
            // An in-stream status with the red LED on, framed for the link's checksum by the device.
            link.Push(0x8A, 0x71, 0x25 | 0x80, 0x00);
            for (var waited = 0; waited < 2000 && s.Status?.RedLedOn != true; waited += 20) await Task.Delay(20);
            Assert.True(s.Status?.RedLedOn);
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public async Task TheConfigurationCanBeReadAgain()
        {
            using var link = Sensor("shimmer3r_session");
            await using var s = new ShimmerSession(link);
            await Within(s.OpenAsync());
            var held = s.ConfigurationBytes;
            var result = await Within(s.ReadConfigurationAsync());
            Assert.True(result.Complete, result.Message);
            Assert.Equal(held, s.ConfigurationBytes);
            Assert.Equal(State.Ready, s.State);
        }

        // --- SerialLink ----------------------------------------------------------------------------

        [Fact]
        public async Task TheHandshakeAndAStreamOverASerialLinkAgainstTheRecordedShimmer3R()
        {
            using var sensor = Sensor();
            var port = new SensorStream(sensor);
            await using var s = new ShimmerSession(new SerialLink(_ => Task.FromResult<Stream>(port), "Shimmer3R-2F31", "Classic, test"));
            var samples = 0;
            var streamed = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            s.Sample += _ => { if (Interlocked.Increment(ref samples) > 20) streamed.TrySetResult(true); };
            await Within(s.OpenAsync());
            Assert.Equal(State.Ready, s.State);
            Assert.Equal("Classic, test", s.Link.Description);
            await Within(s.StartStreamingAsync());
            // Each packet reaches the session on the recorded sensor's thread and then on the link's read
            // loop, and a busy machine can hold either up for longer than a fixed wait: wait for the samples.
            var streaming = await Task.WhenAny(streamed.Task, Task.Delay(15000)) == streamed.Task;
            Assert.True(streaming, $"{Volatile.Read(ref samples)} samples in 15 s");
            await Within(s.StopStreamingAsync());
        }

        [Fact]
        public async Task ASerialPortThatEndsIsALostLinkOnceAndCloseNeverReportsOne()
        {
            var ending = new SensorStream(null);
            var link = new SerialLink(_ => Task.FromResult<Stream>(ending), "x", "Classic, x");
            var lost = new List<string>();
            var lostOnce = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            var received = new List<byte>();
            await link.OpenAsync(b => { lock (received) received.AddRange(b); }, why => { lock (lost) lost.Add(why); lostOnce.TrySetResult(true); });
            ending.Deliver(new byte[] { 1, 2, 3 });
            await link.WriteAsync(new byte[] { 9 });
            Assert.Equal(new byte[] { 9 }, ending.Written.Single());
            ending.End();
            // The read loop reports the loss on its own thread, after it has passed on every byte before the end.
            await Within(lostOnce.Task);
            lock (received) Assert.Equal(new byte[] { 1, 2, 3 }, received);
            lock (lost) Assert.Equal(new[] { "the serial port closed" }, lost);
            await Assert.ThrowsAsync<IOException>(() => link.WriteAsync(new byte[] { 1 }));
            await link.CloseAsync();
            lock (lost) Assert.Single(lost);

            var closing = new SensorStream(null);
            var closed = new SerialLink(_ => Task.FromResult<Stream>(closing), "y", "Classic, y");
            var lostAfterClose = 0;
            await closed.OpenAsync(_ => { }, _ => Interlocked.Increment(ref lostAfterClose));
            await closed.CloseAsync();
            await closed.CloseAsync();
            // A loss that must never be reported has nothing to await: wait until the read loop has read
            // the closed port's end, then give it the time it would take to report one.
            await Within(closing.EndReturned);
            await Task.Delay(100);
            Assert.Equal(0, lostAfterClose);
            Assert.True(closing.Disposed);
            await Assert.ThrowsAsync<InvalidOperationException>(() => closed.OpenAsync(_ => { }, _ => { }));
        }

        [Fact]
        public async Task ASerialPortThatOpensTooSlowlyIsRefused()
        {
            var link = new SerialLink(_ => new TaskCompletionSource<Stream>().Task, "z", "Classic, z", openTimeoutMs: 200);
            var e = await Assert.ThrowsAsync<TimeoutException>(() => link.OpenAsync(_ => { }, _ => { }));
            Assert.Contains("did not open within 0.2 s", e.Message);
        }

        // --- Test links ----------------------------------------------------------------------------

        private sealed class RefusingLink : ILink
        {
            public string Name => "Shimmer3R-OFF";
            public string Description => "BLE";
            public Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default) =>
                Task.FromException(new IOException("the device is out of range"));
            public Task WriteAsync(byte[] bytes) => Task.CompletedTask;
            public Task CloseAsync() => Task.CompletedTask;
            public IUpdateChannel? ModuleUpdate() => null;
        }

        /// <summary>HOST.md: how the bytes are cut into chunks does not matter. No update channel.</summary>
        private sealed class BytewiseLink : ILink
        {
            private readonly ILink _inner;
            public BytewiseLink(ILink inner) { _inner = inner; }
            public string Name => _inner.Name;
            public string Description => _inner.Description;
            public Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default) =>
                _inner.OpenAsync(bytes => { foreach (var b in bytes) onBytes(new[] { b }); }, onLost, cancellationToken);
            public Task WriteAsync(byte[] bytes) => _inner.WriteAsync(bytes);
            public Task CloseAsync() => _inner.CloseAsync();
            public IUpdateChannel? ModuleUpdate() => null;
        }

        /// <summary>
        /// The recorded sensor's link, its update channel holding the image's first write until
        /// <see cref="Release"/>, so that a test acts while the update is mid-image, before VERIFY,
        /// for as long as it needs. Each control point command is noted.
        /// </summary>
        private sealed class HeldUpdateLink : ILink
        {
            private readonly ILink _inner;
            private readonly TaskCompletionSource<bool> _held = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            private readonly TaskCompletionSource<bool> _released = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
            private readonly List<byte> _commands = new List<byte>();

            public HeldUpdateLink(ILink inner) { _inner = inner; }

            /// <summary>Completes once the image's first write is held.</summary>
            public Task Held => _held.Task;

            /// <summary>Lets the held write go on to the device.</summary>
            public void Release() => _released.TrySetResult(true);

            /// <summary>The control point commands written, in order: each write's first byte.</summary>
            public byte[] Commands { get { lock (_commands) return _commands.ToArray(); } }

            public string Name => _inner.Name;
            public string Description => _inner.Description;
            public Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default) =>
                _inner.OpenAsync(onBytes, onLost, cancellationToken);
            public Task WriteAsync(byte[] bytes) => _inner.WriteAsync(bytes);
            public Task CloseAsync() => _inner.CloseAsync();
            public IUpdateChannel? ModuleUpdate() => _inner.ModuleUpdate() is IUpdateChannel c ? new Channel(this, c) : null;

            private sealed class Channel : IUpdateChannel
            {
                private readonly HeldUpdateLink _link;
                private readonly IUpdateChannel _inner;
                public Channel(HeldUpdateLink link, IUpdateChannel inner) { _link = link; _inner = inner; }
                public Task<If820Service> OpenAsync(Action<int> onStatus, Action onLost) => _inner.OpenAsync(onStatus, onLost);
                public Task<If820Service> ReconnectAsync() => _inner.ReconnectAsync();
                public void Drop() => _inner.Drop();
                public Task CloseAsync() => _inner.CloseAsync();

                public async Task WriteAsync(bool toData, byte[] bytes)
                {
                    if (!toData) lock (_link._commands) _link._commands.Add(bytes[0]);
                    else if (_link._held.TrySetResult(true)) await _link._released.Task.ConfigureAwait(false);
                    await _inner.WriteAsync(toData, bytes).ConfigureAwait(false);
                }
            }
        }

        /// <summary>A serial port's stream: what is written goes to the recorded sensor (if any), and what it sends is read back.</summary>
        private sealed class SensorStream : Stream
        {
            private readonly System.Threading.Channels.Channel<byte[]> _incoming = System.Threading.Channels.Channel.CreateUnbounded<byte[]>();
            private readonly RecordedSensor? _sensor;
            private byte[]? _pending;
            private int _pendingAt;
            private readonly TaskCompletionSource<bool> _endReturned = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

            public SensorStream(RecordedSensor? sensor)
            {
                _sensor = sensor;
                sensor?.OpenAsync(Deliver, _ => End());
            }

            public List<byte[]> Written { get; } = new List<byte[]>();
            public bool Disposed { get; private set; }

            /// <summary>Completes once a read has returned the stream's end (0).</summary>
            public Task EndReturned => _endReturned.Task;

            public void Deliver(byte[] bytes) => _incoming.Writer.TryWrite(bytes);
            public void End() => _incoming.Writer.TryComplete();

            public override async Task<int> ReadAsync(byte[] buffer, int offset, int count, CancellationToken cancellationToken)
            {
                if (_pending == null)
                {
                    if (!await _incoming.Reader.WaitToReadAsync(cancellationToken) || !_incoming.Reader.TryRead(out _pending))
                    {
                        _endReturned.TrySetResult(true);
                        return 0;
                    }
                    _pendingAt = 0;
                }
                var n = Math.Min(count, _pending.Length - _pendingAt);
                Buffer.BlockCopy(_pending, _pendingAt, buffer, offset, n);
                _pendingAt += n;
                if (_pendingAt == _pending.Length) _pending = null;
                return n;
            }

            public override async Task WriteAsync(byte[] buffer, int offset, int count, CancellationToken cancellationToken)
            {
                var bytes = buffer.Skip(offset).Take(count).ToArray();
                lock (Written) Written.Add(bytes);
                if (_sensor != null) await _sensor.WriteAsync(bytes);
            }

            protected override void Dispose(bool disposing)
            {
                Disposed = true;
                End();
                base.Dispose(disposing);
            }

            public override bool CanRead => true;
            public override bool CanSeek => false;
            public override bool CanWrite => true;
            public override long Length => throw new NotSupportedException();
            public override long Position { get => throw new NotSupportedException(); set => throw new NotSupportedException(); }
            public override void Flush() { }
            public override int Read(byte[] buffer, int offset, int count) => ReadAsync(buffer, offset, count, CancellationToken.None).GetAwaiter().GetResult();
            public override void Write(byte[] buffer, int offset, int count) => WriteAsync(buffer, offset, count, CancellationToken.None).GetAwaiter().GetResult();
            public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
            public override void SetLength(long value) => throw new NotSupportedException();
        }
    }
}
