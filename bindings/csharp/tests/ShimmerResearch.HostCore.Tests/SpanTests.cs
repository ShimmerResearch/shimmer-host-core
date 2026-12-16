// The NeuroLynQ Span through SpanProtocol, with bytes captured from a Span and its nodes: the typed
// fields of its events (the staged traces check them line by line; here each is checked by name),
// its queries, a call refused unsent, a value that does not fit, and a disposed handle; and each of
// the Span's codes and functions as the header defines them, which the traces cannot see.

using System;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.NeuroLynq;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class SpanTests
    {
        private static byte[] Unhex(string text) => TraceReplayTests.FromHex(text.Replace(" ", ""));

        private static string Hex(byte[] bytes) => TraceReplayTests.Hex(bytes);

        // Captured from a Span (firmware 2.1.0) and two nodes.
        private static readonly byte[] RxVer = Unhex("24 02 09 01 03 07 0B 00 02 00 01 00 33 FD");
        private static readonly byte[] RxSettingsTrial = Unhex("24 02 09 09 00 13 9B C8 00 00 03 34 E8 E8");
        private static readonly byte[] RxAck = Unhex("24 FF D9 B2");
        private static readonly byte[] RxSettingsChannel20 = Unhex("24 02 09 09 00 14 9B C8 00 00 03 34 AC F1");
        private static readonly byte[] RxStatusNode1 = Unhex("24 02 10 09 06 00 00 00 01 9D 00 FB 09 C0 C0 08 00 00 E9 CA 6C");
        private static readonly byte[] RxDataNode1 = Unhex("24 02 0B 09 06 00 00 00 01 9B A8 02 FF E9 B1 7E");
        private static readonly byte[] RxSpectrum = Unhex(
            "2402580907d4d3d3d2d2d2d2d2d2d2d1d1d0d0d0d2d1d1cecfcfcfcfd1cfcfcfcfcecfd1d0d0d0e0d0d2d3d0cfd0d0d0d1d0cfcfd1d0" +
            "d0cfcfcfcfcfd3d0d0cfd4cfcfcfcff3f1cececfcfcfcfcfcfcfcfd3d2cfcfd0cfcfcfcfcfc110");

        private const long T = 1_790_960_000_000;

        private static Event Only(Output output, EventType type) => Assert.Single(output.Events, e => e.Type == type);

        private static SpanProtocol Ready()
        {
            var span = new SpanProtocol();
            Assert.Equal("2403020103cadc", Hex(span.Connect(1000, T).Writes[0]));
            span.Receive(RxVer, 1005, T + 5);
            var output = span.Receive(RxSettingsTrial, 1010, T + 10);
            Assert.Equal(new SpanSettings(19, 0x9BC8, 0, 820), SpanSettings.Of(Only(output, EventType.SpanSettings)));
            Assert.StartsWith("Span, firmware 2.1.0, channel 19", Only(output, EventType.Initialised).Message);
            Assert.Equal(State.Ready, span.State);
            return span;
        }

        [Fact]
        public void ConnectIdentifiesTheSpanAndReadsItsSettings()
        {
            using var fresh = new SpanProtocol();
            Assert.Equal(State.Disconnected, fresh.State);
            Assert.Null(fresh.SpanVersion);
            Assert.Null(fresh.Settings);
            using var span = Ready();
            Assert.Equal(new SpanVersion(7, 11, 2, 1, 0), span.SpanVersion);
            Assert.Equal("2.1.0", span.SpanVersion!.FirmwareText);
            Assert.Equal(new SpanSettings(19, 0x9BC8, 0, 820), span.Settings);
            Assert.Null(span.NextDeadline);
        }

        [Fact]
        public void ASettingsWriteEndsWithTheSettingsReadBackAndItsResult()
        {
            using var span = Ready();
            span.WriteSettings(new SpanSettings(20, 0x9BC8, 0, 820), 1100, T + 100);
            span.Receive(RxAck, 1110, T + 110);
            var output = span.Receive(RxSettingsChannel20, 1120, T + 120);
            Assert.Equal(20, SpanSettings.Of(Only(output, EventType.SpanSettings))!.Channel);
            var result = SpanResult.Of(Only(output, EventType.SpanResult))!;
            Assert.Equal(SpanRequest.WriteSettings, result.Request);
            Assert.Equal(SpanOutcome.Complete, result.Outcome);
            Assert.True(result.Complete);
            Assert.Equal(20, span.Settings!.Channel);
        }

        [Fact]
        public void ANodesStatusAndReadingArriveAsTypedEventsEachWithItsFrame()
        {
            using var span = Ready();
            span.SetSweep(SpanProtocol.DefaultWindowTicks, 1);
            var sent = span.RequestStatus(SpanProtocol.Broadcast, 1100, T + 100);
            Assert.Equal("2401060905ffff9c0015cd", Hex(sent.Writes[0]));
            var status = Only(span.Receive(RxStatusNode1, 1105, T + 105), EventType.NodeStatus);
            Assert.Equal(new NodeStatus(0, 0x09FB, 0xC0, 2240), NodeStatus.Of(status));
            var frame = RadioFrame.Of(status)!;
            Assert.Equal(1, frame.Source);
            Assert.Equal(0, frame.Destination);
            Assert.Equal(0x9D, frame.Am);
            Assert.Equal(-23, frame.RssiRaw);
            Assert.Equal(-68, frame.RssiDbm);
            Assert.Equal(1105, frame.MonotonicMs);
            Assert.Equal(T + 105, frame.WallMs);
            Assert.Equal("00fb09c0c0080000", Hex(frame.Payload));
            // The highest node 0x0001: one slot of 131 ticks, a 4 ms sweep.
            var swept = SpanResult.Of(Only(span.Tick(1104, T + 104), EventType.SpanResult))!;
            Assert.Equal(SpanRequest.RequestStatus, swept.Request);
            Assert.Equal("GET_STATUS: to every node; 1 node(s) answered within the 4 ms sweep", swept.Message);

            span.RequestData(1, 1200, T + 200);
            var output = span.Receive(RxDataNode1, 1205, T + 205);
            Assert.Equal(new NodeData(0, 0x02A8, null), NodeData.Of(Only(output, EventType.NodeData)));
            var answered = SpanResult.Of(Only(output, EventType.SpanResult))!;
            Assert.Equal(SpanRequest.RequestData, answered.Request);
            Assert.Equal("GET_DATA: node 0x0001 answered RSP_DATA", answered.Message);
        }

        [Fact]
        public void ASpectrumScanGivesEachMhzFrom2400()
        {
            using var span = Ready();
            Assert.Equal("2403020907afb9", Hex(span.SpectrumScan(1100, T + 100).Writes[0]));
            var output = span.Receive(RxSpectrum, 1500, T + 500);
            var spectrum = Only(output, EventType.Spectrum);
            Assert.Equal(86, spectrum.Spectrum!.Count);
            Assert.True(spectrum.Spectrum.All(point => point.HasValue)); // every point measured
            Assert.Equal(-89.0, spectrum.Spectrum[0]);
            Assert.Equal(spectrum.Values!.ToArray(), spectrum.Spectrum.Select(point => point!.Value).ToArray());
            Assert.Equal(new SpanResult(SpanRequest.SpectrumScan, SpanOutcome.Complete, "spectrum scan: 86 points from 2400 MHz"),
                SpanResult.Of(Only(output, EventType.SpanResult)));
        }

        [Fact]
        public void ACallTheNodesDoNotTakeEndsAtOnceSendsNothingAndTheSessionGoesOn()
        {
            using var span = Ready();
            var output = span.TestCommand(SpanProtocol.Broadcast, (SpanTest)6, 0, 1100, T + 100);
            Assert.Empty(output.Writes);
            var result = SpanResult.Of(Only(output, EventType.SpanResult))!;
            Assert.Equal(SpanOutcome.NotSent, result.Outcome);
            Assert.False(result.Complete);
            Assert.Equal(State.Ready, span.State);
            Assert.Single(span.TestCommand(SpanProtocol.Broadcast, SpanTest.SetLed, 3, 1101, T + 101).Writes);
        }

        [Fact]
        public void AValueThatDoesNotFitItsFieldThrowsAndADisposedSpanThrows()
        {
            var span = Ready();
            Assert.Throws<ShimmerLibraryException>(() => span.RequestData(0x10000, 1100, T + 100));
            Assert.Throws<ShimmerLibraryException>(() => span.SetSweep(0x10000, SpanProtocol.DefaultHighestAddress));
            Assert.Throws<ShimmerLibraryException>(() => span.WriteSettings(new SpanSettings(256, 0, 0, 820), 1100, T + 100));
            Assert.Throws<ShimmerLibraryException>(() => span.WriteSettings(new SpanSettings(20, -1, 0, 820), 1100, T + 100));
            Assert.Throws<ShimmerLibraryException>(() => span.TestCommand(1, SpanTest.SetLed, 256, 1100, T + 100));
            Assert.Equal(State.Ready, span.State);
            span.Dispose();
            span.Dispose(); // a second dispose does nothing
            Assert.Throws<ObjectDisposedException>(() => span.State);
            Assert.Throws<ObjectDisposedException>(() => span.ReadSettings(1200, T + 200));
        }

        private static string Header() =>
            File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));

        /// <summary>A C# name in the header's form: RequestData as REQUEST_DATA.</summary>
        private static string Snake(string name) => Regex.Replace(name, "(?<=[a-z0-9])([A-Z])", "_$1").ToUpperInvariant();

        [Fact]
        public void TheSpansCodesAreTheHeaders()
        {
            var header = Header();
            int Defined(string name)
            {
                var m = Regex.Match(header, $@"^#define {name} (\d+)", RegexOptions.Multiline);
                Assert.True(m.Success, $"{name} is not defined");
                return int.Parse(m.Groups[1].Value);
            }
            var events = new[]
            {
                EventType.SpanSettings, EventType.Spectrum, EventType.NodeData, EventType.NodeStatus, EventType.RadioFrame,
                EventType.PowerOnReset, EventType.SpanResult,
            };
            foreach (var e in events) Assert.Equal(Defined($"SHIMMER_EVENT_NEUROLYNQ_{Snake(e.ToString())}"), (int)e);
            var requests = Enum.GetValues(typeof(SpanRequest)).Cast<SpanRequest>().ToList();
            Assert.Equal(11, requests.Count);
            foreach (var r in requests) Assert.Equal(Defined($"SHIMMER_NEUROLYNQ_SPAN_REQUEST_{Snake(r.ToString())}"), (int)r);
            var outcomes = Enum.GetValues(typeof(SpanOutcome)).Cast<SpanOutcome>().ToList();
            Assert.Equal(10, outcomes.Count);
            foreach (var o in outcomes) Assert.Equal(Defined($"SHIMMER_NEUROLYNQ_SPAN_{Snake(o.ToString())}"), (int)o);
            Assert.Equal(Abi.SpanSettingChannel, Defined("SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL"));
            Assert.Equal(Abi.SpanSettingGroup, Defined("SHIMMER_NEUROLYNQ_SPAN_SETTING_GROUP"));
            Assert.Equal(Abi.SpanSettingAddress, Defined("SHIMMER_NEUROLYNQ_SPAN_SETTING_ADDRESS"));
            Assert.Equal(Abi.SpanSettingWindowTicks, Defined("SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS"));
        }

        [Fact]
        public void EachOfTheHeadersSpanFunctionsIsDeclared()
        {
            var inHeader = Regex.Matches(Header(), @"\b(shimmer_host_core_neurolynq_span_\w+)\(").Cast<Match>()
                .Select(m => m.Groups[1].Value).Distinct().OrderBy(n => n, StringComparer.Ordinal).ToList();
            var declared = typeof(Native).GetMethods().Select(m => m.Name)
                .Where(n => n.StartsWith("shimmer_host_core_neurolynq_span_", StringComparison.Ordinal)).OrderBy(n => n, StringComparer.Ordinal).ToList();
            Assert.Equal(28, inHeader.Count);
            Assert.Equal(inHeader, declared);
        }
    }
}
