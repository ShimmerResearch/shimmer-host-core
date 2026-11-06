package com.shimmerresearch.logandstream.hil;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TimeZone;

import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;

/**
 * The HIL suite's items (hil/README.md) through the Java binding's LogAndStreamProtocol, over
 * Bluetooth Classic: the serial port the operating system makes for a paired Shimmer3 or
 * Shimmer3R. The items, ids and limits are the Python HIL's; the report is its format, in
 * hil/out/&lt;time&gt;-java/report.json.
 *
 * <pre>
 * ./gradlew hilClassic -PhilArgs="COM7"                       # the quick items; writes nothing
 * ./gradlew hilClassic -PhilArgs="/dev/cu.Shimmer3R-86F8 --write --long"
 * </pre>
 *
 * Opt-in: --write adds config.sampling_rate (writes rates, restores the unit's own), --long adds
 * stream.rollover (ten minutes). The unit lying still, and connected to nothing else.
 */
public final class JavaClassicHil {

    /** Between two links, the unit's rest: the Python HIL's SETTLE_S. */
    static final double SETTLE_S = 8.0;
    static final double[] VOLTS = { 3.0, 4.5 };
    static final String TRANSPORT = "classic";

    /** One item: its problems, empty if it passed. Notes and log lines go to the case. */
    interface Run {
        List<String> run(JavaClassicHil hil, Case c) throws Exception;
    }

    interface Scenario<T> {
        T run(Host h) throws Exception;
    }

    static final class Item {
        final String id;
        final Run run;
        /** Why it is not covered in this run, or null if it runs. */
        final String notCovered;

        Item(String id, Run run, String notCovered) {
            this.id = id;
            this.run = run;
            this.notCovered = notCovered;
        }
    }

    static final class Case {
        final String item;
        final List<String> notes = new ArrayList<String>();
        final List<String> log = new ArrayList<String>();

        Case(String item) {
            this.item = item;
        }

        void note(String text) {
            notes.add(text);
        }

        void say(String text) {
            log.add(String.format(Locale.ROOT, "%.3f  %s", Host.now(), text));
            System.out.println("  " + text);
        }
    }

    /**
     * Every item of the Python HIL, in its order: the ones this runner makes, and the others as not
     * covered, with why. {@code write} and {@code longRuns} are the opt-ins.
     */
    static List<Item> items(boolean write, boolean longRuns) {
        String notPorted = "not yet in the Java Classic runner; the Python HIL covers it";
        List<Item> items = new ArrayList<Item>();
        items.add(new Item("smoke.quick", JavaClassicHil::smokeQuick, null));
        items.add(new Item("stream.rest", JavaClassicHil::streamRest, null));
        items.add(new Item("stream.in_stream", JavaClassicHil::inStream, null));
        items.add(new Item("link.reconnect_loop", JavaClassicHil::reconnectLoop, null));
        items.add(new Item("classic.idle_start", JavaClassicHil::idleStart, null));
        items.add(new Item("config.sampling_rate", JavaClassicHil::samplingRate,
                write ? null : "opt-in: it writes the unit's configuration; run with --write"));
        items.add(new Item("stream.rollover", JavaClassicHil::rollover,
                longRuns ? null : "opt-in: a ten-minute stream; run with --long"));
        items.add(new Item("link.data_rate", null, notPorted));
        items.add(new Item("link.start_on_connected", null, notPorted));
        items.add(new Item("stream.in_stream_overlap", null, notPorted));
        items.add(new Item("soak.config_sessions", null, notPorted));
        return items;
    }

    // --- The bench: one unit, one port ---------------------------------------------------------

    private final Options options;
    private double lastClosed = Double.NEGATIVE_INFINITY;
    /** Why the last link did not close cleanly, or null. */
    String lastCloseProblem;
    String unitName;
    String platform;
    String mac;
    String identity;

    JavaClassicHil(Options options) {
        this.options = options;
    }

    /**
     * Runs {@code scenario} on a fresh link to the unit: the unit rested, opened, handshake done,
     * closed whatever happens. Returns what the scenario returns.
     */
    <T> T withHost(Case c, Scenario<T> scenario) throws Exception {
        double rest = lastClosed + SETTLE_S - Host.now();
        if (rest > 0) {
            Thread.sleep((long) (rest * 1000)); // a unit takes a moment to accept the next link
        }
        Host h = new Host(options.port, c::say);
        try {
            h.open();
            identify(h);
            return scenario.run(h);
        } finally {
            lastCloseProblem = h.close();
            lastClosed = Host.now();
        }
    }

    private void identify(Host h) {
        identity = h.initialised;
        platform = h.platform();
        String m = h.p.getMacAddress();
        if (m != null) {
            mac = m;
            unitName = ("shimmer3r".equals(platform) ? "Shimmer3R-" : "Shimmer3-") + m.substring(m.length() - 4);
        }
    }

    String where() {
        return (unitName != null ? unitName : options.port) + " " + TRANSPORT;
    }

    // --- The items: each the Python HIL's test of the same id ----------------------------------

    /** smoke.quick (test_quick_ble.py): battery, stream 5 s, stop, stream 5 s, on one link. */
    static List<String> smokeQuick(JavaClassicHil hil, final Case c) throws Exception {
        return hil.withHost(c, h -> {
            List<String> problems = new ArrayList<String>();
            int before = h.events.size();
            h.apply(h.p.readBattery(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
            if (!h.run(() -> h.first(Event.Type.BATTERY, before) != null, 5)) {
                problems.add("no battery reply");
                return problems;
            }
            double volts = h.first(Event.Type.BATTERY, before).battery.volts;
            if (volts < VOLTS[0] || volts > VOLTS[1]) {
                problems.add(String.format(Locale.ROOT, "battery %.2f V outside 3.0-4.5 V", volts));
            }
            for (int number = 1; number <= 2; number++) {
                Checks.Stream stream;
                try {
                    stream = h.streamFor(5);
                } catch (Exception e) {
                    String partial = h.stream != null ? Checks.figures(h.stream, h.platform()).summary() : "no samples";
                    c.note("stream " + number + " did not stop cleanly: " + e.getMessage() + "; received " + partial);
                    throw e;
                }
                Checks.Figures f = Checks.figures(stream, h.platform());
                c.note(String.format(Locale.ROOT, "%s; battery %.2f V; stream %d: %s; stop returned READY",
                        h.initialised, volts, number, f.summary()));
                for (String p : Checks.failures(f, 20, 0.01, 2, null)) {
                    problems.add("stream " + number + ": " + p);
                }
            }
            return problems;
        });
    }

    /** stream.rest (test_stream.py): 20 s at the unit's own configuration, lying still. */
    static List<String> streamRest(JavaClassicHil hil, Case c) throws Exception {
        Checks.Stream stream = hil.withHost(c, h -> h.streamFor(20));
        Checks.Figures f = Checks.figures(stream, hil.platform);
        c.note(f.summary());
        return Checks.failures(f, hil.options.accelToleranceMs2);
    }

    /** stream.in_stream (test_in_stream.py): the battery and the status read halfway through 10 s. */
    static List<String> inStream(JavaClassicHil hil, final Case c) throws Exception {
        final int[] asked = { -1 };
        final List<Event> during = new ArrayList<Event>();
        final List<Event> replies = new ArrayList<Event>();
        Checks.Stream stream = hil.withHost(c, h -> {
            int before = h.events.size();
            Checks.Stream s = h.streamFor(10, host -> {
                asked[0] = host.events.size();
                host.apply(host.p.readBattery(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
                host.apply(host.p.readStatus(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
            });
            during.addAll(h.events.subList(before, h.events.size()));
            replies.addAll(h.events.subList(asked[0], h.events.size()));
            return s;
        });
        Checks.Figures f = Checks.figures(stream, hil.platform);
        Event battery = firstOf(replies, Event.Type.BATTERY);
        Event status = firstOf(replies, Event.Type.STATUS);
        List<String> discarded = new ArrayList<String>();
        for (Event e : during) {
            if (e.type == Event.Type.DISCARDED) {
                discarded.add(e.message);
            }
        }
        c.note(f.summary());
        if (battery != null) {
            c.note(String.format(Locale.ROOT, "battery %.2f V, %.0f %%", battery.battery.volts, battery.battery.percent));
        }
        if (status != null) {
            c.note("status: " + status.message);
        }
        List<String> problems = Checks.failures(f, hil.options.accelToleranceMs2);
        if (battery == null) {
            problems.add("no battery reply while streaming");
        } else if (battery.battery.volts < VOLTS[0] || battery.battery.volts > VOLTS[1]) {
            problems.add(String.format(Locale.ROOT, "battery %.2f V, outside 3.0-4.5 V", battery.battery.volts));
        }
        if (status == null) {
            problems.add("no status reply while streaming");
        } else if (!status.status.streaming) {
            problems.add("the status read while streaming does not say streaming");
        }
        if (!discarded.isEmpty()) {
            problems.add("discarded while streaming: " + String.join("; ", discarded));
        }
        return problems;
    }

    static final int CYCLES = 5;

    /** link.reconnect_loop (test_reconnect.py): connect, stream 5 s and close, five times. */
    static List<String> reconnectLoop(JavaClassicHil hil, Case c) throws Exception {
        List<String> problems = new ArrayList<String>();
        for (int n = 1; n <= CYCLES; n++) {
            Checks.Stream stream;
            try {
                stream = hil.withHost(c, h -> h.streamFor(5));
            } catch (Host.HostError e) {
                problems.add("cycle " + n + " of " + CYCLES + ": " + e.getMessage());
                return problems;
            }
            Checks.Figures f = Checks.figures(stream, hil.platform);
            c.say("cycle " + n + ": " + f.summary());
            for (String p : Checks.failures(f, hil.options.accelToleranceMs2)) {
                problems.add("cycle " + n + ": " + p);
            }
            if (hil.lastCloseProblem != null) {
                problems.add("cycle " + n + ": the link did not close cleanly (" + hil.lastCloseProblem + ")");
            }
        }
        c.note(CYCLES + " cycles connected, streamed 5 s and closed");
        return problems;
    }

    static final double IDLE_SECONDS = 40;
    static final double IDLE_LIMIT_S = 0.5;

    /** classic.idle_start (test_idle.py): 40 s connected and idle, then START_STREAMING promptly. */
    static List<String> idleStart(JavaClassicHil hil, Case c) throws Exception {
        double[] result = hil.withHost(c, h -> {
            h.run(() -> false, IDLE_SECONDS);
            double started = Host.now();
            h.apply(h.p.startStreaming(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
            boolean ok = h.run(() -> h.p.getState() == State.STREAMING, 5);
            double took = Host.now() - started;
            if (ok) {
                h.apply(h.p.stopStreaming(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
                h.run(() -> h.p.getState() == State.READY, 5);
            }
            return new double[] { ok ? 1 : 0, took };
        });
        boolean ok = result[0] != 0;
        double took = result[1];
        String idle = Checks.g(IDLE_SECONDS);
        c.note(String.format(Locale.ROOT, "START_STREAMING after %s s idle took %.0f ms", idle, took * 1000));
        List<String> problems = new ArrayList<String>();
        if (!ok) {
            problems.add("streaming did not start after " + idle + " s idle");
        } else if (took >= IDLE_LIMIT_S) {
            problems.add(String.format(Locale.ROOT, "START_STREAMING took %.0f ms after %s s idle", took * 1000, idle));
        }
        return problems;
    }

    static final double[] RATES = { 51.2, 256.0, 512.0 };

    /**
     * config.sampling_rate (test_config.py), opt-in: each rate written, the link closed, and a
     * fresh link verifies it; the unit's own rate restored by the same sequence, whatever failed.
     * Nothing streams on a link that wrote.
     */
    static List<String> samplingRate(JavaClassicHil hil, Case c) throws Exception {
        final Object[] own = hil.withHost(c, h -> new Object[] { h.p.getSamplingRate(), h.channelNames() });
        double ownRate = (Double) own[0];
        List<String> problems = new ArrayList<String>();
        try {
            for (final double rate : RATES) {
                Host.Written w = hil.withHost(c, h -> h.setSamplingRate(rate));
                c.note("write " + Checks.g(rate) + " Hz: " + w.message);
                if (!w.complete) {
                    problems.add(Checks.g(rate) + " Hz not written: " + w.message);
                    continue;
                }
                if (Math.abs(w.rateHz - rate) > 0.005 * rate) {
                    problems.add("asked " + Checks.g(rate) + " Hz, write reported " + Checks.g(w.rateHz) + " Hz");
                }
                Object[] verified = hil.withHost(c, h -> new Object[] { h.p.getSamplingRate(), h.channelNames() });
                double verifiedRate = (Double) verified[0];
                c.note("fresh verify " + Checks.g(rate) + " Hz: " + Checks.g(verifiedRate) + " Hz");
                if (Math.abs(verifiedRate - rate) > 0.005 * rate) {
                    problems.add("asked " + Checks.g(rate) + " Hz, fresh link has " + Checks.g(verifiedRate) + " Hz");
                }
                if (!verified[1].equals(own[1])) {
                    problems.add(Checks.g(rate) + " Hz changed its channels");
                }
            }
        } catch (Exception e) {
            problems.add("the write sequence stopped: " + e.getMessage());
        } finally {
            // Another complete write, close, fresh-verify sequence. It runs even if a write above
            // failed: the firmware can apply a write before its ACK is lost.
            Host.Written restored = hil.withHost(c, h -> h.setSamplingRate(ownRate));
            Object[] fin = hil.withHost(c, h -> new Object[] { h.p.getSamplingRate(), h.channelNames() });
            double finalRate = (Double) fin[0];
            c.note("restore " + Checks.g(ownRate) + " Hz: " + restored.message + "; fresh verify " + Checks.g(finalRate)
                    + " Hz");
            if (!restored.complete) {
                problems.add("its own " + Checks.g(ownRate) + " Hz was not restored: " + restored.message);
            }
            if (Math.abs(finalRate - ownRate) > 0.005 * ownRate) {
                problems.add("fresh link has " + Checks.g(finalRate) + " Hz after restoring " + Checks.g(ownRate) + " Hz");
            }
            if (!fin[1].equals(own[1])) {
                problems.add("its channels changed after restoration");
            }
        }
        return problems;
    }

    static final double ROLLOVER_SECONDS = 600;

    /** stream.rollover (test_rollover.py), opt-in: ten minutes, past the 512 s wrap of the counter. */
    static List<String> rollover(JavaClassicHil hil, Case c) throws Exception {
        Checks.Stream stream = hil.withHost(c, h -> h.streamFor(ROLLOVER_SECONDS));
        Checks.Figures f = Checks.figures(stream, hil.platform);
        int wrapped = Checks.wraps(stream.ticks);
        int unstamped = 0;
        for (double t : stream.ticks) {
            if (t == 0) {
                unstamped++;
            }
        }
        c.note(f.summary() + "; the unit's counter wrapped " + wrapped + " time(s)");
        if (unstamped > 0) {
            c.note(unstamped + " record(s) the firmware never stamped (DEV-1023), held at the last time");
        }
        List<String> problems = Checks.failures(f, hil.options.accelToleranceMs2);
        if (wrapped == 0) {
            problems.add("the unit's counter never wrapped in " + Checks.g(ROLLOVER_SECONDS) + " s");
        }
        problems.addAll(Checks.timelineFaults(stream));
        return problems;
    }

    private static Event firstOf(List<Event> events, Event.Type type) {
        for (Event e : events) {
            if (e.type == type) {
                return e;
            }
        }
        return null;
    }

    // --- The run, and the report ---------------------------------------------------------------

    /** The note of one run: where, then its problems, then its notes, as the Python HIL's. */
    static String note(String where, List<String> problems, List<String> notes) {
        List<String> parts = new ArrayList<String>(problems);
        parts.addAll(notes);
        return where + ": " + String.join("; ", parts);
    }

    public static void main(String[] args) throws Exception {
        Options options;
        try {
            options = Options.parse(args);
        } catch (IllegalArgumentException e) {
            System.err.println(e.getMessage());
            System.err.println(Options.USAGE);
            System.exit(2);
            return;
        }
        File repository = new File(System.getProperty("shimmer.repository", ".")).getCanonicalFile();
        long started = System.currentTimeMillis();
        String library = LogAndStreamProtocol.libraryVersion();
        Integer abi = abiVersion();
        System.out.println("shimmer-logandstream " + library + " (ABI " + abi + "), Java binding, Bluetooth Classic on "
                + options.port);

        JavaClassicHil hil = new JavaClassicHil(options);
        Report report = new Report();
        File out = new File(repository, "hil/out/" + stamp(started, "yyyyMMdd-HHmmss", false) + "-java");
        File logs = new File(out, "logs");
        List<Item> deferred = new ArrayList<Item>();
        for (Item item : items(options.write, options.longRuns)) {
            if (item.notCovered != null) {
                deferred.add(item);
                continue;
            }
            System.out.println();
            System.out.println(item.id + " on " + hil.where());
            Case c = new Case(item.id);
            String status;
            String note;
            try {
                List<String> problems = item.run.run(hil, c);
                status = problems.isEmpty() ? Report.PASS : Report.FAIL;
                note = note(hil.where(), problems, c.notes);
            } catch (Exception e) {
                status = Report.FAIL;
                String message = e.getMessage() != null ? e.getMessage() : e.toString();
                note = note(hil.where(), Arrays.asList(message), c.notes);
            }
            System.out.println("  " + status.toUpperCase(Locale.ROOT) + ": " + note);
            report.record(item.id, status, note);
            writeLog(logs, item.id + "-" + (hil.unitName != null ? hil.unitName : "unit") + "-" + TRANSPORT + ".log",
                    c.log);
        }
        for (Item item : deferred) {
            report.record(item.id, Report.NOT_COVERED, hil.where() + ": " + item.notCovered);
        }

        List<Map<String, Object>> units = new ArrayList<Map<String, Object>>();
        units.add(Report.unit(hil.unitName != null ? hil.unitName : options.port, hil.platform, hil.mac, hil.identity));
        String operator = System.getenv("USERNAME") != null ? System.getenv("USERNAME") : System.getenv("USER");
        Map<String, Object> json = report.report(commit(repository), library, abi, "unnamed",
                operator != null ? operator : "", stamp(System.currentTimeMillis(), "yyyy-MM-dd'T'HH:mm:ss'Z'", true),
                Math.round((System.currentTimeMillis() - started) / 1000.0), units);
        if (!out.isDirectory() && !out.mkdirs()) {
            throw new IOException("could not make " + out);
        }
        File file = new File(out, "report.json");
        Files.write(file.toPath(), Report.json(json).getBytes(StandardCharsets.UTF_8));

        System.out.println();
        for (Map<String, Object> r : report.results()) {
            System.out.println(String.format(Locale.ROOT, "%-12s %s", r.get("status").toString().toUpperCase(Locale.ROOT),
                    r.get("id")));
        }
        System.out.println("report: " + file.getPath());
        System.exit(report.anyFailed() ? 1 : 0);
    }

    private static void writeLog(File logs, String name, List<String> lines) {
        try {
            if (!logs.isDirectory() && !logs.mkdirs()) {
                return;
            }
            StringBuilder text = new StringBuilder();
            for (String line : lines) {
                text.append(line).append('\n');
            }
            Files.write(new File(logs, name).toPath(), text.toString().getBytes(StandardCharsets.UTF_8));
        } catch (IOException e) {
            System.err.println("could not write the log " + name + ": " + e.getMessage());
        }
    }

    static String stamp(long ms, String pattern, boolean utc) {
        SimpleDateFormat f = new SimpleDateFormat(pattern, Locale.ROOT);
        if (utc) {
            f.setTimeZone(TimeZone.getTimeZone("UTC"));
        }
        return f.format(new Date(ms));
    }

    /** The core's C ABI version, as the library reports it; null if it cannot be read. */
    static Integer abiVersion() {
        try {
            return com.sun.jna.NativeLibrary.getInstance("shimmer_logandstream")
                    .getFunction("shimmer_logandstream_abi_version").invokeInt(new Object[0]);
        } catch (RuntimeException | UnsatisfiedLinkError e) {
            return null;
        }
    }

    /** The checkout's commit, with "+dirty" if tracked files changed; "unknown" without git. */
    static String commit(File repository) {
        try {
            String head = git(repository, "rev-parse", "HEAD");
            String status = git(repository, "status", "--porcelain", "--untracked-files=no");
            return head + (status.isEmpty() ? "" : "+dirty");
        } catch (Exception e) {
            return "unknown";
        }
    }

    private static String git(File repository, String... args) throws IOException, InterruptedException {
        List<String> command = new ArrayList<String>();
        command.add("git");
        command.add("-C");
        command.add(repository.getPath());
        command.addAll(Arrays.asList(args));
        Process process = new ProcessBuilder(command).start();
        process.getErrorStream().close();
        byte[] output = readAll(process.getInputStream());
        if (process.waitFor() != 0) {
            throw new IOException("git " + args[0] + " failed");
        }
        return new String(output, StandardCharsets.UTF_8).trim();
    }

    private static byte[] readAll(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buffer = new byte[4096];
        int n;
        while ((n = in.read(buffer)) >= 0) {
            out.write(buffer, 0, n);
        }
        return out.toByteArray();
    }
}
