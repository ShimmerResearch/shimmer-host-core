using System;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore.LogAndStream
{
    /// <summary>The IMUs whose sensors have defaults (SHIMMER_LOGANDSTREAM_IMU_*).</summary>
    public enum Imu
    {
        /// <summary>KXRB5-2042, MPU9150 and LSM303DLHC.</summary>
        Shimmer3 = Abi.ImuShimmer3,
        /// <summary>KXTC9-2050, MPU9250 and LSM303AHTR.</summary>
        Shimmer3NewImu = Abi.ImuShimmer3NewImu,
        /// <summary>LSM6DSV, LIS2DW12, LIS2MDL, ADXL371 and LIS3MDL.</summary>
        Shimmer3R = Abi.ImuShimmer3R,
    }

    /// <summary>The version of the device that wrote a calibration dump.</summary>
    public sealed record CalibrationDumpVersion(long HardwareVersion, long FirmwareIdentifier, long FirmwareMajor, long FirmwareMinor, long FirmwareInternal);

    /// <summary>A record of a calibration dump, as it stands in the bytes.</summary>
    /// <param name="SensorId">The calibration dump's sensor ID, as <see cref="LogAndStreamProtocol.WriteCalibration"/> takes it.</param>
    /// <param name="Time">When it was calibrated: 8 bytes of 32768 Hz ticks, LSB first; all zero if undated (the firmware's mark for its defaults).</param>
    /// <param name="Data">Its calibration bytes: 21 for an inertial sensor's record.</param>
    public sealed record CalibrationDumpRecord(int SensorId, int Range, byte[] Time, byte[] Data)
    {
        public bool Equals(CalibrationDumpRecord? other) =>
            other is not null && SensorId == other.SensorId && Range == other.Range
            && Time.SequenceEqual(other.Time) && Data.SequenceEqual(other.Data);

        public override int GetHashCode() => (SensorId, Range, Data.Length).GetHashCode();
    }

    /// <summary>A calibration dump held as bytes: its stated length, version, and every record.</summary>
    /// <param name="StatedLength">How many bytes follow the first two, as the dump states it.</param>
    public sealed record CalibrationDump(int StatedLength, CalibrationDumpVersion Version, IReadOnlyList<CalibrationDumpRecord> Records);

    /// <summary>A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has them for.</summary>
    /// <param name="Unit">The calibrated units, the Java driver's: "m/(s^2)", "deg/s" or "local_flux".</param>
    /// <param name="SensitivityScale">What its records' sensitivities are divided by: 100 for a gyro, 1 otherwise.</param>
    /// <param name="Ranges">The ranges it has defaults for, lowest first.</param>
    /// <param name="DefaultRange">The range whose defaults apply to a range it has none for.</param>
    public sealed record CalibrationDefaults(string Unit, int SensitivityScale, IReadOnlyList<int> Ranges, int DefaultRange);

    /// <summary>A sensor's default calibration at a range.</summary>
    /// <param name="Range">The range the values are for: the range asked, or the sensor's default range.</param>
    public sealed record DefaultCalibration(int Range, CalibrationValues Values, string Unit, int SensitivityScale);

    /// <summary>
    /// A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46): a calibration dump
    /// read from bytes and built record by record, an inertial sensor's 21-byte calibration record
    /// read and written, and each sensor's defaults by IMU, sensor ID and range. For a host that
    /// shows, edits and saves calibrations with no device connected, from a file or to one.
    /// </summary>
    public static unsafe class CalibrationCodecs
    {
        /// <summary>A range no sensor has defaults for, so that the library answers with the sensor's default range.</summary>
        private const uint NoSuchRange = 256;

        private static T WithCodec<T>(Func<CalibrationCodecHandle, T> f)
        {
            Library.EnsureLoaded();
            using var c = Native.shimmer_host_core_logandstream_calibration_codec_new();
            if (c.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a calibration codec");
            return f(c);
        }

        /// <summary>
        /// A calibration dump read from bytes, as <see cref="LogAndStreamProtocol.CalibrationDump"/> gives
        /// them or a file holds them. Lenient, as the Java driver is: any bytes are read, holding what
        /// records they can; an all-zero dump holds none, and a record cut short ends them.
        /// </summary>
        public static CalibrationDump ParseDump(byte[] dump) => WithCodec(c =>
        {
            Library.Check(Native.shimmer_host_core_logandstream_calibration_codec_parse_dump(c, dump, (uint)dump.Length), "calibration codec");
            var h = Utf8.Doubles(Native.shimmer_host_core_logandstream_calibration_codec_dump_header(c, out var n), n);
            var records = new List<CalibrationDumpRecord>();
            var count = Native.shimmer_host_core_logandstream_calibration_codec_record_count(c);
            for (uint i = 0; i < count; i++)
            {
                var time = Utf8.Bytes(Native.shimmer_host_core_logandstream_calibration_codec_record_time(c, i, out var tn), tn);
                var data = Utf8.Bytes(Native.shimmer_host_core_logandstream_calibration_codec_record_bytes(c, i, out var dn), dn);
                records.Add(new CalibrationDumpRecord(
                    Native.shimmer_host_core_logandstream_calibration_codec_record_sensor_id(c, i),
                    Native.shimmer_host_core_logandstream_calibration_codec_record_range(c, i), time, data));
            }
            return new CalibrationDump((int)h[0],
                new CalibrationDumpVersion((long)h[1], (long)h[2], (long)h[3], (long)h[4], (long)h[5]), records);
        });

        /// <summary>
        /// A calibration dump's bytes, from a device's version and its records in order, as
        /// <see cref="LogAndStreamProtocol.WriteCalibrationDump"/> takes them.
        /// </summary>
        /// <exception cref="ArgumentException">A version number past its field, a time that is not 8 bytes, or more than 255 calibration bytes in a record.</exception>
        public static byte[] DumpBytes(CalibrationDumpVersion version, IEnumerable<CalibrationDumpRecord> records) => WithCodec(c =>
        {
            var v = version;
            foreach (var number in new[] { v.HardwareVersion, v.FirmwareIdentifier, v.FirmwareMajor, v.FirmwareMinor, v.FirmwareInternal })
                if (number < 0 || number > uint.MaxValue)
                    throw new ArgumentException("a calibration dump's version number is past its field", nameof(version));
            if (Native.shimmer_host_core_logandstream_calibration_codec_start_dump(c, (uint)v.HardwareVersion, (uint)v.FirmwareIdentifier,
                    (uint)v.FirmwareMajor, (uint)v.FirmwareMinor, (uint)v.FirmwareInternal) != Abi.Ok)
                throw new ArgumentException("a calibration dump's version number is past its field", nameof(version));
            foreach (var r in records)
            {
                if (r.SensorId < 0 || r.Range < 0
                    || Native.shimmer_host_core_logandstream_calibration_codec_add_record(c, (uint)r.SensorId, (uint)r.Range,
                        r.Time, (uint)r.Time.Length, r.Data, (uint)r.Data.Length) != Abi.Ok)
                    throw new ArgumentException(
                        $"a calibration dump's record (sensor {r.SensorId}, range {r.Range}) needs an 8-byte time and at most 255 calibration bytes",
                        nameof(records));
            }
            return Utf8.Bytes(Native.shimmer_host_core_logandstream_calibration_codec_dump(c, out var n), n);
        });

        /// <summary>
        /// An inertial sensor's 21-byte calibration record read (the Java driver's
        /// parseCalParamByteArray), its sensitivities divided by <paramref name="sensitivityScale"/>
        /// (<see cref="CalibrationDefaults.SensitivityScale"/>: 100 for a gyro); null for a record that
        /// holds none (shorter than 21 bytes, or all 0xFF or all zero), and for a scale that is not a
        /// positive number.
        /// </summary>
        public static CalibrationValues? ParseRecord(byte[] record, double sensitivityScale = 1) => WithCodec(c =>
        {
            var p = Native.shimmer_host_core_logandstream_calibration_codec_parse_record(c, record, (uint)record.Length, sensitivityScale, out var n);
            return p == null || n != 15 ? null : CalibrationValues.FromValues(Utf8.Doubles(p, n), 0);
        });

        /// <summary>
        /// An inertial sensor's 21-byte calibration record (the Java driver's
        /// generateCalParamByteArray), its sensitivities times <paramref name="sensitivityScale"/>:
        /// offsets truncated toward zero, sensitivities and the alignment (in hundredths) rounded half
        /// up, a value past its bytes keeping its low bytes.
        /// </summary>
        /// <exception cref="ArgumentException">Parts of the wrong length, or a scale that is not a positive number.</exception>
        public static byte[] Record(CalibrationValues values, double sensitivityScale = 1)
        {
            if (values.Offset.Count != 3 || values.Sensitivity.Count != 3 || values.Alignment.Count != 9)
                throw new ArgumentException("a calibration is an offset (3), a sensitivity (3) and an alignment (9)", nameof(values));
            return WithCodec(c =>
            {
                var p = Native.shimmer_host_core_logandstream_calibration_codec_record(c, values.Offset.ToArray(),
                    values.Sensitivity.ToArray(), values.Alignment.ToArray(), sensitivityScale, out var n);
                if (p == null)
                    throw new ArgumentException($"a sensitivity scale is a positive number, not {sensitivityScale}", nameof(sensitivityScale));
                return Utf8.Bytes(p, n);
            });
        }

        /// <summary>
        /// A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has defaults
        /// for; null for a sensor the IMU does not have.
        /// </summary>
        public static CalibrationDefaults? Defaults(Imu imu, int sensorId)
        {
            Library.EnsureLoaded();
            if (sensorId < 0) return null;
            var id = (uint)sensorId;
            var mask = Native.shimmer_host_core_logandstream_default_calibration_ranges((int)imu, id);
            var unit = Utf8.Read(Native.shimmer_host_core_logandstream_calibration_unit(id));
            if (mask == 0 || unit == null) return null;
            var ranges = Enumerable.Range(0, 32).Where(r => (mask >> r & 1) != 0).ToArray();
            return new CalibrationDefaults(unit, Native.shimmer_host_core_logandstream_calibration_sensitivity_scale(id), ranges,
                Native.shimmer_host_core_logandstream_default_calibration_range((int)imu, id, NoSuchRange));
        }

        /// <summary>
        /// A sensor's default calibration at a range for an IMU: that range's, or where it has none the
        /// sensor's default range's (a Shimmer3's LSM303DLHC mag has no range 0, and gives range 1's);
        /// null for a sensor the IMU does not have.
        /// </summary>
        public static DefaultCalibration? Default(Imu imu, int sensorId, int range)
        {
            Library.EnsureLoaded();
            if (sensorId < 0 || range < 0) return null;
            var id = (uint)sensorId;
            var used = Native.shimmer_host_core_logandstream_default_calibration_range((int)imu, id, (uint)range);
            var unit = Utf8.Read(Native.shimmer_host_core_logandstream_calibration_unit(id));
            if (used < 0 || unit == null) return null;
            var values = WithCodec(c => Utf8.Doubles(
                Native.shimmer_host_core_logandstream_calibration_codec_default(c, (int)imu, id, (uint)range, out var n), n));
            if (values.Length != 15) return null;
            return new DefaultCalibration(used, CalibrationValues.FromValues(values, 0), unit,
                Native.shimmer_host_core_logandstream_calibration_sensitivity_scale(id));
        }
    }
}
