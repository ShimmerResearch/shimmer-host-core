package com.shimmerresearch.hostcore.verisense;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

import com.sun.jna.Pointer;
import com.sun.jna.ptr.IntByReference;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * A Verisense's calibration blob, read by the shimmer-host-core library: each inertial sensor's
 * calibration at each of its ranges, as the device holds it and gives it to a host (from firmware
 * v2.00.004, {@link #firmwareHasBlob}). Read from the device's bytes ({@link #parse}), or the one the
 * firmware seeds for a board and firmware ({@link #seed}). Given to a {@link VerisenseDataStream} or
 * {@link VerisenseDataFile}, it calibrates their inertial sensors' samples with the device's own
 * calibration: each sensor with the blob's block at the range it is at, and with its default where the
 * blob has none.
 * <p>
 * Not thread-safe: one thread at a time. {@link #close()} it when done.
 */
public final class VerisenseCalibration implements AutoCloseable {

	/** The calibration sensors' IDs: the blob's own, not the data blocks' sensor IDs. */
	public static final int LSM6DSV_ACCEL = 37;
	public static final int LSM6DSV_GYRO = 38;
	public static final int LIS2DW12_ACCEL = 39;
	public static final int LSM6DS3_ACCEL = 40;
	public static final int LSM6DS3_GYRO = 41;
	public static final int LIS2MDL_MAG = 42;

	/** A block of the blob: a calibration sensor's calibration at one range. */
	public static final class Block {
		public final int sensorId;
		/** The full scale's index. */
		public final int range;
		/** 0 unknown, 1 poor, 2 ok, 3 good. */
		public final int quality;
		/** When it was calibrated, in seconds since 1970; 0 for a default the firmware seeded. */
		public final long timeS;
		/** The calibration: an inertial sensor's 60 bytes, or any other kept as it is. */
		public final byte[] data;

		Block(double[] v, byte[] data) {
			sensorId = (int) v[0];
			range = (int) v[1];
			quality = (int) v[2];
			timeS = (long) v[3];
			this.data = data;
		}

		/** A seeded default rather than the device's own calibration. */
		public boolean isDefault() {
			return timeS == 0;
		}
	}

	/**
	 * An inertial sensor's calibration at one range, each value the float32 the blob holds: the bias in
	 * counts, the sensitivity in counts per unit, each per axis, and the alignment, row by row.
	 */
	public static final class Imu {
		public final double[] bias;
		public final double[] sensitivity;
		public final double[][] alignment;

		Imu(double[] v) {
			bias = new double[] { v[0], v[1], v[2] };
			sensitivity = new double[] { v[3], v[4], v[5] };
			alignment = new double[][] { { v[6], v[7], v[8] }, { v[9], v[10], v[11] }, { v[12], v[13], v[14] } };
		}

		/** Its 15 values, as the C ABI gives them: the bias, the sensitivity, then the alignment by rows. */
		public double[] values() {
			double[] v = new double[15];
			System.arraycopy(bias, 0, v, 0, 3);
			System.arraycopy(sensitivity, 0, v, 3, 3);
			for (int r = 0; r < 3; r++) {
				System.arraycopy(alignment[r], 0, v, 6 + 3 * r, 3);
			}
			return v;
		}
	}

	/** The layout's version. */
	public final int formatVersion;
	/** The board that wrote it. */
	public final int hardwareMajor;
	public final int hardwareMinor;
	/** The firmware that wrote it. */
	public final int firmwareMajor;
	public final int firmwareMinor;
	public final int firmwareInternal;
	/** Bytes 10-11, kept to write back as they were. */
	public final int reserved;
	public final List<Block> blocks;

	private final NativeLibrary mLib = NativeLibrary.Holder.LIB;
	private Pointer mCalibration;
	private final byte[] mBytes;

	private VerisenseCalibration(Pointer c) {
		mCalibration = c;
		IntByReference n = new IntByReference();
		Pointer bytes = mLib.shimmer_host_core_verisense_calibration_bytes(c, n);
		mBytes = bytes == null ? new byte[0] : bytes.getByteArray(0, n.getValue());
		double[] h = mLib.shimmer_host_core_verisense_calibration_values(c, n).getDoubleArray(0, n.getValue());
		formatVersion = (int) h[0];
		hardwareMajor = (int) h[1];
		hardwareMinor = (int) h[2];
		firmwareMajor = (int) h[3];
		firmwareMinor = (int) h[4];
		firmwareInternal = (int) h[5];
		reserved = (int) h[6];
		int count = mLib.shimmer_host_core_verisense_calibration_block_count(c);
		List<Block> blocks = new ArrayList<Block>(count);
		for (int i = 0; i < count; i++) {
			double[] v = mLib.shimmer_host_core_verisense_calibration_block_values(c, i, n).getDoubleArray(0, n.getValue());
			Pointer data = mLib.shimmer_host_core_verisense_calibration_block_data(c, i, n);
			blocks.add(new Block(v, data == null ? new byte[0] : data.getByteArray(0, n.getValue())));
		}
		this.blocks = Collections.unmodifiableList(blocks);
	}

	/**
	 * Reads a blob as the device gave it.
	 *
	 * @throws IllegalArgumentException with why, for bytes whose lengths do not add up: shorter than its
	 *                                  header, its length field not its length less 2, a block past its
	 *                                  end, bytes after its last block
	 */
	public static VerisenseCalibration parse(byte[] blob) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		Pointer c = lib.shimmer_host_core_verisense_calibration_new();
		int code = lib.shimmer_host_core_verisense_calibration_parse(c, blob, blob.length);
		if (code != NativeLibrary.OK) {
			String why = code == NativeLibrary.ERROR_REFUSED
					? lib.shimmer_host_core_verisense_calibration_refusal(c).getString(0, "UTF-8")
					: "the shimmer-host-core library refused the call (" + code + ")";
			lib.shimmer_host_core_verisense_calibration_free(c);
			throw new IllegalArgumentException(why);
		}
		return new VerisenseCalibration(c);
	}

	/** The blob the firmware seeds for this board and firmware where its EEPROM holds none. */
	public static VerisenseCalibration seed(int hardwareMajor, int hardwareMinor, int firmwareMajor, int firmwareMinor,
			int firmwareInternal) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		Pointer c = lib.shimmer_host_core_verisense_calibration_new();
		int code = lib.shimmer_host_core_verisense_calibration_seed(c, hardwareMajor, hardwareMinor, firmwareMajor,
				firmwareMinor, firmwareInternal);
		if (code != NativeLibrary.OK) {
			lib.shimmer_host_core_verisense_calibration_free(c);
			throw new IllegalArgumentException("a board or firmware version past its fields");
		}
		return new VerisenseCalibration(c);
	}

	/** The blob's bytes, as the device holds them and takes them back. */
	public byte[] getBytes() {
		return mBytes.clone();
	}

	/**
	 * A calibration sensor's calibration at a range, as the firmware finds it (the first block for them
	 * whose data is an inertial sensor's); null where the blob has none.
	 */
	public Imu imu(int sensorId, int range) {
		IntByReference n = new IntByReference();
		Pointer p = mLib.shimmer_host_core_verisense_calibration_imu(calibration(), sensorId, range, n);
		return p == null ? null : new Imu(p.getDoubleArray(0, n.getValue()));
	}

	/** The CRC-16/CCITT of a blob's bytes: the calibration's version, which each logged payload carries. */
	public static int crc(byte[] blob) {
		return NativeLibrary.Holder.LIB.shimmer_host_core_verisense_calibration_crc(blob, blob.length);
	}

	/** The calibration sensors a board's blob holds, in the blob's order, by the board's generation. */
	public static int[] calibrationSensors(int hardwareMajor, int hardwareMinor) {
		NativeLibrary lib = NativeLibrary.Holder.LIB;
		int[] ids = new int[lib.shimmer_host_core_verisense_calibration_sensor_count(hardwareMajor, hardwareMinor)];
		for (int i = 0; i < ids.length; i++) {
			ids[i] = lib.shimmer_host_core_verisense_calibration_sensor(hardwareMajor, hardwareMinor, i);
		}
		return ids;
	}

	/** Whether this firmware has the blob (from v2.00.004). */
	public static boolean firmwareHasBlob(int firmwareMajor, int firmwareMinor, int firmwareInternal) {
		int code = NativeLibrary.Holder.LIB.shimmer_host_core_verisense_calibration_firmware_has_blob(firmwareMajor,
				firmwareMinor, firmwareInternal);
		if (code < 0) {
			throw new IllegalArgumentException("a firmware version past its fields");
		}
		return code == 1;
	}

	/** The core's handle, for a stream or files to copy the blob from. */
	Pointer calibration() {
		if (mCalibration == null) {
			throw new IllegalStateException("this VerisenseCalibration is closed");
		}
		return mCalibration;
	}

	/** Frees the core's blob. Further calls throw IllegalStateException; closing again does nothing. */
	@Override
	public void close() {
		if (mCalibration != null) {
			mLib.shimmer_host_core_verisense_calibration_free(mCalibration);
			mCalibration = null;
		}
	}
}
