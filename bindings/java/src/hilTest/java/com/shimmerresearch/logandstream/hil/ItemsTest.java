package com.shimmerresearch.logandstream.hil;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import org.junit.Test;

/** Which items a run makes, and which it reports not covered: no hardware. */
public class ItemsTest {

    private static JavaClassicHil.Item item(List<JavaClassicHil.Item> items, String id) {
        for (JavaClassicHil.Item i : items) {
            if (i.id.equals(id)) {
                return i;
            }
        }
        throw new AssertionError("no item " + id);
    }

    @Test
    public void everyPythonItemIsListedOnce() {
        List<String> ids = new ArrayList<String>();
        for (JavaClassicHil.Item i : JavaClassicHil.items(false, false)) {
            assertTrue("twice: " + i.id, !ids.contains(i.id));
            ids.add(i.id);
        }
        assertTrue(ids.containsAll(Arrays.asList("smoke.quick", "stream.rest", "stream.in_stream", "link.reconnect_loop",
                "classic.idle_start", "config.sampling_rate", "stream.rollover", "link.data_rate",
                "link.start_on_connected", "stream.in_stream_overlap", "soak.config_sessions")));
        assertEquals(11, ids.size());
    }

    @Test
    public void theRoutineRunIsTheQuickItemsAndWritesNothing() {
        List<JavaClassicHil.Item> items = JavaClassicHil.items(false, false);
        List<String> run = new ArrayList<String>();
        for (JavaClassicHil.Item i : items) {
            if (i.notCovered == null) {
                assertNotNull(i.run);
                run.add(i.id);
            }
        }
        assertEquals(Arrays.asList("smoke.quick", "stream.rest", "stream.in_stream", "link.reconnect_loop",
                "classic.idle_start"), run);
        assertTrue(item(items, "config.sampling_rate").notCovered.contains("--write"));
        assertTrue(item(items, "stream.rollover").notCovered.contains("--long"));
    }

    @Test
    public void theOptInsRunOnlyWhenAskedFor() {
        assertNull(item(JavaClassicHil.items(true, false), "config.sampling_rate").notCovered);
        assertNotNull(item(JavaClassicHil.items(true, false), "stream.rollover").notCovered);
        assertNull(item(JavaClassicHil.items(false, true), "stream.rollover").notCovered);
        assertNotNull(item(JavaClassicHil.items(false, true), "config.sampling_rate").notCovered);
    }

    @Test
    public void theLimitsAreThePythonHils() {
        assertEquals(8.0, JavaClassicHil.SETTLE_S, 0);
        assertEquals(5, JavaClassicHil.CYCLES);
        assertEquals(40, JavaClassicHil.IDLE_SECONDS, 0);
        assertEquals(0.5, JavaClassicHil.IDLE_LIMIT_S, 0);
        assertEquals(600, JavaClassicHil.ROLLOVER_SECONDS, 0);
        assertTrue(Arrays.equals(new double[] { 51.2, 256.0, 512.0 }, JavaClassicHil.RATES));
    }

    @Test
    public void aRunsNoteIsWhereThenProblemsThenNotes() {
        assertEquals("Shimmer3-3E36 classic: 3 missing; 200 samples",
                JavaClassicHil.note("Shimmer3-3E36 classic", Arrays.asList("3 missing"), Arrays.asList("200 samples")));
        assertEquals("COM7 classic: ", JavaClassicHil.note("COM7 classic", new ArrayList<String>(),
                new ArrayList<String>()));
    }
}
