using System;
using System.Collections.Generic;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>A block of a Verisense calibration blob: a calibration sensor at one range.</summary>
    /// <param name="SensorId">The calibration sensor (<see cref="VerisenseCalibration.Lsm6dsvAccel"/> and the others).</param>
    /// <param name="Range">The full scale's index.</param>
    /// <param name="Quality">0 unknown, 1 poor, 2 ok, 3 good.</param>
    /// <param name="TimeS">When it was calibrated, seconds since 1970; 0 for a default the firmware seeded.</param>
    /// <param name="Data">The calibration: an inertial sensor's 60 bytes, or any other as it is.</param>
    public sealed record VerisenseCalibrationBlock(int SensorId, int Range, int Quality, long TimeS, byte[] Data);

    /// <summary>An inertial sensor's calibration at one range, as the blob holds it (float32s).</summary>
    /// <param name="Bias">Per axis, in counts.</param>
    /// <param name="Sensitivity">Per axis, in counts per unit.</param>
    /// <param name="Alignment">Row by row, 9 values.</param>
    public sealed record VerisenseImuCalibration(double[] Bias, double[] Sensitivity, double[] Alignment);

    /// <summary>
    /// A Verisense's calibration blob: each inertial sensor's calibration at each of its ranges, as the
    /// device holds it and gives it to a host (from firmware v2.00.004), read or seeded as the firmware
    /// seeds it, and written back as the same bytes.
    /// </summary>
    /// <remarks>
    /// The library also calibrates a stream's and files' samples with a blob; this binding does not
    /// have the Verisense stream and files yet. Not thread-safe; dispose of it when done.
    /// </remarks>
    public sealed class VerisenseCalibration : IDisposable
    {
        public const int Lsm6dsvAccel = Abi.VerisenseCalibrationLsm6dsvAccel;
        public const int Lsm6dsvGyro = Abi.VerisenseCalibrationLsm6dsvGyro;
        public const int Lis2dw12Accel = Abi.VerisenseCalibrationLis2dw12Accel;
        public const int Lsm6ds3Accel = Abi.VerisenseCalibrationLsm6ds3Accel;
        public const int Lsm6ds3Gyro = Abi.VerisenseCalibrationLsm6ds3Gyro;
        public const int Lis2mdlMag = Abi.VerisenseCalibrationLis2mdlMag;

        private readonly VerisenseCalibrationHandle _c;

        private VerisenseCalibration()
        {
            Library.EnsureLoaded();
            _c = Native.shimmer_logandstream_verisense_calibration_new();
            if (_c.IsInvalid) throw new OutOfMemoryException("the shimmer-logandstream library could not make a calibration");
        }

        /// <summary>Reads a blob as the device gave it.</summary>
        /// <exception cref="ShimmerRefusedException">Its lengths do not add up; the message says how.</exception>
        public static VerisenseCalibration Parse(byte[] blob)
        {
            if (blob == null) throw new ArgumentNullException(nameof(blob));
            var c = new VerisenseCalibration();
            var code = Native.shimmer_logandstream_verisense_calibration_parse(c._c, blob, (uint)blob.Length);
            if (code == Abi.ErrorRefused)
            {
                var why = Utf8.Read(Native.shimmer_logandstream_verisense_calibration_refusal(c._c)) ?? "";
                c.Dispose();
                throw new ShimmerRefusedException(why);
            }
            Library.Check(code, "VerisenseCalibration");
            return c;
        }

        /// <summary>The blob the firmware seeds for this board and firmware where its EEPROM holds none.</summary>
        public static VerisenseCalibration Seed(int hardwareMajor, int hardwareMinor, int firmwareMajor, int firmwareMinor, int firmwareInternal)
        {
            var c = new VerisenseCalibration();
            var code = Native.shimmer_logandstream_verisense_calibration_seed(c._c, (uint)hardwareMajor, (uint)hardwareMinor,
                (uint)firmwareMajor, (uint)firmwareMinor, (uint)firmwareInternal);
            if (code != Abi.Ok) c.Dispose();
            Library.Check(code, "VerisenseCalibration");
            return c;
        }

        /// <summary>The CRC-16/CCITT of a blob's bytes: the calibration's version, which each payload the device logs carries.</summary>
        public static int Crc(byte[] blob)
        {
            Library.EnsureLoaded();
            var crc = Native.shimmer_logandstream_verisense_calibration_crc(blob, (uint)blob.Length);
            Library.Check(crc, "VerisenseCalibration");
            return crc;
        }

        /// <summary>The calibration sensors a board's blob holds, in the blob's order, by its generation.</summary>
        public static IReadOnlyList<int> CalibrationSensors(int hardwareMajor, int hardwareMinor)
        {
            Library.EnsureLoaded();
            var count = Native.shimmer_logandstream_verisense_calibration_sensor_count((uint)hardwareMajor, (uint)hardwareMinor);
            var ids = new int[count];
            for (uint i = 0; i < count; i++)
                ids[i] = Native.shimmer_logandstream_verisense_calibration_sensor((uint)hardwareMajor, (uint)hardwareMinor, i);
            return ids;
        }

        /// <summary>Whether this firmware has the blob (from v2.00.004).</summary>
        public static bool FirmwareHasBlob(int major, int minor, int internalVersion)
        {
            Library.EnsureLoaded();
            var code = Native.shimmer_logandstream_verisense_calibration_firmware_has_blob((uint)major, (uint)minor, (uint)internalVersion);
            Library.Check(code, "VerisenseCalibration");
            return code == 1;
        }

        /// <summary>The blob's bytes, as the device holds them and takes them back.</summary>
        public unsafe byte[] Bytes
        {
            get
            {
                var p = Native.shimmer_logandstream_verisense_calibration_bytes(Handle, out var len);
                return Utf8.Bytes(p, len);
            }
        }

        private unsafe double[] Header => Utf8.Doubles(Native.shimmer_logandstream_verisense_calibration_values(Handle, out var count), count);

        /// <summary>The layout's version.</summary>
        public int FormatVersion => (int)Header[0];

        /// <summary>The board that wrote it: major, minor.</summary>
        public (int Major, int Minor) Hardware
        {
            get { var h = Header; return ((int)h[1], (int)h[2]); }
        }

        /// <summary>The firmware that wrote it: major, minor, internal.</summary>
        public (int Major, int Minor, int Internal) Firmware
        {
            get { var h = Header; return ((int)h[3], (int)h[4], (int)h[5]); }
        }

        /// <summary>Bytes 10-11, kept to write back as they were.</summary>
        public int Reserved => (int)Header[6];

        /// <summary>Its blocks, in order.</summary>
        public unsafe IReadOnlyList<VerisenseCalibrationBlock> Blocks
        {
            get
            {
                var c = Handle;
                var count = Native.shimmer_logandstream_verisense_calibration_block_count(c);
                var blocks = new List<VerisenseCalibrationBlock>((int)count);
                for (uint i = 0; i < count; i++)
                {
                    var v = Utf8.Doubles(Native.shimmer_logandstream_verisense_calibration_block_values(c, i, out var n), n);
                    var data = Utf8.Bytes(Native.shimmer_logandstream_verisense_calibration_block_data(c, i, out var len), len);
                    blocks.Add(new VerisenseCalibrationBlock((int)v[0], (int)v[1], (int)v[2], (long)v[3], data));
                }
                return blocks;
            }
        }

        /// <summary>A calibration sensor's calibration at a range, as the firmware finds it; null where the blob has none.</summary>
        public unsafe VerisenseImuCalibration? Imu(int sensorId, int range)
        {
            if (sensorId < 0 || range < 0) return null;
            var p = Native.shimmer_logandstream_verisense_calibration_imu(Handle, (uint)sensorId, (uint)range, out var count);
            if (p == null) return null;
            var v = Utf8.Doubles(p, count);
            return new VerisenseImuCalibration(Part(v, 0, 3), Part(v, 3, 3), Part(v, 6, 9));
        }

        private static double[] Part(double[] values, int at, int count)
        {
            var part = new double[count];
            Array.Copy(values, at, part, 0, count);
            return part;
        }

        public void Dispose() => _c.Dispose();

        private VerisenseCalibrationHandle Handle
        {
            get
            {
                if (_c.IsClosed) throw new ObjectDisposedException(nameof(VerisenseCalibration));
                return _c;
            }
        }
    }
}
