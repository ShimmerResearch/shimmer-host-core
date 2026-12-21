// C ABI 48: the docked calibration. A calibration written over Bluetooth while a unit is docked
// stays in RAM and sets a flag; the dock reads that flag, the image in RAM, and clears the flag. Each
// on a dock a conformance trace connects, with the frames the firmware's dock protocol documents.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class Abi48Tests
    {
        private static readonly byte[] FlagsRequest = { 0x24, 0x03, 0x05, 0x01, 0x0D, 0x00, 0x00, 0x00, 0x57, 0x42 };
        private static readonly byte[] FlagClearCount7 = { 0x24, 0x02, 0x04, 0x01, 0x0D, 0x00, 0x07, 0x01, 0x26 };
        private static readonly byte[] FlagSetCount9 = { 0x24, 0x02, 0x04, 0x01, 0x0D, 0x01, 0x09, 0x3E, 0x32 };
        private static readonly byte[] FirstPageRequest = { 0x24, 0x03, 0x05, 0x01, 0x0D, 0x80, 0x00, 0x00, 0x0D, 0x79 };
        private static readonly byte[] ClearRequest = { 0x24, 0x01, 0x03, 0x01, 0x0D, 0x00, 0xF2, 0xCD };
        private static readonly byte[] Ack = { 0x24, 0xFF, 0xD9, 0xB2 };
        private static readonly byte[] BadCommand = { 0x24, 0xFC, 0xBA, 0x82 };

        /// <summary>A dock through the trace's recorded handshake: its connect and replies, up to its first other call.</summary>
        private static DockProtocol Docked(string trace)
        {
            var d = new DockProtocol();
            foreach (var line in File.ReadLines(TraceReplayTests.TracePath(trace)))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                if (call[1] == "connect") d.Connect(m, w);
                else if (call[1] == "receive") d.Receive(TraceReplayTests.FromHex(call[4]), m, w);
                else if (call[1] == "tick") d.Tick(m, w);
                else break;
            }
            Assert.Equal(State.Ready, d.State);
            return d;
        }

        /// <summary>The replies the trace gives the first <paramref name="op"/> call, in order.</summary>
        private static List<byte[]> Replies(string trace, string op)
        {
            var replies = new List<byte[]>();
            var after = false;
            foreach (var line in File.ReadLines(TraceReplayTests.TracePath(trace)))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                if (!after) { after = call[1] == op; continue; }
                if (call[1] != "receive") break;
                replies.Add(TraceReplayTests.FromHex(call[4]));
            }
            Assert.True(after, $"no {op} call in {trace}");
            return replies;
        }

        [Fact]
        public void TheBindingIsAtAbi48AndItsCodesAreTheHeaders()
        {
            Assert.Equal(48u, Abi.Version);
            Assert.Equal(Abi.Version, Library.AbiVersion);
            var header = File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));
            int Defined(string name) => int.Parse(Regex.Match(header, $@"^#define {name} (\d+)", RegexOptions.Multiline).Groups[1].Value);
            Assert.Equal(48, Defined("SHIMMER_HOST_CORE_ABI_VERSION"));
            Assert.Equal((int)EventType.CalibrationDump, Defined("SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP"));
            Assert.Equal(61, (int)EventType.CalibrationDump);
            Assert.Equal((int)DockRequest.ReadCalibrationFlags, Defined("SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_FLAGS"));
            Assert.Equal((int)DockRequest.ReadCalibrationDump, Defined("SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_DUMP"));
            Assert.Equal((int)DockRequest.ClearCalibrationFlag, Defined("SHIMMER_LOGANDSTREAM_DOCK_REQUEST_CLEAR_CALIBRATION_FLAG"));
            Assert.Equal(new[] { 11, 12, 13 }, new[] { DockRequest.ReadCalibrationFlags, DockRequest.ReadCalibrationDump, DockRequest.ClearCalibrationFlag }.Select(r => (int)r));
            Assert.Equal((int)DockOutcome.ChangedDuringRead, Defined("SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ"));
            Assert.Equal(8, (int)DockOutcome.ChangedDuringRead);
            Assert.Equal(DockProtocol.CalibrationRamNewer, Defined("SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER"));
            Assert.Equal(DockProtocol.CalibrationRamSize, Defined("SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_SIZE"));
            Assert.Equal(1, DockProtocol.CalibrationRamNewer);
            Assert.Equal(1024, DockProtocol.CalibrationRamSize);
        }

        [Fact]
        public void TheCalibrationCallsFailTheProtocolOnADockNotConnectedAsItsOtherCallsDo()
        {
            var calls = new Func<DockProtocol, Output>[]
            {
                d => d.ReadCalibrationFlags(1000, 0),
                d => d.ReadCalibrationDump(1000, 0),
                d => d.ClearCalibrationFlag(1000, 0),
                d => d.ReadBattery(1000, 0),
            };
            var names = new[] { "read_calibration_flags", "read_calibration_dump", "clear_calibration_flag", "read_battery" };
            for (var i = 0; i < calls.Length; i++)
            {
                using var d = new DockProtocol();
                var output = calls[i](d);
                Assert.Empty(output.Writes);
                Assert.Contains(output.Events, e => e.Type == EventType.Error && e.Message == $"{names[i]}() called in state Disconnected");
                Assert.DoesNotContain(output.Events, e => e.Type == EventType.CalibrationDump);
                Assert.Equal(State.Failed, d.State);
            }
            var closed = new DockProtocol();
            closed.Dispose();
            Assert.Throws<ObjectDisposedException>(() => closed.ReadCalibrationFlags(1000, 0));
            Assert.Throws<ObjectDisposedException>(() => closed.ReadCalibrationDump(1000, 0));
            Assert.Throws<ObjectDisposedException>(() => closed.ClearCalibrationFlag(1000, 0));
        }

        [Fact]
        public void TheFlagsAreReadAsACalibrationDumpWithNoImageThenTheirResult()
        {
            using var d = Docked("dock_calibration_dump_shimmer3r");
            var sent = d.ReadCalibrationFlags(1000, 0);
            Assert.Equal(new[] { FlagsRequest }, sent.Writes);
            Assert.Empty(sent.Events);

            var read = d.Receive(FlagClearCount7, 1000, 0);
            Assert.Equal(new[] { EventType.CalibrationDump, EventType.DockResult }, read.Events.Select(e => e.Type));
            var dump = DockCalibrationDump.Of(read.Events[0])!;
            Assert.Equal(0, dump.Flags);
            Assert.Equal(7, dump.Count);
            Assert.NotNull(dump.Image);
            Assert.Empty(dump.Image);
            Assert.False(dump.RamNewer);
            Assert.Equal(new[] { 0.0, 7.0 }, read.Events[0].Values);
            Assert.Empty(read.Events[0].Packet!);
            Assert.Null(DockResult.Of(read.Events[0]));

            var result = DockResult.Of(read.Events[1])!;
            Assert.Equal(DockRequest.ReadCalibrationFlags, result.Request);
            Assert.Equal(DockOutcome.Complete, result.Outcome);
            Assert.Contains("the flag is clear", result.Message);
            Assert.Null(DockCalibrationDump.Of(read.Events[1]));
            Assert.Equal(State.Ready, d.State);

            // Set, after a calibration written over Bluetooth: undocking writes the image over the file.
            Assert.Equal(new[] { FlagsRequest }, d.ReadCalibrationFlags(1000, 0).Writes);
            var set = d.Receive(FlagSetCount9, 1000, 0);
            var newer = DockCalibrationDump.Of(set.Events[0])!;
            Assert.Equal(DockProtocol.CalibrationRamNewer, newer.Flags);
            Assert.Equal(9, newer.Count);
            Assert.True(newer.RamNewer);
            Assert.Empty(newer.Image);
            Assert.True(DockResult.Of(set.Events[1])!.Complete);
        }

        [Fact]
        public void TheImageIsReadWholeAsACalibrationDumpTheCardsFileHolds()
        {
            using var d = Docked("dock_calibration_dump_shimmer3");
            var output = d.ReadCalibrationDump(1000, 0);
            Assert.Equal(new[] { FirstPageRequest }, output.Writes);
            foreach (var reply in Replies("dock_calibration_dump_shimmer3", "readcalibrationdump"))
                output = d.Receive(reply, 1000, 0);

            Assert.Equal(new[] { EventType.CalibrationDump, EventType.DockResult }, output.Events.Select(e => e.Type));
            var dump = DockCalibrationDump.Of(output.Events[0])!;
            Assert.Equal(0, dump.Flags);
            Assert.Equal(7, dump.Count);
            Assert.False(dump.RamNewer);
            Assert.Equal(538, dump.Image.Length);
            Assert.Equal(dump.Image.Length - 2, dump.Image[0] | dump.Image[1] << 8);
            Assert.Equal(dump.Image, output.Events[0].Packet);
            var parsed = CalibrationCodecs.ParseDump(dump.Image);
            Assert.Equal(536, parsed.StatedLength);
            Assert.NotEmpty(parsed.Records);

            var result = DockResult.Of(output.Events[1])!;
            Assert.Equal(DockRequest.ReadCalibrationDump, result.Request);
            Assert.True(result.Complete);
            Assert.StartsWith("538 byte(s) of the calibration image in RAM read", result.Message);
        }

        [Fact]
        public void AnImageThatChangesDuringEachOfThreeReadsEndsChangedDuringRead()
        {
            using var d = Docked("dock_calibration_dump_changed_or_too_long");
            d.ReadCalibrationDump(1000, 0);
            var events = new List<Event>();
            foreach (var reply in Replies("dock_calibration_dump_changed_or_too_long", "readcalibrationdump"))
                events.AddRange(d.Receive(reply, 1000, 0).Events);
            Assert.Equal(2, events.Count(e => e.Type == EventType.Discarded));
            Assert.DoesNotContain(events, e => e.Type == EventType.CalibrationDump);
            var result = DockResult.Of(events.Last())!;
            Assert.Equal(DockRequest.ReadCalibrationDump, result.Request);
            Assert.Equal(DockOutcome.ChangedDuringRead, result.Outcome);
            Assert.Equal(State.Ready, d.State);
        }

        [Fact]
        public void TheFlagIsClearedByAWriteTheUnitAcknowledges()
        {
            using var d = Docked("dock_calibration_dump_shimmer3r");
            var sent = d.ClearCalibrationFlag(1000, 0);
            Assert.Equal(new[] { ClearRequest }, sent.Writes);
            var acked = d.Receive(Ack, 1000, 0);
            var result = DockResult.Of(Assert.Single(acked.Events))!;
            Assert.Equal(DockRequest.ClearCalibrationFlag, result.Request);
            Assert.Equal(DockOutcome.Complete, result.Outcome);
            Assert.Equal(State.Ready, d.State);
            Assert.Null(d.NextDeadline);
        }

        [Fact]
        public void FirmwareWithoutTheDockedCalibrationAnswersBadCommandAndTheDockStaysReady()
        {
            using var d = Docked("dock_calibration_dump_shimmer3r");
            Assert.Equal(new[] { FlagsRequest }, d.ReadCalibrationFlags(1000, 0).Writes);
            var refused = d.Receive(BadCommand, 1000, 0);
            Assert.DoesNotContain(refused.Events, e => e.Type == EventType.CalibrationDump);
            var result = DockResult.Of(Assert.Single(refused.Events))!;
            Assert.Equal(DockRequest.ReadCalibrationFlags, result.Request);
            Assert.Equal(DockOutcome.BadCommand, result.Outcome);
            Assert.Contains("not supported", result.Message);
            Assert.Equal(State.Ready, d.State);
        }
    }
}
