package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicReference;

import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.hostcore.logandstream.LslStream;

import org.junit.Test;

/**
 * The LSL stream's description, clock and outlet (C ABI 51) through this binding. The rules
 * are the core's (tests/library/stream_clock.rs, tests/logandstream/lsl_stream.rs, tests/ffi/abi.rs); these hold the binding to carrying them out.
 * <p>
 * The clock trace {@code lsl_stream_clock} is in conformance/library-traces until every binding
 * replays it: the other bindings' replays assert on a header they do not know, so it cannot move to
 * conformance/traces before they do.
 */
public class LslTest {

	private static final String CLOCK_HEADER = "shimmer-host-core-stream-clock-trace\t1";

	private static File tracesDir() {
		return new File(System.getProperty("shimmer.traces", "../../conformance/traces"));
	}

	private static List<String> lines(File f) throws Exception {
		String text = new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8).replace("\r\n", "\n");
		List<String> lines = new ArrayList<String>(Arrays.asList(text.split("\n", -1)));
		while (!lines.isEmpty() && lines.get(lines.size() - 1).isEmpty()) {
			lines.remove(lines.size() - 1);
		}
		return lines;
	}

	/** A protocol taken through a recorded session's handshake, by the trace's own calls. */
	private static LogAndStreamProtocol connected(String name) throws Exception {
		return connected(name, null);
	}

	/** {@link #connected(String)} with {@code macHex} (12 hex digits) as the recorded unit's MAC in the configuration it reads. */
	private static LogAndStreamProtocol connected(String name, String macHex) throws Exception {
		List<String> lines = lines(TraceReplayTest.trace(name));
		if (macHex != null) {
			for (int i = 0; i < lines.size(); i++) {
				lines.set(i, lines.get(i).replace("e747aa7d2f31", macHex));
			}
		}
		LogAndStreamProtocol p = new LogAndStreamProtocol();
		for (String line : lines.subList(1, lines.size())) {
			String[] call = line.split("\t", -1);
			if (!call[0].equals("call")) {
				continue;
			}
			long mono = Long.parseLong(call[2]);
			long wall = Long.parseLong(call[3]);
			switch (call[1]) {
			case "connect":
				p.connect(mono, wall);
				break;
			case "receive":
				p.receive(TraceReplayTest.unhex(call[4]), mono, wall);
				break;
			case "tick":
				p.tick(mono, wall);
				break;
			default:
				break;
			}
			if (!p.getChannels().isEmpty()) {
				return p;
			}
		}
		p.close();
		throw new AssertionError(name + " never reached INITIALISED");
	}

	private static String bits(double v) {
		return String.format("%016x", Double.doubleToRawLongBits(v));
	}

	private static double fromBits(String h) {
		return Double.longBitsToDouble(Long.parseUnsignedLong(h, 16));
	}

	@Test
	public void aConnectedShimmer3rIsDescribedAsConsensysNamesItsStream() throws Exception {
		try (LogAndStreamProtocol p = connected("shimmer3r_session")) {
			try (StreamDescription d = LslStream.describe(p)) {
				assertEquals("Shimmer_2F31", d.getName());
				assertEquals("Sensor_Data", d.getType());
				assertEquals("E747AA7D2F31", d.getSourceId());
				assertEquals(51.2, d.getNominalRate(), 0.0);
				String[][] want = { { "Clock 3_LSB", "Ticks", "Timestamp" }, { "Accel_LN_X", "m/(s^2)", "Low-Noise Accelerometer" }, { "Accel_LN_Y", "m/(s^2)", "Low-Noise Accelerometer" },
						{ "Accel_LN_Z", "m/(s^2)", "Low-Noise Accelerometer" }, { "Gyro_X", "deg/s", "Gyroscope" },
						{ "Gyro_Y", "deg/s", "Gyroscope" }, { "Gyro_Z", "deg/s", "Gyroscope" },
						{ "Mag_X", "local_flux", "Magnetometer" }, { "Mag_Y", "local_flux", "Magnetometer" },
						{ "Mag_Z", "local_flux", "Magnetometer" }, { "Battery", "mV", "Battery Voltage" },
						{ "Batt_Percentage", "%", "Battery Voltage" } };
				assertEquals(want.length, d.getChannels().size());
				for (int i = 0; i < want.length; i++) {
					StreamChannel c = d.getChannels().get(i);
					assertEquals(want[i][0], c.getLabel());
					assertEquals(want[i][1], c.getUnit());
					assertEquals(want[i][2], c.getType());
					// The stream's channel is the protocol's calibrated column of that name.
					assertEquals(c.getLabel(), p.getChannels().get(c.getIndex()).name);
				}
				String[][] acquisition = { { "manufacturer", "Shimmer" }, { "model", "Shimmer3R GSR+ (SR48-8-1)" },
						{ "serial_number", "E747AA7D2F31" }, { "firmware", "LogAndStream v1.01.016" } };
				assertEquals(acquisition.length, d.getAcquisition().size());
				for (int i = 0; i < acquisition.length; i++) {
					assertEquals(acquisition[i][0], d.getAcquisition().get(i)[0]);
					assertEquals(acquisition[i][1], d.getAcquisition().get(i)[1]);
				}
			}
			try (StreamDescription d = LslStream.describe(p, "Lab", "EEG")) {
				assertEquals("Lab", d.getName());
				assertEquals("EEG", d.getType());
				assertEquals("E747AA7D2F31", d.getSourceId());
			}
		}
	}

	@Test
	public void aDeviceBeforeItsHandshakeHasNoStream() {
		try (LogAndStreamProtocol p = new LogAndStreamProtocol()) {
			LslStream.describe(p).close();
			fail("a stream before INITIALISED");
		} catch (IllegalStateException e) {
			assertTrue(e.getMessage(), e.getMessage().contains("no channels"));
		}
	}

	@Test
	public void aDeviceWithNoMacHasAStreamOnlyWhenNamed() throws Exception {
		for (String blank : new String[] { "000000000000", "ffffffffffff" }) {
			try (LogAndStreamProtocol p = connected("shimmer3r_session", blank)) {
				for (String name : new String[] { null, "" }) {
					try {
						LslStream.describe(p, name, null).close();
						fail("a stream with no MAC and no name: " + blank);
					} catch (IllegalStateException e) {
						assertTrue(e.getMessage(), e.getMessage().contains("MAC address is unknown"));
					}
				}
				try (StreamDescription d = LslStream.describe(p, "Lab", null)) {
					assertEquals("Lab", d.getName());
					assertEquals("Lab", d.getSourceId());
				}
				// A C string ends at a NUL: two names that differ only after one would become one stream.
				for (String[] bad : new String[][] { { "bench\0A", null }, { "bench", "Sensor\0Data" } }) {
					try {
						LslStream.describe(p, bad[0], bad[1]).close();
						fail("a NUL in a name or type");
					} catch (IllegalArgumentException e) {
						assertTrue(e.getMessage(), e.getMessage().contains("NUL character"));
					}
				}
				// liblsl puts a name in quotes unescaped when it looks the stream up: an apostrophe breaks that.
				for (String[] bad : new String[][] { { "O'Brien", null }, { "bench", "Sensor'Data" }, { "a\nb", null }, { "bench", "a\rb" } }) {
					try {
						LslStream.describe(p, bad[0], bad[1]).close();
						fail("an apostrophe in a name or type");
					} catch (IllegalArgumentException e) {
						assertTrue(e.getMessage(), e.getMessage().contains("apostrophe or a line break"));
					}
				}
			}
		}
	}

	@Test
	public void theStreamClockTraceIsReplayedToTheLastBit() throws Exception {
		File file = new File(tracesDir().getParentFile(), "library-traces/lsl_stream_clock.trace");
		List<String> lines = lines(file);
		assertEquals(CLOCK_HEADER, lines.get(0));
		StreamClock clock = null;
		int stamps = 0;
		int i = 1;
		while (i < lines.size()) {
			String[] call = lines.get(i).split("\t", -1);
			assertEquals("line " + (i + 1), "call", call[0]);
			String op = call[1];
			if (op.equals("new") || op.equals("newparams")) {
				if (clock != null) {
					clock.close();
				}
				clock = op.equals("new") ? new StreamClock()
						: new StreamClock(fromBits(call[2]), fromBits(call[3]), fromBits(call[4]),
								fromBits(call[5]), fromBits(call[6]), fromBits(call[7]), fromBits(call[8]));
				i++;
				continue;
			}
			String[] want = lines.get(i + 1).split("\t", -1);
			String at = " (line " + (i + 2) + ")";
			if (op.equals("stamp")) {
				assertEquals("stamp", want[0]);
				double got = clock.stamp(fromBits(call[2]), fromBits(call[3]));
				assertEquals("stamp" + at, want[1], bits(got));
				assertEquals("offset" + at, want[2], bits(clock.getOffset()));
				assertEquals("drift" + at, want[3], bits(clock.getDriftPpm()));
				assertEquals("warmed up" + at, want[4], clock.isWarmedUp() ? "1" : "0");
				stamps++;
			} else if (op.equals("latency")) {
				assertEquals("latency", want[0]);
				clock.setClockOffsetMs(fromBits(call[2]));
				assertEquals("latency" + at, want[1], bits(clock.getClockOffsetMs()));
			} else {
				assertEquals("reset", op);
				assertEquals("reset", want[0]);
				clock.reset();
				assertEquals("offset" + at, want[1], bits(clock.getOffset()));
				assertEquals("drift" + at, want[2], bits(clock.getDriftPpm()));
				assertEquals("warmed up" + at, want[3], clock.isWarmedUp() ? "1" : "0");
			}
			i += 2;
		}
		clock.close();
		assertEquals(1619, stamps);
	}

	@Test
	public void aClockRefusesBadSettingsAndIsNotAClockOnceClosed() {
		try {
			new StreamClock(0.0, 1.0, 10.0, 30.0, 0.0, 0.0, 0.0);
			fail("a window of 0");
		} catch (IllegalArgumentException e) {
			assertTrue(e.getMessage(), e.getMessage().contains("positive"));
		}
		try (StreamClock c = new StreamClock(60.0, 1.0, 10.0, 30.0, 0.0, 0.0, 0.0)) {
			assertTrue(Double.isNaN(c.getOffset()));
		}
		StreamClock closed = new StreamClock();
		closed.close();
		closed.close();
		try {
			closed.stamp(1.0, 2.0);
			fail("a closed clock");
		} catch (IllegalStateException e) {
			assertTrue(e.getMessage(), e.getMessage().contains("closed"));
		}
	}

	@Test
	public void aClockIsWarmedUpAfterASecondOfDeviceTimeAndAgainAfterARestart() {
		try (StreamClock c = new StreamClock()) {
			assertFalse(c.isWarmedUp()); // nothing stamped
			c.stamp(10.0, 10.2);
			assertFalse(c.isWarmedUp());
			c.stamp(10.99, 11.2);
			assertFalse(c.isWarmedUp());
			c.stamp(11.0, 11.2);
			assertTrue(c.isWarmedUp()); // a second of device time
			c.stamp(0.5, 11.5); // the device restarted
			assertFalse(c.isWarmedUp());
		}
		try {
			new StreamClock(60.0, 1.0, 10.0, 30.0, 0.0, 0.0, -1.0);
			fail("a negative warm-up");
		} catch (IllegalArgumentException e) {
			assertTrue(e.getMessage(), e.getMessage().contains("positive"));
		}
	}

	@Test
	public void aClockStampsNeverAfterArrivalToWithinRoundingAndIgnoresTimesThatAreNotNumbers() {
		try (StreamClock c = new StreamClock()) {
			assertTrue(Double.isNaN(c.stamp(Double.NaN, 5.0)));
			assertTrue(Double.isNaN(c.stamp(1.0, Double.POSITIVE_INFINITY)));
			assertTrue(Double.isNaN(c.getOffset())); // nothing was learned
			for (int k = 0; k < 100; k++) {
				double arrival = 100.0 + k / 50.0 + 0.03;
				assertTrue(c.stamp(12.5 + k / 50.0, arrival) <= arrival + 1e-9);
			}
		}
	}

	@Test
	public void theClockOffsetTakesEveryStampEarlierAndIsChecked() throws Exception {
		try (StreamClock plain = new StreamClock(); StreamClock shifted = new StreamClock()) {
			assertEquals(0.0, shifted.getClockOffsetMs(), 0.0);
			shifted.setClockOffsetMs(16.9);
			assertEquals(16.9, shifted.getClockOffsetMs(), 1e-9);
			for (int k = 0; k < 3000; k++) {
				double device = 100.0 + k / 100.0;
				double arrival = device + 0.04 + 0.002 * (k % 7);
				double a = plain.stamp(device, arrival);
				double b = shifted.stamp(device, arrival);
				assertTrue(b <= arrival + 1e-12);
				assertEquals(0.0169, a - b, 1e-9);
			}
			assertEquals(0.0169, plain.getOffset() - shifted.getOffset(), 1e-9);
			assertEquals(plain.getDriftPpm(), shifted.getDriftPpm(), 0.0);
			shifted.reset();
			assertEquals("a reset keeps it", 16.9, shifted.getClockOffsetMs(), 1e-9);
			for (double bad : new double[] { -1.0, Double.NaN, Double.POSITIVE_INFINITY, 10001.0 }) {
				try {
					shifted.setClockOffsetMs(bad);
					fail("an offset of " + bad);
				} catch (IllegalArgumentException e) {
					assertTrue(e.getMessage(), e.getMessage().contains("milliseconds"));
				}
			}
			assertEquals(16.9, shifted.getClockOffsetMs(), 1e-9);
		}
	}

	@Test
	public void anOutletIsThereOnlyWhereTheLibraryHasLiblsl() throws Exception {
		try (LogAndStreamProtocol p = connected("shimmer3r_session");
				StreamDescription d = LslStream.describe(p, "JavaOutlet_" + System.nanoTime(), null)) {
			if (!LslOutlet.isAvailable()) {
				assertTrue(Double.isNaN(LslOutlet.localClock()));
				try {
					new LslOutlet(d);
					fail("an outlet without liblsl");
				} catch (UnsupportedOperationException e) {
					assertTrue(e.getMessage(), e.getMessage().contains("lsl-outlet"));
				}
				return;
			}
			assertTrue(LslOutlet.localClock() > 0);
			double[] sample = new double[d.getChannels().size()];
			Arrays.fill(sample, 1.5);
			LslOutlet o = new LslOutlet(d);
			try {
				assertFalse(o.hasConsumers());
				o.push(sample, LslOutlet.localClock());
				try {
					o.push(new double[11], 0.0);
					fail("the wrong number of values");
				} catch (IllegalArgumentException e) {
					assertTrue(e.getMessage(), e.getMessage().contains("12 channels, not 11"));
				}
				// -1 is liblsl's "deduced from the last sample": not a time. Any other negative one is.
				for (double t : new double[] { -1.0, Double.NaN, Double.POSITIVE_INFINITY }) {
					try {
						o.push(sample, t);
						fail("a timestamp that is not a time: " + t);
					} catch (IllegalArgumentException e) {
						assertTrue(e.getMessage(), e.getMessage().contains("not a finite number, or is -1"));
					}
				}
				o.push(sample, -2.0);
			} finally {
				o.close();
			}
			try {
				o.push(sample, 0.0);
				fail("a closed outlet");
			} catch (IllegalStateException e) {
				assertTrue(e.getMessage(), e.getMessage().contains("closed"));
			}
		}
	}

	/**
	 * A streaming callback, a progress poll and the shutdown share a clock and an outlet: calls take
	 * turns and a close waits for the call in progress, so the only thing a late caller sees is
	 * "closed", never freed memory.
	 */
	@Test
	public void aCloseDuringCallsOnOtherThreadsIsSafe() throws Exception {
		if (!LslOutlet.isAvailable()) {
			return;
		}
		for (int round = 0; round < 20; round++) {
			try (LogAndStreamProtocol p = connected("shimmer3r_session");
					StreamDescription d = LslStream.describe(p, "JavaRace_" + System.nanoTime(), null)) {
				final StreamClock clock = new StreamClock();
				final LslOutlet outlet = new LslOutlet(d);
				final double[] sample = new double[d.getChannels().size()];
				final CountDownLatch go = new CountDownLatch(1);
				final AtomicReference<Throwable> failure = new AtomicReference<>();
				List<Thread> threads = new ArrayList<>();
				for (int t = 0; t < 4; t++) {
					final int kind = t;
					Thread th = new Thread(() -> {
						try {
							go.await();
							for (int i = 0; i < 20000; i++) {
								switch (kind) {
								case 0:
									outlet.push(sample, 0.0);
									break;
								case 1:
									outlet.hasConsumers();
									break;
								case 2:
									clock.stamp(i * 0.01, i * 0.01 + 0.02);
									break;
								default:
									clock.getDriftPpm();
									break;
								}
							}
						} catch (IllegalStateException closed) {
							assertTrue(closed.getMessage(), closed.getMessage().contains("closed"));
						} catch (Throwable e) {
							failure.compareAndSet(null, e);
						}
					});
					threads.add(th);
					th.start();
				}
				go.countDown();
				Thread.sleep(5);
				outlet.close();
				clock.close();
				outlet.close(); // twice is fine
				for (Thread th : threads) {
					th.join(10000);
					assertFalse("a thread did not finish", th.isAlive());
				}
				assertEquals(null, failure.get());
			}
		}
	}
}
