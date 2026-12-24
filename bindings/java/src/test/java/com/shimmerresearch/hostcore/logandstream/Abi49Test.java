package com.shimmerresearch.hostcore.logandstream;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;

import org.junit.Test;

import com.shimmerresearch.hostcore.TraceReplayTest;
import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * C ABI 49: a docked unit's configuration given the card's calibration file, a calibration typed for
 * a range not in use, and the dump to write back to the card. On the recorded Shimmer3 a dock trace
 * connects, with the file its {@code dock_range_change_with_the_cards_calibration_file} trace gives.
 */
public class Abi49Test {

	private static final int MPU9X50_GYRO = 30;
	private static final double[] OFFSET = { 1, -2, 3 };
	private static final double[] SENSITIVITY = { 14.5, 14.5, 14.5 };
	private static final double[] ALIGNMENT = { 0, -1, 0, -1, 0, 0, 0, 0, -1 };
	private static final long TYPED_MS = 1797000000000L;

	private static File traces() {
		return new File(System.getProperty("shimmer.traces", "../../conformance/traces"), "logandstream");
	}

	/** The docked Shimmer3, connected as its dock trace connects it. */
	private static DockProtocol docked() throws IOException {
		DockProtocol d = new DockProtocol();
		for (String line : Files.readAllLines(new File(traces(), "dock_connect_shimmer3.trace").toPath(), StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (!call[0].equals("call")) {
				continue;
			}
			long mono = Long.parseLong(call[2]);
			long wall = Long.parseLong(call[3]);
			if (call[1].equals("connect")) {
				d.connect(mono, wall);
			} else if (call[1].equals("receive")) {
				d.receive(TraceReplayTest.unhex(call[4]), mono, wall);
			} else if (call[1].equals("tick")) {
				d.tick(mono, wall);
			}
		}
		return d;
	}

	/** The card's calibration file the trace gives: its hostcalibrations query that gives one. */
	private static byte[] cardsFile() throws IOException {
		File trace = new File(traces(), "dock_range_change_with_the_cards_calibration_file.trace");
		for (String line : Files.readAllLines(trace.toPath(), StandardCharsets.UTF_8)) {
			String[] call = line.split("\t", -1);
			if (call[0].equals("call") && call[1].equals("hostcalibrations") && !call[4].equals("-")) {
				return TraceReplayTest.unhex(call[4]);
			}
		}
		throw new AssertionError("no file in " + trace);
	}

	private static void refused(Configuration c, int range, double[] offset, double[] alignment, long ms, String why) {
		try {
			c.setCalibrationForRange(MPU9X50_GYRO, range, offset, SENSITIVITY, alignment, ms);
			fail("taken: range " + range + " at " + ms);
		} catch (IllegalArgumentException e) {
			assertTrue(e.getMessage(), e.getMessage().contains(why));
		}
	}

	@Test
	public void theBindingIsAtAbi49() throws IOException {
		assertEquals(53, NativeLibrary.ABI_VERSION);
		String header = new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()), StandardCharsets.UTF_8);
		assertTrue(header.contains("#define SHIMMER_HOST_CORE_ABI_VERSION 53"));
	}

	@Test
	public void aDockedConfigurationIsGivenTheCardsCalibrationFile() throws IOException {
		byte[] file = cardsFile();
		try (DockProtocol d = docked(); Configuration c = d.editConfiguration()) {
			assertNotNull("a configuration once the dock has read it", c);
			byte[] before = c.getBytes();
			assertNull("no file given", c.getCalibrationDump());

			refused(c, 99, OFFSET, ALIGNMENT, 0, "at range 99");
			refused(c, 0, OFFSET, ALIGNMENT, -1, "before 1970");
			refused(c, 0, null, ALIGNMENT, 0, "three values each");
			refused(c, 0, OFFSET, Arrays.copyOf(ALIGNMENT, 8), 0, "nine values");
			try {
				c.applyCalibrationDump(null);
				fail("null taken");
			} catch (IllegalArgumentException e) {
				assertTrue(e.getMessage(), e.getMessage().contains("not null"));
			}
			assertEquals("nothing is no dump", 0, c.applyCalibrationDump(new byte[0]));
			assertArrayEquals("a refusal changes nothing", before, c.getBytes());
			assertNull("nothing taken", c.getCalibrationDump());

			long other = c.get("gyro_range") == 0 ? 1 : 0;
			c.setCalibrationForRange(MPU9X50_GYRO, (int) other, OFFSET, SENSITIVITY, ALIGNMENT, TYPED_MS);
			assertArrayEquals("a range not in use: no byte changes", before, c.getBytes());

			int taken = c.applyCalibrationDump(file);
			assertTrue(taken + " records", taken >= 8);
			assertArrayEquals("the file changes no byte", before, c.getBytes());
			byte[] written = c.getCalibrationDump();
			assertNotNull("a dump once the file is given", written);
			assertArrayEquals("a Shimmer3's", new byte[] { 3, 0 }, Arrays.copyOfRange(written, 2, 4));

			c.set("gyro_range", other);
			assertArrayEquals("the typed offsets", new byte[] { 0, 1, (byte) 0xFF, (byte) 0xFE, 0, 3 },
					Arrays.copyOfRange(c.getBytes(), 55, 61));
		}
	}
}
