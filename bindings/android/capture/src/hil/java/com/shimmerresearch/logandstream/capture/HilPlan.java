package com.shimmerresearch.logandstream.capture;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;

/**
 * What a HIL run was asked for, from the instrumentation arguments: the units, the items, and the
 * commit under test. Plain Java, so the JVM unit tests check it without a phone.
 *
 * <pre>
 * -e hilUnit Shimmer3R-2F31,Shimmer3-3E36:2   units by the name they advertise or their device name;
 *                                             after a colon, accel_tolerance_ms2 (default 1)
 * -e hilItems stream.rest,smoke.quick         only these items (default: every item)
 * -e hilCommit 0123abc                        the commit under test, for the report
 * </pre>
 *
 * Without hilUnit there is no run: the test is skipped, and nothing scans or connects.
 */
final class HilPlan {

	/** The items this runner makes, in the order it makes them; all are short and change nothing. */
	static final List<String> RUN = Collections.unmodifiableList(Arrays.asList("smoke.quick", "stream.rest",
			"stream.in_stream", "link.data_rate", "link.reconnect_loop"));

	/** The Python HIL's other items, reported not_covered, with why. */
	static final Map<String, String> NOT_COVERED;

	static {
		Map<String, String> m = new LinkedHashMap<String, String>();
		m.put("classic.idle_start", "a Bluetooth Classic item; the Android runner has BLE only");
		m.put("stream.in_stream_overlap", "not yet in the Android runner");
		m.put("link.start_on_connected", "not yet in the Android runner");
		m.put("config.sampling_rate", "an opt-in configuration write; the Android runner has no write items yet");
		m.put("stream.rollover", "an opt-in ten-minute run; the Android runner has no long items yet");
		m.put("soak.config_sessions", "an opt-in soak; the Android runner has no soak yet");
		NOT_COVERED = Collections.unmodifiableMap(m);
	}

	/** One unit, as the rig file's name and accel_tolerance_ms2. */
	static final class Unit {
		final String name;
		final double accelToleranceMs2;

		Unit(String name, double accelToleranceMs2) {
			this.name = name;
			this.accelToleranceMs2 = accelToleranceMs2;
		}
	}

	final List<Unit> units;
	/** The items asked for, run and not covered alike, in report order. */
	final Set<String> items;
	final String commit;

	private HilPlan(List<Unit> units, Set<String> items, String commit) {
		this.units = units;
		this.items = items;
		this.commit = commit;
	}

	/**
	 * The plan from the instrumentation arguments, looked up by name; null without hilUnit.
	 *
	 * @throws IllegalArgumentException for an argument that cannot be read, or an unknown item
	 */
	static HilPlan parse(Function<String, String> argument) {
		String unitArg = argument.apply("hilUnit");
		if (unitArg == null || unitArg.trim().isEmpty()) {
			return null;
		}
		List<Unit> units = new ArrayList<Unit>();
		for (String spec : unitArg.split(",")) {
			spec = spec.trim();
			if (spec.isEmpty()) {
				continue;
			}
			int colon = spec.indexOf(':');
			String name = colon < 0 ? spec : spec.substring(0, colon);
			double tolerance = 1.0;
			if (colon >= 0) {
				try {
					tolerance = Double.parseDouble(spec.substring(colon + 1));
				} catch (NumberFormatException e) {
					throw new IllegalArgumentException("hilUnit " + spec + ": the accel tolerance is not a number");
				}
			}
			if (name.isEmpty()) {
				throw new IllegalArgumentException("hilUnit " + spec + ": no name");
			}
			units.add(new Unit(name, tolerance));
		}
		if (units.isEmpty()) {
			throw new IllegalArgumentException("hilUnit names no unit");
		}

		Set<String> known = new LinkedHashSet<String>(RUN);
		known.addAll(NOT_COVERED.keySet());
		Set<String> items;
		String itemArg = argument.apply("hilItems");
		if (itemArg == null || itemArg.trim().isEmpty()) {
			items = known;
		} else {
			Set<String> asked = new LinkedHashSet<String>();
			for (String id : itemArg.split(",")) {
				id = id.trim();
				if (id.isEmpty()) {
					continue;
				}
				if (!known.contains(id)) {
					throw new IllegalArgumentException("hilItems: no item " + id + "; the items are " + known);
				}
				asked.add(id);
			}
			// In report order, whatever order they were asked in.
			items = new LinkedHashSet<String>();
			for (String id : known) {
				if (asked.contains(id)) {
					items.add(id);
				}
			}
		}
		String commit = argument.apply("hilCommit");
		return new HilPlan(Collections.unmodifiableList(units), Collections.unmodifiableSet(items),
				commit == null || commit.trim().isEmpty() ? "unknown" : commit.trim());
	}

	/** "shimmer3r" or "shimmer3", as the rig file names a platform: from the handshake's hardware version. */
	static String platform(int hardwareVersion) {
		return hardwareVersion == 10 ? "shimmer3r" : "shimmer3";
	}
}
