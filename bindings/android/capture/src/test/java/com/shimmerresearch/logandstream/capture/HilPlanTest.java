package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

import org.junit.Test;

/** The HIL's instrumentation arguments: no unit, no run. */
public class HilPlanTest {

	private static HilPlan parse(String... keyValues) {
		Map<String, String> args = new HashMap<String, String>();
		for (int i = 0; i < keyValues.length; i += 2) {
			args.put(keyValues[i], keyValues[i + 1]);
		}
		return HilPlan.parse(args::get);
	}

	@Test
	public void withoutAUnitThereIsNoRun() {
		assertNull(parse());
		assertNull(parse("hilUnit", " "));
		assertNull(parse("hilItems", "stream.rest"));
	}

	@Test
	public void unitsAndTheirAccelTolerances() {
		HilPlan plan = parse("hilUnit", "Shimmer3R-2F31, Shimmer3-3E36:2");
		assertEquals(2, plan.units.size());
		assertEquals("Shimmer3R-2F31", plan.units.get(0).name);
		assertEquals(1.0, plan.units.get(0).accelToleranceMs2, 0);
		assertEquals("Shimmer3-3E36", plan.units.get(1).name);
		assertEquals(2.0, plan.units.get(1).accelToleranceMs2, 0);
		assertEquals("unknown", plan.commit);
	}

	@Test
	public void everyItemByDefaultTheRunOnesFirst() {
		HilPlan plan = parse("hilUnit", "Shimmer3R-2F31", "hilCommit", "abc123");
		ArrayList<String> expected = new ArrayList<String>(HilPlan.RUN);
		expected.addAll(HilPlan.NOT_COVERED.keySet());
		assertEquals(expected, new ArrayList<String>(plan.items));
		assertEquals("abc123", plan.commit);
	}

	@Test
	public void theQuickItemsThePythonHilRequiresAreRunOrSayWhyNot() {
		for (String id : Arrays.asList("smoke.quick", "stream.rest", "link.reconnect_loop", "stream.in_stream",
				"link.data_rate")) {
			assertTrue(id, HilPlan.RUN.contains(id));
		}
		assertTrue(HilPlan.NOT_COVERED.get("classic.idle_start").contains("BLE only"));
		for (String id : HilPlan.RUN) {
			assertTrue(id, !HilPlan.NOT_COVERED.containsKey(id));
		}
	}

	@Test
	public void itemsAskedForAreKeptInReportOrder() {
		HilPlan plan = parse("hilUnit", "S3BLE-3E36", "hilItems", "classic.idle_start,stream.rest");
		assertEquals(Arrays.asList("stream.rest", "classic.idle_start"), new ArrayList<String>(plan.items));
	}

	@Test
	public void anUnknownItemOrToleranceIsRefused() {
		for (String[] bad : new String[][] { { "hilUnit", "Shimmer3R-2F31", "hilItems", "stream.nope" },
				{ "hilUnit", "Shimmer3R-2F31:lots" }, { "hilUnit", ":2" }, { "hilUnit", "," } }) {
			try {
				parse(bad);
				fail("accepted " + Arrays.toString(bad));
			} catch (IllegalArgumentException expected) {
				// as it should
			}
		}
	}

	@Test
	public void thePlatformComesFromTheHardwareVersion() {
		assertEquals("shimmer3r", HilPlan.platform(10));
		assertEquals("shimmer3", HilPlan.platform(3));
	}
}
