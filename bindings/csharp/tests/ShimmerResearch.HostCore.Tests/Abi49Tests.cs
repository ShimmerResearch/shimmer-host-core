// C ABI 49: a docked unit's configuration given the card's calibration file, a calibration typed for
// a range not in use, and the dump to write back to the card, on the recorded Shimmer3 a conformance
// trace connects through its dock.

using System;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Interop;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class Abi49Tests
    {
        /// <summary>The MPU9x50 gyro's dump sensor ID.</summary>
        private const uint Gyro = 30;

        private static readonly double[] Offset = { 1, -2, 3 };
        private static readonly double[] Sensitivity = { 14.5, 14.5, 14.5 };
        private static readonly double[] Alignment = { 0, -1, 0, -1, 0, 0, 0, 0, -1 };

        /// <summary>A dock that has replayed every call of the trace.</summary>
        private static DockProtocol Docked(string trace)
        {
            var d = new DockProtocol();
            foreach (var line in File.ReadLines(TraceReplayTests.TracePath(trace)))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                switch (call[1])
                {
                    case "connect": d.Connect(m, w); break;
                    case "receive": d.Receive(TraceReplayTests.FromHex(call[4]), m, w); break;
                    case "tick": d.Tick(m, w); break;
                }
            }
            return d;
        }

        /// <summary>The recorded Shimmer3's card file, as the trace of a range change with it gives it.</summary>
        private static byte[] CardFile()
        {
            var line = File.ReadLines(TraceReplayTests.TracePath("dock_range_change_with_the_cards_calibration_file"))
                .First(l => l.StartsWith("call\thostcalibrations", StringComparison.Ordinal) && !l.Contains("\t-\t"));
            return TraceReplayTests.FromHex(line.Split('\t')[4]);
        }

        [Fact]
        public void TheBindingIsAtAbi49()
        {
            Assert.Equal(53u, Abi.Version);
            Assert.Equal(Abi.Version, Library.AbiVersion);
            var header = File.ReadAllText(Path.Combine(TraceReplayTests.Root, "include", "shimmer_host_core.h"));
            Assert.Equal("53", Regex.Match(header, @"^#define SHIMMER_HOST_CORE_ABI_VERSION (\d+)", RegexOptions.Multiline).Groups[1].Value);
        }

        [Fact]
        public void ADockedConfigurationIsGivenTheCardsCalibrationFile()
        {
            using var d = Docked("dock_connect_shimmer3");
            using var c = d.EditConfiguration()!;
            var before = c.Bytes;
            Assert.Null(c.CalibrationDump);

            // Refusals say why and change nothing; the values must be 3, 3 and 9.
            Assert.Contains("at range 99", Assert.Throws<ShimmerRefusedException>(
                () => c.SetCalibrationForRange(Gyro, 99, Offset, Sensitivity, Alignment, 0)).Message);
            Assert.Contains("before 1970", Assert.Throws<ShimmerRefusedException>(
                () => c.SetCalibrationForRange(Gyro, 0, Offset, Sensitivity, Alignment, -1)).Message);
            Assert.Throws<ArgumentException>(() => c.SetCalibrationForRange(Gyro, 0, Offset.Take(2).ToArray(), Sensitivity, Alignment, 0));
            Assert.Throws<ArgumentNullException>(() => c.ApplyCalibrationDump(null!));
            Assert.Equal(before, c.Bytes);
            Assert.Equal(0, c.ApplyCalibrationDump(Array.Empty<byte>()));
            Assert.Null(c.CalibrationDump);

            // A calibration typed for the range not in use changes no byte; nor does the file.
            var other = c.Get("gyro_range") == 0 ? 1 : 0;
            c.SetCalibrationForRange(Gyro, (uint)other, Offset, Sensitivity, Alignment, 1797000000000);
            Assert.Equal(before, c.Bytes);
            var taken = c.ApplyCalibrationDump(CardFile());
            Assert.True(taken >= 8, $"{taken} records");
            Assert.Equal(before, c.Bytes);
            var written = c.CalibrationDump!;
            Assert.Equal(new byte[] { 3, 0 }, written.Skip(2).Take(2)); // a Shimmer3's

            // The file given after the typed calibration leaves it: the range change writes it.
            c.Set("gyro_range", other);
            Assert.Equal(new byte[] { 0, 1, 0xFF, 0xFE, 0, 3 }, c.Bytes.Skip(55).Take(6));
        }
    }
}
