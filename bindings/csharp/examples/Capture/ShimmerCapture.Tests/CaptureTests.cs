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
            using var sensor = RecordedSensor.ForCapture(Target.TracesDirectory);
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
            // The recorded unit as it was recorded, on v1.01.016: refused before anything is sent.
            var old = new Device(Target.Recorded);
            await old.ConnectAsync(new RecordedSensor(new[] { File.ReadAllText(Path.Combine(Target.TracesDirectory, "shimmer3r_session.trace")) }));
            await Assert.ThrowsAsync<ShimmerSessionException>(() => old.UpdateModuleAsync(image));
            Assert.Equal("the module update needs LogAndStream v1.01.022 or later on the sensor", old.ModuleUpdateBlocked());
            await old.DisconnectAsync();

            // On v1.01.022: while it runs, a stream is refused; a cancel before VERIFY ends it, and the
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
            foreach (var name in RecordedSensor.CaptureTraces)
                Assert.Equal(File.ReadAllBytes(Path.Combine(Repository, "conformance", "traces", name + ".trace")),
                    File.ReadAllBytes(Path.Combine(Target.TracesDirectory, name + ".trace")));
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
                ("PPG_A13", PlotPanel.Ppg), ("PPG1_A13", PlotPanel.Ppg), ("Batt_Percentage", PlotPanel.Other), ("Timestamp", null),
                ("System_Timestamp_Plot", null), ("Packet_Reception_Rate_Trial", null),
            };
            foreach (var (name, panel) in cases) Assert.True(Plot.PanelFor(name) == panel, name);
        }
    }
}
