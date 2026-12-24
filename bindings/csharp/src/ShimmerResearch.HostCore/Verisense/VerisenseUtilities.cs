using System;
using System.Collections.Generic;
using System.IO;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.Verisense
{
    /// <summary>A Verisense's advertised name, &lt;prefix&gt;-&lt;passkey ID&gt;-&lt;ID&gt;, in its parts; the prefix keeps its dashes.</summary>
    public sealed record VerisenseAdvertisedName(string Prefix, string PasskeyId, string UniqueId);

    /// <summary>
    /// What a host does around a Verisense (C ABI 23), named by the library so that every host does it
    /// the same: finding a unit by its advertised name, pairing with it, naming the files it syncs and
    /// the folders they go in, and the words for its charger status and firmware version; and from C ABI 53
    /// building the production configuration it writes to a unit.
    /// </summary>
    /// <remarks>
    /// A refusal throws <see cref="ShimmerRefusedException"/> with the library's reason; a number out
    /// of its field's range throws <see cref="ShimmerLibraryException"/>, and a null string
    /// <see cref="ArgumentNullException"/>. Times are ms since 1970, written as UTC: pass the device's
    /// clock to name the files by local time. Safe to call from any thread.
    /// </remarks>
    public static class VerisenseUtilities
    {
        /// <summary>The folder under a sensor's (<see cref="SensorFolderSegments"/>) for the binary files it syncs.</summary>
        public const string BinaryFiles = Abi.VerisenseBinaryFilesFolder;

        /// <summary>The folder under a sensor's for its calibration blobs read.</summary>
        public const string CalibrationParameters = Abi.VerisenseCalibrationParametersFolder;

        /// <summary>The folder under a sensor's for its sensor calibration.</summary>
        public const string SensorCalibration = Abi.VerisenseSensorCalibrationFolder;

        /// <summary>The six-digit PIN a unit with no passkey set pairs with, from its ID (trimmed, a leading "Verisense-" dropped).</summary>
        /// <exception cref="ShimmerRefusedException">An ID with fewer than 8 hex digits left.</exception>
        public static string PairingPin(string uniqueId) =>
            With(m => Given(m, Native.shimmer_host_core_verisense_pairing_pin(m, Z(uniqueId, nameof(uniqueId)))));

        /// <summary>The fixed passkey of a passkey ID, "123456" for "01" (trimmed); null for any other.</summary>
        public static string? DefaultPasskeyForId(string passkeyId)
        {
            Library.EnsureLoaded();
            return Utf8.Read(Native.shimmer_host_core_verisense_default_passkey(Z(passkeyId, nameof(passkeyId))));
        }

        /// <summary>An advertised name in its parts; null for a name that is not one (fewer than three parts, or one empty).</summary>
        public static VerisenseAdvertisedName? ParseAdvertisedName(string name)
        {
            var z = Z(name, nameof(name));
            return With<VerisenseAdvertisedName?>(m =>
            {
                var parts = new string[3];
                for (uint i = 0; i < 3; i++)
                {
                    var part = Utf8.Read(Native.shimmer_host_core_verisense_advertised_name_part(m, z, i));
                    if (part == null) return null;
                    parts[i] = part;
                }
                return new VerisenseAdvertisedName(parts[0], parts[1], parts[2]);
            });
        }

        /// <summary>The advertised name of its parts, each trimmed; null where one is empty.</summary>
        public static string? BuildAdvertisedName(string prefix, string passkeyId, string uniqueId)
        {
            byte[] p = Z(prefix, nameof(prefix)), k = Z(passkeyId, nameof(passkeyId)), u = Z(uniqueId, nameof(uniqueId));
            return With(m => Utf8.Read(Native.shimmer_host_core_verisense_build_advertised_name(m, p, k, u)));
        }

        /// <summary>The MAC ID at an advertised name's end: its last part's last four hex digits, upper case; null where it has fewer.</summary>
        public static string? MacIdFromName(string name)
        {
            var z = Z(name, nameof(name));
            return With(m => Utf8.Read(Native.shimmer_host_core_verisense_mac_id_from_name(m, z)));
        }

        /// <summary>The tag a host puts in a device's file names: the last four hex digits anywhere in an ID or a name, upper case; empty where it has fewer.</summary>
        public static string DeviceFileTag(string idOrName)
        {
            var z = Z(idOrName, nameof(idOrName));
            return With(m => Given(m, Native.shimmer_host_core_verisense_device_file_tag(m, z)));
        }

        /// <summary>The name of a binary file synced, yyMMdd_HHmmss_00000.bin, by the upload's time and its first payload's index (0 to 65535).</summary>
        public static string UploadBinaryFileName(long uploadTimeMs, int firstPayloadIndex) =>
            With(m => Given(m, Native.shimmer_host_core_verisense_binary_file_name(m, uploadTimeMs, Unsigned(firstPayloadIndex))));

        /// <summary>The name of a calibration blob read, yyMMdd_HHmmss_XXXX.calib, by the read's time and the blob's CRC (0 to 65535, <see cref="VerisenseCalibration.Crc"/>).</summary>
        public static string CalibrationFileName(long readTimeMs, int calibrationCrc) =>
            With(m => Given(m, Native.shimmer_host_core_verisense_calibration_file_name(m, readTimeMs, Unsigned(calibrationCrc))));

        /// <summary>The name of a parsed CSV file, yyMMdd_HHmmss_&lt;source&gt;_00000.csv, by its start time, data source (trimmed) and first payload's index (0 to 65535).</summary>
        /// <exception cref="ShimmerRefusedException">A data source empty once trimmed.</exception>
        public static string ParsedCsvFileName(long startTimeMs, string dataSource, int firstPayloadIndex)
        {
            var z = Z(dataSource, nameof(dataSource));
            return With(m => Given(m, Native.shimmer_host_core_verisense_parsed_csv_file_name(m, startTimeMs, z, Unsigned(firstPayloadIndex))));
        }

        /// <summary>
        /// The trial's, participant's and sensor's folders, each trimmed, one under the other (for
        /// <see cref="Path.Combine(string[])"/>); <see cref="BinaryFiles"/>, <see cref="CalibrationParameters"/>
        /// and <see cref="SensorCalibration"/> go under the sensor's.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">One that is empty, "." or "..", or holds a slash or a backslash.</exception>
        public static string[] SensorFolderSegments(string trialId, string participantId, string sensorUniqueId)
        {
            byte[] t = Z(trialId, nameof(trialId)), p = Z(participantId, nameof(participantId)), s = Z(sensorUniqueId, nameof(sensorUniqueId));
            return With(m =>
            {
                var segments = new string[3];
                for (uint i = 0; i < 3; i++)
                    segments[i] = Given(m, Native.shimmer_host_core_verisense_sensor_folder(m, t, p, s, i));
                return segments;
            });
        }

        /// <summary>A file name with a duplicate's " (n)" before its extension.</summary>
        /// <exception cref="ShimmerRefusedException">An index under 2.</exception>
        public static string ApplyDuplicateSuffix(string fileName, int duplicateIndex)
        {
            var z = Z(fileName, nameof(fileName));
            return With(m => Given(m, Native.shimmer_host_core_verisense_duplicate_file_name(m, z, Unsigned(duplicateIndex))));
        }

        /// <summary>The first of a file name and its duplicates from " (2)" up that is none of the names already there.</summary>
        /// <exception cref="ArgumentException">A name already there that holds a NUL.</exception>
        public static string NextAvailableDuplicateFileName(string fileName, IEnumerable<string> existing)
        {
            var z = Z(fileName, nameof(fileName));
            if (existing == null) throw new ArgumentNullException(nameof(existing));
            // Each name's UTF-8, ended by a NUL, one after another.
            var names = new MemoryStream();
            foreach (var name in existing)
            {
                if (name == null || name.IndexOf('\0') >= 0) throw new ArgumentException("a name is null or holds a NUL", nameof(existing));
                var bytes = Utf8.Z(name);
                names.Write(bytes, 0, bytes.Length);
            }
            var all = names.ToArray();
            return With(m => Given(m, Native.shimmer_host_core_verisense_next_available_file_name(m, z, all, (uint)all.Length)));
        }

        /// <summary>
        /// What a charger status value (0 to 7) means on the charger of the board of this hardware version
        /// and internal version: "Not read yet" for 7, "Unknown" for a value its chip does not give or a
        /// board whose chip is not known.
        /// </summary>
        public static string ChargerStatusText(int hardwareMajor, int hardwareMinor, int hardwareInternal, int statusValue)
        {
            Library.EnsureLoaded();
            return Utf8.Read(Native.shimmer_host_core_verisense_charger_status_text(Unsigned(hardwareMajor), Unsigned(hardwareMinor),
                Unsigned(hardwareInternal), Unsigned(statusValue))) ?? throw OutOfRange();
        }

        /// <summary>A firmware version as text, major.minor.internal, each unpadded ("2.1.3").</summary>
        public static string FirmwareVersionText(int major, int minor, int internalVersion) =>
            With(m => Given(m, Native.shimmer_host_core_verisense_firmware_version_text(m, Unsigned(major), Unsigned(minor), Unsigned(internalVersion))));

        /// <summary>
        /// A production configuration to write (C ABI 53), all 56 bytes, for
        /// <see cref="VerisenseSession.WriteProductionConfig"/>: the ID's 12 hex digits; the hardware and
        /// firmware versions (0 to 255, the internal ones to 65535); the passkey ID (2 characters), the
        /// passkey (6 digits) and the advertising name's prefix (up to 32 characters), each null or empty
        /// where it is not to be set; and whether its BLE DFU service is on at boot. The device reports its
        /// own firmware version whatever is written.
        /// </summary>
        /// <exception cref="ShimmerRefusedException">An ID that is not 12 hex digits, or a text that does not fit its field.</exception>
        public static unsafe byte[] BuildProductionConfig(string verisenseId, int hardwareMajor, int hardwareMinor, int hardwareInternal,
            int firmwareMajor, int firmwareMinor, int firmwareInternal, string? passkeyId = null, string? passkey = null,
            string? advertisingNamePrefix = null, bool dfuEnabled = true)
        {
            var id = Z(verisenseId, nameof(verisenseId));
            byte[]? Optional(string? text) => text == null ? null : Utf8.Z(text);
            return With(m =>
            {
                var code = Native.shimmer_host_core_verisense_build_production_config(m, id, Unsigned(hardwareMajor), Unsigned(hardwareMinor),
                    Unsigned(hardwareInternal), Unsigned(firmwareMajor), Unsigned(firmwareMinor), Unsigned(firmwareInternal), Optional(passkeyId),
                    Optional(passkey), Optional(advertisingNamePrefix), dfuEnabled ? 1 : 0);
                if (code == Abi.ErrorRefused)
                    throw new ShimmerRefusedException(Utf8.Read(Native.shimmer_host_core_verisense_refusal(m)) ?? "");
                if (code == Abi.ErrorArgument) throw OutOfRange();
                Library.Check(code, "production configuration");
                var p = Native.shimmer_host_core_verisense_request_bytes(m, out var len);
                return Utf8.Bytes(p, len);
            });
        }

        /// <summary>A call on a messages handle of its own, freed after: its text is copied first.</summary>
        private static T With<T>(Func<VerisenseMessagesHandle, T> call)
        {
            Library.EnsureLoaded();
            using var m = Native.shimmer_host_core_verisense_new();
            if (m.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a Verisense's messages");
            return call(m);
        }

        /// <summary>The text a call gave; where it gave none, the library's refusal, or a number out of its range.</summary>
        private static string Given(VerisenseMessagesHandle m, IntPtr text)
        {
            var given = Utf8.Read(text);
            if (given != null) return given;
            var refusal = Utf8.Read(Native.shimmer_host_core_verisense_refusal(m));
            if (!string.IsNullOrEmpty(refusal)) throw new ShimmerRefusedException(refusal!);
            throw OutOfRange();
        }

        private static ShimmerLibraryException OutOfRange() =>
            new ShimmerLibraryException("the shimmer-host-core library refused the call: a number out of its field's range");

        private static byte[] Z(string text, string name) => Utf8.Z(text ?? throw new ArgumentNullException(name));

        /// <summary>A number for the library to range-check: a negative one is out of every range.</summary>
        private static uint Unsigned(int value) => value < 0 ? uint.MaxValue : (uint)value;
    }
}
