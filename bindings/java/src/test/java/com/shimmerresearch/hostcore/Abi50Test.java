package com.shimmerresearch.hostcore;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.File;
import java.io.IOException;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.junit.Test;

import com.shimmerresearch.hostcore.internal.NativeLibrary;

/**
 * C ABI 50: the clock-drift monitor ({@link ClockDriftMonitor}). The fit, this host's clock being
 * set and the device's clock stepping, a new baseline and a reset, the readings, and their CSV rows.
 */
public class Abi50Test {

	/** 2025-06-15T15:06:40Z. */
	private static final double T0 = 1_750_000_000.0;
	private static final String NAMES = "host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s";

	private static String header() throws IOException {
		return new String(Files.readAllBytes(new File("../../include/shimmer_host_core.h").toPath()), StandardCharsets.UTF_8);
	}

	/** {@code n} readings every 300 seconds from T0, of a device whose clock runs {@code ppm} fast. */
	private static void feed(ClockDriftMonitor drift, int n, double ppm) {
		double everyS = 300.0;
		for (int i = 0; i < n; i++) {
			double since = i * everyS;
			drift.add(T0 + since, T0 + since + ppm / 1e6 * since, 40.0, since * 1000.0);
		}
	}

	private static ClockDriftReading last(ClockDriftMonitor drift) {
		List<ClockDriftReading> readings = drift.getReadings();
		return readings.get(readings.size() - 1);
	}

	@Test
	public void theBindingIsAtAbi50AndItsCodesAreTheHeaders() throws IOException {
		assertEquals(50, NativeLibrary.ABI_VERSION);
		assertEquals(50, NativeLibrary.Holder.LIB.shimmer_host_core_abi_version());
		String header = header();
		assertTrue(header.contains("#define SHIMMER_HOST_CORE_ABI_VERSION 50"));
		Map<String, Integer> defined = new TreeMap<String, Integer>();
		Matcher define = Pattern.compile("(?m)^#define SHIMMER_CLOCK_DRIFT_(\\w+) +(\\d+)\\b").matcher(header);
		while (define.find()) {
			defined.put(define.group(1), Integer.valueOf(define.group(2)));
		}
		Map<String, Integer> kinds = new TreeMap<String, Integer>();
		for (ClockDriftEventKind kind : ClockDriftEventKind.values()) {
			kinds.put(kind.name(), kind.code);
		}
		assertEquals(defined, kinds);
		assertEquals(3, kinds.size());
		// Every call the header declares for the monitor is one the binding declares, and no other.
		TreeSet<String> inHeader = new TreeSet<String>();
		Matcher call = Pattern.compile("\\b(shimmer_host_core_clock_drift_\\w+)\\(").matcher(header);
		while (call.find()) {
			inHeader.add(call.group(1));
		}
		TreeSet<String> declared = new TreeSet<String>();
		for (Method method : NativeLibrary.class.getMethods()) {
			if (method.getName().startsWith("shimmer_host_core_clock_drift_")) {
				declared.add(method.getName());
			}
		}
		assertEquals(inHeader, declared);
		assertEquals(15, declared.size());
	}

	@Test
	public void theFitRecoversTheRateADeviceDriftsAt() {
		try (ClockDriftMonitor drift = new ClockDriftMonitor()) {
			assertNull(drift.getPpm());
			assertEquals(0, drift.getElapsedMinutes(), 0);
			feed(drift, 1, 100.0);
			assertNull(drift.getPpm());
			drift.reset();
			feed(drift, 12, 49.4);
			assertEquals(49.4, drift.getPpm(), 0.0005);
			assertEquals(0, drift.getDeviceSteps());
			assertEquals(0, drift.getHostSteps());
			assertEquals(55.0, drift.getElapsedMinutes(), 55.0 * 1e-6);
		}
	}

	@Test
	public void aWallClockJumpIsThisHostsAndStartsTheSeriesAgain() {
		try (ClockDriftMonitor drift = new ClockDriftMonitor()) {
			feed(drift, 5, 1000.0);
			ClockDriftReading last = last(drift);
			// This host's clock is set back 1.4 s while its monotonic clock runs the usual 300 s.
			ClockDriftEvent event = drift.add(last.hostS + 300 - 1.4, last.deviceS + 300, 40.0, last.monotonicMs + 300_000);
			assertEquals(ClockDriftEventKind.HOST_STEP, event.kind);
			assertEquals(-1.4, event.stepS, 1e-6);
			assertEquals(1, drift.getHostSteps());
			assertEquals(0, drift.getDeviceSteps());
			assertEquals(1, drift.getReadings().size());
			assertNull(drift.getPpm());
		}
	}

	@Test
	public void aDeviceClockStepIsCountedAndStaysInTheSeries() {
		try (ClockDriftMonitor drift = new ClockDriftMonitor()) {
			feed(drift, 3, 0.0);
			ClockDriftReading last = last(drift);
			ClockDriftEvent event = drift.add(last.hostS + 300, last.deviceS + 300 + 2.5, 40.0, last.monotonicMs + 300_000);
			assertEquals(ClockDriftEventKind.DEVICE_STEP, event.kind);
			assertEquals(2.5, event.stepS, 1e-6);
			assertEquals(1, drift.getDeviceSteps());
			assertEquals(0, drift.getHostSteps());
			assertEquals(4, drift.getReadings().size());
			// A plain reading after it: no step.
			last = last(drift);
			event = drift.add(last.hostS + 300, last.deviceS + 300, 40.0, last.monotonicMs + 300_000);
			assertEquals(new ClockDriftEvent(ClockDriftEventKind.READING, 0.0), event);
			assertEquals(new ClockDriftEvent(ClockDriftEventKind.READING), event);
		}
	}

	@Test
	public void aNewBaselineKeepsTheStepCountsAndAResetClearsThem() {
		try (ClockDriftMonitor drift = new ClockDriftMonitor()) {
			feed(drift, 3, 0.0);
			ClockDriftReading last = last(drift);
			drift.add(last.hostS + 300, last.deviceS + 302.5, 40.0, last.monotonicMs + 300_000);
			drift.rebaseline();
			assertEquals(Collections.emptyList(), drift.getReadings());
			assertEquals(1, drift.getDeviceSteps());
			// The first reading after it is never a step, though the offset has moved.
			assertEquals(ClockDriftEventKind.READING, drift.add(T0 + 5000, T0 + 9000, 40.0, 5_000_000).kind);
			drift.reset();
			assertEquals(Collections.emptyList(), drift.getReadings());
			assertEquals(0, drift.getDeviceSteps());
			assertEquals(0, drift.getHostSteps());
		}
	}

	@Test
	public void aHostsOwnThresholds() {
		try (ClockDriftMonitor drift = new ClockDriftMonitor(0.25, 0.125)) {
			drift.add(1024.0, 1024.0, 40.0, 0.0);
			// Half a second on the device's clock, which the library's own threshold lets through.
			assertEquals(ClockDriftEventKind.DEVICE_STEP, drift.add(1088.0, 1088.5, 40.0, 64_000.0).kind);
			assertEquals(ClockDriftEventKind.HOST_STEP, drift.add(1152.25, 1152.5, 40.0, 128_000.0).kind);
		}
		try (ClockDriftMonitor drift = new ClockDriftMonitor()) {
			drift.add(1024.0, 1024.0, 40.0, 0.0);
			assertEquals(ClockDriftEventKind.READING, drift.add(1088.0, 1088.5, 40.0, 64_000.0).kind);
		}
	}

	@Test
	public void theReadingsAndTheirCsvRows() {
		try (ClockDriftMonitor drift = new ClockDriftMonitor()) {
			assertEquals(Arrays.asList(NAMES), drift.csvRows());
			assertEquals(Arrays.asList(NAMES), drift.csvRows(null));
			feed(drift, 2, 100.0);
			assertEquals(new ClockDriftReading(T0, T0, 40.0, 0.0, 0.0), drift.getReadings().get(0));
			ClockDriftReading second = drift.getReadings().get(1);
			assertEquals(T0 + 300, second.hostS, 0);
			assertEquals(40.0, second.roundTripMs, 0);
			assertEquals(300_000.0, second.monotonicMs, 0);
			assertEquals(0.03, second.offsetS, 1e-6);
			assertEquals(Arrays.asList(NAMES,
					"2025-06-15T15:06:40.000Z,1750000000.000,1750000000.00000,0.000,40,0.000",
					"2025-06-15T15:11:40.000Z,1750000300.000,1750000300.03000,0.030,40,300.000"), drift.csvRows());
			Map<String, Object> metadata = new LinkedHashMap<String, Object>();
			metadata.put("device", "Shimmer3R 95BC");
			metadata.put("transport", "ble");
			metadata.put("ppm_fit", 42.1);
			metadata.put("note", "  line1\r\nline2  ");
			List<String> rows = drift.csvRows(metadata);
			assertEquals(Arrays.asList("# device: Shimmer3R 95BC", "# transport: ble", "# ppm_fit: 42.1", "# note: line1 line2",
					NAMES), rows.subList(0, 5));
			assertEquals(7, rows.size());
		}
	}

	@Test
	public void aClosedMonitorThrows() {
		ClockDriftMonitor drift = new ClockDriftMonitor();
		drift.close();
		drift.close();
		try {
			drift.add(T0, T0, 40.0, 0.0);
			fail("a reading added to a closed ClockDriftMonitor");
		} catch (IllegalStateException expected) {
		}
		try {
			drift.getPpm();
			fail("a closed ClockDriftMonitor's drift");
		} catch (IllegalStateException expected) {
		}
	}
}
