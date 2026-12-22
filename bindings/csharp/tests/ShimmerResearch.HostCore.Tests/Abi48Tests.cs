// C ABI 48: an Infineon test build's image (the build a module runs, which modules it is offered to,
// when it has taken, and the sensor firmware it needs), and the Bluetooth module's label.

using System.IO;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerResearch.HostCore.Tests
{
    public class Abi48Tests
    {
        private const string V16 = "CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1";
        private const string V18 = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50";
        private const string V18Test254 = V18 + ", build=test_254";
        private const string V18Test249 = V18 + ", build=test_249";
        private const string Rn4678 = "RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc";

        [Fact]
        public void TheModuleHasOneLabel()
        {
            using (var p = new LogAndStreamProtocol())
            {
                Assert.Equal("IF820 v1.4.18.18 test_249", p.BluetoothModuleLabel(V18Test249));
                Assert.Equal("IF820 v1.4.16.16", p.BluetoothModuleLabel(V16));
                Assert.Equal("RN4678 v1.23", p.BluetoothModuleLabel(Rn4678));
                Assert.Equal("RN4678 V1.24 (c)Someone", p.BluetoothModuleLabel("RN4678 V1.24\r\n(c)Someone\0\0"));
                Assert.Null(p.BluetoothModuleLabel(""));
            }
            using var d = new DockProtocol();
            Assert.Equal("IF820 v1.4.18.18", d.BluetoothModuleLabel(V18));
            Assert.Null(d.BluetoothModuleLabel("\0\0\0"));
        }

        [Fact]
        public void ATestBuildIsNamedByTheBanner()
        {
            using var p = new LogAndStreamProtocol();
            Assert.Equal("test_249", p.If820ModuleBuild(V18Test249));
            Assert.Equal("1.4.18.18", p.If820ModuleVersion(V18Test249));
            Assert.Null(p.If820ModuleBuild(V18));
            Assert.Null(p.If820ModuleBuild(Rn4678));
        }

        [Fact]
        public void ASameVersionModuleIsOfferedABuildOnlyWhereTheImageReplacesIt()
        {
            string[] replaces = { "release", "test_254" };
            Assert.True(If820Update.UpdateOffered(V16, "1.4.18.18", "test_249", replaces));
            Assert.True(If820Update.UpdateOffered(V18, "1.4.18.18", "test_249", replaces));
            Assert.True(If820Update.UpdateOffered(V18Test254, "1.4.18.18", "test_249", replaces));
            Assert.False(If820Update.UpdateOffered(V18Test249, "1.4.18.18", "test_249", replaces));
            Assert.False(If820Update.UpdateOffered(V18, "1.4.18.18", "test_249"));
            Assert.False(If820Update.UpdateOffered(Rn4678, "1.4.18.18", "test_249", replaces));
            Assert.True(If820Update.UpdateOffered(V18Test254, "1.4.18.18", null, "test_254"));
        }

        [Fact]
        public void AnUpdateHasTakenWhenTheModuleRunsTheImagesVersionAndBuild()
        {
            Assert.True(If820Update.UpdateInstalled(V18Test249, "1.4.18.18", "test_249"));
            Assert.False(If820Update.UpdateInstalled(V18Test254, "1.4.18.18", "test_249"));
            Assert.False(If820Update.UpdateInstalled(V18, "1.4.18.18", "test_249"));
            Assert.True(If820Update.UpdateInstalled(V18, "1.4.18.18"));
            Assert.False(If820Update.UpdateInstalled(V16, "1.4.18.18"));
        }

        /// <summary>The recorded Shimmer3R is on v1.01.022: a public release's image, not a test build's.</summary>
        [Fact]
        public void ATestBuildNeedsASensorThatNamesTheBuild()
        {
            using var p = new LogAndStreamProtocol();
            Assert.Equal(Unsupported.Unknown, p.If820UnsupportedReasonFor(true));
            foreach (var line in File.ReadLines(TraceReplayTests.TracePath("if820_shimmer3r_v1_01_022")))
            {
                var call = line.Split('\t');
                if (call[0] != "call") continue;
                if (call[1] == "if820unsupported") break;
                long m = long.Parse(call[2]), w = long.Parse(call[3]);
                switch (call[1])
                {
                    case "connect": p.Connect(m, w); break;
                    case "receive": p.Receive(TraceReplayTests.FromHex(call[4]), m, w); break;
                    case "tick": p.Tick(m, w); break;
                }
            }
            Assert.Equal(Unsupported.None, p.If820UnsupportedReasonFor(false));
            Assert.Null(p.If820UnsupportedFor(false));
            Assert.Equal(Unsupported.BuildNotReported, p.If820UnsupportedReasonFor(true));
            Assert.Equal(
                "the module update needs LogAndStream v1.01.027 or later on the sensor, the first that names the module's test build",
                p.If820UnsupportedFor(true));
        }
    }
}
