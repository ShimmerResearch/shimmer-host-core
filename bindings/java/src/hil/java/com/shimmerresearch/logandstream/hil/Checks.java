package com.shimmerresearch.logandstream.hil;

import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;

/**
 * The checks on a stream, ported from the Python HIL's hil/checks.py: loss and rate by the unit's
 * own timestamps, so that a loss is a gap in its sequence rather than the PC's scheduling; silence
 * on the link; and the accel of a unit lying still. No hardware: plain arithmetic.
 */
final class Checks {

    static final double TICKS_HZ = 32768;
    static final int TIMESTAMP_BITS = 24;
    static final double GRAVITY_MS2 = 9.81;
    private static final double WRAP = 1L << TIMESTAMP_BITS;

    private Checks() {
    }

    /**
     * What a stream delivered: every sample's device timestamp (raw ticks), when each arrived
     * (monotonic seconds), the calibrated accel where the configuration has one, and the library's
     * calibrated timestamp (ms), its own unwrap of the raw ticks.
     */
    static final class Stream {
        final double rateHz;
        final List<Double> ticks = new ArrayList<Double>();
        final List<Double> arrived = new ArrayList<Double>();
        final List<double[]> accel = new ArrayList<double[]>();
        final List<Double> calibratedMs = new ArrayList<Double>();

        Stream(double rateHz) {
            this.rateHz = rateHz;
        }
    }

    /**
     * The rate a unit samples at: on a Shimmer3R an odd divider samples one tick early, every
     * 2 x floor(divider / 2) ticks (DEV-1238).
     */
    static double effectiveRateHz(String platform, double rateHz) {
        long divider = Math.round(TICKS_HZ / rateHz);
        if ("shimmer3r".equals(platform) && divider % 2 == 1) {
            return TICKS_HZ / (2 * (divider / 2));
        }
        return TICKS_HZ / divider;
    }

    static final class Figures {
        final int samples;
        final long missing;
        final int repeated;
        final double expectedHz;
        final double measuredHz;
        final double longestSilenceS;
        /** Null when the stream has no accel. */
        final Double accelMs2;

        Figures(int samples, long missing, int repeated, double expectedHz, double measuredHz,
                double longestSilenceS, Double accelMs2) {
            this.samples = samples;
            this.missing = missing;
            this.repeated = repeated;
            this.expectedHz = expectedHz;
            this.measuredHz = measuredHz;
            this.longestSilenceS = longestSilenceS;
            this.accelMs2 = accelMs2;
        }

        double lossPercent() {
            long total = samples + missing;
            return total == 0 ? 0.0 : 100.0 * missing / total;
        }

        String summary() {
            String accel = accelMs2 == null ? "" : String.format(Locale.ROOT, ", accel %.2f m/s^2", accelMs2);
            return String.format(Locale.ROOT,
                    "%d samples, %d missing (%.2f %%), %.3f Hz measured against %.3f, longest silence %.0f ms%s",
                    samples, missing, lossPercent(), measuredHz, expectedHz, longestSilenceS * 1000, accel);
        }
    }

    /** The step from one tick to the next, the long way round a wrap: 0 to 2^24 - 1. */
    static double step(double a, double b) {
        double d = (b - a) % WRAP;
        return d < 0 ? d + WRAP : d;
    }

    static Figures figures(Stream stream, String platform) {
        double expected = effectiveRateHz(platform, stream.rateHz);
        double period = TICKS_HZ / expected;
        int n = stream.ticks.size();
        double[] steps = new double[Math.max(0, n - 1)];
        long missing = 0;
        int repeated = 0;
        for (int i = 1; i < n; i++) {
            double d = step(stream.ticks.get(i - 1), stream.ticks.get(i));
            steps[i - 1] = d;
            if (d > 1.5 * period) {
                missing += Math.round(d / period) - 1;
            }
            if (d == 0) {
                repeated++;
            }
        }
        double measured = steps.length == 0 ? 0.0 : TICKS_HZ / median(steps);
        double silence = 0.0;
        for (int i = 1; i < stream.arrived.size(); i++) {
            silence = Math.max(silence, stream.arrived.get(i) - stream.arrived.get(i - 1));
        }
        Double accel = null;
        if (!stream.accel.isEmpty()) {
            double sum = 0;
            for (double[] a : stream.accel) {
                sum += Math.sqrt(a[0] * a[0] + a[1] * a[1] + a[2] * a[2]);
            }
            accel = sum / stream.accel.size();
        }
        return new Figures(n, missing, repeated, expected, measured, silence, accel);
    }

    /** As Python's statistics.median: the middle value, or the mean of the middle two. */
    static double median(double[] values) {
        double[] sorted = values.clone();
        Arrays.sort(sorted);
        int mid = sorted.length / 2;
        return sorted.length % 2 == 1 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2;
    }

    /** How many times the unit's 3-byte counter wrapped: every 2^24 ticks, 512 s. */
    static int wraps(List<Double> ticks) {
        int wraps = 0;
        for (int i = 1; i < ticks.size(); i++) {
            if (ticks.get(i) < ticks.get(i - 1)) {
                wraps++;
            }
        }
        return wraps;
    }

    static List<String> timelineFaults(Stream stream) {
        return timelineFaults(stream, 1.0);
    }

    /**
     * Where the library's calibrated timestamps do not step as the raw ticks do: its unwrap of the
     * 3-byte counter (DEV-1023). Empty if they agree throughout. The ticks step the shorter way
     * round, so a packet a few ticks early steps back; a tick of 0 is a record the firmware never
     * stamped, held at the last time, so the steps into and out of it are not compared.
     */
    static List<String> timelineFaults(Stream stream, double maxErrorMs) {
        List<String> out = new ArrayList<String>();
        double half = WRAP / 2;
        int n = Math.min(stream.ticks.size(), stream.calibratedMs.size());
        for (int i = 1; i < n; i++) {
            double ta = stream.ticks.get(i - 1), tb = stream.ticks.get(i);
            if (ta == 0 || tb == 0) {
                continue;
            }
            double d = step(ta, tb);
            double expected = (d > half ? d - WRAP : d) * 1000.0 / TICKS_HZ;
            double stepped = stream.calibratedMs.get(i) - stream.calibratedMs.get(i - 1);
            if (Math.abs(stepped - expected) > maxErrorMs) {
                out.add(String.format(Locale.ROOT, "sample %d: the timeline stepped %.3f ms where the ticks stepped %.3f ms",
                        i, stepped, expected));
            }
        }
        if (out.size() > 3) {
            int more = out.size() - 3;
            out = new ArrayList<String>(out.subList(0, 3));
            out.add("and " + more + " more");
        }
        return out;
    }

    /** What the figures fail, in words; empty if nothing. {@code accelToleranceMs2} null skips the accel. */
    static List<String> failures(Figures f, double maxLossPercent, double rateTolerance, double maxSilenceS,
            Double accelToleranceMs2) {
        List<String> out = new ArrayList<String>();
        if (f.samples < 2) {
            out.add("only " + f.samples + " sample(s) arrived");
            return out;
        }
        if (f.lossPercent() > maxLossPercent) {
            out.add(String.format(Locale.ROOT, "%d samples missing (%.2f %%, over %s %%)", f.missing, f.lossPercent(),
                    g(maxLossPercent)));
        }
        if (f.repeated > 0) {
            out.add("a timestamp repeated " + f.repeated + " time(s)");
        }
        if (Math.abs(f.measuredHz - f.expectedHz) > rateTolerance * f.expectedHz) {
            out.add(String.format(Locale.ROOT, "the rate is %.3f Hz, not %.3f", f.measuredHz, f.expectedHz));
        }
        if (f.longestSilenceS > maxSilenceS) {
            out.add(String.format(Locale.ROOT, "the stream went silent for %.1f s", f.longestSilenceS));
        }
        if (accelToleranceMs2 != null && f.accelMs2 != null && Math.abs(f.accelMs2 - GRAVITY_MS2) > accelToleranceMs2) {
            out.add(String.format(Locale.ROOT, "accel at rest is %.2f m/s^2, more than %s from 9.81", f.accelMs2,
                    g(accelToleranceMs2)));
        }
        return out;
    }

    /** The checks of stream.rest: 1 % loss, 1 % rate, 1 s silence, the accel at rest. */
    static List<String> failures(Figures f, Double accelToleranceMs2) {
        return failures(f, 1.0, 0.01, 1.0, accelToleranceMs2);
    }

    /** A number as Python's {@code :g} gives the ones these checks print: 20, 51.2, 0.5. */
    static String g(double value) {
        if (value == Math.rint(value) && Math.abs(value) < 1e15) {
            return Long.toString((long) value);
        }
        return new BigDecimal(Double.toString(value)).stripTrailingZeros().toPlainString();
    }
}
