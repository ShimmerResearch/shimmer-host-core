package com.shimmerresearch.logandstream.hil;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import org.junit.Test;

/** The stream checks on made-up streams, as the Python HIL's test_checks.py: no hardware. */
public class ChecksTest {

    private static final int WRAP = 1 << 24;

    private static Checks.Stream stream(double rateHz, List<Double> ticks) {
        Checks.Stream s = new Checks.Stream(rateHz);
        for (int i = 0; i < ticks.size(); i++) {
            s.ticks.add(ticks.get(i));
            s.arrived.add(i * 0.01);
        }
        return s;
    }

    private static List<Double> ticks(long... values) {
        List<Double> out = new ArrayList<Double>();
        for (long v : values) {
            out.add((double) v);
        }
        return out;
    }

    @Test
    public void aGapInTheTimestampsCountsTheSamplesMissing() {
        int period = 128; // 256 Hz
        List<Double> t = new ArrayList<Double>();
        for (int i = 0; i < 100; i++) {
            t.add((double) (i * period));
        }
        for (int i = 0; i < 100; i++) {
            t.add((double) ((100 + 3 + i) * period));
        }
        Checks.Figures f = Checks.figures(stream(256.0, t), "shimmer3");
        assertEquals(200, f.samples);
        assertEquals(3, f.missing);
        assertEquals(256.0, f.measuredHz, 0);
    }

    @Test
    public void timestampsUnwrapPast24Bits() {
        long start = WRAP - 5 * 128;
        List<Double> t = new ArrayList<Double>();
        for (int i = 0; i < 10; i++) {
            t.add((double) ((start + i * 128) % WRAP));
        }
        Checks.Figures f = Checks.figures(stream(256.0, t), "shimmer3");
        assertEquals(0, f.missing);
        assertEquals(0, f.repeated);
    }

    @Test
    public void aShimmer3rWithAnOddDividerSamplesATickEarly() {
        // 250 Hz: divider 131, which a Shimmer3R runs as 130 (DEV-1238).
        assertEquals(Checks.TICKS_HZ / 130, Checks.effectiveRateHz("shimmer3r", 250.0), 0);
        assertEquals(Checks.TICKS_HZ / 131, Checks.effectiveRateHz("shimmer3", 250.0), 0);
        List<Double> t = new ArrayList<Double>();
        for (int i = 0; i < 50; i++) {
            t.add((double) (i * 130));
        }
        assertEquals(Arrays.asList(), Checks.failures(Checks.figures(stream(250.0, t), "shimmer3r"), null));
    }

    @Test
    public void aStreamPastTheWrapCountsEachWrap() {
        int period = 128;
        List<Double> t = new ArrayList<Double>();
        for (long i = 0; i < 3L * WRAP / period; i += 1000) {
            t.add((double) ((i * period) % WRAP));
        }
        assertEquals(2, Checks.wraps(t));
        assertEquals(0, Checks.wraps(ticks(0, 128, 256)));
    }

    @Test
    public void theTimelineStepsAsTheTicksDoAcrossTheWrap() {
        long start = WRAP - 10 * 128;
        List<Double> t = new ArrayList<Double>();
        for (int i = 0; i < 20; i++) {
            t.add((double) ((start + i * 128) % WRAP));
        }
        Checks.Stream s = stream(256.0, t);
        for (int i = 0; i < 20; i++) {
            s.calibratedMs.add((start + i * 128) * 1000.0 / Checks.TICKS_HZ);
        }
        assertEquals(Arrays.asList(), Checks.timelineFaults(s));
        for (int i = 12; i < 20; i++) {
            s.calibratedMs.set(i, s.calibratedMs.get(i) + 512_000); // a second wrap counted
        }
        List<String> faults = Checks.timelineFaults(s);
        assertEquals(1, faults.size());
        assertTrue(faults.get(0), faults.get(0).startsWith("sample 12: the timeline stepped 512003.906"));
    }

    @Test
    public void theTimelineTakesAnEarlyPacketAndAnUnstampedRecordAsTheUnwrapDoes() {
        Checks.Stream s = stream(256.0, ticks(1000, 1128, 1120, 0, 1384));
        for (long t : new long[] { 1000, 1128, 1120, 1120, 1384 }) {
            s.calibratedMs.add(t * 1000.0 / Checks.TICKS_HZ);
        }
        assertEquals(Arrays.asList(), Checks.timelineFaults(s));
    }

    @Test
    public void manyTimelineFaultsAreCutToThreeAndACount() {
        Checks.Stream s = stream(256.0, ticks(128, 256, 384, 512, 640, 768));
        for (int i = 0; i < 6; i++) {
            s.calibratedMs.add(i * 100.0);
        }
        List<String> faults = Checks.timelineFaults(s);
        assertEquals(4, faults.size());
        assertEquals("and 2 more", faults.get(3));
    }

    @Test
    public void eachCheckFailsInItsOwnWords() {
        Checks.Figures f = new Checks.Figures(90, 10, 1, 256.0, 250.0, 1.5, 12.0);
        List<String> problems = Checks.failures(f, 1.0);
        List<String> first = new ArrayList<String>();
        for (String p : problems) {
            first.add(p.split(" ")[0]);
        }
        assertEquals(Arrays.asList("10", "a", "the", "the", "accel"), first);
        assertEquals("10 samples missing (10.00 %, over 1 %)", problems.get(0));
        List<String> noAccel = Checks.failures(f, null);
        assertTrue(noAccel.get(noAccel.size() - 1).startsWith("the stream went silent"));
    }

    @Test
    public void theSmokeLimitsAreLooser() {
        // smoke.quick: 20 % loss and 2 s of silence, no accel check.
        Checks.Figures f = new Checks.Figures(90, 10, 0, 256.0, 256.0, 1.5, 3.0);
        assertEquals(Arrays.asList(), Checks.failures(f, 20, 0.01, 2, null));
    }

    @Test
    public void tooFewSamplesSaySoAlone() {
        Checks.Figures f = Checks.figures(stream(256.0, ticks(5)), "shimmer3");
        assertEquals(Arrays.asList("only 1 sample(s) arrived"), Checks.failures(f, 1.0));
    }

    @Test
    public void theFiguresSummariseThemselves() {
        Checks.Stream s = stream(256.0, ticks(0, 128, 256));
        s.accel.add(new double[] { 0, 0, 9.8 });
        Checks.Figures f = Checks.figures(s, "shimmer3");
        assertEquals(9.8, f.accelMs2, 1e-9);
        assertEquals("3 samples, 0 missing (0.00 %), 256.000 Hz measured against 256.000, longest silence 10 ms, "
                + "accel 9.80 m/s^2", f.summary());
        assertNull(Checks.figures(stream(256.0, ticks(0, 128)), "shimmer3").accelMs2);
    }

    @Test
    public void numbersPrintAsPythonsG() {
        assertEquals("20", Checks.g(20));
        assertEquals("51.2", Checks.g(51.2));
        assertEquals("0.5", Checks.g(0.5));
        assertEquals("40", Checks.g(40.0));
    }

    @Test
    public void theMedianIsPythons() {
        assertEquals(2.5, Checks.median(new double[] { 4, 1, 3, 2 }), 0);
        assertEquals(3, Checks.median(new double[] { 5, 1, 3 }), 0);
    }
}
