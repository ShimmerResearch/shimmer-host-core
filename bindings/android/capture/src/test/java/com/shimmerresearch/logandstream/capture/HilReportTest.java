package com.shimmerresearch.logandstream.capture;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.Map;

import org.junit.Test;

/** The HIL's report: the Python suite's schema, and an item the worst of its runs. */
public class HilReportTest {

	@Test
	public void anItemIsTheWorstOfItsRuns() {
		HilReport r = new HilReport();
		r.record("stream.rest", "pass", "a ble: fine");
		r.record("stream.rest", "not_covered", "b ble: why");
		assertEquals("not_covered", r.status("stream.rest"));
		r.record("stream.rest", "fail", "c ble: broke");
		r.record("stream.rest", "pass", "d ble: fine");
		assertEquals("fail", r.status("stream.rest"));
		assertTrue(r.anyFailed());
	}

	@Test(expected = IllegalArgumentException.class)
	public void aStatusIsOneOfThree() {
		new HilReport().record("stream.rest", "skipped", "");
	}

	@Test
	public void theReportIsThePythonSuitesFormat() {
		HilReport r = new HilReport();
		HilReport.UnitEntry u = r.unit("Shimmer3R-2F31");
		u.platform = "shimmer3r";
		u.mac = "E747AA7D2F31";
		u.identity = "Shimmer3R, LogAndStream v1.01.018";
		u.firmware = "v1.01.018";
		r.record("stream.rest", "pass", "Shimmer3R-2F31 ble: 1024 samples");
		r.record("classic.idle_start", "not_covered", "Shimmer3R-2F31 ble: BLE only");
		assertFalse(r.anyFailed());

		String json = r.toJson("abc123", "0.1.0", 19, "Android 14", 1793966400000L, 95);
		String expected = String.join("\n",
				"{",
				"  \"schema\": \"shimmer-logandstream-hil-report/1\",",
				"  \"kind\": \"automated\",",
				"  \"binding\": \"android\",",
				"  \"subject\": \"shimmer-logandstream: the Android binding over BLE, in LogAndStream Capture\",",
				"  \"commit\": \"abc123\",",
				"  \"library\": {",
				"    \"version\": \"0.1.0\",",
				"    \"abi\": 19,",
				"    \"binding\": \"android\"",
				"  },",
				"  \"os\": \"Android 14\",",
				"  \"bench\": \"unnamed\",",
				"  \"operator\": \"\",",
				"  \"created\": \"2026-11-06T12:00:00Z\",",
				"  \"duration_s\": 95,",
				"  \"units\": [",
				"    {",
				"      \"name\": \"Shimmer3R-2F31\",",
				"      \"platform\": \"shimmer3r\",",
				"      \"mac\": \"E747AA7D2F31\",",
				"      \"radio\": \"\",",
				"      \"transports\": [",
				"        \"ble\"",
				"      ],",
				"      \"identity\": \"Shimmer3R, LogAndStream v1.01.018\",",
				"      \"firmware\": \"v1.01.018\"",
				"    }",
				"  ],",
				"  \"results\": [",
				"    {",
				"      \"id\": \"classic.idle_start\",",
				"      \"status\": \"not_covered\",",
				"      \"runs\": 1,",
				"      \"note\": \"Shimmer3R-2F31 ble: BLE only\"",
				"    },",
				"    {",
				"      \"id\": \"stream.rest\",",
				"      \"status\": \"pass\",",
				"      \"runs\": 1,",
				"      \"note\": \"Shimmer3R-2F31 ble: 1024 samples\"",
				"    }",
				"  ]",
				"}",
				"");
		assertEquals(expected, json);
	}

	@Test
	public void aUnitNeverReachedHasNulls() {
		HilReport r = new HilReport();
		r.unit("Shimmer3-3E36");
		String json = r.toJson("unknown", "0.1.0", null, "Android 14", 0, 0);
		assertTrue(json, json.contains("\"abi\": null"));
		assertTrue(json, json.contains("\"identity\": null"));
		assertTrue(json, json.contains("\"results\": []"));
	}

	@Test
	public void notesAreJoinedAndCut() {
		HilReport r = new HilReport();
		char[] longNote = new char[1500];
		Arrays.fill(longNote, 'x');
		r.record("link.reconnect_loop", "pass", new String(longNote));
		r.record("link.reconnect_loop", "pass", new String(longNote));
		String json = r.toJson("c", "v", 19, "Android 14", 0, 0);
		int start = json.indexOf("\"note\": \"") + 9;
		assertEquals(2000, json.indexOf('"', start) - start);
	}

	@Test
	public void stringsAreEscaped() {
		StringBuilder b = new StringBuilder();
		HilReport.quote(b, "a \"b\" \\ c\nd\te\u0001");
		assertEquals("\"a \\\"b\\\" \\\\ c\\nd\\te\\u0001\"", b.toString());
	}

	@Test
	public void numbersAndNesting() {
		Map<String, Object> m = new LinkedHashMap<String, Object>();
		m.put("x", 1.5);
		m.put("nan", Double.NaN);
		m.put("yes", true);
		m.put("empty", new LinkedHashMap<String, Object>());
		StringBuilder b = new StringBuilder();
		HilReport.write(b, m, "");
		assertEquals("{\n  \"x\": 1.5,\n  \"nan\": null,\n  \"yes\": true,\n  \"empty\": {}\n}", b.toString());
	}
}
