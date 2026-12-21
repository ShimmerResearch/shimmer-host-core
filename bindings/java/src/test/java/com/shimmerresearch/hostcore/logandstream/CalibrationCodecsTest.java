package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;

import org.junit.Test;

import com.shimmerresearch.hostcore.logandstream.CalibrationCodecs.DefaultCalibration;
import com.shimmerresearch.hostcore.logandstream.CalibrationCodecs.Defaults;
import com.shimmerresearch.hostcore.logandstream.CalibrationCodecs.Dump;
import com.shimmerresearch.hostcore.logandstream.CalibrationCodecs.DumpRecord;
import com.shimmerresearch.hostcore.logandstream.CalibrationCodecs.DumpVersion;
import com.shimmerresearch.hostcore.logandstream.CalibrationCodecs.Imu;

/**
 * A Shimmer3's and Shimmer3R's calibrations apart from a device (C ABI 46), as a host uses them: a
 * calibration dump read and built, an inertial sensor's 21-byte record read and written, and each
 * sensor's defaults by IMU, sensor ID and range.
 */
public class CalibrationCodecsTest {

	private static final double[] IDENTITY = { 1, 0, 0, 0, 1, 0, 0, 0, 1 };
	private static final double[] KIONIX = { 2047, 2047, 2047, 83, 83, 83, 0, -1, 0, -1, 0, 0, 0, 0, -1 };

	private static double[] values(double[] offset, double[] sensitivity, double[] alignment) {
		double[] v = new double[15];
		System.arraycopy(offset, 0, v, 0, 3);
		System.arraycopy(sensitivity, 0, v, 3, 3);
		System.arraycopy(alignment, 0, v, 6, 9);
		return v;
	}

	private static byte[] bytes(int... b) {
		byte[] out = new byte[b.length];
		for (int i = 0; i < b.length; i++) {
			out[i] = (byte) b[i];
		}
		return out;
	}

	private static byte[] filled(int n, int b) {
		byte[] out = new byte[n];
		Arrays.fill(out, (byte) b);
		return out;
	}

	@Test
	public void theImuCodesAreTheHeaders() throws Exception {
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()),
				StandardCharsets.UTF_8);
		assertTrue(header.contains("#define SHIMMER_LOGANDSTREAM_IMU_SHIMMER3 " + Imu.SHIMMER3 + " "));
		assertTrue(header.contains("#define SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU " + Imu.SHIMMER3_NEW_IMU + " "));
		assertTrue(header.contains("#define SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R " + Imu.SHIMMER3R + " "));
	}

	@Test
	public void aTwoRecordDumpGoesRoundUnchanged() {
		byte[] record = CalibrationCodecs.record(KIONIX, 1);
		assertArrayEquals(bytes(7, 0xFF, 7, 0xFF, 7, 0xFF, 0, 83, 0, 83, 0, 83, 0, 0x9C, 0, 0x9C, 0, 0, 0, 0, 0x9C), record);
		DumpVersion version = new DumpVersion(10, 3, 1, 0, 22);
		List<DumpRecord> records = Arrays.asList(new DumpRecord(0x0100, 0, new byte[8], record),
				new DumpRecord(0x0200, 2, bytes(1, 2, 3, 4, 5, 6, 7, 8), record));
		byte[] dump = CalibrationCodecs.dumpBytes(version, records);
		Dump parsed = CalibrationCodecs.parseDump(dump);
		assertEquals(dump.length - 2, parsed.statedLength);
		assertEquals(version, parsed.version);
		assertEquals(records, parsed.records);
		assertArrayEquals(dump, CalibrationCodecs.dumpBytes(parsed.version, parsed.records));
		double[] inside = CalibrationCodecs.parseRecord(parsed.records.get(1).data, 1);
		assertArrayEquals(KIONIX, inside, 0);
	}

	@Test
	public void anAllZeroDumpHoldsNoRecordsAndARecordCutShortIsDropped() {
		assertTrue(CalibrationCodecs.parseDump(new byte[64]).records.isEmpty());
		byte[] one = CalibrationCodecs.dumpBytes(new DumpVersion(3, 2, 0, 11, 5),
				Collections.singletonList(new DumpRecord(1, 0, new byte[8], CalibrationCodecs.record(KIONIX, 1))));
		Dump cut = CalibrationCodecs.parseDump(Arrays.copyOf(one, one.length - 5));
		assertTrue(cut.records.isEmpty());
		assertEquals(3, cut.version.hardwareVersion);
	}

	@Test
	public void whatADumpCannotHoldIsRefused() {
		DumpVersion version = new DumpVersion(10, 3, 1, 0, 22);
		for (DumpRecord bad : new DumpRecord[] { new DumpRecord(37, 0, new byte[7], new byte[21]),
				new DumpRecord(37, 0, new byte[8], new byte[256]) }) {
			try {
				CalibrationCodecs.dumpBytes(version, Collections.singletonList(bad));
				fail("refused");
			} catch (IllegalArgumentException expected) {
			}
		}
		try {
			CalibrationCodecs.dumpBytes(new DumpVersion(10, 3, 1, 256, 0), Collections.emptyList());
			fail("refused");
		} catch (IllegalArgumentException expected) {
		}
	}

	@Test
	public void aRecordReadsBigEndianWithTheAlignmentInHundredths() {
		byte[] record = bytes(0x00, 0x64, 0x00, 0xC8, 0xFF, 0xCE, 0x03, 0xE8, 0x03, 0xE8, 0x03, 0xE8, 100, 0, 0, 0, 100,
				0, 0, 0, 100);
		assertArrayEquals(values(new double[] { 100, 200, -50 }, new double[] { 1000, 1000, 1000 }, IDENTITY),
				CalibrationCodecs.parseRecord(record, 1), 0);
		byte[] gyro = bytes(0, 0, 0, 0, 0, 0, 0x33, 0x2C, 0x33, 0x2C, 0x33, 0x2C, 100, 0, 0, 0, 100, 0, 0, 0, 100);
		assertArrayEquals(new double[] { 131, 131, 131 },
				Arrays.copyOfRange(CalibrationCodecs.parseRecord(gyro, 100), 3, 6), 0);
		assertNull(CalibrationCodecs.parseRecord(filled(21, 0xFF), 1));
		assertNull(CalibrationCodecs.parseRecord(new byte[21], 1));
		assertNull(CalibrationCodecs.parseRecord(filled(20, 0x11), 1));
		assertNull(CalibrationCodecs.parseRecord(record, 0));
	}

	@Test
	public void aRecordWrittenTruncatesOffsetsAndKeepsAGyrosHundredths() {
		double[] v = values(new double[] { 2047, -5, 100 }, new double[] { 83, 84, 85 },
				new double[] { 0, -1, 0, -1, 0, 0, 0, 0, -1 });
		assertArrayEquals(v, CalibrationCodecs.parseRecord(CalibrationCodecs.record(v, 1), 1), 0);
		byte[] truncated = CalibrationCodecs.record(
				values(new double[] { 2.9, -2.9, 100.4 }, new double[] { 1, 1, 1 }, IDENTITY), 1);
		assertArrayEquals(new double[] { 2, -2, 100 },
				Arrays.copyOfRange(CalibrationCodecs.parseRecord(truncated, 1), 0, 3), 0);
		byte[] scaled = CalibrationCodecs.record(values(new double[3], new double[] { 131, 65.5, 32.8 }, IDENTITY), 100);
		assertArrayEquals(new double[] { 131, 65.5, 32.8 },
				Arrays.copyOfRange(CalibrationCodecs.parseRecord(scaled, 100), 3, 6), 0);
		try {
			CalibrationCodecs.record(KIONIX, 0);
			fail("refused");
		} catch (IllegalArgumentException expected) {
		}
	}

	private static double sensitivity(int imu, int sensorId, int range) {
		return CalibrationCodecs.defaultCalibration(imu, sensorId, range).values[3];
	}

	@Test
	public void eachSensorsDefaultsByImuSensorAndRange() {
		assertArrayEquals(new double[] { 1631, 815, 408, 135 }, new double[] { sensitivity(Imu.SHIMMER3, 31, 0),
				sensitivity(Imu.SHIMMER3, 31, 1), sensitivity(Imu.SHIMMER3, 31, 2), sensitivity(Imu.SHIMMER3, 31, 3) }, 0);
		assertArrayEquals(new double[] { 1671, 836, 418, 209 },
				new double[] { sensitivity(Imu.SHIMMER3_NEW_IMU, 31, 0), sensitivity(Imu.SHIMMER3_NEW_IMU, 31, 2),
						sensitivity(Imu.SHIMMER3_NEW_IMU, 31, 3), sensitivity(Imu.SHIMMER3_NEW_IMU, 31, 1) },
				0);
		assertEquals(1672, sensitivity(Imu.SHIMMER3R, 37, 0), 0);
		assertEquals(7, sensitivity(Imu.SHIMMER3R, 38, 5), 0);
		Defaults gyro = CalibrationCodecs.defaults(Imu.SHIMMER3R, 38);
		assertEquals("deg/s", gyro.unit);
		assertEquals(100, gyro.sensitivityScale);
		assertArrayEquals(new int[] { 0, 1, 2, 3, 4, 5 }, gyro.ranges);
		assertEquals(0, gyro.defaultRange);
		assertEquals(6842, sensitivity(Imu.SHIMMER3R, 41, 0), 0);
		assertEquals(1711, sensitivity(Imu.SHIMMER3R, 41, 3), 0);
		assertEquals(10, CalibrationCodecs.defaultCalibration(Imu.SHIMMER3R, 40, 0).values[0], 0);
		assertEquals("m/(s^2)", CalibrationCodecs.defaultCalibration(Imu.SHIMMER3R, 39, 0).unit);
	}

	@Test
	public void aShimmer3sLsm303dlhcMagFallsBackToRange1() {
		DefaultCalibration mag = CalibrationCodecs.defaultCalibration(Imu.SHIMMER3, 32, 0);
		assertEquals(1, mag.range);
		assertArrayEquals(new double[] { 1100, 1100, 980 }, Arrays.copyOfRange(mag.values, 3, 6), 0);
		assertEquals("local_flux", mag.unit);
		assertEquals(1, CalibrationCodecs.defaults(Imu.SHIMMER3, 32).defaultRange);
	}

	@Test
	public void aSensorTheImuDoesNotHaveHasNoDefaults() {
		assertNull(CalibrationCodecs.defaultCalibration(Imu.SHIMMER3, 40, 0));
		assertNull(CalibrationCodecs.defaults(Imu.SHIMMER3, 41));
	}
}
