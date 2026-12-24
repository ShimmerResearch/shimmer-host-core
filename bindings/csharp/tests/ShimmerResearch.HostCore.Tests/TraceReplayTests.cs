// Every conformance trace (conformance/traces; see conformance/README.md) replayed through the C#
// binding: each call made through LogAndStreamProtocol, or for an SD trace through SdDataFile, for
// a module update trace through If820Update, for a dock trace through DockProtocol, for a smart
// dock trace through SmartDockProtocol (and a DockProtocol for its Shimmer's UART), for an SD
// session trace through SdSession, for a factory report trace through FactoryTestReport, for a file
// records trace through FileRecords, for a button mode trace through Configuration's button mode
// calls, for a Verisense session trace through VerisenseSession and VerisenseConnectRetry, for a
// Verisense DFU trace through VerisenseDfu and VerisenseDfuAttempts, for a Span trace through
// SpanProtocol, or for a reconnect trace
// through Reconnector (its policy a ReconnectPolicy) and StreamResume.Plan (a calibrationwarnings query
// through CalibrationWarnings, on the protocol or the SD data file; a dock's clockwithconfig through
// ClockWithConfiguration, set and read back; sensorclocktime through SensorClockTime, set and read
// back, and a timeline query through Timeline's values), and what it produced written
// back in the trace's form, must be the trace's lines exactly. Values are compared as their IEEE
// bits.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;
using ShimmerResearch.HostCore.NeuroLynq;
using ShimmerResearch.HostCore.SmartDock;
using ShimmerResearch.HostCore.Verisense;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class TraceReplayTests
    {
        private const string Header = "shimmer-host-core-trace\t1";
        private const string SdHeader = "shimmer-host-core-sd-trace\t1";
        private const string If820Header = "shimmer-host-core-if820-trace\t1";
        private const string ReconnectHeader = "shimmer-host-core-reconnect-trace\t1";
        private const string DockHeader = "shimmer-host-core-dock-trace\t1";
        private const string SmartDockHeader = "shimmer-host-core-smart-dock-trace\t1";
        private const string SdSessionHeader = "shimmer-host-core-sd-session-trace\t1";
        private const string FactoryReportHeader = "shimmer-host-core-factory-report-trace\t1";
        private const string FileRecordsHeader = "shimmer-host-core-file-records-trace\t1";
        private const string ButtonModeHeader = "shimmer-host-core-button-mode-trace\t1";
        private const string VerisenseSessionHeader = "shimmer-host-core-verisense-session-trace\t1";
        private const string VerisenseDfuHeader = "shimmer-host-core-verisense-dfu-trace\t1";
        private const string SpanHeader = "shimmer-host-core-span-trace\t1";

        internal static readonly string Root = FindRoot();

        private static string Traces => Path.Combine(Root, "conformance", "traces");

        private static string FindRoot()
        {
            var dir = AppContext.BaseDirectory;
            while (dir != null && !File.Exists(Path.Combine(dir, "Cargo.toml"))) dir = Path.GetDirectoryName(dir);
            return dir ?? throw new DirectoryNotFoundException("the repository's root (Cargo.toml) above " + AppContext.BaseDirectory);
        }

        public static IEnumerable<object[]> AllTraces() =>
            Directory.GetFiles(Traces, "*.trace", SearchOption.AllDirectories)
                .Select(p => Path.GetFileNameWithoutExtension(p)).OrderBy(n => n, StringComparer.Ordinal)
                .Select(n => new object[] { n });

        /// <summary>A trace's file by its name alone, from whichever family's folder of conformance/traces holds it.</summary>
        internal static string TracePath(string name) =>
            Directory.GetFiles(Traces, name + ".trace", SearchOption.AllDirectories).Single();

        /// <summary>A trace's lines, without the empty one after its last LF.</summary>
        private static string[] TraceLines(string path)
        {
            var lines = File.ReadAllText(path, Encoding.UTF8).Split('\n');
            return lines.Length > 0 && lines[lines.Length - 1].Length == 0 ? lines.Take(lines.Length - 1).ToArray() : lines;
        }

        [Fact]
        public void ThereAreTraces()
        {
            var names = AllTraces().Select(a => (string)a[0]).ToList();
            Assert.True(names.Count >= 20);
            Assert.True(names.Count(n => n.StartsWith("sd_", StringComparison.Ordinal)) >= 7);
            Assert.True(names.Count(n => n.StartsWith("if820_", StringComparison.Ordinal)) >= 10);
            Assert.True(names.Count(n => n.StartsWith("dock_", StringComparison.Ordinal)) >= 20);
            Assert.True(names.Count(n => n.StartsWith("dock_configuration_clock_", StringComparison.Ordinal)) >= 2);
            Assert.True(names.Count(n => n.StartsWith("smart_dock_", StringComparison.Ordinal)) >= 20);
            Assert.True(names.Count(n => n.StartsWith("sd_session_", StringComparison.Ordinal)) >= 3);
            Assert.True(names.Count(n => n.StartsWith("factory_report_", StringComparison.Ordinal)) >= 11);
            Assert.True(names.Count(n => n.StartsWith("verisense_session_", StringComparison.Ordinal)) >= 19);
            Assert.True(names.Count(n => n.StartsWith("verisense_dfu_", StringComparison.Ordinal)) >= 6);
            Assert.True(names.Count(n => n.StartsWith("event_channel_", StringComparison.Ordinal)) >= 14);
            Assert.True(names.Count(n => n.StartsWith("audio_", StringComparison.Ordinal)) >= 10);
            Assert.True(names.Count(n => n.StartsWith("file_records_", StringComparison.Ordinal)) >= 3);
            Assert.True(names.Count(n => n.StartsWith("button_mode_", StringComparison.Ordinal)) >= 1);
            Assert.True(names.Count(n => n.StartsWith("calibration_warning_", StringComparison.Ordinal)) >= 2);
            Assert.True(names.Count(n => n.StartsWith("sd_calibration_warning_", StringComparison.Ordinal)) >= 1);
            Assert.True(names.Count(n => n.StartsWith("timeline_", StringComparison.Ordinal)) >= 3);
            Assert.True(names.Count(n => n.StartsWith("reconnect_", StringComparison.Ordinal)) >= 5);
            Assert.True(names.Count(n => n.StartsWith("span_", StringComparison.Ordinal)) >= 8);
        }

        [Theory]
        [MemberData(nameof(AllTraces))]
        public void ReplaysIdentically(string trace)
        {
            var lines = TraceLines(TracePath(trace));
            switch (lines[0])
            {
                case SdHeader: ReplaySdDataFile(lines); return;
                case If820Header: ReplayIf820Update(lines); return;
                case DockHeader: ReplayDock(lines); return;
                case SmartDockHeader: ReplaySmartDock(lines); return;
                case SdSessionHeader: ReplaySdSession(lines); return;
                case FactoryReportHeader: ReplayFactoryReport(lines); return;
                case FileRecordsHeader: ReplayFileRecords(lines); return;
                case ButtonModeHeader: ReplayButtonMode(lines); return;
                case VerisenseSessionHeader: ReplayVerisenseSession(lines); return;
                case VerisenseDfuHeader: ReplayVerisenseDfu(lines); return;
                case ReconnectHeader: ReplayReconnect(lines); return;
                case SpanHeader: ReplaySpan(lines); return;
                default: Assert.Equal(Header, lines[0]); ReplayProtocol(lines); return;
            }
        }

        // --- The trace's forms -----------------------------------------------------------------

        internal static string Bits(double v) => ((ulong)BitConverter.DoubleToInt64Bits(v)).ToString("x16");

        internal static string Bits(IEnumerable<double> values) => string.Join(" ", values.Select(Bits));

        internal static double FromBits(string hex) => BitConverter.Int64BitsToDouble((long)Convert.ToUInt64(hex, 16));

        internal static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

        internal static byte[] FromHex(string hex) => Convert.FromHexString(hex);

        /// <summary>The lines from <paramref name="i"/> + 1 to the next call line.</summary>
        private static List<string> Expected(string[] lines, int i, out int end)
        {
            end = i + 1;
            while (end < lines.Length && !lines[end].StartsWith("call\t", StringComparison.Ordinal)) end++;
            return lines.Skip(i + 1).Take(end - i - 1).ToList();
        }

        private static List<string> EventLines(IEnumerable<Event> events, IReadOnlyList<Channel> channels)
        {
            var lines = new List<string>();
            foreach (var e in events)
            {
                switch (e.Type)
                {
                    case EventType.StateChanged:
                        lines.Add($"event\tstate\t{StateName(e.State!.Value)}");
                        break;
                    case EventType.Initialised:
                        lines.Add($"event\tinitialised\t{e.Message}");
                        foreach (var c in channels)
                            lines.Add($"channel\t{(c.Format == Format.Calibrated ? "CAL" : "UNCAL")}\t{c.Units}\t{c.Name}");
                        break;
                    case EventType.Sample:
                        lines.Add($"event\tsample\t{Hex(e.Packet!)}\t{Bits(e.Values!)}");
                        break;
                    case EventType.DataRateProgress:
                        lines.Add($"event\trateprogress\t{Bits(e.Values!)}");
                        break;
                    case EventType.DataRateResult:
                        lines.Add($"event\trateresult\t{Bits(e.Values!)}\t{e.Message}");
                        break;
                    case EventType.ConfigurationResult:
                        lines.Add($"event\tconfigresult\t{Bits(e.Values!)}\t{e.Message}");
                        break;
                    case EventType.Battery:
                        lines.Add($"event\tbattery\t{Bits(e.Values!)}\t{e.Message}");
                        break;
                    case EventType.Status:
                        lines.Add($"event\tstatus\t{Bits(e.Values!)}\t{e.Message}");
                        break;
                    case EventType.RealTimeClock:
                        lines.Add($"event\tclock\t{Bits(e.Values!)}");
                        break;
                    case EventType.LoggingResult:
                        lines.Add($"event\tloggingresult\t{Bits(e.Values!)}\t{e.Message}");
                        break;
                    case EventType.FactoryTestResult:
                        lines.Add($"event\tfactorytest\t{Bits(e.Values!)}\t{Hex(Encoding.UTF8.GetBytes(FactoryTestResult.Of(e)!.Report))}");
                        break;
                    case EventType.FactoryTestReportText:
                        lines.Add($"event\tfactorytestreporttext\t{Hex(Encoding.UTF8.GetBytes(e.Message!))}");
                        break;
                    case EventType.CommandResult:
                        lines.Add($"event\tcommandresult\t{Bits(e.Values!)}\t{e.Message}");
                        break;
                    case EventType.SdResult:
                    {
                        // From the typed result, so that its reading of the values is checked too.
                        var result = SdResult.Of(e)!;
                        lines.Add($"event\tsdresult\t{Bits(result.Values)}\t{result.Message}");
                        foreach (var entry in result.Entries) lines.Add($"sdentry\t{Bits(entry.Values)}\t{entry.Name}");
                        break;
                    }
                    case EventType.NamesResult:
                    {
                        var n = NamesResult.Of(e)!;
                        var values = new[] { n.Complete ? 1.0 : 0.0, n.Command, n.Valid == null ? -1.0 : n.Valid.Value ? 1.0 : 0.0 };
                        lines.Add($"event\tnamesresult\t{Bits(values)}\t{n.Message}");
                        break;
                    }
                    case EventType.SdData:
                        lines.Add($"event\tsddata\t{Bits((double)e.SdOffset!.Value)}\t{Hex(e.Packet!)}");
                        break;
                    // The five of C ABI 22, each from its typed result, so that its reading of the values is checked too.
                    case EventType.EventStreamResult:
                    {
                        var r = EventStreamResult.Of(e)!;
                        lines.Add($"event\teventstream\t{Bits(new[] { Flag(r.Complete), Flag(r.Enabled) })}\t{r.Message}");
                        break;
                    }
                    case EventType.EventRecord:
                    {
                        var r = EventRecord.Of(e)!;
                        lines.Add($"event\teventrecord\t{Bits(new double[] { r.Kind, r.Flags, r.Sequence, r.Ticks, r.Channel, r.State, r.Dropped })}\t{r.Description}");
                        break;
                    }
                    case EventType.EventChannelStatus:
                    {
                        var r = EventChannelStatus.Of(e)!;
                        var values = new[]
                        {
                            r.InputsEnabled, Flag(r.Streaming), Flag(r.FileOpen), Flag(r.FileError), Flag(r.TtlArmed), Flag(r.TtlThrottled),
                            r.State, r.NextSequence, r.SessionDropped, r.LinkLost,
                        };
                        lines.Add($"event\teventstatus\t{Bits(values)}\t{r.Summary}");
                        break;
                    }
                    case EventType.AudioSupport:
                    {
                        var r = AudioSupport.Of(e)!;
                        lines.Add($"event\taudiosupport\t{Bits(r.Supported == null ? -1.0 : Flag(r.Supported.Value))}\t{r.Message}");
                        break;
                    }
                    case EventType.AudioStatus:
                    {
                        var r = AudioStatus.Of(e)!;
                        var values = new double[]
                        {
                            r.Version, r.Mode, r.State, r.Fault, r.Seconds, r.SilenceSamples, r.EscapeDrains, r.WriteErrors, r.AdfErrors,
                            r.AdfSaturation, r.FingerprintChunks, r.FingerprintChunksSkipped,
                        };
                        lines.Add($"event\taudiostatus\t{Bits(values)}\t{r.Summary}");
                        break;
                    }
                    case EventType.Error:
                        lines.Add($"event\terror\t{e.Message}");
                        break;
                    case EventType.Discarded:
                        lines.Add($"event\tdiscarded\t{e.Message}");
                        break;
                    case EventType.LinkLost:
                        lines.Add($"event\tlinklost\t{e.Message}");
                        break;
                    default:
                        throw new InvalidOperationException($"no trace form for {e.Type}");
                }
            }
            return lines;
        }

        private static double Flag(bool on) => on ? 1.0 : 0.0;

        /// <summary>A query's answer, as the C ABI gives it: 1, 0, or -1 for not known.</summary>
        private static string Answer(bool? answer) => answer == null ? "-1" : answer.Value ? "1" : "0";

        private static string StateName(State s) => s switch
        {
            State.FactoryTesting => "FACTORY_TESTING",
            _ => s.ToString().ToUpperInvariant(),
        };

        // --- Protocol traces ---------------------------------------------------------------------

        internal static Output Call(LogAndStreamProtocol p, string op, long m, long w, string[] a)
        {
            string Arg(int i) => i < a.Length ? a[i] : "";
            switch (op)
            {
                case "connect": return p.Connect(m, w);
                case "receive": return p.Receive(FromHex(Arg(0)), m, w);
                case "tick": return p.Tick(m, w);
                case "start": return p.StartStreaming(m, w);
                case "stop": return p.StopStreaming(m, w);
                case "ratetest": return p.StartDataRateTest(uint.Parse(Arg(0)), m, w);
                case "samplingrate": return p.SetSamplingRate(FromBits(Arg(0)), m, w);
                case "writeconfig": return p.WriteConfiguration(FromHex(Arg(0)), m, w);
                case "writeexg": return p.WriteExgRegisters(FromHex(Arg(0)), m, w);
                case "writecalibdump": return p.WriteCalibrationDump(FromHex(Arg(0)), m, w);
                case "writecalibration":
                {
                    var v = Arg(2).Split(' ').Select(FromBits).ToArray();
                    return p.WriteCalibration(uint.Parse(Arg(0)), uint.Parse(Arg(1)), v.Take(3).ToArray(), v.Skip(3).Take(3).ToArray(), v.Skip(6).Take(9).ToArray(), m, w);
                }
                case "readclock": return p.ReadRealTimeClock(m, w);
                case "setclock": return p.SetRealTimeClock(m, w);
                case "setclockat": return p.SetRealTimeClockAt(long.Parse(Arg(0)), m, w);
                case "autoclock": p.AutoClock = Arg(0) == "1"; return null!;
                case "keepalive":
                    p.KeepAlive = Arg(0) == "1";
                    Assert.Equal(Arg(0) == "1", p.KeepAlive);
                    return null!;
                case "firststreamquiet":
                    p.FirstStreamQuiet = Arg(0) == "1";
                    Assert.Equal(Arg(0) == "1", p.FirstStreamQuiet);
                    return null!;
                case "streamkeepalive":
                    p.StreamKeepAlive = Arg(0) == "1";
                    Assert.Equal(Arg(0) == "1", p.StreamKeepAlive);
                    return null!;
                case "sensorclocktime":
                {
                    // A setting (C ABI 32): it sends nothing, so only the deadline follows; read back as set.
                    var on = int.Parse(Arg(0)) != 0;
                    p.SensorClockTime = on;
                    Assert.Equal(on, p.SensorClockTime);
                    return null!;
                }
                case "handshakecrc": p.HandshakeCrcMode = int.Parse(Arg(0)); return null!;
                case "inquire": return p.Inquire(m, w);
                case "readcalibdump": return p.ReadCalibrationDump(m, w);
                case "readbattery": return p.ReadBattery(m, w);
                case "readstatus": return p.ReadStatus(m, w);
                case "startlogging": return p.StartLogging(m, w);
                case "stoplogging": return p.StopLogging(m, w);
                case "startstreamingandlogging": return p.StartStreamingAndLogging(m, w);
                case "stopstreamingandlogging": return p.StopStreamingAndLogging(m, w);
                case "factorytest": return p.StartFactoryTest(uint.Parse(Arg(0)), m, w);
                case "readbtversion": return p.ReadBluetoothModuleVersion(m, w);
                case "toggleled": return p.ToggleLed(m, w);
                case "updatesdlogconfig": return p.UpdateSdLogConfig(m, w);
                case "crcmode": return p.SetCrcMode(uint.Parse(Arg(0)), m, w);
                case "updatecalibdump": return p.UpdateCalibrationDump(m, w);
                case "readconfig": return p.ReadConfiguration(m, w);
                case "runsettings":
                {
                    var gsr = int.Parse(Arg(2));
                    var power = int.Parse(Arg(3));
                    return p.WriteRunningSettings(FromBits(Arg(0)), Arg(1) == "-" ? null : FromHex(Arg(1)),
                        gsr < 0 ? (int?)null : gsr, power < 0 ? (bool?)null : power == 1, m, w);
                }
                case "readinfomem": return p.ReadConfigurationMemory(uint.Parse(Arg(0)), uint.Parse(Arg(1)), m, w);
                case "writeinfomem": return p.WriteConfigurationMemory(uint.Parse(Arg(0)), FromHex(Arg(1)), m, w);
                case "readcardmem": return p.ReadExpansionBoardMemory(uint.Parse(Arg(0)), uint.Parse(Arg(1)), m, w);
                case "writecardmem": return p.WriteExpansionBoardMemory(uint.Parse(Arg(0)), FromHex(Arg(1)), m, w);
                case "configure": return p.Configure(FromHex(Arg(0)), m, w);
                case "writeboard": return p.WriteExpansionBoard(uint.Parse(Arg(0)), uint.Parse(Arg(1)), uint.Parse(Arg(2)), m, w);
                case "probeevents": return p.ProbeEventChannel(m, w);
                case "eventstream": return p.SetEventStream(Arg(0) == "1", m, w);
                case "readeventstatus": return p.ReadEventChannelStatus(m, w);
                case "probeaudio": return p.ProbeAudio(m, w);
                case "readaudiostatus": return p.ReadAudioStatus(m, w);
                case "sdfreespace": return p.SdFreeSpace(m, w);
                case "sdlist": return p.SdListDirectory(Arg(1), uint.Parse(Arg(0)), m, w);
                case "sdinfo": return p.SdFileInfo(Arg(0), m, w);
                case "sddelete": return p.SdDelete(Arg(0), m, w);
                case "sddownload": return p.SdDownload(Arg(1), ulong.Parse(Arg(0)), m, w);
                case "sdabort": return p.SdAbort(m, w);
                case "readnames": return p.ReadNames(m, w);
                case "writenames": return p.WriteNames(new Names(Arg(0), Arg(1), Arg(2), Arg(3)), m, w);
                case "restorestocknames": return p.RestoreStockNames(m, w);
                case "rebootondisconnect": return p.SetRebootOnDisconnect(Arg(0) == "1", m, w);
                case "linklost": return p.LinkLost(Arg(0), m, w);
                // Queries: their answers are written before the deadline, below.
                case "macaddress":
                case "rewrittenbytes":
                case "sensorunavailable":
                case "exgmodes":
                case "raterows":
                case "settinggate":
                case "calibrations":
                case "calibrationwarnings":
                case "sdbackuppath":
                case "names":
                case "namecheck":
                case "if820unsupported":
                case "crc":
                case "memoryread":
                case "olderconfig":
                case "eventchannel":
                case "audio":
                case "firmwarerules":
                case "calibdump":
                case "inquiry":
                case "statusbytes":
                case "timeline":
                    return null!;
                default: throw new InvalidOperationException($"unknown call {op}");
            }
        }

        /// <summary>
        /// A configuration of the connected device with a trace's edits made, and the view the op asks of it
        /// (the answer line without its op).
        /// </summary>
        private static string ConfigView(LogAndStreamProtocol p, string op, string[] a)
        {
            using var c = p.EditConfiguration() ?? throw new InvalidOperationException("a configuration after the handshake");
            var edits = a.Length > 0 ? a[0] : "-";
            if (edits != "-")
            {
                foreach (var edit in edits.Split(','))
                {
                    var eq = edit.IndexOf('=');
                    var name = edit.Substring(0, eq);
                    var value = edit.Substring(eq + 1);
                    if (name.StartsWith("sensor:", StringComparison.Ordinal)) c.SetSensorEnabled(name.Substring(7), value != "0");
                    else if (name == "exgmode") c.SetExgMode(int.Parse(value));
                    else if (name == "eventchannel") c.SetEventChannel(value != "0");
                    else if (name == "audio") c.SetAudio(value != "0");
                    else if (name == "sampling") c.SetSamplingRate(double.Parse(value, System.Globalization.CultureInfo.InvariantCulture));
                    else c.Set(name, long.Parse(value));
                }
            }
            string Join(IEnumerable<string> parts, string sep) { var j = string.Join(sep, parts); return j.Length == 0 ? "none" : j; }
            switch (op)
            {
                case "sensorunavailable": return $"{a[1]}\t{c.SensorUnavailable(a[1]) ?? "none"}";
                case "settinggate": return $"{a[1]}\t{c.SettingGate(a[1]) ?? "none"}";
                case "exgmodes": return $"{c.ExgMode}\t{Join(c.ExgModes.Select(m => m.Label), "|")}\t{Hex(c.Bytes)}";
                default:
                    return $"{Join(c.RateRows.Select(r => $"{r.Sensor}:{Bits(r.Hz)}:{(r.Covers ? 1 : 0)}"), " ")}\t{Join(c.Problems, "|")}";
            }
        }

        private static List<string> QueryLines(LogAndStreamProtocol p, string op, string[] a)
        {
            var got = new List<string>();
            switch (op)
            {
                case "rewrittenbytes":
                {
                    var ranges = string.Join(" ", p.ConfigRewrittenRanges.Select(r => $"{r.Start}+{r.Length}/{r.Mask:x2}"));
                    got.Add($"rewrittenbytes	{(ranges.Length == 0 ? "none" : ranges)}");
                    break;
                }
                case "sensorunavailable":
                case "exgmodes":
                case "raterows":
                case "settinggate":
                    got.Add($"{op}\t{ConfigView(p, op, a)}");
                    break;
                case "macaddress":
                    got.Add($"macaddress\t{p.MacAddress ?? "none"}");
                    break;
                case "names":
                {
                    var r = p.NameRecord;
                    got.Add(r == null
                        ? "names\tnone"
                        : $"names\t{(r.Valid ? "1" : "0")}\t{r.Names.BtClassic}\t{r.Names.Ble}\t{r.Names.UsbProduct}\t{r.Names.UsbManufacturer}");
                    break;
                }
                case "namecheck":
                {
                    var field = (NameField)int.Parse(a[0]);
                    var text = a.Length > 1 ? a[1] : "";
                    got.Add($"namecheck\t{p.NameLimit(field)}\t{p.NameProblem(field, text) ?? "none"}\t{p.NamePreview(field, text)}\t{p.StockName(field)}");
                    break;
                }
                case "if820unsupported":
                    got.Add($"if820unsupported\t{p.If820Unsupported ?? "none"}");
                    break;
                case "crc":
                    got.Add($"crc\t{p.CrcMode}\t{p.CrcFailures}");
                    break;
                case "memoryread":
                {
                    var r = p.MemoryRead;
                    got.Add(r == null ? "memoryread\tnone" : $"memoryread\t{r.Command}\t{r.Offset}\t{Hex(r.Bytes)}");
                    break;
                }
                case "calibdump":
                {
                    var dump = p.CalibrationDump;
                    got.Add(dump == null ? "calibdump\tnone" : $"calibdump\t{Hex(dump)}");
                    break;
                }
                case "inquiry":
                {
                    var reply = p.InquiryResponse;
                    var ids = p.InquiryChannelIds;
                    got.Add(reply == null || ids == null ? "inquiry\tnone" : $"inquiry\t{Hex(reply)}\t{Hex(ids)}");
                    break;
                }
                case "statusbytes":
                {
                    var status = p.StatusBytes;
                    var pushed = p.StatusPushed;
                    got.Add(status == null || pushed == null ? "statusbytes\tnone" : $"statusbytes\t{Hex(status)}\t{(pushed.Value ? 1 : 0)}");
                    break;
                }
                case "olderconfig":
                {
                    using var c = p.EditOlderConfiguration();
                    got.Add(c == null ? "olderconfig\tnone" : $"olderconfig\t{Hex(c.Bytes)}");
                    break;
                }
                case "eventchannel":
                    got.Add($"eventchannel\t{Answer(p.EventChannel)}");
                    break;
                case "audio":
                    got.Add($"audio\t{Answer(p.Audio)}");
                    break;
                case "firmwarerules":
                {
                    // The bytes as a configuration of the connected device's, then its firmware's checks.
                    var device = p.DeviceIdentity;
                    Configuration? c = null;
                    try
                    {
                        if (device != null) c = new Configuration(FromHex(a.Length > 0 ? a[0] : ""), device);
                    }
                    catch (ArgumentException)
                    {
                        // Bytes that make no configuration.
                    }
                    using (c)
                        got.Add(c == null ? "firmwarerules\tnone" : $"firmwarerules\t{c.ApplyFirmwareRules(p)}\t{Hex(c.Bytes)}");
                    break;
                }
                case "sdbackuppath":
                    got.Add($"sdbackuppath\t{p.SdBackupPath(a.Length > 1 ? a[1] : "", a[0])}");
                    break;
                case "calibrations":
                    foreach (var c in p.Calibrations)
                        got.Add($"calibration\t{c.SensorId}\t{c.Range}\t{c.Sensor}\t{c.RangeLabel}\t{Bits(c.Values)}");
                    break;
                case "calibrationwarnings":
                    got.AddRange(WarningLines(p.CalibrationWarnings));
                    break;
                case "timeline":
                    // From the typed timeline, so that its reading of the values is checked too.
                    got.Add($"timeline\t{Bits(p.Timeline?.Values ?? NotPlaced)}");
                    break;
            }
            return got;
        }

        /// <summary>
        /// The C ABI's timeline values before a stream is placed (C ABI 32), which the binding gives as
        /// null: source 0, no wraps, and the core's quiet NaN (its bits 7ff8000000000000) for the rest.
        /// </summary>
        private static readonly double[] NotPlaced =
        {
            0, BitConverter.Int64BitsToDouble(0x7ff8000000000000), BitConverter.Int64BitsToDouble(0x7ff8000000000000), 0,
            BitConverter.Int64BitsToDouble(0x7ff8000000000000), BitConverter.Int64BitsToDouble(0x7ff8000000000000),
        };

        /// <summary>A calibrationwarnings call's answer: a line per warning, nothing when there are none.</summary>
        private static IEnumerable<string> WarningLines(IReadOnlyList<CalibrationWarning> warnings) =>
            warnings.Select(w => $"calibrationwarning\t{w.Key}\t{w.Message}");

        private static void ReplayProtocol(string[] lines)
        {
            using var p = new LogAndStreamProtocol();
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                var args = f.Skip(4).ToArray();
                var output = Call(p, f[1], long.Parse(f[2]), long.Parse(f[3]), args);
                var got = QueryLines(p, f[1], args);
                if (output != null)
                {
                    got.AddRange(output.Writes.Select(w => $"write\t{Hex(w)}"));
                    got.AddRange(EventLines(output.Events, p.Channels));
                }
                var deadline = p.NextDeadline;
                got.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline}");
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- SD traces -----------------------------------------------------------------------------

        private static void ReplaySdDataFile(string[] lines)
        {
            using var reader = new SdDataFile();
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                var expected = Expected(lines, i, out var end);
                if (f[1] == "calibrationwarnings")
                {
                    // A query: its answer is the warnings alone, with no events and no records line.
                    var warnings = WarningLines(reader.CalibrationWarnings).ToList();
                    Assert.True(expected.SequenceEqual(warnings), Difference($"the output of the call on line {i + 1}", expected, warnings));
                    i = end;
                    continue;
                }
                IReadOnlyList<Event> events;
                string? error = null;
                try
                {
                    events = f[1] switch
                    {
                        "receive" => reader.Receive(FromHex(f[2])),
                        "finish" => reader.Finish(),
                        _ => throw new InvalidOperationException($"unknown call {f[1]}"),
                    };
                }
                catch (SdDataFileException e)
                {
                    events = e.EventsBefore;
                    error = e.Message;
                }
                var got = EventLines(events, reader.Channels);
                if (error != null) got.Add($"event\terror\t{error}");
                got.Add($"records\t{reader.Records}\t{reader.DroppedRecords}");
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- SD session traces --------------------------------------------------------------------

        private static void ReplaySdSession(string[] lines)
        {
            using var session = new SdSession();
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                var got = new List<string>();
                if (f[1] == "choosefiles")
                {
                    try
                    {
                        got.Add(string.Join("\t", new[] { "files" }.Concat(SdSession.ChooseFiles(f.Skip(2)))));
                    }
                    catch (ArgumentException e)
                    {
                        got.Add($"refused\t{e.Message}");
                    }
                }
                else
                {
                    var events = f[1] switch
                    {
                        "startfile" => session.StartFile(f[2]),
                        "receive" => session.Receive(FromHex(f[2])),
                        "finishfile" => session.FinishFile(),
                        "finish" => session.Finish(),
                        _ => throw new InvalidOperationException($"unknown call {f[1]}"),
                    };
                    got.AddRange(EventLines(events, session.Channels));
                    got.Add($"records\t{session.Records}\t{session.DroppedRecords}");
                }
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- Factory report traces -----------------------------------------------------------------

        private static void ReplayFactoryReport(string[] lines)
        {
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call" && (f[1] == "parse" || f[1] == "verisenseparse"), $"line {i + 1}: {lines[i]}");
                var printed = Encoding.UTF8.GetString(FromHex(f[2]));
                var report = f[1] == "parse" ? FactoryTestReport.Parse(printed) : FactoryTestReport.ParseVerisense(printed);
                var got = new List<string>();
                var records = new[] { report.Fields }.Concat(report.Tests.Select(t => t.Fields)).ToList();
                for (var r = 0; r < records.Count; r++)
                {
                    got.Add($"record\t{r}");
                    foreach (var field in records[r])
                        got.Add(field.Value is string text
                            ? $"text\t{field.Key}\t{Hex(Encoding.UTF8.GetBytes(text))}"
                            : $"number\t{field.Key}\t{Bits((double)field.Value)}");
                }
                foreach (var failed in report.Failed) got.Add($"failed\t{failed.Number}\t{failed.Test ?? "none"}");
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- File records traces -------------------------------------------------------------------

        private static void ReplayFileRecords(string[] lines)
        {
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                string Arg(int k) => k < f.Length ? f[k] : "";
                var got = new List<string>();
                try
                {
                    FileRecords file;
                    switch (f[1])
                    {
                        case "eventfile": file = FileRecords.ParseEventFile(FromHex(Arg(2))); break;
                        case "audiowav":
                        {
                            // A length of 0 is one the host does not know: none given.
                            var length = long.Parse(Arg(2));
                            file = FileRecords.ParseAudioWavHeader(FromHex(Arg(3)), length == 0 ? (long?)null : length);
                            break;
                        }
                        case "audiofingerprint": file = FileRecords.ParseAudioFingerprintFile(FromHex(Arg(2))); break;
                        default: throw new InvalidOperationException($"line {i + 1}: unknown call {f[1]}");
                    }
                    var records = new[] { file.Header }.Concat(file.Records).ToList();
                    for (var r = 0; r < records.Count; r++)
                    {
                        got.Add($"record\t{r}");
                        foreach (var field in records[r])
                            got.Add(field.Value is string text
                                ? $"text\t{field.Key}\t{Hex(Encoding.UTF8.GetBytes(text))}"
                                : $"number\t{field.Key}\t{Bits((double)field.Value)}");
                    }
                }
                catch (ShimmerRefusedException e)
                {
                    got.Add($"refused\t{e.Message}");
                }
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- Button mode traces --------------------------------------------------------------------

        // The C ABI's codes, each the binding's value by name, so that a value mapped wrong fails.
        private static readonly ButtonLogging[] ButtonLoggings =
            { ButtonLogging.AsBefore, ButtonLogging.None, ButtonLogging.SinglePress, ButtonLogging.DoublePress };

        private static readonly ButtonMode[] ButtonModes =
        {
            ButtonMode.Legacy, ButtonMode.Disabled, ButtonMode.SinglePress, ButtonMode.DoublePress, ButtonMode.DoubleRecorded, ButtonMode.Recorded,
        };

        private static void ReplayButtonMode(string[] lines)
        {
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                var got = new List<string>();
                switch (f[1])
                {
                    case "split":
                    {
                        var parts = Configuration.SplitButtonMode(long.Parse(f[2]));
                        got.Add($"split\t{(parts.RecordsPresses ? 1 : 0)}\t{Array.IndexOf(ButtonLoggings, parts.Logging)}");
                        break;
                    }
                    case "join":
                    {
                        var mode = Configuration.JoinButtonMode(f[2] == "1", ButtonLoggings[int.Parse(f[3])]);
                        got.Add(mode == null ? "join\tnone" : $"join\t{Array.IndexOf(ButtonModes, mode.Value)}");
                        break;
                    }
                    case "canrecord":
                        got.Add($"canrecord\t{(Configuration.CanRecordPressesWith(ButtonLoggings[int.Parse(f[2])]) ? 1 : 0)}");
                        break;
                    case "withrecording":
                        got.Add($"withrecording\t{Configuration.WithPressRecording(long.Parse(f[2]), f[3] == "1")}");
                        break;
                    case "options":
                        got.AddRange(Configuration.ButtonLoggingOptions().Select(o => $"option\t{Array.IndexOf(ButtonLoggings, o.Logging)}\t{o.Label}"));
                        break;
                    default: throw new InvalidOperationException($"line {i + 1}: unknown call {f[1]}");
                }
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- Module update traces ----------------------------------------------------------------

        private static List<string> StepLines(IEnumerable<UpdateStep> steps)
        {
            var lines = new List<string>();
            foreach (var s in steps)
            {
                switch (s.Kind)
                {
                    case UpdateStepKind.Open: lines.Add($"step\topen\t{s.Attempt}"); break;
                    case UpdateStepKind.Reconnect: lines.Add($"step\treconnect\t{s.Attempt}"); break;
                    case UpdateStepKind.Drop: lines.Add("step\tdrop"); break;
                    case UpdateStepKind.Write: lines.Add($"step\twrite\t{s.Id}\t{(s.ToData ? 1 : 0)}\t{Hex(s.Data)}"); break;
                    case UpdateStepKind.Progress: lines.Add($"step\tprogress\t{s.Sent}\t{s.Total}"); break;
                    case UpdateStepKind.Status: lines.Add($"step\tstatus\t{s.Text}"); break;
                    case UpdateStepKind.Finished:
                    {
                        var r = s.Result!;
                        var service = r.Service == null ? -1 : (int)r.Service.Value;
                        var values = new long[] { r.Complete ? 1 : 0, r.Cancelled ? 1 : 0, r.Transient ? 1 : 0, r.Status ?? -1, r.Bytes, r.Crc32, r.Chunk, service, r.DurationMs };
                        lines.Add("step\tfinished\t" + string.Join("\t", values) + "\t" + r.Message);
                        break;
                    }
                }
            }
            return lines;
        }

        private static void ReplayIf820Update(string[] lines)
        {
            var header = lines[1].Split('\t');
            Assert.Equal("new", header[0]);
            using var u = new If820Update(FromHex(header[1]), int.Parse(header[2]));
            var i = 2;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                long N(int k) => long.Parse(f[k]);
                var steps = f[1] switch
                {
                    "start" => u.Start(N(2)),
                    "opened" => u.Opened((int)N(2), N(3) == 1 ? If820Service.Secure : If820Service.Plain, N(4)),
                    "openfailed" => u.OpenFailed((int)N(2), f.Length > 5 ? f[5] : "", N(3) == 1, N(4)),
                    "written" => u.Written((int)N(2), N(3) == 1, N(4)),
                    "status" => u.Status((int)N(2), N(3)),
                    "linklost" => u.LinkLost(N(2)),
                    "cancel" => u.Cancel(N(2)),
                    "tick" => u.Tick(N(2)),
                    _ => throw new InvalidOperationException($"line {i + 1}: unknown call {f[1]}"),
                };
                var got = StepLines(steps);
                var deadline = u.NextDeadline;
                got.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline}");
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- Dock traces ---------------------------------------------------------------------------

        private static Output? DockCall(DockProtocol d, string op, long m, long w, string[] a)
        {
            switch (op)
            {
                case "connect": return d.Connect(m, w);
                case "receive": return d.Receive(FromHex(a[0]), m, w);
                case "tick": return d.Tick(m, w);
                case "linklost": return d.LinkLost(a[0], m, w);
                case "readbattery": return d.ReadBattery(m, w);
                case "readclock": return d.ReadRealTimeClock(m, w);
                case "setclock": return d.SetRealTimeClock(m, w);
                case "readconfig": return d.ReadConfiguration(m, w);
                case "writeconfig": return d.WriteConfiguration(FromHex(a[0]), m, w);
                case "clockwithconfig":
                {
                    // A setting: it sends nothing, so only the deadline follows; read back as set.
                    var on = int.Parse(a[0]) != 0;
                    d.ClockWithConfiguration = on;
                    Assert.Equal(on, d.ClockWithConfiguration);
                    return null;
                }
                case "readmemory": return d.ReadExpansionBoardMemory(uint.Parse(a[0]), uint.Parse(a[1]), m, w);
                case "writememory": return d.WriteExpansionBoardMemory(uint.Parse(a[0]), FromHex(a[1]), m, w);
                case "readbtversion": return d.ReadBluetoothModuleVersion(m, w);
                case "factorytest": return d.StartFactoryTest(uint.Parse(a[0]), m, w);
                case "readclocksettime": return d.ReadClockSetTime(m, w);
                case "writeboardid": return d.WriteExpansionBoardId(uint.Parse(a[0]), FromHex(a[1]), m, w);
                case "enterbootloader": return d.EnterBootloader(uint.Parse(a[0]), m, w);
                case "writeboard": return d.WriteExpansionBoard(uint.Parse(a[0]), uint.Parse(a[1]), uint.Parse(a[2]), m, w);
                // Queries: their answers come first, below.
                case "clocksettime":
                case "identity":
                case "namesunsupported":
                case "readnames":
                case "buildnames":
                case "namecheck":
                case "calibrations":
                case "calibrationwarnings":
                case "rewrittenbytes":
                case "hostcalibrations":
                    return null;
                default: throw new InvalidOperationException($"unknown dock call {op}");
            }
        }

        /// <summary>A dock query's answer, the trace's lines before the call's writes and events.</summary>
        private static List<string> DockAnswer(DockProtocol d, string op, string[] a)
        {
            var got = new List<string>();
            switch (op)
            {
                case "identity":
                {
                    var i = d.DeviceIdentity;
                    var device = i == null
                        ? "none"
                        : string.Join("\t", i.HardwareVersion, i.FirmwareIdentifier, i.FirmwareMajor, i.FirmwareMinor, i.FirmwareInternal,
                            i.ExpansionBoardId, i.ExpansionBoardRevision, i.ExpansionBoardSpecial);
                    var config = d.ConfigurationBytes;
                    got.Add($"identity\t{d.MacAddress ?? "none"}\t{device}");
                    got.Add($"configuration\t{(config.Length == 0 ? "none" : Hex(config))}");
                    break;
                }
                case "namesunsupported":
                    got.Add($"namesunsupported\t{d.NamesUnsupported ?? "none"}");
                    break;
                // C ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
                case "calibrations":
                    foreach (var c in d.Calibrations)
                        got.Add($"calibration\t{c.SensorId}\t{c.Range}\t{c.Sensor}\t{c.RangeLabel}\t{Bits(c.Values)}");
                    break;
                case "calibrationwarnings":
                    got.AddRange(WarningLines(d.CalibrationWarnings));
                    break;
                case "rewrittenbytes":
                {
                    var ranges = string.Join(" ", d.ConfigRewrittenRanges.Select(r => $"{r.Start}+{r.Length}/{r.Mask:x2}"));
                    got.Add($"rewrittenbytes\t{(ranges.Length == 0 ? "none" : ranges)}");
                    break;
                }
                // C ABI 49: a new configuration of the docked device given the card's calibration
                // file ("-" gives nothing), then each edit in order: a setting's key and number, or a
                // calibration typed for a range.
                case "hostcalibrations":
                {
                    using var c = d.EditConfiguration() ?? throw new InvalidOperationException("a configuration once it is read");
                    var taken = c.ApplyCalibrationDump(a[0] == "-" ? Array.Empty<byte>() : FromHex(a[0]));
                    if (a[1] != "-")
                    {
                        foreach (var edit in a[1].Split(','))
                        {
                            var eq = edit.IndexOf('=');
                            var (name, value) = (edit.Substring(0, eq), edit.Substring(eq + 1));
                            if (name.StartsWith("calibration:", StringComparison.Ordinal))
                            {
                                var f = name.Substring("calibration:".Length).Split(':');
                                var v = value.Split(';').Select(x => double.Parse(x, CultureInfo.InvariantCulture)).ToArray();
                                c.SetCalibrationForRange(uint.Parse(f[0]), uint.Parse(f[1]), v.Take(3).ToArray(), v.Skip(3).Take(3).ToArray(),
                                    v.Skip(6).ToArray(), long.Parse(f[2]));
                            }
                            else
                            {
                                c.Set(name, long.Parse(value));
                            }
                        }
                    }
                    var dump = c.CalibrationDump;
                    got.Add($"hostcalibrations\t{taken}\t{Hex(c.Bytes)}\t{(dump == null ? "none" : Hex(dump))}");
                    break;
                }
                case "clocksettime":
                    got.Add($"clocksettime\t{(d.ClockSetTime is long ms ? Bits((double)ms) : "none")}");
                    break;
                case "readnames":
                {
                    var valid = d.ReadNames(FromHex(a[0]));
                    var r = d.NameRecord!;
                    Assert.Equal(valid, r.Valid);
                    var n = r.Names;
                    got.Add($"names\t{(valid ? "1" : "0")}\t{n.BtClassic}\t{n.Ble}\t{n.UsbProduct}\t{n.UsbManufacturer}\t{d.NamesProblem ?? "none"}");
                    break;
                }
                case "buildnames":
                {
                    var record = d.BuildNames(new Names(a[0], a[1], a[2], a[3]));
                    got.Add($"record\t{(record == null ? "none" : Hex(record))}");
                    break;
                }
                case "namecheck":
                {
                    var field = (NameField)int.Parse(a[0]);
                    var text = a[1];
                    got.Add($"namecheck\t{d.NameLimit(field)}\t{d.NameProblem(field, text) ?? "none"}\t{d.NamePreview(field, text)}\t{d.StockName(field)}");
                    break;
                }
            }
            return got;
        }

        /// <summary>A dock's events in the trace's form: the protocol's, and its own two from their typed results.</summary>
        private static List<string> DockEventLines(IEnumerable<Event> events)
        {
            var lines = new List<string>();
            foreach (var e in events)
            {
                switch (e.Type)
                {
                    case EventType.ExpansionBoardMemory:
                        lines.Add($"event\tmemory\t{Bits((double)e.MemoryOffset!.Value)}\t{Hex(e.Packet!)}");
                        break;
                    case EventType.DockResult:
                    {
                        var result = DockResult.Of(e)!;
                        lines.Add($"event\tdockresult\t{Bits(result.Values)}\t{result.Message}");
                        break;
                    }
                    default:
                        lines.AddRange(EventLines(new[] { e }, Array.Empty<Channel>()));
                        break;
                }
            }
            return lines;
        }

        private static void ReplayDock(string[] lines)
        {
            using var d = new DockProtocol();
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                var args = f.Skip(4).ToArray();
                var got = DockAnswer(d, f[1], args);
                var output = DockCall(d, f[1], long.Parse(f[2]), long.Parse(f[3]), args);
                if (output != null)
                {
                    got.AddRange(output.Writes.Select(w => $"write\t{Hex(w)}"));
                    got.AddRange(DockEventLines(output.Events));
                }
                var deadline = d.NextDeadline;
                got.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline}");
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- Smart dock traces ---------------------------------------------------------------------

        private static Output? SmartDockCall(SmartDockProtocol b, string op, long m, long w, string[] a)
        {
            switch (op)
            {
                case "connect": return b.Connect(m, w);
                case "receive": return b.Receive(FromHex(a[0]), m, w);
                case "tick": return b.Tick(m, w);
                case "linklost": return b.LinkLost(a[0], m, w);
                case "readoccupancy": return b.ReadOccupancy(m, w);
                case "readactiveslot": return b.ReadActiveSlot(m, w);
                case "selectslot": return b.SelectSlot(uint.Parse(a[0]), (SlotAccess)int.Parse(a[1]), m, w);
                case "disconnectall": return b.DisconnectAllSlots(m, w);
                case "base": return null; // a query: its answer comes first, below
                default: throw new InvalidOperationException($"unknown base call {op}");
            }
        }

        /// <summary>A base's events in the trace's form: the protocol's, and its own from their typed values.</summary>
        private static List<string> SmartDockEventLines(IEnumerable<Event> events)
        {
            var lines = new List<string>();
            foreach (var e in events)
            {
                switch (e.Type)
                {
                    case EventType.Occupancy:
                        lines.Add($"event\toccupancy\t{Bits(e.Occupancy!.Select(held => held ? 1.0 : 0.0))}");
                        break;
                    case EventType.ActiveSlot:
                        lines.Add($"event\tactiveslot\t{Bits(ActiveSlot.ValuesOf(ActiveSlot.Of(e)))}");
                        break;
                    case EventType.SmartDockRestarted:
                        lines.Add("event\trestarted");
                        break;
                    case EventType.SmartDockResult:
                    {
                        var result = SmartDockResult.Of(e)!;
                        lines.Add($"event\tbaseresult\t{Bits(result.Values)}\t{result.Message}");
                        break;
                    }
                    default:
                        lines.AddRange(EventLines(new[] { e }, Array.Empty<Channel>()));
                        break;
                }
            }
            return lines;
        }

        /// <summary>A base's trace, and its uart calls through a DockProtocol for the Shimmer's UART:
        /// a new one at each uartconnect.</summary>
        private static void ReplaySmartDock(string[] lines)
        {
            using var b = new SmartDockProtocol();
            DockProtocol? uart = null;
            try
            {
                var i = 1;
                while (i < lines.Length)
                {
                    var f = lines[i].Split('\t');
                    Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                    var args = f.Skip(4).ToArray();
                    var (m, w) = (long.Parse(f[2]), long.Parse(f[3]));
                    var got = new List<string>();
                    long? deadline;
                    if (f[1].StartsWith("uart", StringComparison.Ordinal))
                    {
                        var op = f[1].Substring("uart".Length);
                        if (op == "connect")
                        {
                            uart?.Dispose();
                            uart = new DockProtocol();
                        }
                        got.AddRange(DockAnswer(uart!, op, args));
                        var output = DockCall(uart!, op, m, w, args);
                        if (output != null)
                        {
                            got.AddRange(output.Writes.Select(x => $"write\t{Hex(x)}"));
                            got.AddRange(DockEventLines(output.Events));
                        }
                        deadline = uart!.NextDeadline;
                    }
                    else
                    {
                        if (f[1] == "base")
                        {
                            var v = b.SmartDockVersion;
                            var version = v == null ? "none" : string.Join("\t", v.Hardware, v.FirmwareIdentifier, v.Major, v.Minor, v.Internal);
                            got.Add($"base\t{version}\t{b.SlotCount}");
                        }
                        var output = SmartDockCall(b, f[1], m, w, args);
                        if (output != null)
                        {
                            got.AddRange(output.Writes.Select(x => $"write\t{Hex(x)}"));
                            got.AddRange(SmartDockEventLines(output.Events));
                        }
                        deadline = b.NextDeadline;
                    }
                    got.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline}");
                    var expected = Expected(lines, i, out var end);
                    Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                    i = end;
                }
            }
            finally
            {
                uart?.Dispose();
            }
        }

        // --- Span traces ---------------------------------------------------------------------------

        /// <summary>The core's quiet NaN (its bits 7ff8000000000000), as a trace writes a spectrum's point not measured.</summary>
        private static readonly double QuietNaN = BitConverter.Int64BitsToDouble(0x7ff8000000000000);

        private static Output? SpanCall(SpanProtocol s, string op, long m, long w, string[] a)
        {
            uint U(int i) => uint.Parse(a[i], CultureInfo.InvariantCulture);
            int I(int i) => int.Parse(a[i], CultureInfo.InvariantCulture);
            switch (op)
            {
                case "connect": return s.Connect(m, w);
                case "receive": return s.Receive(FromHex(a[0]), m, w);
                case "tick": return s.Tick(m, w);
                case "linklost": return s.LinkLost(a[0], m, w);
                case "readsettings": return s.ReadSettings(m, w);
                case "writesettings": return s.WriteSettings(new SpanSettings(I(0), I(1), I(2), I(3)), m, w);
                case "spectrumscan": return s.SpectrumScan(m, w);
                case "send": return s.Send(U(0), FromHex(a[1]), m, w);
                case "requestdata": return s.RequestData(U(0), m, w);
                case "requeststatus": return s.RequestStatus(U(0), m, w);
                case "startrecording": return s.StartRecording(U(0), U(1), m, w);
                case "stoprecording": return s.StopRecording(U(0), m, w);
                case "stopall": return s.StopAll(U(0), m, w);
                case "testcommand": return s.TestCommand(U(0), (SpanTest)U(1), U(2), m, w);
                case "sync": return s.Sync(U(0), m, w);
                case "sweep": s.SetSweep(U(0), U(1)); return null; // sends nothing; its times are only the line's
                case "span": return null; // a query: its answer comes first, below
                default: throw new InvalidOperationException($"unknown Span call {op}");
            }
        }

        /// <summary>A radio frame's seven values, in a trace's order.</summary>
        private static double[] FrameValues(RadioFrame f) =>
            new double[] { f.Destination, f.Source, f.Am, f.RssiRaw, f.RssiDbm, f.MonotonicMs, f.WallMs };

        /// <summary>A Span's events in the trace's form: the protocol's, and its own seven from their typed fields.</summary>
        private static List<string> SpanEventLines(IEnumerable<Event> events)
        {
            var lines = new List<string>();
            foreach (var e in events)
            {
                switch (e.Type)
                {
                    case EventType.SpanSettings:
                    {
                        var st = SpanSettings.Of(e)!;
                        lines.Add($"event\tspansettings\t{Bits(new double[] { st.Channel, st.Group, st.Address, st.WindowTicks })}");
                        break;
                    }
                    case EventType.Spectrum:
                        lines.Add($"event\tspectrum\t{Bits(e.Spectrum!.Select(v => v ?? QuietNaN))}");
                        break;
                    case EventType.NodeData:
                    {
                        var d = NodeData.Of(e)!;
                        var values = FrameValues(RadioFrame.Of(e)!).Concat(new double[] { d.GsrRange, d.GsrAdc, d.HeartRate ?? -1 });
                        lines.Add($"event\tnodedata\t{Bits(values)}\t{Hex(RadioFrame.Of(e)!.Payload)}");
                        break;
                    }
                    case EventType.NodeStatus:
                    {
                        var st = NodeStatus.Of(e)!;
                        var values = FrameValues(RadioFrame.Of(e)!).Concat(new double[] { st.Status, st.BatteryAdc, st.Charger, st.UsedKib ?? -1 });
                        lines.Add($"event\tnodestatus\t{Bits(values)}\t{Hex(RadioFrame.Of(e)!.Payload)}");
                        break;
                    }
                    case EventType.RadioFrame:
                        lines.Add($"event\tradioframe\t{Bits(FrameValues(RadioFrame.Of(e)!))}\t{Hex(RadioFrame.Of(e)!.Payload)}");
                        break;
                    case EventType.PowerOnReset:
                        lines.Add("event\tpoweronreset");
                        break;
                    case EventType.SpanResult:
                    {
                        var result = SpanResult.Of(e)!;
                        lines.Add($"event\tspanresult\t{Bits(result.Values)}\t{result.Message}");
                        break;
                    }
                    default:
                        lines.AddRange(EventLines(new[] { e }, Array.Empty<Channel>()));
                        break;
                }
            }
            return lines;
        }

        /// <summary>A Span query's answer, the trace's line before the call's output.</summary>
        private static List<string> SpanAnswer(SpanProtocol s, string op)
        {
            var got = new List<string>();
            if (op != "span") return got;
            var v = s.SpanVersion;
            var version = v == null ? "none" : string.Join("\t", v.Hardware, v.FirmwareIdentifier, v.Major, v.Minor, v.Internal);
            var st = s.Settings;
            var settings = st == null ? "none" : string.Join("\t", st.Channel, st.Group, st.Address, st.WindowTicks);
            got.Add($"span\t{version}\t{settings}");
            return got;
        }

        /// <summary>A Span trace through one SpanProtocol.</summary>
        private static void ReplaySpan(string[] lines)
        {
            using var s = new SpanProtocol();
            var i = 1;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                var args = f.Skip(4).ToArray();
                var got = SpanAnswer(s, f[1]);
                var output = SpanCall(s, f[1], long.Parse(f[2], CultureInfo.InvariantCulture), long.Parse(f[3], CultureInfo.InvariantCulture), args);
                if (output != null)
                {
                    got.AddRange(output.Writes.Select(x => $"write\t{Hex(x)}"));
                    got.AddRange(SpanEventLines(output.Events));
                }
                var deadline = s.NextDeadline;
                got.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline}");
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        // --- Verisense session traces --------------------------------------------------------------

        private static readonly string[] VerisenseCauses = { "timeout", "linklost", "unexpectedreply", "refused" };
        /// <summary>A session's queries (C ABI 51, the last five 53) by the traces' names: the test's own table, not the binding's names.</summary>
        private static readonly string[] VerisenseQueries =
        {
            "status", "status2", "time", "set_time", "ble_link_parameters", "ble_link_optimisation",
            "pending_events", "event_log", "record_buffer_details", "rwc_schedule", "flash_lookup_table",
            "production_config", "operational_config",
        };

        private static string Number(double v) => v.ToString(System.Globalization.CultureInfo.InvariantCulture);

        /// <summary>
        /// A trace's debug command request, [header][length, 2 bytes][mode][arguments], as the command
        /// and its arguments: the first one byte, or two LSB first; the second two, LSB first; 0 where absent.
        /// </summary>
        private static (VerisenseDebugCommand Command, int Arg0, int Arg1) DebugCommandArguments(byte[] request)
        {
            static int LittleEndian(byte[] bytes, int from, int to)
            {
                var n = 0;
                for (var k = Math.Min(to, bytes.Length) - 1; k >= from; k--) n = (n << 8) | bytes[k];
                return n;
            }
            return ((VerisenseDebugCommand)request[3], LittleEndian(request, 4, 6), LittleEndian(request, 6, 8));
        }

        private static List<string> VerisenseLines(VerisenseSession s, VerisenseOutput output)
        {
            var lines = output.Writes.Select(w => $"write\t{(w.WithResponse ? 1 : 0)}\t{Hex(w.Data)}").ToList();
            foreach (var e in output.Events)
            {
                switch (e.Kind)
                {
                    case VerisenseEventKind.StateChanged: lines.Add($"event\tstate\t{StateName(e.State!.Value)}"); break;
                    case VerisenseEventKind.Ready:
                    {
                        lines.Add("event\tready");
                        var production = s.Production;
                        lines.Add($"production\t{production?.Count ?? 0}");
                        if (production != null)
                            foreach (var field in production)
                                lines.Add(field.Value is string text ? $"text\t{field.Key}\t{text}" : $"number\t{field.Key}\t{Bits((double)field.Value)}");
                        var operational = s.Operational;
                        lines.Add(operational == null ? "operational\tnone" : $"operational\t{Hex(operational)}");
                        break;
                    }
                    case VerisenseEventKind.Result:
                    {
                        var request = e.Request switch
                        {
                            VerisenseRequest.StartStreaming => "start_streaming",
                            VerisenseRequest.StopStreaming => "stop_streaming",
                            _ => "write_operational_config",
                        };
                        lines.Add($"event\tresult\t{request}\t{(e.Complete ? 1 : 0)}\t{e.Text}");
                        break;
                    }
                    case VerisenseEventKind.Stream: lines.Add($"event\tstream\t{Hex(e.Data)}"); break;
                    case VerisenseEventKind.SyncData: lines.Add($"event\tsyncdata\t{e.Index}\t{Hex(e.Data)}"); break;
                    case VerisenseEventKind.SyncResult: lines.Add($"event\tsyncresult\t{(e.Complete ? 1 : 0)}\t{e.Payloads}\t{e.Text}"); break;
                    case VerisenseEventKind.Discarded: lines.Add($"event\tdiscarded\t{e.Text}"); break;
                    case VerisenseEventKind.Error: lines.Add($"event\terror\t{VerisenseCauses[(int)e.Cause!.Value]}\t{e.Text}"); break;
                    // The seven of C ABI 23, each from its typed properties and the binding's own names.
                    case VerisenseEventKind.Calibration:
                        lines.Add($"event\tcalibration\t{(e.Blocks == null ? "none" : e.Blocks.Value.ToString())}\t{Hex(e.Data)}");
                        break;
                    case VerisenseEventKind.PpgLedTestFailed:
                    {
                        var support = e.HasMax86xxx == null ? "unknown" : e.HasMax86xxx.Value ? "1" : "0";
                        lines.Add($"event\tppgledtestfailed\t{e.PpgLedTestFailure!.Value.Name()}\t{support}");
                        break;
                    }
                    case VerisenseEventKind.DebugReply: lines.Add($"event\tdebugreply\t{e.DebugCommand!.Value.Name()}\t{Hex(e.Data)}"); break;
                    case VerisenseEventKind.PayloadCrcErrors:
                        lines.Add($"event\tpayloadcrcerrors\t{e.BankIndexes.Count}\t{string.Join(",", e.BankIndexes)}");
                        break;
                    case VerisenseEventKind.FactoryTestReportText:
                        lines.Add($"event\tfactorytestreporttext\t{Hex(Encoding.UTF8.GetBytes(e.Text))}");
                        break;
                    case VerisenseEventKind.FactoryTestReport:
                        lines.Add($"event\tfactorytestreport\t{(int)e.Outcome!.Value}\t{Hex(Encoding.UTF8.GetBytes(e.Text))}");
                        break;
                    case VerisenseEventKind.OperationResult:
                    {
                        // A debug command by its own name, a hardware test by its number; the others by the
                        // operation's, with neither.
                        var operation = e.Operation!.Value;
                        Assert.Equal(operation == VerisenseOperation.DebugCommand, e.DebugCommand != null);
                        Assert.Equal(operation == VerisenseOperation.HardwareTest, e.HardwareTest != null);
                        var name = operation switch
                        {
                            VerisenseOperation.DebugCommand => e.DebugCommand!.Value.Name(),
                            VerisenseOperation.HardwareTest => $"{operation.Name()}_{(int)e.HardwareTest!.Value}",
                            _ => operation.Name(),
                        };
                        lines.Add($"event\toperation\t{name}\t{(e.Complete ? 1 : 0)}\t{e.Text}");
                        break;
                    }
                    // The three of C ABI 53.
                    case VerisenseEventKind.Throughput:
                    {
                        var t = e.Throughput!;
                        lines.Add($"event\tthroughput\t{Bits(new[] { t.Bytes, t.Chunks, t.ElapsedMs, t.BytesPerSecond })}");
                        break;
                    }
                    case VerisenseEventKind.HubFirmwareProgress: lines.Add($"event\thubfirmwareprogress\t{e.Page}\t{e.Pages}"); break;
                    case VerisenseEventKind.HubFirmwareVersion: lines.Add($"event\thubfirmwareversion\t{e.Text}"); break;
                    case VerisenseEventKind.QueryResult:
                    {
                        // Its bytes are there only where the device answered.
                        var query = e.Query!.Value;
                        Assert.Equal(VerisenseQueries[(int)query], query.Name());
                        Assert.True(e.Answered || e.Data.Length == 0);
                        lines.Add($"event\tquery\t{query.Name()}\t{(e.Complete ? 1 : 0)}\t{(e.Answered ? Hex(e.Data) : "none")}\t{e.Text}");
                        break;
                    }
                    default: throw new InvalidOperationException($"no trace line for {e.Kind}");
                }
            }
            var deadline = s.NextDeadline;
            lines.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline}");
            return lines;
        }

        private static void ReplayVerisenseSession(string[] lines)
        {
            var s = new VerisenseSession();
            VerisenseConnectRetry? retry = null;
            try
            {
                var i = 1;
                while (i < lines.Length)
                {
                    var f = lines[i].Split('\t');
                    Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                    long T() => long.Parse(f[2]);
                    var got = new List<string>();
                    switch (f[1])
                    {
                        case "connect": got = VerisenseLines(s, s.Connect(T())); break;
                        case "receive": got = VerisenseLines(s, s.Receive(FromHex(f[3]), T())); break;
                        case "tick": got = VerisenseLines(s, s.Tick(T())); break;
                        case "linklost": got = VerisenseLines(s, s.LinkLost(T())); break;
                        case "start": got = VerisenseLines(s, s.StartStreaming(T())); break;
                        case "stop": got = VerisenseLines(s, s.StopStreaming(T())); break;
                        case "writeconfig": got = VerisenseLines(s, s.WriteOperationalConfig(FromHex(f[3]), T())); break;
                        case "sync": got = VerisenseLines(s, s.Sync(T())); break;
                        case "readcalibration": got = VerisenseLines(s, s.ReadCalibration(T())); break;
                        case "writecalibration": got = VerisenseLines(s, s.WriteCalibration(FromHex(f[3]), T())); break;
                        case "ppgledtest": got = VerisenseLines(s, s.Max86xxxLedTest(f[3] == "1", T())); break;
                        case "debugcommand":
                        {
                            var request = FromHex(f[3]);
                            var (command, arg0, arg1) = DebugCommandArguments(request);
                            got = VerisenseLines(s, request.Length > 4 ? s.DebugCommand(command, arg0, arg1, T()) : s.DebugCommand(command, T()));
                            break;
                        }
                        case "factorytestreport":
                        {
                            int N(int k) => int.Parse(f[k]);
                            var quietMs = long.Parse(f[7]);
                            got = VerisenseLines(s, quietMs == VerisenseSession.ReportQuietMs
                                ? s.RunFactoryTestReport(N(3), N(4), N(5), N(6), T())
                                : s.RunFactoryTestReport(N(3), N(4), N(5), N(6), quietMs, T()));
                            break;
                        }
                        case "stopfactorytestreport": got = VerisenseLines(s, s.StopFactoryTestReport(T())); break;
                        case "writeproductionconfig": got = VerisenseLines(s, s.WriteProductionConfig(FromHex(f[3]), T())); break;
                        case "hardwaretest":
                            got = VerisenseLines(s, s.RunHardwareTest((VerisenseHardwareTest)int.Parse(f[3]), int.Parse(f[4]), int.Parse(f[5]), int.Parse(f[6]), T()));
                            break;
                        case "enterdfumode": got = VerisenseLines(s, s.EnterDfuMode((VerisenseLink)int.Parse(f[3]), T())); break;
                        case "throughputtest": got = VerisenseLines(s, s.RunThroughputTest(int.Parse(f[3]), T())); break;
                        case "uploadhubfirmware": got = VerisenseLines(s, s.UploadHubFirmware(FromHex(f[4]), (VerisenseLink)int.Parse(f[3]), T())); break;
                        case "query":
                            got = VerisenseLines(s, f[3] == "set_time"
                                ? s.SetTime(long.Parse(f[4]), T())
                                : s.Query((VerisenseQuery)Array.IndexOf(VerisenseQueries, f[3]), T()));
                            break;
                        case "new": s.Dispose(); s = new VerisenseSession(); break;
                        case "retry": retry?.Dispose(); retry = new VerisenseConnectRetry(int.Parse(f[2])); break;
                        case "retrybegin": retry!.Begin(); break;
                        case "retrycancel": retry!.Cancel(); break;
                        case "retryfailed":
                        {
                            var r = retry!.Failed(f[2] == "other" ? null : (VerisenseCause?)Array.IndexOf(VerisenseCauses, f[2]));
                            got.Add(r.Again ? $"again\t{r.Retry}\t{r.Reason}" : r.Cancelled ? "cancelled" : "giveup");
                            break;
                        }
                        default: throw new InvalidOperationException($"line {i + 1}: unknown call {f[1]}");
                    }
                    var expected = Expected(lines, i, out var end);
                    Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                    i = end;
                }
            }
            finally
            {
                s.Dispose();
                retry?.Dispose();
            }
        }

        // --- Verisense DFU traces ------------------------------------------------------------------

        private static List<string> VerisenseDfuLines(VerisenseDfu d, IEnumerable<VerisenseDfuStep> steps)
        {
            var lines = new List<string>();
            foreach (var s in steps)
            {
                switch (s.Kind)
                {
                    case VerisenseDfuStepKind.Write:
                    {
                        var channel = s.Channel switch
                        {
                            VerisenseDfuChannel.Serial => "serial",
                            VerisenseDfuChannel.ControlPoint => "controlpoint",
                            VerisenseDfuChannel.Packet => "packet",
                            _ => "buttonless",
                        };
                        lines.Add($"step\twrite\t{s.Id}\t{channel}\t{Hex(s.Data)}");
                        break;
                    }
                    case VerisenseDfuStepKind.Progress: lines.Add($"step\tprogress\t{(s.InitPacket ? "init" : "firmware")}\t{s.Sent}\t{s.Total}"); break;
                    case VerisenseDfuStepKind.Status: lines.Add($"step\tstatus\t{s.Text}"); break;
                    case VerisenseDfuStepKind.Log: lines.Add($"step\tlog\t{s.Text}"); break;
                    case VerisenseDfuStepKind.Finished:
                    {
                        var r = s.Result!;
                        var values = new long[] { r.Complete ? 1 : 0, r.Cancelled ? 1 : 0, r.Transient ? 1 : 0, r.Result ?? -1, r.ExtendedError ?? -1, r.FirmwareBytes };
                        lines.Add("step\tfinished\t" + string.Join("\t", values) + "\t" + r.Message);
                        break;
                    }
                }
            }
            var deadline = d.NextDeadline;
            lines.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline}");
            return lines;
        }

        private static void ReplayVerisenseDfu(string[] lines)
        {
            VerisenseDfu? d = null;
            VerisenseDfuAttempts? a = null;
            try
            {
                var i = 1;
                while (i < lines.Length)
                {
                    var f = lines[i].Split('\t');
                    Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                    int N(int k) => int.Parse(f[k]);
                    string Attempt() => $"attempt\t{a!.Attempt}\t{a.Total}";
                    var got = new List<string>();
                    switch (f[1])
                    {
                        case "secure":
                            d?.Dispose();
                            d = f[2] == "serial"
                                ? VerisenseDfu.Serial(FromHex(f[8]), FromHex(f[9]), N(5), N(6), N(7))
                                : VerisenseDfu.Ble(FromHex(f[8]), FromHex(f[9]), N(3), N(4), N(5), N(6), N(7));
                            break;
                        case "buttonless": d?.Dispose(); d = VerisenseDfu.Buttonless(); break;
                        case "start": got = VerisenseDfuLines(d!, d!.Start(N(2))); break;
                        case "received": got = VerisenseDfuLines(d!, d!.Received(FromHex(f[3]), N(2))); break;
                        case "written": got = VerisenseDfuLines(d!, d!.Written(N(2), N(3) == 1, N(4))); break;
                        case "linklost": got = VerisenseDfuLines(d!, d!.LinkLost(N(2))); break;
                        case "cancel": got = VerisenseDfuLines(d!, d!.Cancel(N(2))); break;
                        case "tick": got = VerisenseDfuLines(d!, d!.Tick(N(2))); break;
                        case "writesize": got.Add($"writesize\t{d!.WriteSize}"); break;
                        case "attempts":
                            a?.Dispose();
                            a = new VerisenseDfuAttempts(f[2] == "enterdfumode" ? VerisenseDfuStage.EnterDfuMode : VerisenseDfuStage.Transfer, N(3));
                            got.Add(Attempt());
                            break;
                        case "attemptfailed":
                        {
                            var retry = a!.Failed(new VerisenseDfuResult(N(2) == 1, N(3) == 1, N(4) == 1, null, null, 0, ""));
                            got.Add(retry == null ? "retry\tnone" : $"retry\t{retry.Attempt}\t{retry.DelayMs}\t{retry.Status}");
                            got.Add(Attempt());
                            break;
                        }
                        default: throw new InvalidOperationException($"line {i + 1}: unknown call {f[1]}");
                    }
                    var expected = Expected(lines, i, out var end);
                    Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                    i = end;
                }
            }
            finally
            {
                d?.Dispose();
                a?.Dispose();
            }
        }

        // --- Reconnect traces -----------------------------------------------------------------------

        private static List<string> ReconnectLines(Reconnector r, IEnumerable<ReconnectAction> actions)
        {
            var lines = new List<string>();
            foreach (var a in actions)
            {
                switch (a.Kind)
                {
                    case ReconnectActionKind.StartAttempt: lines.Add($"action\tstart\t{a.Attempt}"); break;
                    case ReconnectActionKind.AbandonAttempt:
                        lines.Add($"action\tabandon\t{a.Attempt}\t" + a.Reason switch
                        {
                            AbandonReason.Timeout => "timeout",
                            AbandonReason.Cancelled => "cancelled",
                            var other => throw new InvalidOperationException($"no reason {other}"),
                        });
                        break;
                    case ReconnectActionKind.AttemptFailed:
                        lines.Add($"action\tfailed\t{a.Attempt}\t{(a.TimedOut ? 1 : 0)}\t{(a.NextDelayMs is long ms ? ms.ToString(CultureInfo.InvariantCulture) : "none")}");
                        break;
                    case ReconnectActionKind.CloseLateLink: lines.Add($"action\tcloselate\t{a.Attempt}"); break;
                    case ReconnectActionKind.Finished:
                        lines.Add("action\tfinished\t" + a.Outcome switch
                        {
                            ReconnectOutcome.Connected => "connected",
                            ReconnectOutcome.Cancelled => "cancelled",
                            ReconnectOutcome.GaveUp => "gaveup",
                            var other => throw new InvalidOperationException($"no outcome {other}"),
                        });
                        break;
                }
            }
            var deadline = r.NextDeadline;
            lines.Add(deadline == null ? "deadline\tnone" : $"deadline\t{deadline.Value.ToString(CultureInfo.InvariantCulture)}");
            return lines;
        }

        private static void ReplayReconnect(string[] lines)
        {
            var p = lines[1].Split('\t');
            Assert.Equal("new", p[0]);
            long L(string s) => long.Parse(s, CultureInfo.InvariantCulture);
            var maxAttempts = L(p[7]);
            var maxDuration = L(p[8]);
            var policy = new ReconnectPolicy
            {
                InitialDelayMs = L(p[1]),
                RetryDelayMs = L(p[2]),
                BackoffFactor = double.Parse(p[3], CultureInfo.InvariantCulture),
                MaxDelayMs = L(p[4]),
                AttemptTimeoutMs = L(p[5]),
                SettleMs = L(p[6]),
                MaxAttempts = maxAttempts < 0 ? (int?)null : (int)maxAttempts,
                MaxDurationMs = maxDuration < 0 ? (long?)null : maxDuration,
            };
            using var r = new Reconnector(policy, L(p[9]));
            var i = 2;
            while (i < lines.Length)
            {
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                bool? After(string s) => s == "-1" ? (bool?)null : s == "1";
                var got = f[1] switch
                {
                    "resume" => new List<string>
                    {
                        "resume\t" + StreamResume.Plan(f[2] == "1", f[3] == "1", After(f[4]), After(f[5])) switch
                        {
                            StreamResumeAction.None => "none",
                            StreamResumeAction.StartStreaming => "start",
                            StreamResumeAction.StartStreamingAndLogging => "startandlog",
                            var other => throw new InvalidOperationException($"no resume {other}"),
                        },
                    },
                    "tick" => ReconnectLines(r, r.Tick(L(f[2]))),
                    "succeeded" => ReconnectLines(r, r.AttemptSucceeded(int.Parse(f[2], CultureInfo.InvariantCulture), L(f[3]))),
                    "failed" => ReconnectLines(r, r.AttemptFailed(int.Parse(f[2], CultureInfo.InvariantCulture), L(f[3]))),
                    "cancel" => ReconnectLines(r, r.Cancel()),
                    _ => throw new InvalidOperationException($"line {i + 1}: unknown call {f[1]}"),
                };
                var expected = Expected(lines, i, out var end);
                Assert.True(expected.SequenceEqual(got), Difference($"the output of the call on line {i + 1}", expected, got));
                i = end;
            }
        }

        /// <summary>Where two runs of lines first differ, for a failure's message.</summary>
        internal static string Difference(string what, IReadOnlyList<string> expected, IReadOnlyList<string> got)
        {
            var k = 0;
            while (k < expected.Count && k < got.Count && expected[k] == got[k]) k++;
            string At(IReadOnlyList<string> l) => k < l.Count ? (l[k].Length > 300 ? l[k].Substring(0, 300) + "..." : l[k]) : "(nothing)";
            return $"{what}: line {k + 1} of {expected.Count} expected\n  {At(expected)}\nbut was\n  {At(got)}";
        }
    }
}
