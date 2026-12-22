// C ABI 47: an ExG register bank replaced in the configuration under edit, the CRC a module image
// is checked against, why a module may not be updated as a code, and the platform that wrote a name
// record. Each on a device a conformance trace connects.

using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class Abi47Tests
    {
        private static readonly byte[] Bank = { 0x02, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03 };

        /// <summary>The trace's calls, up to its first <paramref name="until"/> call.</summary>
        private static void Replay(string trace, string until, Action<long, long> connect, Action<byte[], long, long> receive, Action<long, long> tick)
        {
            foreach (var line in File.ReadLines(TraceReplayTests.TracePath(trace)))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                if (call[1] == until) return;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                switch (call[1])
                {
                    case "connect": connect(m, w); break;
                    case "receive": receive(TraceReplayTests.FromHex(call[4]), m, w); break;
                    case "tick": tick(m, w); break;
                }
            }
        }

        private static void Replay(LogAndStreamProtocol p, string trace, string until) =>
            Replay(trace, until, (m, w) => p.Connect(m, w), (d, m, w) => p.Receive(d, m, w), (m, w) => p.Tick(m, w));

        [Fact]
        public void TheBindingIsAtAbi47AndItsCodesAreTheHeaders()
        {
            Assert.Equal(48u, Abi.Version);
            Assert.Equal(Abi.Version, Library.AbiVersion);
            var header = File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));
            int Defined(string name) => int.Parse(Regex.Match(header, $@"^#define {name} (\d+)", RegexOptions.Multiline).Groups[1].Value);
            Assert.Equal((int)NamePlatform.Unknown, Defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_UNKNOWN"));
            Assert.Equal((int)NamePlatform.Shimmer3, Defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3"));
            Assert.Equal((int)NamePlatform.Shimmer3R, Defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R"));
            Assert.Equal((int)NamePlatform.Shimmer4Sdk, Defined("SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER4_SDK"));
            Assert.Equal((int)Unsupported.None, Defined("SHIMMER_IF820_REASON_NONE"));
            Assert.Equal((int)Unsupported.Unknown, Defined("SHIMMER_IF820_REASON_UNKNOWN"));
            Assert.Equal((int)Unsupported.NotShimmer3R, Defined("SHIMMER_IF820_REASON_NOT_SHIMMER3R"));
            Assert.Equal((int)Unsupported.NotLogAndStream, Defined("SHIMMER_IF820_REASON_NOT_LOGANDSTREAM"));
            Assert.Equal((int)Unsupported.FirmwareTooOld, Defined("SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD"));
            Assert.Equal((int)Unsupported.BuildNotReported, Defined("SHIMMER_IF820_REASON_BUILD_NOT_REPORTED"));
        }

        [Fact]
        public void ABankIsReplacedInTheConfigurationUnderEdit()
        {
            using var p = new LogAndStreamProtocol();
            Replay(p, "config_bytes_unchanged", "writeconfig");
            using var c = p.EditConfiguration()!;
            var before = c.Bytes;
            Assert.Contains("no ExG chip 2", Assert.Throws<ShimmerRefusedException>(() => c.SetExgRegisters(2, Bank)).Message);
            Assert.Contains("no ExG chip -1", Assert.Throws<ShimmerRefusedException>(() => c.SetExgRegisters(-1, Bank)).Message);
            Assert.Contains("10 bytes, not 9", Assert.Throws<ShimmerRefusedException>(() => c.SetExgRegisters(0, Bank.Take(9).ToArray())).Message);
            Assert.Contains("10 bytes, not 20", Assert.Throws<ShimmerRefusedException>(() => c.SetExgRegisters(0, Bank.Concat(Bank).ToArray())).Message);
            Assert.Throws<ArgumentNullException>(() => c.SetExgRegisters(0, null!));
            Assert.Equal(before, c.Bytes);

            c.SetExgRegisters(1, Bank);
            var after = c.Bytes;
            Assert.Equal(Bank, after.Skip(20).Take(10));
            Assert.Equal(before.Take(20), after.Take(20));
            Assert.Equal(before.Skip(30), after.Skip(30));
            c.SetExgRegisters(0, Bank);
            Assert.Equal(Bank, c.Bytes.Skip(10).Take(10));
        }

        [Fact]
        public void AnImageIsCheckedAgainstItsCrc()
        {
            Assert.Equal(0xCBF43926u, If820Update.Crc32(Encoding.ASCII.GetBytes("123456789")));
            Assert.Equal(0u, If820Update.Crc32(Array.Empty<byte>()));
            Assert.Throws<ArgumentNullException>(() => If820Update.Crc32(null!));
        }

        [Theory]
        [InlineData("if820_shimmer3r_v1_01_022", Unsupported.None)]
        [InlineData("if820_refused_on_shimmer3", Unsupported.NotShimmer3R)]
        [InlineData("if820_refused_before_v1_01_022", Unsupported.FirmwareTooOld)]
        public void WhyAModuleMayNotBeUpdatedIsACode(string trace, Unsupported reason)
        {
            using var p = new LogAndStreamProtocol();
            Assert.Equal(Unsupported.Unknown, p.If820UnsupportedReason);
            Replay(p, trace, "if820unsupported");
            Assert.Equal(reason, p.If820UnsupportedReason);
            Assert.Equal(reason == Unsupported.None, p.If820Unsupported == null);
        }

        [Fact]
        public void ANameRecordSaysWhichPlatformWroteIt()
        {
            using (var p = new LogAndStreamProtocol()) Assert.Null(p.NamesPlatform);
            using var d = new DockProtocol();
            Replay("dock_connect_shimmer3r", "", (m, w) => d.Connect(m, w), (b, m, w) => d.Receive(b, m, w), (m, w) => d.Tick(m, w));
            Assert.Null(d.NamesPlatform);
            var record = d.BuildNames(new Names("Acme", "Acme", "Acme", "Acme"))!;
            Assert.True(d.ReadNames(record));
            Assert.Equal(NamePlatform.Shimmer3R, d.NamesPlatform);
            // The flags' bits 1-2, read whether the record is valid or not: a Shimmer3's, its CRC now wrong.
            record[3] = (byte)((int)NamePlatform.Shimmer3 << 1);
            Assert.False(d.ReadNames(record));
            Assert.Equal(NamePlatform.Shimmer3, d.NamesPlatform);
        }
    }
}
