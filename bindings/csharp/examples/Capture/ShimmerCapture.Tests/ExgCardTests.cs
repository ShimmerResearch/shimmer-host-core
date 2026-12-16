// The configuration editor's ExG card (bindings/CAPTURE.md, "The ExG card") and what it shows held,
// on the recorded sensor's configuration. The recording's board (SR48, GSR+) has no ExG, so the card
// is checked with the configuration taken as an SR47 (ECG/EMG/Resp) board's; nothing is written.

using System;
using System.Linq;
using System.Threading.Tasks;
using ShimmerCapture;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerCapture.Tests
{
    public class ExgCardTests
    {
        /// <summary>The recorded sensor's configuration and identity, as the handshake read them.</summary>
        private static async Task<(byte[] Bytes, DeviceIdentity Identity)> Recorded()
        {
            using var sensor = Target.CreateRecorded();
            var device = new Device(Target.Recorded);
            await device.ConnectAsync(sensor);
            try
            {
                return (device.DeviceConfiguration(), device.Identity()!);
            }
            finally
            {
                await device.DisconnectAsync();
            }
        }

        private static DeviceIdentity Sr47(DeviceIdentity id) => id with { ExpansionBoardId = 47, ExpansionBoardRevision = 8, ExpansionBoardSpecial = 1 };

        private static string Gain(Configuration c)
        {
            var gain = ExgCard.FrontSettings(c).Single(s => s.Key == "exg_gain");
            var v = c.Get("exg_gain");
            return gain.Options.Single(o => o.Value == v).Label;
        }

        [Fact]
        public async Task ABoardWithoutExgHasNoCardAndShowsItsExgSensorsHeld()
        {
            var (bytes, id) = await Recorded();
            using var c = new Configuration(bytes, id);
            Assert.False(ExgCard.Shown(c));
            Assert.False(ExgCard.OnCard(c, "exg_gain"));
            // The ExG sensors the GSR+ board does not carry are held, with the library's reason.
            var held = Configure.HeldSensors(c);
            Assert.Contains(held, h => h.Key == "ecg" && h.Why.Length > 0);
            Assert.DoesNotContain(held, h => c.Sensors.Contains(h.Key));
            // The TCXO is always held, with why.
            Assert.Contains(Configure.HeldSettings(c), h => h.Key == "tcxo" && h.Name == "TCXO" && h.Why.Length > 0);
        }

        [Fact]
        public async Task TheCardOnAnSr47Board()
        {
            var (bytes, id) = await Recorded();
            var sr47 = Sr47(id);
            var c = new Configuration(bytes, sr47);
            try
            {
                Assert.True(ExgCard.Shown(c));
                // Off and each mode the board has, by the library's labels, three unipolar inputs included; custom only while held.
                var choices = ExgCard.Choices(c);
                Assert.Equal(new[] { "", "ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar" }, choices.Select(m => m.Sensor));
                Assert.Equal(new[] { "Off", "ECG", "EMG", "Test signal", "Respiration", "Three unipolar inputs" }, choices.Select(m => m.Label));
                Assert.Equal(-1, choices[0].At);
                Assert.Equal("The chips hold: Off.", ExgCard.Holds(c));

                // The gain and resolution up front; the rest of the ExG settings under Advanced; none in the list.
                Assert.Equal(new[] { "exg_gain", "exg_resolution" }, ExgCard.FrontSettings(c).Select(s => s.Key));
                var advanced = ExgCard.AdvancedSettings(c).Select(s => s.Key).ToList();
                Assert.Contains("exg_rate", advanced);
                Assert.Contains("exg_reference_electrode", advanced);
                Assert.Contains("exg_respiration_detect_freq", advanced);
                Assert.DoesNotContain("exg_gain", advanced);
                Assert.All(c.Settings.Where(s => s.Key.StartsWith("exg_", StringComparison.Ordinal)), s => Assert.True(ExgCard.OnCard(c, s.Key)));
                Assert.False(ExgCard.OnCard(c, "gsr_range"));
                // The card names the ExG modes itself: none in the held sensors.
                Assert.DoesNotContain(Configure.HeldSensors(c), h => ExgCard.IsExgSensor(h.Key));

                // One mode at a time.
                c.SetExgMode(choices.Single(m => m.Sensor == "ecg").At);
                c.SetExgMode(choices.Single(m => m.Sensor == "emg").At);
                Assert.Equal(new[] { "emg" }, c.Sensors.Where(k => ExgCard.IsExgSensor(k) && c.SensorEnabled(k)));
                Assert.Equal("emg", ExgCard.HoldsSensor(c));
                Assert.Equal("The chips hold: EMG.", ExgCard.Holds(c));

                // The test signal at the Java driver's gain 1: 0x15 in CH1SET and CH2SET, bytes 3 and 4 of each bank.
                c.SetExgMode(choices.Single(m => m.Sensor == "exg_test").At);
                var banks = new[] { ExgCard.BankHex(c.Bytes, 0), ExgCard.BankHex(c.Bytes, 1) };
                foreach (var bank in banks)
                {
                    var b = bank.Split(' ');
                    Assert.Equal(10, b.Length);
                    Assert.Equal(("15", "15"), (b[3], b[4]));
                }
                Assert.Equal("1", Gain(c));

                // A bank edited by hand is the edit's: CH1SET and CH2SET at 0x05 is gain 6.
                var edited = banks[0].Split(' ');
                edited[3] = "05";
                edited[4] = "05";
                var next = ExgCard.EditBank(c, sr47, 0, string.Join(" ", edited));
                c.Dispose();
                c = next;
                Assert.Equal("6", Gain(c));
                Assert.Equal(string.Join(" ", edited), ExgCard.BankHex(c.Bytes, 0));
                Assert.Equal(banks[1], ExgCard.BankHex(c.Bytes, 1));

                // Not 10 bytes of hex: refused, saying what it takes, and nothing changes.
                var before = c.Bytes;
                foreach (var bad in new[] { "zz", "", "00 a0 10", "00 a0 10 40 40 2d 00 00 02 03 04", "000 a0 10 40 40 2d 00 00 02 03" })
                    Assert.Equal(ExgCard.BankFormat, Assert.Throws<ArgumentException>(() => ExgCard.EditBank(c, sr47, 1, bad)).Message.Split(" (Parameter")[0]);
                Assert.Equal(before, c.Bytes);

                // Off turns the ExG sensors off.
                c.SetExgMode(-1);
                Assert.DoesNotContain(c.Sensors, k => ExgCard.IsExgSensor(k) && c.SensorEnabled(k));
                Assert.Equal(-1, c.ExgMode);
            }
            finally
            {
                c.Dispose();
            }
        }

        [Fact]
        public void TheBanksHex()
        {
            var bytes = Enumerable.Range(0, 40).Select(i => (byte)i).ToArray();
            Assert.Equal("0a 0b 0c 0d 0e 0f 10 11 12 13", ExgCard.BankHex(bytes, 0));
            Assert.Equal("14 15 16 17 18 19 1a 1b 1c 1d", ExgCard.BankHex(bytes, 1));
            Assert.Equal(new byte[] { 2, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0, 0, 2, 3 }, ExgCard.ParseBank("0x02,0xA0,0x10,0x40,0x40,0x2d,0,0,2,3"));
            Assert.Equal(new byte[] { 2, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0, 0, 2, 3 }, ExgCard.ParseBank(" 02 a0 10 40 40 2d 00 00 02 03 "));
            Assert.Null(ExgCard.ParseBank("zz"));
            Assert.Null(ExgCard.ParseBank("02 a0 10 40 40 2d 00 00 02"));
            Assert.Null(ExgCard.ParseBank("002 a0 10 40 40 2d 00 00 02 03"));
        }

        [Fact]
        public void TheRateRowsAndTheCalibrationWarningInWords()
        {
            Assert.Equal("Gyroscope: 51.2 Hz, keeps up with the 51.2 Hz stream", Configure.RateText(new RateRow("gyro", 51.2, true), 51.2));
            Assert.Equal("Magnetometer: 10 Hz, slower than the 51.2 Hz stream", Configure.RateText(new RateRow("mag", 10, false), 51.2));
            var stale = new CalibrationWarning(CalibrationWarning.StaleLowNoiseAccelDefault, "the pre-2025 default");
            Assert.Same(stale, Configure.StaleWarning(new[] { new CalibrationWarning("other", "x"), stale }));
            Assert.Null(Configure.StaleWarning(Array.Empty<CalibrationWarning>()));
        }
    }
}
