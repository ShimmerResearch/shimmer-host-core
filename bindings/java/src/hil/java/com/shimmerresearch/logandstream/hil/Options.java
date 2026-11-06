package com.shimmerresearch.logandstream.hil;

import java.util.ArrayList;
import java.util.List;

/** The Classic runner's arguments: {@code <port> [--write] [--long] [--accel-tolerance <m/s^2>]}. */
final class Options {

    static final String USAGE = "usage: hilClassic -PhilArgs=\"<port> [--write] [--long] [--accel-tolerance <m/s^2>]\"\n"
            + "  <port>              the serial port the operating system made for the paired unit:\n"
            + "                      COM7 (Windows), /dev/cu.Shimmer3R-86F8 (macOS)\n"
            + "  --write             also config.sampling_rate: writes rates to the unit and restores its own\n"
            + "  --long              also stream.rollover: a ten-minute stream\n"
            + "  --accel-tolerance   how far from 9.81 m/s^2 the accel at rest may be (default 1)";

    final String port;
    final boolean write;
    final boolean longRuns;
    final double accelToleranceMs2;

    private Options(String port, boolean write, boolean longRuns, double accelToleranceMs2) {
        this.port = port;
        this.write = write;
        this.longRuns = longRuns;
        this.accelToleranceMs2 = accelToleranceMs2;
    }

    /** Throws IllegalArgumentException, saying why, for anything it does not take. */
    static Options parse(String[] args) {
        List<String> ports = new ArrayList<String>();
        boolean write = false;
        boolean longRuns = false;
        double tolerance = 1.0;
        for (int i = 0; i < args.length; i++) {
            String a = args[i].trim();
            if (a.isEmpty()) {
                continue;
            }
            if ("--write".equals(a)) {
                write = true;
            } else if ("--long".equals(a)) {
                longRuns = true;
            } else if ("--accel-tolerance".equals(a)) {
                if (i + 1 >= args.length) {
                    throw new IllegalArgumentException("--accel-tolerance needs a value");
                }
                try {
                    tolerance = Double.parseDouble(args[++i].trim());
                } catch (NumberFormatException e) {
                    throw new IllegalArgumentException("--accel-tolerance is not a number: " + args[i]);
                }
                if (!(tolerance > 0) || Double.isInfinite(tolerance)) {
                    throw new IllegalArgumentException("--accel-tolerance must be above 0");
                }
            } else if (a.startsWith("-")) {
                throw new IllegalArgumentException("unknown option " + a);
            } else {
                ports.add(a);
            }
        }
        if (ports.size() != 1) {
            throw new IllegalArgumentException(ports.isEmpty() ? "no port given" : "one port only, not " + ports);
        }
        return new Options(ports.get(0), write, longRuns, tolerance);
    }
}
