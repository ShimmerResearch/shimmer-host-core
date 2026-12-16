// Read from device, and the configuration image (bindings/CAPTURE.md, the configuration), with no
// hardware: what a read found against the copy held, Save .bin's name, the file Load .bin refuses,
// and what a write's read-back says; then the same against the recorded sensor, which keeps a
// configuration written as a device does.

using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerCapture;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;
using Xunit;

namespace ShimmerCapture.Tests
{
    public class ConfigurationImageTests
    {
        private static byte[] Image(int length = 384) => Enumerable.Range(0, length).Select(i => (byte)(i * 7)).ToArray();

        private static byte[] With(byte[] image, params int[] changed)
        {
            var copy = (byte[])image.Clone();
            foreach (var at in changed) copy[at] ^= 0x01;
            return copy;
        }

        private static Task<bool> NoRawAudio(string question) => Task.FromResult(false);

        /// <summary>The gyroscope's range, changed to another of its options: an edit of the configuration.</summary>
        private static void ChangeGyroRange(Configuration c)
        {
            var range = c.Settings.First(s => s.Key == "gyro_range");
            var now = c.Get(range.Key);
            c.Set(range.Key, range.Options.First(o => o.Value != now).Value);
        }

        // --- The rules and the words --------------------------------------------------------------------

        [Fact]
        public void AReadSaysWhichBytesDifferFromTheCopyHeld()
        {
            var held = Image();
            var same = Configure.ReadVerdict(held, Image());
            Assert.Equal((Tone.Ok, "Read from the device: all 384 bytes are what the app held."), (same.Tone, same.Text));
            Assert.Empty(same.Differ);

            var one = Configure.ReadVerdict(held, With(held, 5));
            Assert.Equal((Tone.Warning, "Read from the device: 1 byte differs from what the app held (at 5); the app now holds the device's."), (one.Tone, one.Text));
            Assert.Equal(new[] { 5 }, one.Differ);

            var eight = Configure.ReadVerdict(held, With(held, 0, 1, 2, 3, 100, 200, 300, 383));
            Assert.Equal("Read from the device: 8 bytes differ from what the app held (at 0, 1, 2, 3, 100, 200, 300, 383); the app now holds the device's.", eight.Text);

            // The first eight are named, the rest counted; all are in the verdict.
            var ten = Configure.ReadVerdict(held, With(held, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9));
            Assert.Equal("Read from the device: 10 bytes differ from what the app held (at 0, 1, 2, 3, 4, 5, 6, 7 and 2 more); the app now holds the device's.", ten.Text);
            Assert.Equal(Enumerable.Range(0, 10), ten.Differ);

            // Another length is not compared.
            var shorter = Configure.ReadVerdict(held, Image(128));
            Assert.Equal((Tone.Error, "Read from the device: read 128 bytes, the app held 384; not compared."), (shorter.Tone, shorter.Text));
            Assert.Empty(shorter.Differ);
        }

        [Fact]
        public void ReadFromDeviceAsksFirstOnlyWhereTheEditHasChangesNotWritten()
        {
            Assert.Null(Configure.UnsavedQuestion(0));
            Assert.Equal("This edit changes 3 byte(s) of the device's configuration that are not written. Reading from the device discards them. Read?",
                Configure.UnsavedQuestion(3));
        }

        [Fact]
        public void AConfigurationImageIsNamedAsARecordingIs()
        {
            var at = new DateTimeOffset(2026, 11, 3, 14, 25, 1, TimeSpan.Zero);
            Assert.Equal("Shimmer3R_2F31_config_20261103_142501.bin", Files.ConfigurationImageName("Shimmer3R", "E7:47:AA:7D:2F:31", at, TimeZoneInfo.Utc));
            Assert.Equal("Shimmer3_813F_config_20261103_142501.bin", Files.ConfigurationImageName("Shimmer3", "0006668c813f", at, TimeZoneInfo.Utc));
            Assert.Equal("Shimmer3R_0000_config_20261103_142501.bin", Files.ConfigurationImageName("Shimmer3R", null, at, TimeZoneInfo.Utc));
            // Its stamp is the recording's own.
            Assert.Equal(Files.RecordingFileName("Shimmer3R", "E747AA7D2F31", at, TimeZoneInfo.Utc).Replace("_2026", "_config_2026").Replace(".csv", ".bin"),
                Files.ConfigurationImageName("Shimmer3R", "E747AA7D2F31", at, TimeZoneInfo.Utc));
        }

        [Fact]
        public void AFileOfAnotherLengthIsNotAConfigurationImageForThisSensor()
        {
            Assert.Null(Configure.ImageProblem(384, 384));
            Assert.Equal("this file holds 128 byte(s), and this sensor's configuration is 384: it is not a configuration image for this sensor",
                Configure.ImageProblem(128, 384));
            Assert.Equal("this file holds 385 byte(s), and this sensor's configuration is 384: it is not a configuration image for this sensor",
                Configure.ImageProblem(385, 384));
            Assert.NotNull(Configure.ImageProblem(0, 384));
        }

        [Fact]
        public void AReadBackIsComparedApartFromTheBytesTheFirmwareRewrites()
        {
            var written = Image();
            // The MAC's six bytes whole, and one bit of another byte: as the library lists them.
            var ranges = new[] { new RewrittenRange(224, 6, 0xFF), new RewrittenRange(218, 1, 0x01) };
            const string verified = "Verified: the configuration read back matches what was written, apart from the bytes the firmware rewrites (the MAC address and the configuration-file flag).";

            var same = Configure.ReadBackVerdict(written, Image(), ranges);
            Assert.Equal((Tone.Ok, verified), (same.Tone, same.Text));
            Assert.Empty(same.Differ);

            // Rewritten by the firmware: every MAC byte, and the flag's bit.
            var back = With(written, 218, 224, 229);
            back[225] = (byte)~written[225];
            Assert.Equal((Tone.Ok, verified), (Configure.ReadBackVerdict(written, back, ranges).Tone, Configure.ReadBackVerdict(written, back, ranges).Text));

            // Another bit of the flag's byte is the configuration's, and must match.
            var bit = (byte[])written.Clone();
            bit[218] ^= 0x02;
            var flagged = Configure.ReadBackVerdict(written, bit, ranges);
            Assert.Equal(Tone.Error, flagged.Tone);
            Assert.Equal(new[] { 218 }, flagged.Differ);
            Assert.Equal("1 byte read back differently from what was written (first at offset 218, 0xDA). The sensor may have corrected them, " +
                "or the write may not have taken; read the configuration again to see its own.", flagged.Text);

            // Outside the ranges, and just past the MAC's end.
            var three = Configure.ReadBackVerdict(written, With(written, 10, 230, 300), ranges);
            Assert.Equal(new[] { 10, 230, 300 }, three.Differ);
            Assert.StartsWith("3 bytes read back differently from what was written (first at offset 10, 0xA). ", three.Text);

            // Given no ranges, every byte must match.
            Assert.Equal(new[] { 224 }, Configure.ReadBackVerdict(written, With(written, 224), Array.Empty<RewrittenRange>()).Differ);

            // A different length is a failure.
            var shorter = Configure.ReadBackVerdict(written, Image(128), ranges);
            Assert.Equal((Tone.Error, "Not verified: the configuration read back is 128 byte(s) and what was written is 384."), (shorter.Tone, shorter.Text));
        }

        // --- Against the recorded sensor ----------------------------------------------------------------

        [Fact]
        public async Task ReadFromDeviceReplacesTheCopyAndAWriteIsVerifiedByItsReadBack()
        {
            using var sensor = Target.CreateRecorded();
            var device = new Device(Target.Recorded);
            await device.ConnectAsync(sensor);
            var first = device.DeviceConfiguration();
            Assert.True(first.Length > 0);
            Assert.Null(device.Figures().ConfigurationRead);
            Assert.Null(device.Figures().ReadBack);

            // Read again from the sensor: the app's copy is what was read, and the verdict names every
            // byte of it that differs from the copy held before. (The recorded sensor answers a read
            // made again as its trace next answered it, so its first re-read need not be the handshake's.)
            var read = await device.ReadConfigurationAsync();
            Assert.NotNull(read);
            var held = device.DeviceConfiguration();
            Assert.Equal(first.Length, held.Length);
            Assert.Equal(Enumerable.Range(0, held.Length).Where(i => first[i] != held[i]), read!.Differ);
            Assert.Equal(read.Differ.Count == 0 ? Tone.Ok : Tone.Warning, read.Tone);
            Assert.Equal(read, device.Figures().ConfigurationRead);
            Assert.Equal(0, device.Figures().ConfigurationWrites);
            Assert.True(device.Figures().Ready);

            // Read once more, nothing having changed it: every byte is what was held.
            read = await device.ReadConfigurationAsync();
            Assert.Equal((Tone.Ok, $"Read from the device: all {held.Length} bytes are what the app held."), (read!.Tone, read.Text));
            Assert.Equal(held, device.DeviceConfiguration());

            // The sensor answers the next read of the first chunk with byte 10 changed: the copy is
            // replaced, and the verdict says which byte.
            var reply = new byte[] { 0xFF, 0x8D, 0x80 }.Concat(held.Take(128)).ToArray();
            reply[3 + 10] ^= 0xFF;
            sensor.FailNext(0x8E, reply);
            read = await device.ReadConfigurationAsync();
            Assert.Equal((Tone.Warning, "Read from the device: 1 byte differs from what the app held (at 10); the app now holds the device's."), (read!.Tone, read.Text));
            Assert.Equal(new[] { 10 }, read.Differ);
            Assert.Equal((byte)(held[10] ^ 0xFF), device.DeviceConfiguration()[10]);
            using (var taken = device.EditConfiguration()!) Assert.Equal(device.DeviceConfiguration(), taken.Bytes);
            // And back: the sensor's own again.
            read = await device.ReadConfigurationAsync();
            Assert.Equal(new[] { 10 }, read!.Differ);
            Assert.Equal(held, device.DeviceConfiguration());

            // An edit written: read back and compared with what was written.
            byte[] written;
            using (var edit = device.EditConfiguration()!)
            {
                ChangeGyroRange(edit);
                Assert.True(await device.WriteConfigurationAsync(edit, NoRawAudio));
                written = edit.Bytes;
            }
            var f = device.Figures();
            Assert.True(f.ConfigurationComplete);
            Assert.NotNull(f.ReadBack);
            Assert.Equal(Tone.Ok, f.ReadBack!.Tone);
            Assert.StartsWith("Verified: the configuration read back matches what was written", f.ReadBack.Text);
            Assert.Null(f.ConfigurationRead);
            Assert.NotEqual(held, device.DeviceConfiguration());

            // The sensor keeps it: read again, it is what the app holds, and an edit taken has the write.
            var again = await device.ReadConfigurationAsync();
            Assert.Equal(Tone.Ok, again!.Tone);
            Assert.Null(device.Figures().ReadBack);
            Assert.Empty(Configure.ReadBackVerdict(written, device.DeviceConfiguration(), device.Session!.ConfigRewrittenRanges).Differ);
            Assert.True(device.Figures().Errors == 0, device.Figures().LastError);
            await device.DisconnectAsync();

            // Not connected: nothing read, and it says so.
            Assert.Null(await new Device(Target.Recorded).ReadConfigurationAsync());
        }

        [Fact]
        public async Task ALoadedImageTakesTheEditsPlaceAndIsWrittenOnlyByWrite()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-image-" + Guid.NewGuid());
            Directory.CreateDirectory(folder);
            var device = new Device(Target.Recorded);
            await device.ConnectAsync();
            var held = device.DeviceConfiguration();

            // Save .bin: the edit's bytes as they stand, under the image's name.
            var name = device.ConfigurationImageName(new DateTimeOffset(2026, 11, 3, 14, 25, 1, TimeZoneInfo.Local.GetUtcOffset(new DateTime(2026, 11, 3, 14, 25, 1))));
            Assert.Equal("Shimmer3R_2F31_config_20261103_142501.bin", name);
            var path = Path.Combine(folder, name);
            byte[] edited, written;
            using (var edit = device.EditConfiguration()!)
            {
                ChangeGyroRange(edit);
                edited = edit.Bytes;
                device.SaveConfigurationImage(path, edited);
            }
            Assert.Equal(edited, File.ReadAllBytes(path));
            Assert.NotEqual(held, edited);

            // Load .bin: in place of the edit, with the settings the device's own edit has. Nothing is written.
            using (var loaded = device.LoadConfigurationImage(path))
            using (var own = device.EditConfiguration()!)
            {
                Assert.Equal(edited, loaded.Bytes);
                Assert.Equal(own.Settings.Select(s => s.Key), loaded.Settings.Select(s => s.Key));
                Assert.Equal(held, device.DeviceConfiguration());
                Assert.Equal(0, device.Figures().ConfigurationWrites);

                // A file of another length is refused, saying so, and the device's stays as it was.
                foreach (var bytes in new[] { edited.Take(edited.Length - 1).ToArray(), edited.Concat(new byte[] { 0 }).ToArray(), Array.Empty<byte>() })
                {
                    var wrong = Path.Combine(folder, $"wrong-{bytes.Length}.bin");
                    File.WriteAllBytes(wrong, bytes);
                    var refused = Assert.Throws<InvalidOperationException>(() => device.LoadConfigurationImage(wrong));
                    Assert.Equal(Configure.ImageProblem(bytes.Length, held.Length), refused.Message);
                }
                Assert.Equal(held, device.DeviceConfiguration());

                // Write: now the device holds the image, as the firmware's checks left it, verified by its read-back.
                Assert.True(await device.WriteConfigurationAsync(loaded, NoRawAudio));
                written = loaded.Bytes;
            }
            var f = device.Figures();
            Assert.Equal(1, f.ConfigurationWrites);
            Assert.Equal(Tone.Ok, f.ReadBack?.Tone);
            Assert.Empty(Configure.ReadBackVerdict(written, device.DeviceConfiguration(), device.Session!.ConfigRewrittenRanges).Differ);
            await device.DisconnectAsync();

            // Not connected: no image is loaded.
            Assert.Throws<InvalidOperationException>(() => new Device(Target.Recorded).LoadConfigurationImage(path));
        }
    }
}
