// C ABI 53: a Verisense session's operations for production and service, as a host uses them: their
// codes and names, a production configuration built, a hardware test's result, an algorithm hub's
// firmware sent, and what each refuses. Every operation is replayed by TraceReplayTests.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.Verisense;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class Abi53Tests
    {
        /// <summary>The hub firmware trace's calls, each in its fields: the unit an SR68-10 on firmware v2.02.001.</summary>
        private static List<string[]> HubCalls() =>
            File.ReadLines(TraceReplayTests.TracePath("verisense_session_hub_firmware"))
                .Select(line => line.Split('\t')).Where(f => f[0] == "call").ToList();

        /// <summary>A session through its bootstrap, READY, with the hub firmware trace's unit.</summary>
        private static VerisenseSession Ready()
        {
            var s = new VerisenseSession();
            s.Connect(1000);
            foreach (var call in HubCalls().Skip(1).Take(2)) s.Receive(TraceReplayTests.FromHex(call[3]), long.Parse(call[2]));
            Assert.Equal(State.Ready, s.State);
            return s;
        }

        [Fact]
        public void TheOperationsCodesAndNamesAreTheLibrarys()
        {
            Assert.Equal(53u, Abi.Version);
            Assert.Equal(Abi.Version, Library.AbiVersion);
            var header = File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));
            var defined = Regex.Matches(header, @"^#define SHIMMER_(\w+) (0x[0-9A-F]+|\d+)\b", RegexOptions.Multiline)
                .ToDictionary(m => m.Groups[1].Value, m => m.Groups[2].Value.StartsWith("0x", StringComparison.Ordinal)
                    ? int.Parse(m.Groups[2].Value.Substring(2), NumberStyles.HexNumber) : int.Parse(m.Groups[2].Value));
            // Every one of a kind the header has, by the library's name, and no other.
            void Same(string prefix, IEnumerable<(string Name, int Code)> binding) =>
                Assert.Equal(
                    defined.Where(d => d.Key.StartsWith(prefix, StringComparison.Ordinal)).Select(d => (d.Key.Substring(prefix.Length).ToLowerInvariant(), d.Value)).OrderBy(d => d.Value),
                    binding.OrderBy(b => b.Code));
            Same("VERISENSE_OPERATION_", Enum.GetValues<VerisenseOperation>().Select(o => (o.Name(), (int)o)));
            Same("VERISENSE_HARDWARE_TEST_", Enum.GetValues<VerisenseHardwareTest>().Select(t => (t.Name(), (int)t)));
            Same("VERISENSE_DEBUG_", Enum.GetValues<VerisenseDebugCommand>().Select(c => (c.Name(), (int)c)));
            Same("VERISENSE_QUERY_", Enum.GetValues<VerisenseQuery>().Select(q => (q.Name(), (int)q)));
            Same("VERISENSE_LINK_", Enum.GetValues<VerisenseLink>().Select(l => (l.ToString().ToLowerInvariant(), (int)l)));
            Assert.Equal((int)VerisenseEventKind.Throughput, defined["EVENT_VERISENSE_THROUGHPUT"]);
            Assert.Equal((int)VerisenseEventKind.HubFirmwareProgress, defined["EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS"]);
            Assert.Equal((int)VerisenseEventKind.HubFirmwareVersion, defined["EVENT_VERISENSE_HUB_FIRMWARE_VERSION"]);
            Assert.Equal(VerisenseSession.ThroughputMaxDurationMs, defined["VERISENSE_THROUGHPUT_MAX_DURATION_MS"]);
        }

        [Fact]
        public void AProductionConfigurationIsBuiltFromItsFields()
        {
            var config = VerisenseUtilities.BuildProductionConfig("E12345672F31", 68, 10, 1, 2, 2, 1, "01", "123456", "Trial", dfuEnabled: false);
            Assert.Equal(56, config.Length);
            Assert.Equal("01123456Trial", Encoding.ASCII.GetString(config, 15, 13));
            Assert.Equal(0, config[55]);
            // The texts not set, by default and as empty ones.
            var plain = VerisenseUtilities.BuildProductionConfig("E12345672F31", 68, 10, 1, 2, 2, 1);
            Assert.All(plain.Skip(15).Take(40), b => Assert.Equal(0xFF, b));
            Assert.Equal(1, plain[55]);
            Assert.Equal(plain, VerisenseUtilities.BuildProductionConfig("E12345672F31", 68, 10, 1, 2, 2, 1, "", "", ""));

            // It is written as it is, and complete on its ACK.
            using var s = Ready();
            var write = Assert.Single(s.WriteProductionConfig(config, 1040).Writes);
            Assert.Equal(new byte[] { 0x23, 56, 0 }.Concat(config), write.Data);
            var e = Assert.Single(s.Receive(TraceReplayTests.FromHex("430000"), 1060).Events);
            Assert.Equal((VerisenseOperation.WriteProductionConfig, true), (e.Operation, e.Complete));
        }

        [Fact]
        public void WhatIsNoProductionConfigurationIsRefused()
        {
            var refused = Assert.Throws<ShimmerRefusedException>(() => VerisenseUtilities.BuildProductionConfig("E12345672F31", 68, 10, 1, 2, 2, 1, "01", "12345"));
            Assert.Equal("the passkey is not six digits", refused.Message);
            Assert.Throws<ShimmerRefusedException>(() => VerisenseUtilities.BuildProductionConfig("E1234567", 68, 10, 1, 2, 2, 1));
            Assert.Throws<ArgumentNullException>(() => VerisenseUtilities.BuildProductionConfig(null!, 68, 10, 1, 2, 2, 1));
            // A number out of its field's range is no refusal: it has no reason of the library's.
            foreach (var (major, minor, boardInternal) in new[] { (256, 10, 1), (68, 256, 1), (68, 10, 65536), (-1, 10, 1) })
            {
                var e = Record.Exception(() => VerisenseUtilities.BuildProductionConfig("E12345672F31", major, minor, boardInternal, 2, 2, 1));
                Assert.IsType<ShimmerLibraryException>(e);
                e = Record.Exception(() => VerisenseUtilities.BuildProductionConfig("E12345672F31", 68, 10, 1, major, minor, boardInternal));
                Assert.IsType<ShimmerLibraryException>(e);
            }
        }

        [Fact]
        public void WhatTheOperationsRefuseLeavesTheSessionAsItWas()
        {
            using var s = new VerisenseSession();
            // The firmware answers a test it has no code for (0x00, 0x0A, 0x0C, 0x0D) as passed.
            foreach (var test in new[] { 0x00, 0x0A, 0x0C, 0x0D, 0xFE, 0x104, -1 })
                Assert.Throws<ShimmerLibraryException>(() => s.RunHardwareTest((VerisenseHardwareTest)test, 68, 10, 1, 0));
            foreach (var (major, minor, boardInternal) in new[] { (256, 10, 1), (68, 256, 1), (68, 10, 65536), (-1, 10, 1) })
                Assert.Throws<ShimmerLibraryException>(() => s.RunHardwareTest(VerisenseHardwareTest.Eeprom, major, minor, boardInternal, 0));
            foreach (var link in new[] { (VerisenseLink)2, (VerisenseLink)(-1) })
            {
                Assert.Throws<ShimmerLibraryException>(() => s.EnterDfuMode(link, 0));
                Assert.Throws<ShimmerLibraryException>(() => s.UploadHubFirmware(new byte[13], link, 0));
            }
            Assert.Throws<ShimmerLibraryException>(() => s.RunThroughputTest(65536, 0));
            Assert.Throws<ShimmerLibraryException>(() => s.RunThroughputTest(-1, 0));
            Assert.Throws<ArgumentNullException>(() => s.WriteProductionConfig(null!, 0));
            Assert.Throws<ArgumentNullException>(() => s.UploadHubFirmware(null!, VerisenseLink.Ble, 0));
            // A stop with no report under way is nothing either.
            var stopped = s.StopFactoryTestReport(0);
            Assert.Empty(stopped.Writes);
            Assert.Empty(stopped.Events);
            Assert.Equal(State.Disconnected, s.State);
            // Before the bootstrap an operation is out of place: the session fails, as for any call.
            Assert.Equal(VerisenseCause.Refused, s.EnterDfuMode(VerisenseLink.Usb, 0).Events[0].Cause);
            Assert.Equal(State.Failed, s.State);
        }

        [Fact]
        public void AHardwareTestsResultSaysWhichTest()
        {
            using var s = Ready();
            Assert.Equal(TraceReplayTests.FromHex("28050004440a0100"), Assert.Single(s.RunHardwareTest(VerisenseHardwareTest.Eeprom, 68, 10, 1, 1040).Writes).Data);
            var e = Assert.Single(s.Receive(TraceReplayTests.FromHex("480000"), 2540).Events);
            Assert.Equal((VerisenseEventKind.OperationResult, VerisenseOperation.HardwareTest, true), (e.Kind, e.Operation, e.Complete));
            Assert.Equal(VerisenseHardwareTest.Eeprom, e.HardwareTest);
            // Its number, 4, is a debug command's too: it is not taken for one.
            Assert.Null(e.DebugCommand);
            Assert.Equal("the hardware test eeprom passed", e.Text);
            // And the other way about.
            s.DebugCommand(VerisenseDebugCommand.ClearPendingEvents, 2560);
            e = Assert.Single(s.Receive(TraceReplayTests.FromHex("490000"), 2580).Events);
            Assert.Equal((VerisenseOperation.DebugCommand, VerisenseDebugCommand.ClearPendingEvents, true), (e.Operation, e.DebugCommand, e.Complete));
            Assert.Null(e.HardwareTest);
            Assert.Equal(State.Ready, s.State);
        }

        [Fact]
        public void AnAlgorithmHubTakesItsFirmwarePageByPage()
        {
            using var s = Ready();
            // The trace's upload, up to the next: two pages, one of them sent again.
            var calls = HubCalls();
            var from = calls.FindIndex(f => f[1] == "uploadhubfirmware");
            var to = calls.FindLastIndex(f => f[1] == "uploadhubfirmware");
            var output = s.UploadHubFirmware(TraceReplayTests.FromHex(calls[from][4]), VerisenseLink.Usb, long.Parse(calls[from][2]));
            var writes = output.Writes.ToList();
            var events = output.Events.ToList();
            foreach (var f in calls.Skip(from + 1).Take(to - from - 1))
            {
                output = f[1] == "tick" ? s.Tick(long.Parse(f[2])) : s.Receive(TraceReplayTests.FromHex(f[3]), long.Parse(f[2]));
                writes.AddRange(output.Writes);
                events.AddRange(output.Events);
            }
            Assert.All(writes, w => Assert.True(w.WithResponse));
            Assert.Equal(
                new[] { VerisenseEventKind.HubFirmwareProgress, VerisenseEventKind.HubFirmwareProgress, VerisenseEventKind.HubFirmwareVersion, VerisenseEventKind.OperationResult },
                events.Select(e => e.Kind));
            Assert.Equal(new[] { (1, 2), (2, 2) }, events.Take(2).Select(e => (e.Page, e.Pages)));
            Assert.Equal("50.4.4", events[2].Text);
            Assert.Equal((VerisenseOperation.UploadHubFirmware, true), (events[3].Operation, events[3].Complete));
            Assert.Null(events[3].HardwareTest);
            Assert.Equal(State.Ready, s.State);
        }
    }
}
