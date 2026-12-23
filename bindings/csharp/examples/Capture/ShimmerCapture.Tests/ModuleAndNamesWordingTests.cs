// What Shimmer Capture says of the Bluetooth module's label, the platform that wrote a name record,
// a module image chosen and a module that may not be updated (bindings/CAPTURE.md; Text, in
// Figures.cs), with the library's own answers from the recorded sensor.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerCapture;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerCapture.Tests
{
    public class ModuleAndNamesWordingTests
    {
        private const string Recorded = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1";

        /// <summary>
        /// A conformance trace's calls made on a protocol, up to its first <paramref name="until"/> call:
        /// the connect, what the sensor sent, the ticks, and the names read.
        /// </summary>
        private static void Replay(LogAndStreamProtocol p, string trace, string until)
        {
            foreach (var line in File.ReadLines(CheckTests.ConformanceTrace(trace)))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                if (call[1] == until) return;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                switch (call[1])
                {
                    case "connect": p.Connect(m, w); break;
                    case "receive": p.Receive(Convert.FromHexString(call[4]), m, w); break;
                    case "tick": p.Tick(m, w); break;
                    case "readnames": p.ReadNames(m, w); break;
                    default: throw new InvalidOperationException($"{trace}: a {call[1]} call is not replayed");
                }
            }
        }

        [Fact]
        public void TheModuleIsShownByTheLibrarysLabelAndLoggedWithItsOwnTextAfterIt()
        {
            // The module's own text as the docked sensor gave it, and the library's label for it: the
            // same from the dock protocol and the LogAndStream protocol.
            var text = File.ReadLines(CheckTests.ConformanceTrace("dock_capture_view"))
                .Single(l => l.StartsWith("event\tdockresult\t", StringComparison.Ordinal) && l.Contains("CYW20820")).Split('\t').Last();
            using var dock = new DockProtocol();
            using var protocol = new LogAndStreamProtocol();
            var label = dock.BluetoothModuleLabel(text);
            Assert.Equal(label, protocol.BluetoothModuleLabel(text));
            Assert.Equal("IF820 v1.4.18.18", Text.BluetoothModuleShown(label));
            Assert.Equal("Bluetooth module: IF820 v1.4.18.18 (CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50)",
                Text.BluetoothModuleLogLine(label, text));
        }

        [Fact]
        public void AModuleThatGaveNoTextIsNotReportedAndATextNoRuleKnowsIsLoggedOnce()
        {
            Assert.Equal("not reported", Text.BluetoothModuleShown(null));
            Assert.Equal("Bluetooth module: not reported", Text.BluetoothModuleLogLine(null, ""));
            Assert.Equal("Bluetooth module: not reported", Text.BluetoothModuleLogLine(null, "\0\0"));
            Assert.Equal("Bluetooth module: Some module 2", Text.BluetoothModuleLogLine("Some module 2", " Some module 2 "));
        }

        [Fact]
        public async Task ADeviceKeepsTheModulesLabelWithItsOwnTextAndLogsBoth()
        {
            var device = new Device(Target.Recorded);
            var log = new List<string>();
            device.Log += e => { lock (log) log.Add(e.Message); };
            await device.ConnectAsync();
            Assert.Null(device.Figures().BluetoothModuleLabel);
            Assert.True(await device.ReadBluetoothModuleAsync());
            var f = device.Figures();
            Assert.Equal("IF820 v1.4.16.16", f.BluetoothModuleLabel);
            Assert.Equal(Recorded, f.BluetoothModule);
            lock (log) Assert.Contains($"Bluetooth module: IF820 v1.4.16.16 ({Recorded})", log);
            await device.DisconnectAsync();
        }

        [Fact]
        public void ThePlatformThatWroteANameRecordInTheViewsWords()
        {
            Assert.Null(Text.NamePlatformName(null));
            Assert.Equal("unknown", Text.NamePlatformName(NamePlatform.Unknown));
            Assert.Equal("Shimmer3", Text.NamePlatformName(NamePlatform.Shimmer3));
            Assert.Equal("Shimmer3R", Text.NamePlatformName(NamePlatform.Shimmer3R));
            Assert.Equal("Shimmer4 SDK", Text.NamePlatformName(NamePlatform.Shimmer4Sdk));
            using (var before = new LogAndStreamProtocol())
            {
                Replay(before, "names_view", "readnames");
                Assert.Null(Text.NamePlatformName(before.NamesPlatform));
            }
            using var p = new LogAndStreamProtocol();
            Replay(p, "names_view", "writenames");
            Assert.NotNull(p.NameRecord);
            Assert.Equal("Shimmer3R", Text.NamePlatformName(p.NamesPlatform));
        }

        [Fact]
        public async Task TheNamesViewSaysWhichPlatformWroteTheRecordOnceItIsRead()
        {
            var device = new Device(Target.Recorded);
            await device.ConnectAsync();
            var names = new NamesCard(device);
            Assert.Null(names.WrittenBy);
            Assert.Null(await names.ReadAsync());
            Assert.Equal("Written by: Shimmer3R", names.WrittenBy);
            await device.DisconnectAsync();
        }

        [Fact]
        public void AModuleImageChosenIsNamedWithItsSizeAndItsCrc32InEightHexDigits()
        {
            var image = Enumerable.Range(0, 1300).Select(i => (byte)((i * 7 + 3) & 255)).ToArray();
            Assert.Equal("if820.bin, 1.3 KB, CRC-32 5d8caf24", Text.ModuleImageLine("if820.bin", image.Length, If820Update.Crc32(image)));
            Assert.Equal("empty.bin, 0 B, CRC-32 00000000", Text.ModuleImageLine("empty.bin", 0, If820Update.Crc32(Array.Empty<byte>())));
            Assert.Equal("x, 9 B, CRC-32 cbf43926", Text.ModuleImageLine("x", 9, 0xCBF43926));

            // As the module's view holds it: read from its file, by the file's name, the bytes kept to send.
            var folder = Path.Combine(Path.GetTempPath(), "capture-" + Guid.NewGuid());
            Directory.CreateDirectory(folder);
            try
            {
                var path = Path.Combine(folder, "if820.bin");
                File.WriteAllBytes(path, image);
                var chosen = ModuleImage.Read(path);
                Assert.Equal("if820.bin, 1.3 KB, CRC-32 5d8caf24", chosen.Line);
                Assert.Equal(0x5D8CAF24u, chosen.Crc32);
                Assert.Equal(image, chosen.Bytes);
            }
            finally
            {
                Directory.Delete(folder, true);
            }
        }

        [Fact]
        public void ARefusalAFirmwareUpdateWouldMendSaysSoAndTheOthersStandAsTheLibraryGivesThem()
        {
            // The sensor as it was recorded, on LogAndStream v1.01.016.
            using (var p = new LogAndStreamProtocol())
            {
                Replay(p, "shimmer3r_session", "start");
                Assert.Equal(Unsupported.FirmwareTooOld, p.If820UnsupportedReason);
                Assert.Equal("the module update needs LogAndStream v1.01.022 or later on the sensor: update the firmware first",
                    Text.ModuleRefusalLine(p.If820Unsupported ?? "", p.If820UnsupportedReason));
            }
            Assert.Equal("some firmware: update the firmware first", Text.ModuleRefusalLine("some firmware", Unsupported.NotLogAndStream));
            Assert.Equal("the module update is for a Shimmer3R only", Text.ModuleRefusalLine("the module update is for a Shimmer3R only", Unsupported.NotShimmer3R));
            Assert.Equal("not known yet", Text.ModuleRefusalLine("not known yet", Unsupported.Unknown));
            Assert.Equal("no build named", Text.ModuleRefusalLine("no build named", Unsupported.BuildNotReported));
        }
    }
}
