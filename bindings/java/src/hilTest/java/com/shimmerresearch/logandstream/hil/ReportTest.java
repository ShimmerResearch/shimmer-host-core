package com.shimmerresearch.logandstream.hil;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import org.junit.Test;

/** The results, the report and its JSON, as the Python HIL's conftest.py writes them: no hardware. */
public class ReportTest {

    @Test
    public void anItemIsTheWorstOfItsRuns() {
        Report r = new Report();
        r.record("a", Report.PASS, "1");
        r.record("a", Report.NOT_COVERED, "2");
        r.record("a", Report.PASS, "3");
        assertEquals(Report.NOT_COVERED, r.status("a"));
        r.record("a", Report.FAIL, "4");
        r.record("a", Report.NOT_COVERED, "5");
        assertEquals(Report.FAIL, r.status("a"));
        assertTrue(r.anyFailed());
        Map<String, Object> result = r.results().get(0);
        assertEquals(5, result.get("runs"));
        assertEquals("1; 2; 3; 4; 5", result.get("note"));
    }

    @Test
    public void notCoveredIsNotAFailure() {
        Report r = new Report();
        r.record("b", Report.NOT_COVERED, "why");
        r.record("a", Report.PASS, "");
        assertFalse(r.anyFailed());
        assertNull(r.status("c"));
        // By id, as the Python report sorts them.
        assertEquals("a", r.results().get(0).get("id"));
    }

    @Test(expected = IllegalArgumentException.class)
    public void onlyTheThreeStatuses() {
        new Report().record("a", "skipped", "");
    }

    @Test
    public void aLongNoteIsCut() {
        Report r = new Report();
        char[] long_ = new char[3000];
        Arrays.fill(long_, 'x');
        r.record("a", Report.PASS, new String(long_));
        assertEquals(Report.NOTE_LIMIT, ((String) r.results().get(0).get("note")).length());
    }

    @Test
    public void theReportHasThePythonSchemasFields() {
        Report r = new Report();
        r.record("stream.rest", Report.PASS, "Shimmer3R-86F8 classic: fine");
        List<Map<String, Object>> units = new ArrayList<Map<String, Object>>();
        units.add(Report.unit("Shimmer3R-86F8", "shimmer3r", "EC06D80D86F8", "identity"));
        Map<String, Object> report = r.report("abc+dirty", "0.1.0", 19, "unnamed", "Windows 11 10.0", "2026-11-06T12:00:00Z", 42, units);
        assertEquals(Arrays.asList("schema", "kind", "binding", "subject", "commit", "library", "os", "bench", "operator",
                "created", "duration_s", "units", "results"), new ArrayList<String>(report.keySet()));
        assertEquals("java", report.get("binding"));
        assertEquals("Windows 11 10.0", report.get("os"));
        assertEquals("", report.get("operator"));
        assertEquals("shimmer-logandstream-hil-report/1", report.get("schema"));
        assertEquals("automated", report.get("kind"));
        @SuppressWarnings("unchecked")
        Map<String, Object> library = (Map<String, Object>) report.get("library");
        assertEquals("java", library.get("binding"));
        assertEquals(19, library.get("abi"));
        assertEquals(Arrays.asList("name", "platform", "mac", "radio", "transports", "identity"),
                new ArrayList<String>(units.get(0).keySet()));
        assertEquals(Collections.singletonList("classic"), units.get(0).get("transports"));
    }

    @Test
    public void theJsonIsLaidOutAsPythonsIndentTwo() {
        Map<String, Object> m = new LinkedHashMap<String, Object>();
        m.put("s", "a \"q\" \\ \n é");
        m.put("n", 3);
        m.put("l", 42L);
        m.put("d", 2.5);
        m.put("nan", Double.NaN);
        m.put("b", true);
        m.put("z", null);
        m.put("e", new ArrayList<Object>());
        m.put("o", new LinkedHashMap<String, Object>());
        m.put("list", Arrays.asList("x", 1));
        String expected = "{\n"
                + "  \"s\": \"a \\\"q\\\" \\\\ \\n \\u00e9\",\n"
                + "  \"n\": 3,\n"
                + "  \"l\": 42,\n"
                + "  \"d\": 2.5,\n"
                + "  \"nan\": null,\n"
                + "  \"b\": true,\n"
                + "  \"z\": null,\n"
                + "  \"e\": [],\n"
                + "  \"o\": {},\n"
                + "  \"list\": [\n"
                + "    \"x\",\n"
                + "    1\n"
                + "  ]\n"
                + "}\n";
        assertEquals(expected, Report.json(m));
    }
}
