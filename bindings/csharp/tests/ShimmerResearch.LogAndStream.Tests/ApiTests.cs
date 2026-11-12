// The C# binding as a host uses it, beyond what the traces replay: its lifecycle, its exceptions,
// the configuration editor on the configuration the config_bytes_unchanged trace's handshake leaves
// (a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off), a whole SD recording, and a
// docked device's configuration as the dock_connect_shimmer3r trace's dock reads it.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using ShimmerResearch.LogAndStream;
using ShimmerResearch.LogAndStream.Interop;
using Xunit;

namespace ShimmerResearch.LogAndStream.Tests
{
    public class ApiTests
    {
        private static string Trace(string name) => Path.Combine(TraceReplayTests.Root, "conformance", "traces", name + ".trace");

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
            Assert.Null(p.EditConfiguration());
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
        public void ABaseRefusesWhatItsCommandsCannotCarry()
        {
            using var b = new SmartDockProtocol();
            Assert.Null(b.BaseVersion);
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
        public void EachBaseCodeIsReadAsTheNameItStandsFor()
        {
            // The traces compare the codes as the binding writes them back; here each is read by name.
            static byte[] Ascii(string text) => System.Text.Encoding.ASCII.GetBytes(text);
            using var b = new SmartDockProtocol();
            b.Connect(1000, 0);
            b.Receive(Ascii("V,2,3,0,5,0\r\n"), 1000, 0);
            var connected = b.Receive(Ascii("Q,110100\r\n"), 1000, 0);
            Assert.Equal(new[] { true, true, false, true, false, false }, connected.Events.First(e => e.Type == EventType.Occupancy).Occupancy);
            Assert.Equal(new BaseVersion(BaseVersion.Base6, 3, 0, 5, 0), b.BaseVersion);
            Assert.Equal("SDC,04$", System.Text.Encoding.ASCII.GetString(b.SelectSlot(4, SlotAccess.WithSdCard, 1000, 0).Writes[0]));
            b.Receive(Ascii("C,04\r\n"), 1000, 0);
            var settled = b.Tick(7000, 0);
            Assert.Equal(new ActiveSlot(4, SlotAccess.WithSdCard), settled.Events.First(e => e.Type == EventType.ActiveSlot).ActiveSlot);
            Assert.Equal(new BaseResult(BaseRequest.SelectSlot, BaseOutcome.Complete, "slot 4 with its SD card routed, settled 6000 ms; the Shimmer's UART is its Shimmer's"),
                settled.Events.First(e => e.Type == EventType.BaseResult).Base);
            b.ReadOccupancy(7000, 0);
            var refused = b.Receive(Ascii("E\r\n"), 7000, 0).Events.Single().Base!;
            Assert.Equal((BaseRequest.ReadOccupancy, BaseOutcome.Refused), (refused.Request, refused.Outcome));
            b.ReadActiveSlot(7000, 0);
            var unanswered = b.Tick(8000, 0).Events.Single().Base!;
            Assert.Equal((BaseRequest.ReadActiveSlot, BaseOutcome.Unanswered), (unanswered.Request, unanswered.Outcome));
            b.DisconnectAllSlots(8000, 0);
            var other = b.Receive(Ascii("P,05\r\n"), 8000, 0).Events;
            Assert.Equal(new ActiveSlot(5, SlotAccess.WithoutSdCard), other.First(e => e.Type == EventType.ActiveSlot).ActiveSlot);
            Assert.Equal((BaseRequest.DisconnectAllSlots, BaseOutcome.OtherSlot), (other.Last().Base!.Request, other.Last().Base!.Outcome));
            b.ReadOccupancy(8000, 0);
            Assert.Equal(BaseOutcome.MalformedReply, b.Receive(Ascii("Q,1101\r\n"), 8000, 0).Events.Single().Base!.Outcome);
            b.ReadOccupancy(8000, 0);
            Assert.Equal(BaseOutcome.Unfinished, b.LinkLost("unplugged", 8000, 0).Events.First().Base!.Outcome);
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
        public void StreamingAndLoggingTogetherFailTheProtocolOutOfPlace()
        {
            using var p = new LogAndStreamProtocol();
            p.Connect(1000, 2000);
            var output = p.StartStreamingAndLogging(1010, 2010);
            Assert.Contains(output.Events, e => e.Type == EventType.Error && e.Message == "start_streaming_and_logging() called in state Connecting");
            using var q = new LogAndStreamProtocol();
            q.Connect(1000, 2000);
            output = q.StopStreamingAndLogging(1010, 2010);
            Assert.Contains(output.Events, e => e.Type == EventType.Error && e.Message == "stop_streaming_and_logging() called in state Connecting");
        }
    

        // --- ABI 21 ------------------------------------------------------------------------------

        [Fact]
        public void TheLastSmallCommandsFailTheProtocolBeforeTheHandshake()
        {
            var calls = new (string Name, Func<LogAndStreamProtocol, Output> Run)[]
            {
                ("set_crc_mode", p => p.SetCrcMode(0, 1010, 2010)),
                ("update_calibration_dump", p => p.UpdateCalibrationDump(1010, 2010)),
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
                Assert.Contains(output.Events, e => e.Type == EventType.Error && e.Message == $"{name}() called in state Connecting");
                Assert.Equal(State.Failed, p.State);
            }
            using var q = new LogAndStreamProtocol();
            Assert.Throws<ShimmerLibraryException>(() => q.SetCrcMode(256, 1000, 0));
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
    }
}
