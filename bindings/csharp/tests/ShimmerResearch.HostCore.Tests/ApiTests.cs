// The C# binding as a host uses it, beyond what the traces replay: its lifecycle, its exceptions,
// the configuration editor on the configuration the config_bytes_unchanged trace's handshake leaves
// (a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off), a whole SD recording, and a
// docked device's configuration as the dock_connect_shimmer3r trace's dock reads it.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.LogAndStream;
using ShimmerResearch.HostCore.SmartDock;
using ShimmerResearch.HostCore.Verisense;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class ApiTests
    {
        private static string Trace(string name) => TraceReplayTests.TracePath(name);

        private static string Sd(string name) => Path.Combine(TraceReplayTests.Root, "tests", "data", "sd", name);

        /// <summary>Replays the trace's handshake into <paramref name="p"/>; the configuration it then writes back unchanged.</summary>
        private static byte[] Handshake(LogAndStreamProtocol p)
        {
            foreach (var line in File.ReadLines(Trace("config_bytes_unchanged")))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                switch (call[1])
                {
                    case "writeconfig": return TraceReplayTests.FromHex(call[4]);
                    case "connect": p.Connect(m, w); break;
                    case "receive": p.Receive(TraceReplayTests.FromHex(call[4]), m, w); break;
                    case "tick": p.Tick(m, w); break;
                }
            }
            throw new InvalidOperationException("the trace writes no configuration");
        }

        [Fact]
        public void TheLibraryIsTheVersionThisBindingWasBuiltFor()
        {
            Library.EnsureLoaded();
            Assert.Equal(Abi.Version, Library.AbiVersion);
            Assert.Matches(@"^\d+\.\d+\.\d+", Library.Version);
        }

        [Fact]
        public void ANewProtocolIsDisconnectedWithNothingPending()
        {
            using var p = new LogAndStreamProtocol();
            Assert.Equal(State.Disconnected, p.State);
            Assert.Null(p.NextDeadline);
            Assert.True(double.IsNaN(p.SamplingRate));
            Assert.Empty(p.Channels);
            Assert.Empty(p.ConfigurationBytes);
            Assert.Null(p.MacAddress);
            Assert.Null(p.DeviceIdentity);
            Assert.Null(p.NameRecord);
            Assert.Empty(p.Calibrations);
            Assert.Empty(p.CalibrationWarnings);
            Assert.Null(p.EditConfiguration());
        }

        [Fact]
        public void TheCalibrationDumpAndTheRewrittenBytesAreNoneBeforeTheHandshake()
        {
            using var p = new LogAndStreamProtocol();
            Assert.Null(p.CalibrationDump);
            Assert.Empty(p.ConfigRewrittenRanges);
            var output = p.WriteCalibrationDump(new byte[] { 2, 0, 1, 2 }, 1000, 2000);
            Assert.Empty(output.Writes);
            Assert.Equal(State.Disconnected, p.State);
            Assert.Contains(output.Events, e => e.Message == "write_calibration_dump() not sent; called in state Disconnected");
        }

        [Fact]
        public void TheHostViewsAnswerForTheGsrBoard()
        {
            using var p = new LogAndStreamProtocol();
            Handshake(p);
            using var c = p.EditConfiguration()!;
            Assert.Contains("GSR+ (SR48)", c.SensorUnavailable("ecg"));
            Assert.Null(c.SensorUnavailable("gsr"));
            Assert.Empty(c.ExgModes);
            Assert.Equal(-1, c.ExgMode);
            Assert.Throws<ShimmerRefusedException>(() => c.SetExgMode(0));
            Assert.Empty(c.SetExgMode(-1));
            var row = Assert.Single(c.RateRows, r => r.Sensor == "gyro");
            Assert.Equal(60.0, row.Hz);
            Assert.True(row.Covers);
            Assert.Contains("firmware clears", c.SettingGate("tcxo"));
            Assert.Null(c.SettingGate("gyro_range"));
        }

        [Fact]
        public void TheClocksDefaultToNow()
        {
            using var p = new LogAndStreamProtocol();
            var before = Library.MonotonicMs();
            var output = p.Connect();
            Assert.Contains(output.Events, e => e.Type == EventType.StateChanged && e.State == State.Connecting);
            Assert.InRange(p.NextDeadline!.Value, before, Library.MonotonicMs() + 60_000);
        }

        [Fact]
        public void ADisposedObjectRefusesCalls()
        {
            var p = new LogAndStreamProtocol();
            p.Dispose();
            p.Dispose(); // a second dispose does nothing
            Assert.Throws<ObjectDisposedException>(() => p.State);
            Assert.Throws<ObjectDisposedException>(() => p.Connect(1000, 0));
            var u = new If820Update(new byte[] { 1, 2, 3 });
            u.Dispose();
            Assert.Throws<ObjectDisposedException>(() => u.Start(1000));
            var f = new SdDataFile();
            f.Dispose();
            Assert.Throws<ObjectDisposedException>(() => f.Finish());
        }

        [Fact]
        public void ALinkLostReasonComesBackAsGiven()
        {
            using var p = new LogAndStreamProtocol();
            p.Connect(1000, 1_700_000_000_000);
            var output = p.LinkLost("the radio went off", 1100, 1_700_000_000_100);
            var lost = Assert.Single(output.Events, e => e.Type == EventType.LinkLost);
            Assert.Equal("the radio went off", lost.Message);
            Assert.Equal(State.Disconnected, p.State);
        }

        [Fact]
        public void ACalibrationOfTheWrongShapeIsRefusedBeforeTheCore()
        {
            using var p = new LogAndStreamProtocol();
            var e = Assert.Throws<ArgumentException>(() => p.WriteCalibration(30, 0, new double[3], new double[2], new double[9], 1000, 0));
            Assert.Contains("sensitivity is 3 values, not 2", e.Message);
        }

        [Fact]
        public void AHostReadsTheConfigurationAndTheDeviceItCameFrom()
        {
            using var p = new LogAndStreamProtocol();
            var written = Handshake(p);
            Assert.Equal(State.Ready, p.State);
            Assert.Equal(384, p.ConfigurationBytes.Length);
            Assert.Equal(written, p.ConfigurationBytes);
            Assert.Equal("hardware 10, firmware 3 v1.01.016, expansion board SR48-8-1", p.DeviceIdentity!.ToString());
            Assert.Equal(51.2, p.SamplingRate);
            Assert.NotEmpty(p.Channels);
            Assert.Equal(0, p.ChannelIndex(p.Channels[0].Name, p.Channels[0].Format));
            Assert.Throws<KeyNotFoundException>(() => p.ChannelIndex("No such channel"));
        }

        [Fact]
        public void ARangeSetReadsBack()
        {
            using var p = new LogAndStreamProtocol();
            Handshake(p);
            using var c = p.EditConfiguration()!;
            var gsrRange = c.Settings.Single(s => s.Key == "gsr_range");
            Assert.Equal(("GSR Range", false, (string?)null), (gsrRange.Label, gsrRange.IsText, gsrRange.ReadOnly));
            // The Java driver's labels, with the ohm sign (U+2126): UTF-8 across the ABI.
            Assert.Equal(
                new[] { (0L, "8kΩ to 63kΩ"), (1L, "63kΩ to 220kΩ"), (2L, "220kΩ to 680kΩ"), (3L, "680kΩ to 4.7MΩ"), (4L, "Auto Range") },
                gsrRange.Options.Select(o => (o.Value, o.Label)));
            Assert.Equal(4, c.Get("gsr_range"));
            var before = c.Bytes;
            c.Set("gsr_range", 1);
            Assert.Equal(1, c.Get("gsr_range"));
            Assert.NotEqual(before, c.Bytes);
            Assert.Equal(384, c.Bytes.Length);
            Assert.Empty(c.Problems);
        }

        [Fact]
        public void ASensorTurnedOnSaysWhatElseItChanged()
        {
            using var p = new LogAndStreamProtocol();
            Handshake(p);
            using var c = p.EditConfiguration()!;
            Assert.Contains("gsr", c.Sensors);
            Assert.False(c.SensorEnabled("gsr"));
            Assert.Equal(new[] { "internal_exp_power turned on: gsr needs it" }, c.SetSensorEnabled("gsr", true));
            Assert.True(c.SensorEnabled("gsr"));
            Assert.Equal(1, c.Get("internal_exp_power"));
            Assert.Empty(c.SetSensorEnabled("gsr", true));
        }

        [Fact]
        public void ARefusedChangeThrowsWhyAndChangesNothing()
        {
            using var p = new LogAndStreamProtocol();
            Handshake(p);
            using var c = p.EditConfiguration()!;
            var before = c.Bytes;
            Assert.Equal("gyro_range does not take 9", Assert.Throws<ShimmerRefusedException>(() => c.Set("gyro_range", 9)).Message);
            Assert.Equal("mag_range cannot be set: the part has one range", Assert.Throws<ShimmerRefusedException>(() => c.Set("mag_range", 0)).Message);
            Assert.Equal("device_name is text; set it with set_text", Assert.Throws<ShimmerRefusedException>(() => c.Set("device_name", 1)).Message);
            Assert.Equal("no number setting no_such_setting", Assert.Throws<ShimmerRefusedException>(() => c.Get("no_such_setting")).Message);
            Assert.Equal("this device has no sensor ecg", Assert.Throws<ShimmerRefusedException>(() => c.SetSensorEnabled("ecg", true)).Message);
            Assert.Equal("this device has no sensor ecg", Assert.Throws<ShimmerRefusedException>(() => c.SensorEnabled("ecg")).Message);
            Assert.Equal(before, c.Bytes);
        }

        [Fact]
        public void BytesReadSomeOtherWayAreEditedTheSame()
        {
            byte[] held;
            DeviceIdentity device;
            using (var p = new LogAndStreamProtocol()) { held = Handshake(p); device = p.DeviceIdentity!; }
            using (var c = new Configuration(held, device))
            {
                Assert.Equal("Shimmer_2F31", c.GetText("device_name"));
                c.SetText("device_name", "Bench_2F31");
                Assert.Equal("Bench_2F31", c.GetText("device_name"));
                Assert.Equal("no text setting gyro_range", Assert.Throws<ShimmerRefusedException>(() => c.GetText("gyro_range")).Message);
                c.SetSamplingRate(102.4);
                Assert.Equal(102.4, c.SamplingRate);
            }
            Assert.Contains("does not support", Assert.Throws<ArgumentException>(() => new Configuration(held, 2, 1, 1, 16, 48, 8, 1)).Message);
        }

        [Fact]
        public void AWholeRecordingIsReadInChunks()
        {
            using var reader = new SdDataFile();
            using var file = File.OpenRead(Sd("shimmer3_imu_gsr_bmp280_15min.bin"));
            long samples = 0;
            double? first = null;
            var ticks = -1;
            foreach (var e in reader.ReadAll(file))
            {
                if (e.Type == EventType.Initialised)
                {
                    Assert.StartsWith("Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.005, 102.4 Hz", e.Message);
                    ticks = reader.ChannelIndex("Timestamp", Format.Raw);
                }
                else if (e.Type == EventType.Sample)
                {
                    first ??= e.Values![ticks];
                    samples++;
                }
            }
            Assert.Equal((93994L, 93994L, 0L), (samples, reader.Records, reader.DroppedRecords));
            Assert.Equal(102.4, reader.SamplingRate);
            Assert.Throws<KeyNotFoundException>(() => reader.ChannelIndex("RealTime"));
            // The first record on its own counter time (DEV-1095): 1814 ticks before the header's.
            Assert.Equal(1422600 - 1814, first);
        }

        [Fact]
        public void AFileLoggedWithSdSyncThrowsAndPointsToConsensys()
        {
            var data = File.ReadAllBytes(Sd("shimmer3_gsr_ppg.bin"));
            data[16] |= 0x04; // SDH_TIME_SYNC
            using var reader = new SdDataFile();
            var e = Assert.Throws<SdDataFileException>(() => reader.Receive(data));
            Assert.Contains("SD sync", e.Message);
            Assert.Contains("import it with Consensys", e.Message);
            Assert.Empty(e.EventsBefore);
            Assert.Empty(reader.Receive(data));
            Assert.Empty(reader.Channels);
        }

        [Fact]
        public void ADockedDevicesConfigurationIsEditedAsAConnectedDevicesIs()
        {
            using var d = new DockProtocol();
            Assert.Equal(State.Disconnected, d.State);
            Assert.Null(d.EditConfiguration());
            Assert.Null(d.DeviceIdentity);
            Assert.Null(d.NameRecord);
            foreach (var line in File.ReadLines(Trace("dock_connect_shimmer3r")))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                if (call[1] == "connect") d.Connect(m, w);
                else if (call[1] == "receive") d.Receive(TraceReplayTests.FromHex(call[4]), m, w);
            }
            Assert.Equal(State.Ready, d.State);
            using var c = d.EditConfiguration()!;
            Assert.Equal(d.ConfigurationBytes, c.Bytes);
            c.Set("gyro_range", 2);
            Assert.Equal(2, c.Get("gyro_range"));
            Assert.NotEqual(d.ConfigurationBytes, c.Bytes);
        }

        /// <summary>A dock connected to the device a dock trace records: its connect, then each reply it read.</summary>
        private static DockProtocol Docked(string trace)
        {
            var d = new DockProtocol();
            foreach (var line in File.ReadLines(Trace(trace)))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                if (call[1] == "connect") d.Connect(m, w);
                else if (call[1] == "receive") d.Receive(TraceReplayTests.FromHex(call[4]), m, w);
            }
            Assert.Equal(State.Ready, d.State);
            return d;
        }

        [Fact]
        public void ADockedDevicesCalibrationsWarningsAndRewrittenBytesAreAConnectedDevicesAre()
        {
            // C ABI 36: none before the configuration is read; then its blocks over the defaults, since
            // the dock reads no calibration dump.
            using (var fresh = new DockProtocol())
            {
                Assert.Empty(fresh.Calibrations);
                Assert.Empty(fresh.CalibrationWarnings);
                Assert.Empty(fresh.ConfigRewrittenRanges);
            }
            using (var d = Docked("dock_calibrations_shimmer3r"))
            {
                Assert.NotEmpty(d.Calibrations);
                Assert.Contains(d.Calibrations, c => c.Sensor == "gyro" && c.RangeLabel == "+/- 250dps");
                Assert.Empty(d.CalibrationWarnings);
                Assert.Equal(new[] { new RewrittenRange(224, 6, 0xFF), new RewrittenRange(230, 1, 0x01) }, d.ConfigRewrittenRanges);
            }
            // The recorded Shimmer3's configuration holds the pre-2025 low-noise accel default.
            using (var d = Docked("dock_calibration_warning_stale_ln_accel_default"))
            {
                Assert.Equal(new[] { "stale_ln_accel_default" }, d.CalibrationWarnings.Select(w => w.Key));
                Assert.Contains(d.Calibrations, c => c.Sensor == "accel_ln" && c.Own);
            }
        }

        [Fact]
        public void ADockRefusesWhatItsFramesCannotCarry()
        {
            using var d = new DockProtocol();
            Assert.Throws<ShimmerLibraryException>(() => d.ReadExpansionBoardMemory(65536, 1, 1000, 0));
            Assert.Throws<ShimmerLibraryException>(() => d.WriteExpansionBoardMemory(65536, new byte[] { 1 }, 1000, 0));
            Assert.Throws<ShimmerLibraryException>(() => d.StartFactoryTest(256, 1000, 0));
            d.Dispose();
            d.Dispose(); // a second dispose does nothing
            Assert.Throws<ObjectDisposedException>(() => d.State);
            Assert.Throws<ObjectDisposedException>(() => d.Connect(1000, 0));
        }

        [Fact]
        public void ASmartDockRefusesWhatItsCommandsCannotCarry()
        {
            using var b = new SmartDockProtocol();
            Assert.Null(b.SmartDockVersion);
            Assert.Equal(0, b.SlotCount);
            b.Connect(1000, 0);
            Assert.Throws<ShimmerLibraryException>(() => b.SelectSlot(256, SlotAccess.WithoutSdCard, 1010, 0));
            Assert.Throws<ShimmerLibraryException>(() => b.SelectSlot(1, (SlotAccess)2, 1010, 0));
            Assert.Equal(State.Connecting, b.State);
            b.Dispose();
            b.Dispose(); // a second dispose does nothing
            Assert.Throws<ObjectDisposedException>(() => b.State);
        }

        [Fact]
        public void EachSmartDockCodeIsReadAsTheNameItStandsFor()
        {
            // The traces compare the codes as the binding writes them back; here each is read by name.
            static byte[] Ascii(string text) => System.Text.Encoding.ASCII.GetBytes(text);
            using var b = new SmartDockProtocol();
            b.Connect(1000, 0);
            b.Receive(Ascii("V,2,3,0,5,0\r\n"), 1000, 0);
            var connected = b.Receive(Ascii("Q,110100\r\n"), 1000, 0);
            Assert.Equal(new[] { true, true, false, true, false, false }, connected.Events.First(e => e.Type == EventType.Occupancy).Occupancy);
            Assert.Equal(new SmartDockVersion(SmartDockVersion.Base6, 3, 0, 5, 0), b.SmartDockVersion);
            Assert.Equal("SDC,04$", System.Text.Encoding.ASCII.GetString(b.SelectSlot(4, SlotAccess.WithSdCard, 1000, 0).Writes[0]));
            b.Receive(Ascii("C,04\r\n"), 1000, 0);
            var settled = b.Tick(7000, 0);
            Assert.Equal(new ActiveSlot(4, SlotAccess.WithSdCard), ActiveSlot.Of(settled.Events.First(e => e.Type == EventType.ActiveSlot)));
            Assert.Equal(new SmartDockResult(SmartDockRequest.SelectSlot, SmartDockOutcome.Complete, "slot 4 with its SD card routed, settled 6000 ms; the Shimmer's UART is its Shimmer's"),
                SmartDockResult.Of(settled.Events.First(e => e.Type == EventType.SmartDockResult)));
            // A command whose try fails is sent again 2000 ms later, 15 tries in all; each failed try
            // but the last is a Discarded saying which, and the last try's failure is the result.
            long now = 7000;
            List<Event> EveryTry(string? line)
            {
                for (var attempt = 1; ; attempt++)
                {
                    List<Event> events;
                    if (line == null)
                    {
                        now = b.NextDeadline!.Value;
                        events = b.Tick(now, 0).Events.ToList();
                    }
                    else
                    {
                        events = b.Receive(Ascii(line), now, 0).Events.ToList();
                    }
                    if (attempt == 15) return events;
                    Assert.EndsWith($"try {attempt} of 15; sent again in 2000 ms", events.Single(e => e.Type == EventType.Discarded).Message);
                    Assert.Equal(now + 2000, b.NextDeadline);
                    now = b.NextDeadline!.Value;
                    Assert.Single(b.Tick(now, 0).Writes);
                }
            }
            b.ReadOccupancy(now, 0);
            var refused = SmartDockResult.Of(EveryTry("E\r\n").Single())!;
            Assert.Equal(new SmartDockResult(SmartDockRequest.ReadOccupancy, SmartDockOutcome.Refused, "occupancy read: SDQ$: refused (E), try 15 of 15"), refused);
            Assert.Equal(7000 + 14 * 2000, now);
            b.ReadActiveSlot(now, 0);
            var unanswered = SmartDockResult.Of(EveryTry(null).Single())!;
            Assert.Equal((SmartDockRequest.ReadActiveSlot, SmartDockOutcome.Unanswered), (unanswered.Request, unanswered.Outcome));
            b.DisconnectAllSlots(now, 0);
            var other = EveryTry("P,05\r\n");
            Assert.Equal(new ActiveSlot(5, SlotAccess.WithoutSdCard), ActiveSlot.Of(other.First(e => e.Type == EventType.ActiveSlot)));
            Assert.Equal((SmartDockRequest.DisconnectAllSlots, SmartDockOutcome.OtherSlot), (SmartDockResult.Of(other.Last())!.Request, SmartDockResult.Of(other.Last())!.Outcome));
            // Refused once, then taken on the second try.
            b.ReadOccupancy(now, 0);
            Assert.EndsWith("try 1 of 15; sent again in 2000 ms", b.Receive(Ascii("E\r\n"), now, 0).Events.Single().Message);
            Assert.Equal("SDQ$", System.Text.Encoding.ASCII.GetString(b.Tick(now + 2000, 0).Writes.Single()));
            var taken = SmartDockResult.Of(b.Receive(Ascii("Q,110100\r\n"), now + 2000, 0).Events.Last())!;
            Assert.Equal(new SmartDockResult(SmartDockRequest.ReadOccupancy, SmartDockOutcome.Complete, "slot(s) 1, 2, 4 hold a Shimmer, read on try 2 of 15"), taken);
            now += 2000;
            b.ReadOccupancy(now, 0);
            Assert.Equal(SmartDockOutcome.MalformedReply, SmartDockResult.Of(b.Receive(Ascii("Q,1101\r\n"), now, 0).Events.Single())!.Outcome);
            b.ReadOccupancy(now, 0);
            Assert.Equal(SmartDockOutcome.Unfinished, SmartDockResult.Of(b.LinkLost("unplugged", now, 0).Events.First())!.Outcome);
        }

        [Fact]
        public void AnUpdateIsOfferedOnlyForAnOlderIf820()
        {
            Assert.False(If820Update.UpdateAvailable("RN4678 V1.23.5 8/24/2021", "1.4.18.18"));
            using var p = new LogAndStreamProtocol();
            Assert.Null(p.If820ModuleVersion("RN4678 V1.23.5 8/24/2021"));
        }
            // --- ABI 19 ------------------------------------------------------------------------------

        [Fact]
        public void AnSdSessionsFilesAreChosenByNumberAndAListThatIsNotOneIsRefused()
        {
            Assert.Equal(new[] { "999", "1000" }, SdSession.ChooseFiles(new[] { "1000", "Calib.ini", "999" }));
            var e = Assert.Throws<ArgumentException>(() => SdSession.ChooseFiles(new[] { "000", "0" }));
            Assert.Equal("file 0 is given twice, as \"0\" and \"000\"", e.Message);
            Assert.Throws<ArgumentException>(() => SdSession.ChooseFiles(Array.Empty<string>()));
            Assert.Throws<ArgumentException>(() => SdSession.ChooseFiles(new[] { "notes" }));
        }

        [Fact]
        public void AnSdSessionReadsItsFilesAsOneRecordingAndARefusedFileIsAnEventNotAnException()
        {
            using var session = new SdSession();
            Assert.True(double.IsNaN(session.SamplingRate));
            Assert.Empty(session.Receive(new byte[] { 1 }));
            var events = new List<Event>();
            foreach (var line in File.ReadLines(Trace("sd_session_a_file_refused")).Where(l => l.StartsWith("call\t", StringComparison.Ordinal)))
            {
                var f = line.Split('\t');
                events.AddRange(f[1] switch
                {
                    "startfile" => session.StartFile(f[2]),
                    "receive" => session.Receive(Convert.FromHexString(f[2])),
                    "finishfile" => session.FinishFile(),
                    _ => session.Finish(),
                });
            }
            Assert.Single(events, x => x.Type == EventType.Initialised);
            Assert.Contains(events, x => x.Type == EventType.Error && x.Message == "file 001 refused: its trial ID (2) is not the first file's (1)");
            Assert.Equal(4, events.Count(x => x.Type == EventType.Sample));
            Assert.Equal(51.2, session.SamplingRate);
            Assert.NotEmpty(session.Channels);
            session.Dispose();
            Assert.Throws<ObjectDisposedException>(() => session.Finish());
        }

        [Fact]
        public void TheFactoryTestResultsReportIsReadTestByTest()
        {
            var report = File.ReadLines(Trace("factory_test_everything_fail"))
                .Where(l => l.StartsWith("event\tfactorytest\t", StringComparison.Ordinal))
                .Select(l => System.Text.Encoding.UTF8.GetString(Convert.FromHexString(l.Split('\t')[3])))
                .Single();
            var r = FactoryTestReport.Parse(report);
            Assert.Equal("FAIL", r.Verdict);
            Assert.Equal("SHIMMER3R", r.Fields.Text("board"));
            Assert.Equal(1.0, r.Fields.Number("complete"));
            Assert.Equal(0x0080_1040, r.Fields.Number("failure_mask"));
            Assert.Equal(0x0080_1000, r.Fields.Number("failure_mask_meant"));
            Assert.Equal(new[] { new FactoryTestReport.FailedTest(13, "SD_CARD"), new FactoryTestReport.FailedTest(24, "I2C4") }, r.Failed);
            var sd = r.Tests.Single(t => t.Test == "SD_CARD");
            Assert.Equal(13, sd.Number);
            Assert.Equal("FAIL", sd.Verdict);
            var vref = r.Tests.Single(t => t.Test == "VREF");
            Assert.Equal(3002, vref.Fields.Number("vref_mv"));
            Assert.Equal("PASS", vref.Verdict);
            Assert.NotEmpty(vref.Detail);

            var none = FactoryTestReport.Parse("hello");
            Assert.Empty(none.Tests);
            Assert.Null(none.Verdict);
            Assert.Equal(0.0, none.Fields.Number("started"));
            Assert.Throws<KeyNotFoundException>(() => none.Fields.Text("board"));
        }

        [Fact]
        public void AVerisenseSessionFailsOnACallOutOfPlaceAndGivesNothingBeforeItsBootstrap()
        {
            using var s = new VerisenseSession();
            Assert.Equal(State.Disconnected, s.State);
            Assert.Null(s.Production);
            Assert.Null(s.Operational);
            Assert.Null(s.NextDeadline);
            var output = s.StartStreaming(1000);
            Assert.Empty(output.Writes);
            Assert.Equal(VerisenseEventKind.Error, output.Events[0].Kind);
            Assert.Equal(VerisenseCause.Refused, output.Events[0].Cause);
            Assert.Equal("start_streaming() called in state Disconnected", output.Events[0].Text);
            Assert.Equal(State.Failed, s.State);
            s.Dispose();
            Assert.Throws<ObjectDisposedException>(() => s.Connect(0));

            using var retry = new VerisenseConnectRetry();
            Assert.Equal(new VerisenseRetry(true, false, 1, "request-timeout"), retry.Failed(VerisenseCause.Timeout));
            Assert.Equal(new VerisenseRetry(false, false, 0, null), retry.Failed(null));
            retry.Begin();
            retry.Cancel();
            Assert.Equal(new VerisenseRetry(false, true, 0, null), retry.Failed(VerisenseCause.LinkLost));
            Assert.Throws<ShimmerLibraryException>(() => retry.Failed((VerisenseCause)7));
        }

        [Fact]
        public void AVerisenseDfuRefusesWhatItCannotTakeAndAPackageWithABootloaderFinishesAtItsStart()
        {
            Assert.Throws<ArgumentOutOfRangeException>(() => VerisenseDfu.Serial(new byte[1], new byte[1], 256));
            using var d = VerisenseDfu.Ble(new byte[] { 1, 2, 3 }, new byte[] { 4 }, 244);
            var steps = d.Start(0);
            var finished = Assert.Single(steps);
            Assert.Equal(VerisenseDfuStepKind.Finished, finished.Kind);
            Assert.False(finished.Result!.Complete);
            Assert.False(finished.Result.Transient);
            Assert.Null(d.NextDeadline);

            using var entry = VerisenseDfu.Buttonless();
            Assert.Equal(0, entry.WriteSize);
            var write = Assert.Single(entry.Start(0));
            Assert.Equal(VerisenseDfuChannel.Buttonless, write.Channel);
            Assert.Equal(new byte[] { 0x01 }, write.Data);
            Assert.Empty(entry.Cancel(1));
            Assert.True(Assert.Single(entry.LinkLost(2)).Result!.Complete, "the unit rebooting");

            Assert.Equal(26, VerisenseDfu.WriteDfuModeRequest);
            Assert.True(VerisenseDfu.UsbDfuRefused(0x76));
            Assert.False(VerisenseDfu.UsbDfuRefused(0x46));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseDfu.UsbDfuRefused(256));

            using var attempts = new VerisenseDfuAttempts(VerisenseDfuStage.Transfer);
            Assert.Equal((1, 3), (attempts.Attempt, attempts.Total));
            var transient = new VerisenseDfuResult(false, false, true, null, null, 0, "");
            Assert.Equal(new VerisenseDfuRetry(2, 3, 2000, "Reconnecting to bootloader (attempt 2 of 3)..."), attempts.Failed(transient));
            Assert.Null(attempts.Failed(transient with { Transient = false }));
            Assert.Throws<ShimmerLibraryException>(() => new VerisenseDfuAttempts((VerisenseDfuStage)2));
        }

        [Fact]
        public void AVerisenseCalibrationBlobIsReadBackAsItWasSeededAndAMalformedOneIsRefused()
        {
            using var seed = VerisenseCalibration.Seed(68, 9, 2, 0, 4);
            Assert.Equal(2, seed.FormatVersion);
            Assert.Equal((68, 9), seed.Hardware);
            Assert.Equal((2, 0, 4), seed.Firmware);
            Assert.Equal(14, seed.Blocks.Count);
            Assert.Equal(1020, seed.Bytes.Length);
            Assert.Equal(VerisenseCalibration.Lsm6dsvAccel, seed.Blocks[0].SensorId);
            var imu = seed.Imu(VerisenseCalibration.Lsm6dsvAccel, 0)!;
            Assert.Equal(new double[] { 0, 0, 0 }, imu.Bias);
            Assert.Equal((float)1671.665922915, imu.Sensitivity[0]);
            Assert.Null(seed.Imu(VerisenseCalibration.Lis2dw12Accel, 9));

            using var read = VerisenseCalibration.Parse(seed.Bytes);
            Assert.Equal(seed.Bytes, read.Bytes);
            Assert.Equal(VerisenseCalibration.Crc(seed.Bytes), VerisenseCalibration.Crc(read.Bytes));
            Assert.Equal(0x29B1, VerisenseCalibration.Crc(System.Text.Encoding.ASCII.GetBytes("123456789")));
            var refused = Assert.Throws<ShimmerRefusedException>(() => VerisenseCalibration.Parse(new byte[4]));
            Assert.Equal("a calibration blob is at least 12 bytes; this is 4", refused.Message);
            Assert.Throws<ShimmerLibraryException>(() => VerisenseCalibration.Seed(256, 0, 2, 0, 4));

            Assert.Equal(new[] { 37, 38, 39, 42 }, VerisenseCalibration.CalibrationSensors(68, 9));
            Assert.Equal(new[] { 39, 40, 41 }, VerisenseCalibration.CalibrationSensors(61, 4));
            Assert.False(VerisenseCalibration.FirmwareHasBlob(2, 0, 3));
            Assert.True(VerisenseCalibration.FirmwareHasBlob(2, 0, 4));
        }

        [Fact]
        public void AVerisenseFactoryTestReportIsReadIntoTheShimmerReportsShape()
        {
            var report = string.Join("\r\n", new[]
            {
                "//*** TEST START ***//",
                "Firmware version: v2.00.009",
                "Battery:",
                " - WS_TEST_0006 - FAIL: VBatt = 483mV (3700-4400mV)",
                "Overall Result = FAIL (0x00000020)",
                "//*** TEST END ***//",
            }) + "\r\n";
            var r = FactoryTestReport.ParseVerisense(report);
            Assert.Equal("VERISENSE", r.Fields.Text("board"));
            Assert.Equal("LEGACY", r.Fields.Text("numbering"));
            Assert.Equal("FAIL", r.Verdict);
            var battery = Assert.Single(r.Tests);
            Assert.Equal(6, battery.Number);
            Assert.Equal("BATTERY_VOLTAGE", battery.Test);
            Assert.Equal(new[] { new FactoryTestReport.FailedTest(6, "BATTERY_VOLTAGE") }, r.Failed);
            Assert.Throws<ArgumentNullException>(() => FactoryTestReport.ParseVerisense(null!));
        }

        [Fact]
        public void StreamingAndLoggingTogetherAreRefusedOutOfPlace()
        {
            using var p = new LogAndStreamProtocol();
            p.Connect(1000, 2000);
            var output = p.StartStreamingAndLogging(1010, 2010);
            Assert.Contains(output.Events, e => e.Type == EventType.Discarded && e.Message == "start_streaming_and_logging() not sent; called in state Connecting");
            using var q = new LogAndStreamProtocol();
            q.Connect(1000, 2000);
            output = q.StopStreamingAndLogging(1010, 2010);
            Assert.Contains(output.Events, e => e.Type == EventType.Discarded && e.Message == "stop_streaming_and_logging() not sent; called in state Connecting");
        }
    

        // --- ABI 21 ------------------------------------------------------------------------------

        [Fact]
        public void TheLastSmallCommandsAreRefusedBeforeTheHandshake()
        {
            var calls = new (string Name, Func<LogAndStreamProtocol, Output> Run)[]
            {
                ("set_crc_mode", p => p.SetCrcMode(0, 1010, 2010)),
                ("update_calibration_dump", p => p.UpdateCalibrationDump(1010, 2010)),
                ("read_configuration", p => p.ReadConfiguration(1010, 2010)),
                ("set_real_time_clock_at", p => p.SetRealTimeClockAt(1767225600000, 1010, 2010)),
                ("inquire", p => p.Inquire(1010, 2010)),
                ("read_calibration_dump", p => p.ReadCalibrationDump(1010, 2010)),
                ("write_running_settings", p => p.WriteRunningSettings(100, new byte[] { 1, 2, 3 }, 5, true, 1010, 2010)),
                ("read_configuration_memory", p => p.ReadConfigurationMemory(0, 4, 1010, 2010)),
                ("write_configuration_memory", p => p.WriteConfigurationMemory(0, new byte[] { 1 }, 1010, 2010)),
                ("read_expansion_board_memory", p => p.ReadExpansionBoardMemory(0, 4, 1010, 2010)),
                ("write_expansion_board_memory", p => p.WriteExpansionBoardMemory(0, new byte[] { 1 }, 1010, 2010)),
            };
            foreach (var (name, run) in calls)
            {
                using var p = new LogAndStreamProtocol();
                Assert.Equal((0, 0ul), (p.CrcMode, p.CrcFailures));
                Assert.Null(p.MemoryRead);
                Assert.Null(p.EditOlderConfiguration());
                p.Connect(1000, 2000);
                var output = run(p);
                Assert.Empty(output.Writes);
                Assert.Contains(output.Events, e => e.Type == EventType.Discarded && e.Message == $"{name}() not sent; called in state Connecting");
                Assert.Equal(State.Connecting, p.State);
            }
            using var q = new LogAndStreamProtocol();
            Assert.Throws<ShimmerLibraryException>(() => q.SetCrcMode(256, 1000, 0));
            Assert.Throws<ArgumentException>(() => q.WriteRunningSettings(0, new byte[] { 1, 2 }, null, null, 1000, 0));
            Assert.Throws<ShimmerLibraryException>(() => q.WriteRunningSettings(0, null, 8, null, 1000, 0));
        }

        // --- ABI 24 ------------------------------------------------------------------------------

        [Fact]
        public void TheSrBoardsAreListedForEachHardware()
        {
            var shimmer3r = SrBoard.ListFor(10);
            Assert.Equal(new[] { 31, 38, 47, 48, 49 }, shimmer3r.Select(b => b.Id));
            Assert.Equal(new SrBoard(47, "ECG/EMG/Resp", "ECG/EMG/Resp (SR47)"), shimmer3r[2]);
            var shimmer3 = SrBoard.ListFor(3);
            Assert.Equal(new[] { 8, 14, 31, 36, 37, 38, 44, 46, 47, 48, 49, 55 }, shimmer3.Select(b => b.Id));
            Assert.Equal("High-g Accel (SR55)", shimmer3[11].Label);
            Assert.Equal(shimmer3, SrBoard.ListFor(0));
        }

        [Fact]
        public void TheSrNumberWriteIsRefusedBeforeTheHandshakeAndRefusesWhatIsNotAByte()
        {
            using (var p = new LogAndStreamProtocol())
            {
                p.Connect(1000, 2000);
                var output = p.WriteExpansionBoard(47, 8, 1, 1010, 2010);
                Assert.Empty(output.Writes);
                Assert.Contains(output.Events, e => e.Type == EventType.Discarded && e.Message == "write_expansion_board() not sent; called in state Connecting");
                Assert.Equal(State.Connecting, p.State);
            }
            using var q = new LogAndStreamProtocol();
            Assert.Throws<ShimmerLibraryException>(() => q.WriteExpansionBoard(256, 8, 1, 1000, 0));
            using var d = new DockProtocol();
            Assert.Throws<ShimmerLibraryException>(() => d.WriteExpansionBoard(47, 8, 256, 1000, 0));
        }

        [Fact]
        public void TheBytesReadAreNoneAndTheDumpWriteIsRefusedBeforeTheHandshake()
        {
            // C ABI 26: no calibration dump, inquiry or status is held before the handshake.
            using var p = new LogAndStreamProtocol();
            Assert.Null(p.CalibrationDump);
            Assert.Null(p.InquiryResponse);
            Assert.Null(p.InquiryChannelIds);
            Assert.Null(p.StatusBytes);
            Assert.Null(p.StatusPushed);
            p.Connect(1000, 2000);
            var output = p.WriteCalibrationDump(new byte[] { 0x02, 0x00, 0x01, 0x02 }, 1010, 2010);
            Assert.Empty(output.Writes);
            Assert.Contains(output.Events, e => e.Type == EventType.Discarded && e.Message == "write_calibration_dump() not sent; called in state Connecting");
            Assert.Equal(State.Connecting, p.State);
            Assert.Null(p.CalibrationDump);
        }

        [Fact]
        public void TheDocksLastPropertiesRefuseWhatTheirFramesCannotCarry()
        {
            using var d = new DockProtocol();
            Assert.Null(d.ClockSetTime);
            Assert.Throws<ShimmerLibraryException>(() => d.WriteExpansionBoardId(256, new byte[] { 1 }, 1000, 0));
            Assert.Throws<ShimmerLibraryException>(() => d.EnterBootloader(256, 1000, 0));
            Assert.Equal(10, (int)DockRequest.EnterBootloader);
        }

        [Fact]
        public void ADocksConfigurationWriteSetsTheClockFirstUntilTurnedOffAndTheSettingSendsNothing()
        {
            // C ABI 31: on by default, as Consensys sets the clock before a docked configuration write.
            using var d = new DockProtocol();
            Assert.True(d.ClockWithConfiguration);
            d.ClockWithConfiguration = false;
            Assert.False(d.ClockWithConfiguration);
            Assert.Equal(State.Disconnected, d.State);
            Assert.Null(d.NextDeadline);
            d.ClockWithConfiguration = true;
            Assert.True(d.ClockWithConfiguration);
            d.Dispose();
            Assert.Throws<ObjectDisposedException>(() => d.ClockWithConfiguration);
            Assert.Throws<ObjectDisposedException>(() => d.ClockWithConfiguration = false);
        }

        // --- ABI 32 ------------------------------------------------------------------------------

        [Fact]
        public void TheSensorsClockTimeIsOffUntilTurnedOnTheSettingSendsNothingAndNothingIsPlacedBeforeAStream()
        {
            var p = new LogAndStreamProtocol();
            Assert.False(p.SensorClockTime);
            Assert.Null(p.Timeline);
            p.SensorClockTime = true;
            Assert.True(p.SensorClockTime);
            Assert.Equal(State.Disconnected, p.State);
            Assert.Null(p.NextDeadline);
            Assert.Null(p.Timeline);
            p.SensorClockTime = false;
            Assert.False(p.SensorClockTime);
            p.Dispose();
            Assert.Throws<ObjectDisposedException>(() => p.SensorClockTime);
            Assert.Throws<ObjectDisposedException>(() => p.SensorClockTime = true);
            Assert.Throws<ObjectDisposedException>(() => p.Timeline);
        }

        [Fact]
        public void AShimmer3RsClockReadPlacesTheStreamExactlyAndTheFirstSampleCarriesItsTime()
        {
            var events = new List<Event>();
            using var p = AfterTrace("timeline_shimmer3r_exact", events);
            Assert.True(p.SensorClockTime);
            var realTime = p.ChannelIndex("RealTime");
            Assert.Equal(p.Channels.Count - 1, realTime);
            Assert.Equal(new Channel("RealTime", Format.Calibrated, "ms"), p.Channels[realTime]);
            var t = p.Timeline;
            Assert.NotNull(t);
            Assert.Equal(TimelineSource.Exact, t!.Source);
            Assert.Equal((0.0, 0), (t.UncertaintyMs, t.RecoveredWraps));
            Assert.True(t.WrapMarginMs > 0, $"a wrap margin of {t.WrapMarginMs} ms");
            var first = events.First(e => e.Type == EventType.Sample);
            Assert.Equal(t.FirstSampleMs, first.Values![realTime]);
            Assert.Equal(new[] { 3.0, t.FirstSampleMs, 0.0, 0.0, t.WrapMarginMs, t.SkewMs }, t.Values);
            // C ABI 37: the device's clock against the host's at the read, a finite figure from a read.
            Assert.False(double.IsNaN(t.SkewMs));
        }

        [Fact]
        public void AStreamWithNoClockReadIsPlacedByTheHostsClockWithAMissedWrapAddedBack()
        {
            using var p = AfterTrace("timeline_host_with_a_missed_wrap");
            var t = p.Timeline;
            Assert.NotNull(t);
            Assert.Equal(TimelineSource.Host, t!.Source);
            Assert.True(double.IsNaN(t.UncertaintyMs));
            Assert.True(double.IsNaN(t.WrapMarginMs));
            Assert.True(double.IsNaN(t.SkewMs), "no clock read, no skew");
            Assert.Equal(1, t.RecoveredWraps);
            using var shimmer3 = AfterTrace("timeline_shimmer3_estimated");
            Assert.Equal(TimelineSource.Estimated, shimmer3.Timeline!.Source);
            Assert.Equal(10.0, shimmer3.Timeline.UncertaintyMs);
            Assert.True(shimmer3.Timeline.SkewMs > 0, $"a skew of {shimmer3.Timeline.SkewMs} ms");
        }

        // --- ABI 33 ------------------------------------------------------------------------------

        private static ReconnectAction Start(int attempt) => new ReconnectAction(ReconnectActionKind.StartAttempt) { Attempt = attempt };

        private static ReconnectAction Abandon(int attempt, AbandonReason reason) =>
            new ReconnectAction(ReconnectActionKind.AbandonAttempt) { Attempt = attempt, Reason = reason };

        private static ReconnectAction Failed(int attempt, bool timedOut, long? nextDelayMs) =>
            new ReconnectAction(ReconnectActionKind.AttemptFailed) { Attempt = attempt, TimedOut = timedOut, NextDelayMs = nextDelayMs };

        private static ReconnectAction CloseLate(int attempt) => new ReconnectAction(ReconnectActionKind.CloseLateLink) { Attempt = attempt };

        private static ReconnectAction Finished(ReconnectOutcome outcome) => new ReconnectAction(ReconnectActionKind.Finished) { Outcome = outcome };

        [Fact]
        public void AReconnectWithTheLibrarysPolicyTriesAt1sBacksOffTo15sAndAbandonsATryAfter30s()
        {
            using var r = new Reconnector(0);
            Assert.Equal(1000L, r.NextDeadline);
            Assert.Empty(r.Tick(999));
            long now = 1000;
            var delays = new long[] { 2000, 4000, 8000, 15000, 15000 };
            for (var attempt = 1; attempt <= delays.Length; attempt++)
            {
                Assert.Equal(new[] { Start(attempt) }, r.Tick(now));
                Assert.Equal(now + 30000, r.NextDeadline);
                now += 100;
                Assert.Equal(new[] { Failed(attempt, false, delays[attempt - 1]) }, r.AttemptFailed(attempt, now));
                now += delays[attempt - 1];
                Assert.Equal(now, r.NextDeadline);
            }

            // The sixth overruns: abandoned at 30 s, given 5 s to unwind, then failed, timed out.
            Assert.Equal(new[] { Start(6) }, r.Tick(now));
            now += 30000;
            Assert.Equal(new[] { Abandon(6, AbandonReason.Timeout) }, r.Tick(now));
            Assert.Equal(now + 5000, r.NextDeadline);
            Assert.Equal(new[] { Failed(6, true, 15000) }, r.AttemptFailed(6, now + 10));

            // A report about a try that is not the current one is ignored.
            Assert.Empty(r.AttemptSucceeded(6, now + 20));
            Assert.Empty(r.AttemptFailed(3, now + 20));

            Assert.Equal(new[] { Finished(ReconnectOutcome.Cancelled) }, r.Cancel());
            Assert.Null(r.NextDeadline);
            Assert.Empty(r.Cancel());
            Assert.Empty(r.Tick(now + 100000));
        }

        /// <summary>A fixed run of a reconnect: six tries failing, a seventh overrunning, an eighth connecting; each call's actions and the deadline after it.</summary>
        private static List<string> Script(Reconnector r)
        {
            var log = new List<string>();
            void Record(IReadOnlyList<ReconnectAction> actions) =>
                log.Add(string.Join("; ", actions) + " | " + (r.NextDeadline?.ToString() ?? "none"));
            for (var attempt = 1; attempt <= 6; attempt++)
            {
                var due = r.NextDeadline!.Value;
                Record(r.Tick(due));
                Record(r.AttemptFailed(attempt, due + 250));
            }
            Record(r.Tick(r.NextDeadline!.Value));
            Record(r.Tick(r.NextDeadline!.Value));
            Record(r.Tick(r.NextDeadline!.Value));
            Record(r.Tick(r.NextDeadline!.Value));
            Record(r.AttemptSucceeded(8, r.NextDeadline!.Value - 1));
            return log;
        }

        [Fact]
        public void TheDefaultPolicyIsTheLibrarysOwnAndAHostsIsTakenAsTheLibraryTakesIt()
        {
            Assert.Equal(new ReconnectPolicy(), ReconnectPolicy.Default);
            Assert.Equal((1000L, 2000L, 2.0, 15000L, 30000L, 5000L, (int?)null, (long?)null),
                (ReconnectPolicy.Default.InitialDelayMs, ReconnectPolicy.Default.RetryDelayMs, ReconnectPolicy.Default.BackoffFactor,
                 ReconnectPolicy.Default.MaxDelayMs, ReconnectPolicy.Default.AttemptTimeoutMs, ReconnectPolicy.Default.SettleMs,
                 ReconnectPolicy.Default.MaxAttempts, ReconnectPolicy.Default.MaxDurationMs));

            // The binding's defaults are the library's: the same run, with each, does the same.
            using (var library = new Reconnector(5))
            using (var binding = new Reconnector(ReconnectPolicy.Default, 5))
            {
                var expected = Script(library);
                Assert.Equal(expected, Script(binding));
                Assert.EndsWith("Finished, Attempt = 0, Reason = , TimedOut = False, NextDelayMs = , Outcome = Connected } | none", expected.Last());
            }

            // A limit on tries: the second failure gives up.
            using (var two = new Reconnector(new ReconnectPolicy { MaxAttempts = 2 }, 0))
            {
                Assert.Equal(new[] { Start(1) }, two.Tick(1000));
                Assert.Equal(new[] { Failed(1, false, 2000) }, two.AttemptFailed(1, 1100));
                Assert.Equal(new[] { Start(2) }, two.Tick(3100));
                Assert.Equal(new[] { Failed(2, false, null), Finished(ReconnectOutcome.GaveUp) }, two.AttemptFailed(2, 3200));
                Assert.Null(two.NextDeadline);
            }

            // A limit on time: a next try that would start past it is not made.
            using (var brief = new Reconnector(new ReconnectPolicy { MaxDurationMs = 3000 }, 0))
            {
                Assert.Equal(new[] { Start(1) }, brief.Tick(1000));
                Assert.Equal(new[] { Failed(1, false, null), Finished(ReconnectOutcome.GaveUp) }, brief.AttemptFailed(1, 1500));
            }

            // What the library cannot use takes the default's: a factor below 1 and a timeout of 0; a
            // limit of 0 tries is none.
            using (var odd = new Reconnector(new ReconnectPolicy { InitialDelayMs = 0, BackoffFactor = 0.5, AttemptTimeoutMs = 0, MaxAttempts = 0 }, 0))
            {
                Assert.Equal(0L, odd.NextDeadline);
                Assert.Equal(new[] { Start(1) }, odd.Tick(0));
                Assert.Equal(30000L, odd.NextDeadline);
                Assert.Equal(new[] { Failed(1, false, 2000) }, odd.AttemptFailed(1, 10));
                Assert.Equal(new[] { Start(2) }, odd.Tick(2010));
                Assert.Equal(new[] { Failed(2, false, 4000) }, odd.AttemptFailed(2, 2020));
            }
        }

        [Fact]
        public void ATryThatConnectsAfterItWasAbandonedIsClosedAndACancelAbandonsTheTryUnderWay()
        {
            using var r = new Reconnector(new ReconnectPolicy { AttemptTimeoutMs = 1000 }, 0);
            Assert.Equal(new[] { Start(1) }, r.Tick(1000));
            Assert.Equal(new[] { Abandon(1, AbandonReason.Timeout) }, r.Tick(2000));
            Assert.Equal(7000L, r.NextDeadline);
            Assert.Equal(new[] { CloseLate(1), Failed(1, true, 2000) }, r.AttemptSucceeded(1, 2500));
            Assert.Equal(4500L, r.NextDeadline);

            Assert.Equal(new[] { Start(2) }, r.Tick(4500));
            Assert.Equal(new[] { Abandon(2, AbandonReason.Cancelled), Finished(ReconnectOutcome.Cancelled) }, r.Cancel());
            Assert.Null(r.NextDeadline);
            Assert.Equal(new[] { CloseLate(2) }, r.AttemptSucceeded(2, 4600));
            Assert.Empty(r.AttemptSucceeded(2, 4700));
        }

        [Fact]
        public void AReconnectRefusesNegativeTimesAndTriesAndIsUnusableOnceDisposed()
        {
            Assert.Throws<ArgumentNullException>(() => new Reconnector(null!, 0));
            Assert.Throws<ArgumentOutOfRangeException>(() => new Reconnector(new ReconnectPolicy { InitialDelayMs = -1 }, 0));
            Assert.Throws<ArgumentOutOfRangeException>(() => new Reconnector(new ReconnectPolicy { SettleMs = -1 }, 0));
            Assert.Throws<ArgumentOutOfRangeException>(() => new Reconnector(new ReconnectPolicy { MaxAttempts = -1 }, 0));
            Assert.Throws<ArgumentOutOfRangeException>(() => new Reconnector(new ReconnectPolicy { MaxDurationMs = -1 }, 0));

            var r = new Reconnector(0);
            Assert.Throws<ArgumentOutOfRangeException>(() => r.AttemptFailed(-1, 0));
            Assert.Throws<ArgumentOutOfRangeException>(() => r.AttemptSucceeded(-1, 0));
            r.Dispose();
            r.Dispose();
            Assert.Throws<ObjectDisposedException>(() => r.NextDeadline);
            Assert.Throws<ObjectDisposedException>(() => r.Tick(1000));
            Assert.Throws<ObjectDisposedException>(() => r.AttemptSucceeded(1, 1000));
            Assert.Throws<ObjectDisposedException>(() => r.AttemptFailed(1, 1000));
            Assert.Throws<ObjectDisposedException>(() => r.Cancel());
        }

        [Theory]
        [InlineData(false, true, false, false, StreamResumeAction.None)]
        [InlineData(true, false, true, false, StreamResumeAction.None)]
        [InlineData(true, true, true, true, StreamResumeAction.None)]
        [InlineData(true, false, false, false, StreamResumeAction.StartStreaming)]
        [InlineData(true, true, false, true, StreamResumeAction.StartStreaming)]
        [InlineData(true, true, false, false, StreamResumeAction.StartStreamingAndLogging)]
        [InlineData(true, true, null, null, StreamResumeAction.StartStreaming)]
        [InlineData(true, true, false, null, StreamResumeAction.StartStreaming)]
        [InlineData(true, true, null, false, StreamResumeAction.StartStreamingAndLogging)]
        [InlineData(true, false, null, null, StreamResumeAction.StartStreaming)]
        public void OnlyAStreamIsPutBackAndALogOnlyWhenTheStatusSaysItEnded(bool streaming, bool logging, bool? streamingAfter, bool? loggingAfter,
            StreamResumeAction expected)
        {
            Assert.Equal(expected, StreamResume.Plan(streaming, logging, streamingAfter, loggingAfter));
            if (streamingAfter != null && loggingAfter != null)
            {
                var status = new DeviceStatus(false, streamingAfter.Value || loggingAfter.Value, true, loggingAfter.Value, streamingAfter.Value,
                    true, false, false, null, null, null);
                Assert.Equal(expected, StreamResume.Plan(streaming, logging, status));
            }
            if (streamingAfter == null && loggingAfter == null)
                Assert.Equal(expected, StreamResume.Plan(streaming, logging, (DeviceStatus?)null));
        }

        // --- ABI 22 ------------------------------------------------------------------------------

        /// <summary>A protocol that has made every call of a protocol trace, and the events they produced.</summary>
        private static LogAndStreamProtocol AfterTrace(string name, List<Event>? events = null)
        {
            var p = new LogAndStreamProtocol();
            foreach (var line in File.ReadLines(Trace(name)))
            {
                var f = line.Split('\t');
                if (f[0] != "call") continue;
                var output = TraceReplayTests.Call(p, f[1], long.Parse(f[2]), long.Parse(f[3]), f.Skip(4).ToArray());
                if (output != null) events?.AddRange(output.Events);
            }
            return p;
        }

        private static List<Event> EventsOf(string trace)
        {
            var events = new List<Event>();
            AfterTrace(trace, events).Dispose();
            return events;
        }

        [Fact]
        public void TheEventChannelAndAudioCallsAreRefusedBeforeTheHandshake()
        {
            var calls = new (string Name, Func<LogAndStreamProtocol, Output> Run)[]
            {
                ("probe_event_channel", p => p.ProbeEventChannel(1010, 2010)),
                ("set_event_stream", p => p.SetEventStream(true, 1010, 2010)),
                ("read_event_channel_status", p => p.ReadEventChannelStatus(1010, 2010)),
                ("probe_audio", p => p.ProbeAudio(1010, 2010)),
                ("read_audio_status", p => p.ReadAudioStatus(1010, 2010)),
            };
            foreach (var (name, run) in calls)
            {
                using var p = new LogAndStreamProtocol();
                Assert.Equal(((bool?)null, (bool?)null), (p.EventChannel, p.Audio));
                p.Connect(1000, 2000);
                var output = run(p);
                Assert.Empty(output.Writes);
                Assert.Contains(output.Events, e => e.Type == EventType.Discarded && e.Message == $"{name}() not sent; called in state Connecting");
                Assert.Equal(State.Connecting, p.State);
            }
        }

        [Fact]
        public void TheEventChannelsAndTheRecordersEventsAreReadByName()
        {
            var events = EventsOf("event_channel_opted_in_and_out");
            var optInEvent = events.First(e => e.Type == EventType.EventStreamResult);
            var optIn = EventStreamResult.Of(optInEvent)!;
            Assert.Equal((true, true), (optIn.Complete, optIn.Enabled));
            Assert.StartsWith("event stream on: acknowledged", optIn.Message);
            Assert.Equal(optInEvent.Message, optIn.Message);
            var optOut = EventStreamResult.Of(events.Last(e => e.Type == EventType.EventStreamResult))!;
            Assert.Equal((true, false), (optOut.Complete, optOut.Enabled));
            var record = EventRecord.Of(events.First(e => e.Type == EventType.EventRecord))!;
            Assert.Equal(new EventRecord(EventRecord.KindInputsState, 0, 0, 1000, EventRecord.ChannelNone, 0, 0, "Initial state"), record);
            Assert.Equal((false, false), (record.ButtonHeld, record.TtlHigh));
            Assert.True((record with { State = 3 }).ButtonHeld && (record with { State = 2 }).TtlHigh);

            var status = EventChannelStatus.Of(EventsOf("event_channel_status_read").Single(e => e.Type == EventType.EventChannelStatus))!;
            Assert.Equal(
                new EventChannelStatus(3, true, false, false, true, false, 1, 4, 0, 2,
                    "inputs 0x03, streaming, TTL armed, state 0x01, next seq 4, 0 dropped this session, 2 lost on the link"),
                status);

            var audio = EventsOf("audio_status_read");
            Assert.Equal(new AudioSupport(true, "audio recording: answered GET_AUDIO_STATUS; the firmware records audio"),
                AudioSupport.Of(audio.Single(e => e.Type == EventType.AudioSupport)));
            var recorder = AudioStatus.Of(audio.Single(e => e.Type == EventType.AudioStatus))!;
            Assert.Equal((1, 2, 2, 4), (recorder.Version, recorder.Mode, recorder.State, recorder.Fault));
            Assert.Equal((240L, 65536L, 140L, 0L), (recorder.Seconds, recorder.SilenceSamples, recorder.EscapeDrains, recorder.WriteErrors));
            Assert.Equal((270L, 266L, 59L, 3L), (recorder.AdfErrors, recorder.AdfSaturation, recorder.FingerprintChunks, recorder.FingerprintChunksSkipped));
            Assert.StartsWith("mode 2, Recording, fault: The card fell behind; silence was written, 240 s", recorder.Summary);

            // A probe the link's loss cut short found nothing either way.
            Assert.Equal(new AudioSupport(null, "audio recording: not finished; the link was lost"),
                AudioSupport.Of(EventsOf("audio_probe_link_lost").Single(e => e.Type == EventType.AudioSupport)));
        }

        [Fact]
        public void TheStatusCarriesTheRecordersTwoFlagsWhereTheFirmwareSendsThem()
        {
            var pushed = EventsOf("audio_status_pushed_with_its_bits").Where(e => e.Type == EventType.Status).Select(e => DeviceStatus.Of(e)!).ToList();
            Assert.Equal(
                new (bool?, bool?, bool?)[] { (false, false, false), (false, true, false), (true, false, true), (false, false, false) },
                pushed.Select(s => (s.UsbPluggedIn, s.AudioRecording, s.AudioFault)));
            // A Shimmer3 sends one status byte, which holds none of the three.
            var shimmer3 = EventsOf("status_read_shimmer3").Where(e => e.Type == EventType.Status).Select(e => DeviceStatus.Of(e)!).ToList();
            Assert.NotEmpty(shimmer3);
            Assert.All(shimmer3, s => Assert.Equal(((bool?)null, (bool?)null, (bool?)null), (s.UsbPluggedIn, s.AudioRecording, s.AudioFault)));
        }

        [Fact]
        public void AConfigurationHasBytes232And233sSettingsWhereTheDeviceHasThem()
        {
            var wanted = new[] { "button_mode", "log_triggers", "ttl_input", "audio_mode", "sound_level" };
            static List<string> Keys(Configuration c) => c.Settings.Select(s => s.Key).ToList();
            bool[] Has(Configuration c) { var keys = Keys(c); return wanted.Select(keys.Contains).ToArray(); }
            var none = new bool[5];
            // Each device's button mode is "As before", so its log triggers are held, not offered (SettingGate).
            var eventChannels = new[] { true, false, true, false, false };
            var audios = new[] { false, false, false, true, true };
            var cases = new (string Trace, bool? EventChannel, bool? Audio, bool[] Settings)[]
            {
                // The event channel found, audio never asked about.
                ("event_channel_probe_answered", true, null, eventChannels),
                ("event_channel_probe_refused", false, null, none),
                ("event_channel_not_asked_v1_00_051", false, null, none),
                // Audio found, the event channel never asked about.
                ("audio_probe_answered", null, true, audios),
                ("audio_not_asked_v1_01_026", null, true, audios),
                ("audio_probe_unanswered", null, false, none),
                ("audio_not_asked_v1_01_024", null, false, none),
            };
            foreach (var (trace, eventChannel, audio, settings) in cases)
            {
                using var p = AfterTrace(trace);
                Assert.Equal((eventChannel, audio), (p.EventChannel, p.Audio));
                using var c = p.EditConfiguration()!;
                Assert.Equal(settings, Has(c));

                // The same bytes read some other way: neither byte's settings until the host says so,
                // and then the rest as they were.
                using var other = new Configuration(c.Bytes, p.DeviceIdentity!);
                var plain = Keys(other);
                Assert.Equal(none, Has(other));
                other.SetEventChannel(true);
                Assert.Equal(eventChannels, Has(other));
                Assert.Contains("As before", other.SettingGate("log_triggers"));
                other.SetAudio(true);
                Assert.Equal(new[] { true, false, true, true, true }, Has(other));
                Assert.Equal(plain.Count + 4, Keys(other).Count);
                other.SetEventChannel(false);
                other.SetAudio(false);
                Assert.Equal(plain, Keys(other));
            }

            // A Shimmer3 has no microphone: saying it records audio brings nothing in.
            using var shimmer3 = AfterTrace("status_read_shimmer3");
            Assert.Equal(3, shimmer3.DeviceIdentity!.HardwareVersion);
            using var s3 = shimmer3.EditConfiguration()!;
            var before = Keys(s3);
            s3.SetAudio(true);
            Assert.Equal(before, Keys(s3));
        }

        [Fact]
        public void AHostMakesTheFirmwaresChecksOnAConfiguration()
        {
            using var p = AfterTrace("event_channel_probe_answered");
            using var c = p.EditConfiguration()!;
            Assert.Throws<ArgumentNullException>(() => c.ApplyFirmwareRules(null!));
            // The device's own configuration needs no correcting twice.
            c.ApplyFirmwareRules(p);
            Assert.Equal(0, c.ApplyFirmwareRules(p));
            // Every press recorded and an undock start: a press cannot start logging, so the firmware
            // holds Start Logging On Button Press off, and the check does it first.
            c.Set("button_mode", 5);
            c.Set("log_triggers", 1);
            c.Set("button_start", 1);
            Assert.Equal(1, c.ApplyFirmwareRules(p));
            Assert.Equal((0L, 5L), (c.Get("button_start"), c.Get("button_mode")));
            Assert.Equal(0, c.ApplyFirmwareRules(p));

            // A protocol that has read no device: only the TCXO rule, whatever the bytes hold.
            var bytes = c.Bytes;
            bytes[218] |= 0x10;
            bytes[232] = 0xFF;
            bytes[233] = 0xFF;
            using var other = new Configuration(bytes, 10, 1, 1, 25, 48, 8, 1);
            var fresh = new LogAndStreamProtocol();
            Assert.Equal(1, other.ApplyFirmwareRules(fresh));
            var after = other.Bytes;
            Assert.Equal((0, 0xFF, 0xFF), (after[218] & 0x10, (int)after[232], (int)after[233]));
            fresh.Dispose();
            Assert.Throws<ObjectDisposedException>(() => other.ApplyFirmwareRules(fresh));
        }

        [Fact]
        public void AHostAsksWhatAConfigurationsDeviceDoesWithBytes232And233()
        {
            // C ABI 45: the board's inputs, byte 232's behaviour as the firmware reads it, the sound
            // level read back, the default names a host shows as placeholders, and blank bytes.
            using var p = AfterTrace("event_channel_probe_answered");
            using var c = p.EditConfiguration()!;
            Assert.Equal(new BoardSupport(true, true), c.BoardSupport);
            using (var sr48 = new Configuration(c.Bytes, 10, 1, 1, 25, 48, 6, 0))
                Assert.Equal(new BoardSupport(false, false), sr48.BoardSupport);

            var cases = new (int Raw, bool ButtonStart, ButtonLogModeBehaviour Holds)[]
            {
                (0x00, false, new(false, false, false, true, false, false)), // legacy: byte 217 decides
                (0x00, true, new(true, false, false, false, false, false)),
                (0x01, false, new(false, false, false, false, false, true)),
                (0x02, false, new(true, false, false, false, false, false)),
                (0x0B, false, new(true, true, false, true, false, false)),
                (0x05, false, new(false, false, true, false, false, false)),
                (0x12, false, new(true, false, false, false, true, false)),
            };
            foreach (var (raw, buttonStart, holds) in cases)
            {
                var bytes = c.Bytes;
                bytes[232] = (byte)raw;
                bytes[217] = (byte)(buttonStart ? bytes[217] | 0x20 : bytes[217] & ~0x20);
                using var e = new Configuration(bytes, 10, 1, 1, 25, 48, 8, 1);
                Assert.Null(e.ButtonLogModeBehaviour);
                e.SetEventChannel(true);
                Assert.Equal(holds, e.ButtonLogModeBehaviour);
            }

            Assert.True(Configuration.SoundLevelSupportedByReadback(0x11, 0x11));
            Assert.False(Configuration.SoundLevelSupportedByReadback(0x11, 0x01));
            Assert.Null(Configuration.SoundLevelSupportedByReadback(0x01, 0x11));
            Assert.Throws<ShimmerLibraryException>(() => Configuration.SoundLevelSupportedByReadback(256, 0));

            var mac = c.Bytes;
            var deviceName = $"Shimmer_{mac[228]:X2}{mac[229]:X2}";
            Assert.Equal(deviceName, c.DefaultText("device_name"));
            Assert.Equal("DefaultTrial", c.DefaultText("trial_name"));
            Assert.Throws<ShimmerRefusedException>(() => c.DefaultText("gsr_range"));
            c.SetText("device_name", "");
            Assert.Equal(deviceName, c.GetText("device_name"));

            Assert.False(c.IsBlank);
            var erased = c.Bytes;
            for (var i = 0; i < 6; i++) erased[i] = 0xFF;
            using (var blank = new Configuration(erased, 10, 1, 1, 25, 48, 8, 1))
                Assert.True(blank.IsBlank);
        }

        [Fact]
        public void TheAbi45CodesAreTheHeaders()
        {
            var header = File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));
            int Defined(string name)
            {
                var m = Regex.Match(header, $@"^#define {name} (\d+)", RegexOptions.Multiline);
                Assert.True(m.Success, $"{name} is not defined");
                return int.Parse(m.Groups[1].Value);
            }
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES"), Abi.BoardRecordsPresses);
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT"), Abi.BoardTtlInput);
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING"), Abi.ButtonPressTogglesLogging);
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS"), Abi.ButtonDoublePress);
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES"), Abi.ButtonRecordsPresses);
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING"), Abi.ButtonUndockStartsLogging);
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED"), Abi.ButtonLoggingDisabled);
            Assert.Equal(Defined("SHIMMER_LOGANDSTREAM_BUTTON_DISABLED"), Abi.ButtonDisabled);
        }

        // C ABI 46: a Shimmer3's and Shimmer3R's calibrations apart from a device.

        private static readonly double[] Identity = { 1, 0, 0, 0, 1, 0, 0, 0, 1 };

        private static CalibrationValues Values(double[] offset, double[] sensitivity, double[] alignment) =>
            new CalibrationValues(offset, sensitivity, alignment);

        private static readonly CalibrationValues Kionix =
            Values(new double[] { 2047, 2047, 2047 }, new double[] { 83, 83, 83 }, new double[] { 0, -1, 0, -1, 0, 0, 0, 0, -1 });

        private static void SameValues(CalibrationValues expected, CalibrationValues? actual)
        {
            Assert.NotNull(actual);
            Assert.Equal(expected.Values, actual!.Values);
        }

        [Fact]
        public void TheAbi46CodesAreTheHeaders()
        {
            var header = File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));
            int Defined(string name) => int.Parse(Regex.Match(header, $@"^#define {name} (\d+)", RegexOptions.Multiline).Groups[1].Value);
            Assert.Equal(50, Defined("SHIMMER_HOST_CORE_ABI_VERSION"));
            Assert.Equal((int)Imu.Shimmer3, Defined("SHIMMER_LOGANDSTREAM_IMU_SHIMMER3"));
            Assert.Equal((int)Imu.Shimmer3NewImu, Defined("SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU"));
            Assert.Equal((int)Imu.Shimmer3R, Defined("SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R"));
        }

        [Fact]
        public void ATwoRecordCalibrationDumpGoesRoundUnchanged()
        {
            var record = CalibrationCodecs.Record(Kionix);
            Assert.Equal(new byte[] { 7, 0xFF, 7, 0xFF, 7, 0xFF, 0, 83, 0, 83, 0, 83, 0, 0x9C, 0, 0x9C, 0, 0, 0, 0, 0x9C }, record);
            var version = new CalibrationDumpVersion(10, 3, 1, 0, 22);
            var records = new[]
            {
                new CalibrationDumpRecord(0x0100, 0, new byte[8], record),
                new CalibrationDumpRecord(0x0200, 2, new byte[] { 1, 2, 3, 4, 5, 6, 7, 8 }, record),
            };
            var dump = CalibrationCodecs.DumpBytes(version, records);
            var parsed = CalibrationCodecs.ParseDump(dump);
            Assert.Equal(dump.Length - 2, parsed.StatedLength);
            Assert.Equal(version, parsed.Version);
            Assert.Equal(records, parsed.Records);
            Assert.Equal(dump, CalibrationCodecs.DumpBytes(parsed.Version, parsed.Records));
            SameValues(Kionix, CalibrationCodecs.ParseRecord(parsed.Records[1].Data));
        }

        [Fact]
        public void AnAllZeroDumpHoldsNoRecordsAndARecordCutShortIsDropped()
        {
            Assert.Empty(CalibrationCodecs.ParseDump(new byte[64]).Records);
            var one = CalibrationCodecs.DumpBytes(new CalibrationDumpVersion(3, 2, 0, 11, 5),
                new[] { new CalibrationDumpRecord(1, 0, new byte[8], CalibrationCodecs.Record(Kionix)) });
            var cut = CalibrationCodecs.ParseDump(one.Take(one.Length - 5).ToArray());
            Assert.Empty(cut.Records);
            Assert.Equal(3, cut.Version.HardwareVersion);
        }

        [Fact]
        public void WhatACalibrationDumpCannotHoldIsRefused()
        {
            var version = new CalibrationDumpVersion(10, 3, 1, 0, 22);
            Assert.Throws<ArgumentException>(() => CalibrationCodecs.DumpBytes(version, new[] { new CalibrationDumpRecord(37, 0, new byte[7], new byte[21]) }));
            Assert.Throws<ArgumentException>(() => CalibrationCodecs.DumpBytes(version, new[] { new CalibrationDumpRecord(37, 0, new byte[8], new byte[256]) }));
            Assert.Throws<ArgumentException>(() => CalibrationCodecs.DumpBytes(new CalibrationDumpVersion(10, 3, 1, 256, 0), Array.Empty<CalibrationDumpRecord>()));
        }

        [Fact]
        public void ACalibrationRecordReadsBigEndianWithTheAlignmentInHundredths()
        {
            var record = new byte[] { 0x00, 0x64, 0x00, 0xC8, 0xFF, 0xCE, 0x03, 0xE8, 0x03, 0xE8, 0x03, 0xE8, 100, 0, 0, 0, 100, 0, 0, 0, 100 };
            SameValues(Values(new double[] { 100, 200, -50 }, new double[] { 1000, 1000, 1000 }, Identity), CalibrationCodecs.ParseRecord(record));
            var gyro = new byte[] { 0, 0, 0, 0, 0, 0, 0x33, 0x2C, 0x33, 0x2C, 0x33, 0x2C, 100, 0, 0, 0, 100, 0, 0, 0, 100 };
            Assert.Equal(new double[] { 131, 131, 131 }, CalibrationCodecs.ParseRecord(gyro, 100)!.Sensitivity);
            Assert.Null(CalibrationCodecs.ParseRecord(Enumerable.Repeat((byte)0xFF, 21).ToArray()));
            Assert.Null(CalibrationCodecs.ParseRecord(new byte[21]));
            Assert.Null(CalibrationCodecs.ParseRecord(Enumerable.Repeat((byte)0x11, 20).ToArray()));
            Assert.Null(CalibrationCodecs.ParseRecord(record, 0));
        }

        [Fact]
        public void ACalibrationRecordWrittenTruncatesOffsetsAndKeepsAGyrosHundredths()
        {
            var v = Values(new double[] { 2047, -5, 100 }, new double[] { 83, 84, 85 }, new double[] { 0, -1, 0, -1, 0, 0, 0, 0, -1 });
            SameValues(v, CalibrationCodecs.ParseRecord(CalibrationCodecs.Record(v)));
            var truncated = CalibrationCodecs.Record(Values(new[] { 2.9, -2.9, 100.4 }, new double[] { 1, 1, 1 }, Identity));
            Assert.Equal(new double[] { 2, -2, 100 }, CalibrationCodecs.ParseRecord(truncated)!.Offset);
            var scaled = CalibrationCodecs.Record(Values(new double[3], new[] { 131, 65.5, 32.8 }, Identity), 100);
            Assert.Equal(new[] { 131, 65.5, 32.8 }, CalibrationCodecs.ParseRecord(scaled, 100)!.Sensitivity);
            Assert.Throws<ArgumentException>(() => CalibrationCodecs.Record(Kionix, 0));
        }

        private static double Sensitivity(Imu imu, int sensorId, int range) => CalibrationCodecs.Default(imu, sensorId, range)!.Values.Sensitivity[0];

        [Fact]
        public void EachSensorsDefaultCalibrationByImuSensorAndRange()
        {
            Assert.Equal(new double[] { 1631, 815, 408, 135 }, Enumerable.Range(0, 4).Select(r => Sensitivity(Imu.Shimmer3, 31, r)));
            Assert.Equal(new double[] { 1671, 836, 418, 209 }, new[] { 0, 2, 3, 1 }.Select(r => Sensitivity(Imu.Shimmer3NewImu, 31, r)));
            Assert.Equal(1672, Sensitivity(Imu.Shimmer3R, 37, 0));
            Assert.Equal(7, Sensitivity(Imu.Shimmer3R, 38, 5));
            var gyro = CalibrationCodecs.Defaults(Imu.Shimmer3R, 38)!;
            Assert.Equal(("deg/s", 100, 0), (gyro.Unit, gyro.SensitivityScale, gyro.DefaultRange));
            Assert.Equal(new[] { 0, 1, 2, 3, 4, 5 }, gyro.Ranges);
            Assert.Equal(new double[] { 6842, 3421, 2281, 1711 }, Enumerable.Range(0, 4).Select(r => Sensitivity(Imu.Shimmer3R, 41, r)));
            Assert.Equal(new double[] { 10, 10, 10 }, CalibrationCodecs.Default(Imu.Shimmer3R, 40, 0)!.Values.Offset);
            Assert.Equal("m/(s^2)", CalibrationCodecs.Default(Imu.Shimmer3R, 39, 0)!.Unit);
        }

        [Fact]
        public void AShimmer3sLsm303dlhcMagFallsBackToRange1AndASensorTheImuLacksHasNoDefaults()
        {
            var mag = CalibrationCodecs.Default(Imu.Shimmer3, 32, 0)!;
            Assert.Equal(1, mag.Range);
            Assert.Equal(new double[] { 1100, 1100, 980 }, mag.Values.Sensitivity);
            Assert.Equal("local_flux", mag.Unit);
            Assert.Equal(1, CalibrationCodecs.Defaults(Imu.Shimmer3, 32)!.DefaultRange);
            Assert.Null(CalibrationCodecs.Default(Imu.Shimmer3, 40, 0));
            Assert.Null(CalibrationCodecs.Defaults(Imu.Shimmer3, 41));
        }

        [Fact]
        public void TheModesThatRecordSpeechAreTold()
        {
            // Modes 2 and 3 keep raw audio, whatever else the byte holds.
            for (var value = 0; value <= 255; value++)
                Assert.Equal((value & 3) >= 2, Configuration.AudioModeRecordsSpeech(value));
            Assert.Throws<ShimmerLibraryException>(() => Configuration.AudioModeRecordsSpeech(256));
            Assert.Throws<ShimmerLibraryException>(() => Configuration.AudioModeRecordsSpeech(-1));
        }

        [Fact]
        public void TheButtonModeCallsRefuseWhatTheyCannotTake()
        {
            foreach (var raw in new long[] { 256, -1 })
            {
                Assert.Throws<ShimmerLibraryException>(() => Configuration.SplitButtonMode(raw));
                Assert.Throws<ShimmerLibraryException>(() => Configuration.WithPressRecording(raw, false));
            }
            foreach (var logging in new[] { (ButtonLogging)(-1), (ButtonLogging)4 })
            {
                Assert.Throws<ShimmerLibraryException>(() => Configuration.JoinButtonMode(false, logging));
                Assert.Throws<ShimmerLibraryException>(() => Configuration.CanRecordPressesWith(logging));
            }
            // Presses are recorded only with no press or a double press: a single press has no mode for it.
            Assert.Null(Configuration.JoinButtonMode(true, ButtonLogging.SinglePress));
            Assert.Equal(ButtonMode.DoubleRecorded, Configuration.JoinButtonMode(true, ButtonLogging.DoublePress));
            Assert.Equal(new ButtonModeParts(true, ButtonLogging.DoublePress), Configuration.SplitButtonMode((long)ButtonMode.DoubleRecorded));
            Assert.Equal(
                new[] { ButtonLogging.AsBefore, ButtonLogging.None, ButtonLogging.SinglePress, ButtonLogging.DoublePress },
                Configuration.ButtonLoggingOptions().Select(o => o.Logging));
        }

        [Fact]
        public void AVerisenseSessionsOperationsRefuseWhatTheyCannotTakeAndFailItOutOfPlace()
        {
            using var s = new VerisenseSession();
            Assert.Throws<ArgumentNullException>(() => s.WriteCalibration(null!, 0));
            foreach (var (command, arg0, arg1) in new[]
            {
                (VerisenseDebugCommand.LedTest, 256, 0),
                (VerisenseDebugCommand.LedTest, -1, 0),
                (VerisenseDebugCommand.IcPowerConsumptionTest, 65536, 0),
                (VerisenseDebugCommand.IcPowerConsumptionTest, 0, 65536),
                // The PPG LED test is a call of its own; the transfer loop, a request alone.
                ((VerisenseDebugCommand)0x0E, 1, 0),
                ((VerisenseDebugCommand)0x0B, 0, 0),
                ((VerisenseDebugCommand)(0x100 | (int)VerisenseDebugCommand.SystemReset), 0, 0),
            })
                Assert.Throws<ShimmerLibraryException>(() => s.DebugCommand(command, arg0, arg1, 0));
            foreach (var (major, minor, hardwareInternal, suite) in new[] { (256, 9, 0, 0), (68, 256, 0, 0), (68, 9, 65536, 0), (68, 9, 0, 256), (-1, 9, 0, 0) })
                Assert.Throws<ShimmerLibraryException>(() => s.RunFactoryTestReport(major, minor, hardwareInternal, suite, 0));
            Assert.Throws<ArgumentOutOfRangeException>(() => s.RunFactoryTestReport(68, 9, 0, 0, -1, 0));
            // Nothing happened: the session is as it was made.
            Assert.Equal(State.Disconnected, s.State);
            Assert.Null(s.NextDeadline);
            // Before the bootstrap, an operation is out of place: the session fails.
            var output = s.ReadCalibration(0);
            Assert.Equal(VerisenseEventKind.Error, output.Events[0].Kind);
            Assert.Equal(VerisenseCause.Refused, output.Events[0].Cause);
            Assert.Equal(State.Failed, s.State);
            Assert.Equal(4, VerisenseSession.PayloadCrcCheckMost);
            Assert.Equal(120000L, VerisenseSession.ReportQuietMs);
            Assert.Equal(1000L, VerisenseSession.ReportQuietMinMs);
            Assert.Equal("led_test", VerisenseDebugCommand.LedTest.Name());
            Assert.Equal("ppg-comms", PpgLedTestFailure.PpgComms.Name());
        }

        [Fact]
        public void AHostsVerisenseUtilitiesRefuseWhatTheyCannotTake()
        {
            // A null string is the binding's to refuse; a number out of its field's range, the library's.
            Assert.Throws<ArgumentNullException>(() => VerisenseUtilities.PairingPin(null!));
            Assert.Throws<ArgumentNullException>(() => VerisenseUtilities.DefaultPasskeyForId(null!));
            Assert.Throws<ArgumentNullException>(() => VerisenseUtilities.NextAvailableDuplicateFileName("a.csv", null!));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseUtilities.UploadBinaryFileName(0, 65536));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseUtilities.UploadBinaryFileName(0, -1));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseUtilities.CalibrationFileName(0, 65536));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseUtilities.FirmwareVersionText(256, 0, 0));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseUtilities.FirmwareVersionText(0, 0, 65536));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseUtilities.ChargerStatusText(68, 9, 0, 256));
            Assert.Throws<ShimmerLibraryException>(() => VerisenseUtilities.ChargerStatusText(68, 9, 65536, 2));
            // Neither is a refusal: a refusal is the library's reason.
            Assert.IsNotType<ShimmerRefusedException>(Record.Exception(() => VerisenseUtilities.FirmwareVersionText(256, 0, 0)));
            var refused = Assert.Throws<ShimmerRefusedException>(() => VerisenseUtilities.PairingPin(""));
            Assert.Contains("not a Verisense ID", refused.Message);
            Assert.Equal("175169", VerisenseUtilities.PairingPin("2107150342A9"));
            // The names already there: none, and one that holds a NUL.
            Assert.Equal("a.csv", VerisenseUtilities.NextAvailableDuplicateFileName("a.csv", Array.Empty<string>()));
            Assert.Equal("a (2).csv", VerisenseUtilities.NextAvailableDuplicateFileName("a.csv", new[] { "a.csv" }));
            Assert.Throws<ArgumentException>(() => VerisenseUtilities.NextAvailableDuplicateFileName("a.csv", new[] { "a\0.csv" }));
            Assert.Equal(
                new[] { "TRIAL1", "P001", "2107150342A9", VerisenseUtilities.BinaryFiles },
                VerisenseUtilities.SensorFolderSegments(" TRIAL1 ", "P001", "2107150342A9").Append(VerisenseUtilities.BinaryFiles));
            Assert.Null(VerisenseUtilities.ParseAdvertisedName("no-tokens"));
            Assert.Equal(new VerisenseAdvertisedName("My-Trial", "00", "21071503ABCD"), VerisenseUtilities.ParseAdvertisedName("My-Trial-00-21071503ABCD"));
        }

        [Fact]
        public void AHostPairsTheFilesWrittenBesideADataFile()
        {
            Assert.Equal(
                new[] { (0, "events", ""), (1, "audio", ".WAV .AFP") },
                SdCompanionKind.All.Select(k => (k.Index, k.Name, string.Join(" ", k.Extensions))));
            using var p = new LogAndStreamProtocol();
            Assert.Equal("events/T_1/S-000/001", p.SdCompanionPath("data/T_1/S-000/001", 0));
            Assert.Equal("audio/T_1/S-000/001.WAV", p.SdCompanionPath("data/T_1/S-000/001", 1, 0));
            Assert.Equal("audio/T_1/S-000/001.AFP", p.SdCompanionPath("data/T_1/S-000/001", 1, 1));
            Assert.Equal("audio/T_1/S-000", p.SdCompanionPath("data/T_1/S-000", 1));
            // An extension the kind has not, a kind there is not, a path outside data.
            Assert.Null(p.SdCompanionPath("data/T_1/S-000/001", 0, 0));
            Assert.Null(p.SdCompanionPath("data/T_1/S-000/001", 1, 2));
            Assert.Null(p.SdCompanionPath("data/T_1/S-000/001", 1, -2));
            Assert.Null(p.SdCompanionPath("data/T_1/S-000/001", 2));
            Assert.Null(p.SdCompanionPath("data/T_1/S-000/001", -1));
            Assert.Null(p.SdCompanionPath("events/T_1/S-000/001", 0));

            Assert.Equal("data/T_1/S-000/001", p.SdDataPathForCompanion("events/T_1/S-000/001"));
            Assert.Equal("data/T_1/S-000/001", p.SdDataPathForCompanion("audio/T_1/S-000/001.AFP"));
            Assert.Equal("data/T_1/S-000", p.SdDataPathForCompanion("audio/T_1/S-000"));
            Assert.Null(p.SdDataPathForCompanion("data/T_1/S-000/001"));
            Assert.Null(p.SdDataPathForCompanion("audiox/T_1"));
        }

        [Fact]
        public void AnSdHeadersButtonLogModeAndAudioModeAreReadFromAFileAndFromASession()
        {
            foreach (var (name, shimmer3r) in new[] { ("shimmer3r_bmp390_gsr.bin", true), ("shimmer3_gsr_ppg.bin", false) })
            {
                var bytes = File.ReadAllBytes(Sd(name));
                // Byte 226 only from a Shimmer3R.
                int? audio = shimmer3r ? bytes[226] : null;
                using var f = new SdDataFile();
                using var s = new SdSession();
                Assert.Equal(((int?)null, (int?)null), (f.ButtonLogMode, f.AudioMode));
                Assert.Equal(((int?)null, (int?)null), (s.ButtonLogMode, s.AudioMode));
                f.Receive(bytes);
                s.StartFile("000");
                s.Receive(bytes);
                Assert.Equal(((int?)bytes[225], audio), (f.ButtonLogMode, f.AudioMode));
                Assert.Equal(((int?)bytes[225], audio), (s.ButtonLogMode, s.AudioMode));
            }
        }

        [Fact]
        public void AnSdHeadersCalibrationWarningIsReadByKeyAndThereIsNoneBeforeTheHeader()
        {
            // A Shimmer3 file whose header holds the pre-2025 low-noise accel default.
            using var f = new SdDataFile();
            Assert.Empty(f.CalibrationWarnings);
            foreach (var call in File.ReadLines(Trace("sd_calibration_warning_stale_ln_accel_default")).Select(l => l.Split('\t')))
                if (call[0] == "call" && call[1] == "receive") f.Receive(TraceReplayTests.FromHex(call[2]));
            var warning = Assert.Single(f.CalibrationWarnings);
            Assert.Equal(CalibrationWarning.StaleLowNoiseAccelDefault, warning.Key);
            Assert.Contains("17 %", warning.Message);
            Assert.Equal(warning.Message, warning.ToString());
            // Found afresh, the same each time.
            Assert.Equal(warning, Assert.Single(f.CalibrationWarnings));

            // A Shimmer3R's header: nothing to tell.
            using var r = new SdDataFile();
            r.Receive(File.ReadAllBytes(Sd("shimmer3r_bmp390_gsr.bin")));
            Assert.Empty(r.CalibrationWarnings);
        }

        [Fact]
        public void TheFilesBesideADataFileAreReadByKeyAndRefuseWhatTheyCannotRead()
        {
            // An event file of a header and one record, its last.
            var file = new byte[64 + 16];
            new byte[] { (byte)'S', (byte)'E', (byte)'V', (byte)'T', 0x01, 0x40, 0x10, 0x0A }.CopyTo(file, 0);
            file[64] = 3;
            file[65] = 0x80;
            file[76] = 0xFF;
            var events = FileRecords.ParseEventFile(file);
            Assert.Equal((1.0, 64.0, 16.0, 10.0),
                (events.Header.Number("version"), events.Header.Number("header_length"), events.Header.Number("record_length"), events.Header.Number("hardware_version")));
            Assert.Equal((0.0, 1.0), (events.Header.Number("trailing_bytes"), events.Header.Number("complete")));
            var record = Assert.Single(events.Records);
            Assert.Equal(new[] { "kind", "flags", "seq", "ticks", "channel", "state", "dropped", "describe" }, record.Keys);
            Assert.Equal((3.0, 128.0, 255.0, "End of file"), (record.Number("kind"), record.Number("flags"), record.Number("channel"), record.Text("describe")));
            Assert.Throws<InvalidCastException>(() => record.Text("kind"));
            Assert.Throws<KeyNotFoundException>(() => record.Number("no_such_field"));

            // An audio WAV cut short has its sample count only where the host gives the file's length.
            var wav = File.ReadLines(Trace("file_records_audio_wav_headers"))
                .Select(l => l.Split('\t'))
                .First(f => f[0] == "call" && f[2] == "2513");
            var header = Convert.FromHexString(wav[3]);
            var alone = FileRecords.ParseAudioWavHeader(header);
            Assert.Empty(alone.Records);
            Assert.Equal((0.0, "CF9B9E3615BC"), (alone.Header.Number("closed"), alone.Header.Text("mac")));
            Assert.False(alone.Header.ContainsKey("samples"));
            Assert.Equal(1000.0, FileRecords.ParseAudioWavHeader(header, 2513).Header.Number("samples"));

            // A fingerprint file's records are its chunks, each followed by its landmarks.
            var fingerprint = File.ReadLines(Trace("file_records_audio_fingerprint_files"))
                .Select(l => l.Split('\t'))
                .First(f => f[0] == "call");
            var landmarks = FileRecords.ParseAudioFingerprintFile(Convert.FromHexString(fingerprint[2]));
            Assert.Equal((2.0, 3.0), (landmarks.Header.Number("chunks"), landmarks.Header.Number("records")));
            Assert.Equal(new[] { "CHUNK", "LANDMARK", "LANDMARK", "CHUNK", "LANDMARK" }, landmarks.Records.Select(r => r.Text("kind")));

            // A file that does not read says why, in the library's words.
            Assert.Equal("too short to be an event file",
                Assert.Throws<ShimmerRefusedException>(() => FileRecords.ParseEventFile(Array.Empty<byte>())).Message);
            Assert.Equal("an audio WAV's header is 512 bytes; got 0",
                Assert.Throws<ShimmerRefusedException>(() => FileRecords.ParseAudioWavHeader(Array.Empty<byte>())).Message);
            Assert.Equal("too short to be a fingerprint file",
                Assert.Throws<ShimmerRefusedException>(() => FileRecords.ParseAudioFingerprintFile(Array.Empty<byte>())).Message);
            Assert.Throws<ArgumentNullException>(() => FileRecords.ParseEventFile(null!));
            Assert.Throws<ArgumentNullException>(() => FileRecords.ParseAudioWavHeader(null!));
            Assert.Throws<ArgumentNullException>(() => FileRecords.ParseAudioFingerprintFile(null!));
            Assert.Throws<ArgumentOutOfRangeException>(() => FileRecords.ParseAudioWavHeader(header, -1));
        }
    }
}
