package com.shimmerresearch.hostcore.logandstream;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.function.Function;

import com.shimmerresearch.hostcore.internal.NativeLibrary;
import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

/**
 * A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46): a calibration dump read
 * from bytes and built record by record, an inertial sensor's 21-byte calibration record read and
 * written, and each sensor's defaults by IMU, sensor ID and range. For a host that shows, edits and
 * saves calibrations with no device connected, from a file or to one. A calibration's values are
 * {@link LogAndStreamProtocol#writeCalibration}'s 15, as {@link Calibration#inForce} holds them: the
 * offset (3), the sensitivity (3) and the alignment (9, row by row).
 */
public final class CalibrationCodecs {

	/** The IMUs whose sensors have defaults (SHIMMER_LOGANDSTREAM_IMU_*). */
	public static final class Imu {
		/** KXRB5-2042, MPU9150 and LSM303DLHC. */
		public static final int SHIMMER3 = NativeLibrary.IMU_SHIMMER3;
		/** KXTC9-2050, MPU9250 and LSM303AHTR. */
		public static final int SHIMMER3_NEW_IMU = NativeLibrary.IMU_SHIMMER3_NEW_IMU;
		/** LSM6DSV, LIS2DW12, LIS2MDL, ADXL371 and LIS3MDL. */
		public static final int SHIMMER3R = NativeLibrary.IMU_SHIMMER3R;

		private Imu() {
		}
	}

	/** The version of the device that wrote a calibration dump. */
	public static final class DumpVersion {
		public final int hardwareVersion;
		public final int firmwareIdentifier;
		public final int firmwareMajor;
		public final int firmwareMinor;
		public final int firmwareInternal;

		public DumpVersion(int hardwareVersion, int firmwareIdentifier, int firmwareMajor, int firmwareMinor,
				int firmwareInternal) {
			this.hardwareVersion = hardwareVersion;
			this.firmwareIdentifier = firmwareIdentifier;
			this.firmwareMajor = firmwareMajor;
			this.firmwareMinor = firmwareMinor;
			this.firmwareInternal = firmwareInternal;
		}

		@Override
		public boolean equals(Object o) {
			if (!(o instanceof DumpVersion)) {
				return false;
			}
			DumpVersion v = (DumpVersion) o;
			return hardwareVersion == v.hardwareVersion && firmwareIdentifier == v.firmwareIdentifier
					&& firmwareMajor == v.firmwareMajor && firmwareMinor == v.firmwareMinor
					&& firmwareInternal == v.firmwareInternal;
		}

		@Override
		public int hashCode() {
			return Arrays.hashCode(
					new int[] { hardwareVersion, firmwareIdentifier, firmwareMajor, firmwareMinor, firmwareInternal });
		}
	}

	/** A record of a calibration dump, as it stands in the bytes. */
	public static final class DumpRecord {
		/** The calibration dump's sensor ID, as {@link LogAndStreamProtocol#writeCalibration} takes it. */
		public final int sensorId;
		public final int range;
		/**
		 * When it was calibrated: 8 bytes of 32768 Hz ticks, LSB first; all zero if undated (the
		 * firmware's mark for its defaults).
		 */
		public final byte[] time;
		/** Its calibration bytes: 21 for an inertial sensor's record. */
		public final byte[] data;

		public DumpRecord(int sensorId, int range, byte[] time, byte[] data) {
			this.sensorId = sensorId;
			this.range = range;
			this.time = time.clone();
			this.data = data.clone();
		}

		@Override
		public boolean equals(Object o) {
			if (!(o instanceof DumpRecord)) {
				return false;
			}
			DumpRecord r = (DumpRecord) o;
			return sensorId == r.sensorId && range == r.range && Arrays.equals(time, r.time)
					&& Arrays.equals(data, r.data);
		}

		@Override
		public int hashCode() {
			return 31 * (31 * sensorId + range) + Arrays.hashCode(data);
		}
	}

	/** A calibration dump held as bytes: its stated length, version, and every record. */
	public static final class Dump {
		/** How many bytes follow the first two, as the dump states it. */
		public final int statedLength;
		public final DumpVersion version;
		public final List<DumpRecord> records;

		Dump(int statedLength, DumpVersion version, List<DumpRecord> records) {
			this.statedLength = statedLength;
			this.version = version;
			this.records = Collections.unmodifiableList(records);
		}
	}

	/** A sensor's defaults for an IMU: its units, sensitivity scale, and the ranges it has them for. */
	public static final class Defaults {
		/** The calibrated units, the Java driver's: "m/(s^2)", "deg/s" or "local_flux". */
		public final String unit;
		/** What its records' sensitivities are divided by: 100 for a gyro, 1 otherwise. */
		public final int sensitivityScale;
		/** The ranges it has defaults for, lowest first. */
		public final int[] ranges;
		/** The range whose defaults apply to a range it has none for. */
		public final int defaultRange;

		Defaults(String unit, int sensitivityScale, int[] ranges, int defaultRange) {
			this.unit = unit;
			this.sensitivityScale = sensitivityScale;
			this.ranges = ranges;
			this.defaultRange = defaultRange;
		}
	}

	/** A sensor's default calibration at a range. */
	public static final class DefaultCalibration {
		/** The range the values are for: the range asked, or the sensor's default range. */
		public final int range;
		/** Its 15 values, writeCalibration's order. */
		public final double[] values;
		public final String unit;
		public final int sensitivityScale;

		DefaultCalibration(int range, double[] values, String unit, int sensitivityScale) {
			this.range = range;
			this.values = values;
			this.unit = unit;
			this.sensitivityScale = sensitivityScale;
		}
	}

	/** A range no sensor has defaults for, so that the library answers with the sensor's default range. */
	private static final int NO_SUCH_RANGE = 256;

	private CalibrationCodecs() {
	}

	private static NativeLibrary lib() {
		return NativeLibrary.Holder.LIB;
	}

	private static <T> T withCodec(Function<Pointer, T> f) {
		Pointer c = lib().shimmer_host_core_logandstream_calibration_codec_new();
		try {
			return f.apply(c);
		} finally {
			lib().shimmer_host_core_logandstream_calibration_codec_free(c);
		}
	}

	private static byte[] bytesOut(Pointer p, IntByReference n) {
		return p == null ? new byte[0] : p.getByteArray(0, n.getValue());
	}

	/**
	 * A calibration dump read from bytes, as {@link LogAndStreamProtocol#getCalibrationDump} gives them
	 * or a file holds them. Lenient, as the Java driver is: any bytes are read, holding what records
	 * they can; an all-zero dump holds none, and a record cut short ends them.
	 */
	public static Dump parseDump(byte[] dump) {
		return withCodec(c -> {
			if (lib().shimmer_host_core_logandstream_calibration_codec_parse_dump(c, dump, dump.length) != NativeLibrary.OK) {
				throw new IllegalStateException("the shimmer-host-core library failed reading a calibration dump");
			}
			IntByReference n = new IntByReference();
			double[] h = lib().shimmer_host_core_logandstream_calibration_codec_dump_header(c, n).getDoubleArray(0,
					n.getValue());
			List<DumpRecord> records = new ArrayList<>();
			int count = lib().shimmer_host_core_logandstream_calibration_codec_record_count(c);
			for (int i = 0; i < count; i++) {
				byte[] time = bytesOut(lib().shimmer_host_core_logandstream_calibration_codec_record_time(c, i, n), n);
				byte[] data = bytesOut(lib().shimmer_host_core_logandstream_calibration_codec_record_bytes(c, i, n), n);
				records.add(new DumpRecord(lib().shimmer_host_core_logandstream_calibration_codec_record_sensor_id(c, i),
						lib().shimmer_host_core_logandstream_calibration_codec_record_range(c, i), time, data));
			}
			return new Dump((int) h[0],
					new DumpVersion((int) h[1], (int) h[2], (int) h[3], (int) h[4], (int) h[5]), records);
		});
	}

	/**
	 * A calibration dump's bytes, from a device's version and its records in order, as
	 * {@link LogAndStreamProtocol#writeCalibrationDump} takes them.
	 *
	 * @throws IllegalArgumentException for a version number past its field, a time that is not 8
	 *                                  bytes, or more than 255 calibration bytes in a record
	 */
	public static byte[] dumpBytes(DumpVersion version, List<DumpRecord> records) {
		return withCodec(c -> {
			DumpVersion v = version;
			if (lib().shimmer_host_core_logandstream_calibration_codec_start_dump(c, v.hardwareVersion,
					v.firmwareIdentifier, v.firmwareMajor, v.firmwareMinor, v.firmwareInternal) != NativeLibrary.OK) {
				throw new IllegalArgumentException("a calibration dump's version number is past its field");
			}
			for (DumpRecord r : records) {
				if (lib().shimmer_host_core_logandstream_calibration_codec_add_record(c, r.sensorId, r.range, r.time,
						r.time.length, r.data, r.data.length) != NativeLibrary.OK) {
					throw new IllegalArgumentException("a calibration dump's record (sensor " + r.sensorId + ", range "
							+ r.range + ") needs an 8-byte time and at most 255 calibration bytes");
				}
			}
			IntByReference n = new IntByReference();
			return bytesOut(lib().shimmer_host_core_logandstream_calibration_codec_dump(c, n), n);
		});
	}

	/**
	 * An inertial sensor's 21-byte calibration record read (parseCalParamByteArray), its
	 * sensitivities divided by {@code sensitivityScale} ({@link Defaults#sensitivityScale}: 100 for a
	 * gyro): its 15 values; null for a record that holds none (shorter than 21 bytes, or all 0xFF or
	 * all zero), and for a scale that is not a positive number.
	 */
	public static double[] parseRecord(byte[] record, double sensitivityScale) {
		return withCodec(c -> {
			IntByReference n = new IntByReference();
			Pointer p = lib().shimmer_host_core_logandstream_calibration_codec_parse_record(c, record, record.length,
					sensitivityScale, n);
			return p == null || n.getValue() != 15 ? null : p.getDoubleArray(0, 15);
		});
	}

	/**
	 * An inertial sensor's 21-byte calibration record (generateCalParamByteArray) from its 15
	 * values, its sensitivities times {@code sensitivityScale}: offsets truncated toward zero,
	 * sensitivities and the alignment (in hundredths) rounded half up, a value past its bytes keeping
	 * its low bytes.
	 *
	 * @throws IllegalArgumentException for other than 15 values, or a scale that is not a positive
	 *                                  number
	 */
	public static byte[] record(double[] values, double sensitivityScale) {
		if (values.length != 15) {
			throw new IllegalArgumentException("a calibration is 15 values, not " + values.length);
		}
		double[] offset = Arrays.copyOfRange(values, 0, 3);
		double[] sensitivity = Arrays.copyOfRange(values, 3, 6);
		double[] alignment = Arrays.copyOfRange(values, 6, 15);
		return withCodec(c -> {
			IntByReference n = new IntByReference();
			Pointer p = lib().shimmer_host_core_logandstream_calibration_codec_record(c, offset, sensitivity, alignment,
					sensitivityScale, n);
			if (p == null) {
				throw new IllegalArgumentException("a sensitivity scale is a positive number, not " + sensitivityScale);
			}
			return bytesOut(p, n);
		});
	}

	/**
	 * A sensor's defaults for an IMU ({@link Imu}): its units, sensitivity scale, and the ranges it
	 * has defaults for; null for a sensor the IMU does not have.
	 */
	public static Defaults defaults(int imu, int sensorId) {
		int mask = lib().shimmer_host_core_logandstream_default_calibration_ranges(imu, sensorId);
		String unit = lib().shimmer_host_core_logandstream_calibration_unit(sensorId);
		if (mask == 0 || unit == null) {
			return null;
		}
		int[] ranges = new int[Integer.bitCount(mask)];
		for (int r = 0, k = 0; r < 32; r++) {
			if ((mask >>> r & 1) != 0) {
				ranges[k++] = r;
			}
		}
		return new Defaults(unit, lib().shimmer_host_core_logandstream_calibration_sensitivity_scale(sensorId), ranges,
				lib().shimmer_host_core_logandstream_default_calibration_range(imu, sensorId, NO_SUCH_RANGE));
	}

	/**
	 * A sensor's default calibration at a range for an IMU ({@link Imu}): that range's, or where it
	 * has none the sensor's default range's (a Shimmer3's LSM303DLHC mag has no range 0, and gives
	 * range 1's); null for a sensor the IMU does not have.
	 */
	public static DefaultCalibration defaultCalibration(int imu, int sensorId, int range) {
		int used = lib().shimmer_host_core_logandstream_default_calibration_range(imu, sensorId, range);
		String unit = lib().shimmer_host_core_logandstream_calibration_unit(sensorId);
		if (used < 0 || unit == null) {
			return null;
		}
		double[] values = withCodec(c -> {
			IntByReference n = new IntByReference();
			Pointer p = lib().shimmer_host_core_logandstream_calibration_codec_default(c, imu, sensorId, range, n);
			return p == null ? null : p.getDoubleArray(0, n.getValue());
		});
		if (values == null || values.length != 15) {
			return null;
		}
		return new DefaultCalibration(used, values, unit,
				lib().shimmer_host_core_logandstream_calibration_sensitivity_scale(sensorId));
	}
}
