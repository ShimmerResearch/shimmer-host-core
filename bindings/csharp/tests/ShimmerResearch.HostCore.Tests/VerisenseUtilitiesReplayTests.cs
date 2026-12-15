// The Verisense host's utilities' vectors (conformance/verisense/utilities.vectors; see
// conformance/README.md) replayed through VerisenseUtilities: each call made through the binding's
// own API, a refusal as its ShimmerRefusedException, and what it gave written back in the vectors'
// form, must be the file's lines exactly. The other Verisense vector files are not replayed here:
// their classes are not in this binding yet.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Verisense;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class VerisenseUtilitiesReplayTests
    {
        private const string Header = "shimmer-host-core-verisense-vectors\t1";

        private static string Vectors => Path.Combine(TraceReplayTests.Root, "conformance", "verisense", "utilities.vectors");

        [Fact]
        public void TheUtilitiesVectorsReplayIdentically()
        {
            var text = File.ReadAllText(Vectors, Encoding.UTF8);
            var lines = text.Split('\n');
            if (lines.Length > 0 && lines[lines.Length - 1].Length == 0) lines = lines.Take(lines.Length - 1).ToArray();
            Assert.Equal(Header, lines[0]);
            var calls = 0;
            var i = 1;
            while (i < lines.Length)
            {
                // Fields may be empty, or hold leading or trailing spaces: each is kept as it is.
                var f = lines[i].Split('\t');
                Assert.True(f[0] == "call", $"line {i + 1}: {lines[i]}");
                string got;
                try
                {
                    got = Call(f);
                }
                catch (ShimmerRefusedException e)
                {
                    got = $"refused\t{e.Message}";
                }
                var end = i + 1;
                while (end < lines.Length && !lines[end].StartsWith("call\t", StringComparison.Ordinal)) end++;
                var expected = lines.Skip(i + 1).Take(end - i - 1).ToList();
                Assert.True(expected.SequenceEqual(new[] { got }),
                    TraceReplayTests.Difference($"the output of the call on line {i + 1}", expected, new[] { got }));
                calls++;
                i = end;
            }
            Assert.True(calls >= 100);
        }

        /// <summary>The one line a call gives: its text, or none.</summary>
        private static string Call(string[] f)
        {
            int N(int k) => int.Parse(f[k]);
            long Ms(int k) => long.Parse(f[k]);
            string Maybe(string what, string? given) => $"{what}\t{given ?? "none"}";
            switch (f[1])
            {
                case "pairingpin": return $"pin\t{VerisenseUtilities.PairingPin(f[2])}";
                case "defaultpasskey": return Maybe("passkey", VerisenseUtilities.DefaultPasskeyForId(f[2]));
                case "parsename":
                {
                    var name = VerisenseUtilities.ParseAdvertisedName(f[2]);
                    return name == null ? "name\tnone" : $"name\t{name.Prefix}\t{name.PasskeyId}\t{name.UniqueId}";
                }
                case "buildname": return Maybe("name", VerisenseUtilities.BuildAdvertisedName(f[2], f[3], f[4]));
                case "macid": return Maybe("macid", VerisenseUtilities.MacIdFromName(f[2]));
                case "filetag": return $"filetag\t{VerisenseUtilities.DeviceFileTag(f[2])}";
                case "binaryfilename": return $"filename\t{VerisenseUtilities.UploadBinaryFileName(Ms(2), N(3))}";
                case "calibrationfilename": return $"filename\t{VerisenseUtilities.CalibrationFileName(Ms(2), N(3))}";
                case "csvfilename": return $"filename\t{VerisenseUtilities.ParsedCsvFileName(Ms(2), f[3], N(4))}";
                case "folders":
                    return $"folders\t{VerisenseUtilities.BinaryFiles}\t{VerisenseUtilities.CalibrationParameters}\t{VerisenseUtilities.SensorCalibration}";
                case "sensorfolders": return $"segments\t{string.Join("\t", VerisenseUtilities.SensorFolderSegments(f[2], f[3], f[4]))}";
                case "duplicate": return $"filename\t{VerisenseUtilities.ApplyDuplicateSuffix(f[2], N(3))}";
                case "nextavailable": return $"filename\t{VerisenseUtilities.NextAvailableDuplicateFileName(f[2], f.Skip(3))}";
                case "chargerstatus": return $"charger\t{VerisenseUtilities.ChargerStatusText(N(2), N(3), N(4), N(5))}";
                case "firmwaretext": return $"firmware\t{VerisenseUtilities.FirmwareVersionText(N(2), N(3), N(4))}";
                default: throw new InvalidOperationException($"unknown call {f[1]}");
            }
        }
    }
}
