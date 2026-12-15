package com.shimmerresearch.hostcore.hil;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import java.util.TimeZone;

import com.shimmerresearch.hostcore.Event;
import com.shimmerresearch.hostcore.Output;
import com.shimmerresearch.hostcore.State;
import com.shimmerresearch.hostcore.logandstream.Configuration;
import com.shimmerresearch.hostcore.logandstream.DockProtocol;
import com.shimmerresearch.hostcore.logandstream.DockResult;
import com.shimmerresearch.hostcore.logandstream.LogAndStreamProtocol;

/**
 * The HIL's USB items (hil/SPEC.md) through the Java binding's DockProtocol: {@code usb.reads} by
 * default, and {@code usb.config_write} only with {@code --write}. Writes
 * {@code hil/out/<time>-java/report.json}.
 *
 * <p>macOS and Linux only: it sets the serial port up with {@code stty} ({@code -f} on macOS,
 * {@code -F} on Linux) and reads it as a file. Not for Windows.
 */
public final class JavaUsbHil {
    private static final String SETTING = "rtc_error_leds";
    private static final int TIMEOUT_MS = 15000;
    private static final String USAGE = "Usage: JavaUsbHil <USB serial port> [--write]\n"
            + "macOS and Linux only (the port is set up with stty); not for Windows.";

    private final String port;
    private final List<String[]> results = new ArrayList<String[]>(); // id, status, note
    private String identity;
    private String platform = "";

    private JavaUsbHil(String port) { this.port = port; }

    public static void main(String[] args) throws Exception {
        if (args.length < 1 || args.length > 2 || (args.length == 2 && !"--write".equals(args[1]))) {
            System.err.println(USAGE);
            System.exit(2);
        }
        String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
        if (os.startsWith("windows")) {
            System.err.println(USAGE);
            System.exit(2);
        }
        long started = System.currentTimeMillis();
        JavaUsbHil hil = new JavaUsbHil(args[0]);
        hil.run(args.length == 2);
        boolean failed = hil.report(started);
        System.exit(failed ? 1 : 0);
    }

    private void run(boolean write) {
        List<String> reads = new ArrayList<String>();
        Bench bench = null;
        try {
            bench = new Bench(port);
            bench.open();
            identity = bench.identity;
            platform = bench.protocol.getDeviceIdentity() != null
                    && bench.protocol.getDeviceIdentity().hardwareVersion == 10 ? "shimmer3r" : "shimmer3";
            System.out.println("READY: " + identity + ", configuration "
                    + bench.protocol.getConfiguration().length + " bytes");
            bench.request(DockResult.Request.READ_BATTERY, bench.protocol::readBattery);
            bench.request(DockResult.Request.READ_REAL_TIME_CLOCK, bench.protocol::readRealTimeClock);
            bench.request(DockResult.Request.READ_BLUETOOTH_MODULE_VERSION, bench.protocol::readBluetoothModuleVersion);
            bench.request(DockResult.Request.READ_CONFIGURATION, bench.protocol::readConfiguration);
        } catch (Exception e) {
            reads.add(String.valueOf(e.getMessage()));
        }
        record("usb.reads", reads, "battery, clock, Bluetooth module and configuration read");

        if (write) {
            List<String> problems = new ArrayList<String>();
            if (!reads.isEmpty() || bench == null) {
                problems.add("not run: usb.reads failed, so nothing was written");
            } else {
                bench = writeAndRestore(bench, problems);
            }
            record("usb.config_write", problems,
                    "rtc_error_leds toggled, read back, restored, and read again on a fresh link");
        }
        if (bench != null) bench.close();
    }

    /** Toggles the setting, reads it back, restores it whatever happened, and reads it again on a
     * fresh link. The write's failure and the restore's are reported apart. */
    private Bench writeAndRestore(Bench bench, List<String> problems) {
        final byte[] original = bench.protocol.getConfiguration();
        final long originalValue;
        final byte[] edited;
        try (Configuration config = bench.protocol.editConfiguration()) {
            if (config == null) {
                problems.add("no editable configuration");
                return bench;
            }
            originalValue = config.get(SETTING);
            if (originalValue != 0 && originalValue != 1) {
                problems.add(SETTING + " is " + originalValue + ", not an on/off setting");
                return bench;
            }
            config.set(SETTING, 1 - originalValue);
            edited = config.getBytes();
        }
        if (writableDifferences(original, edited).size() != 1) {
            problems.add("the edit changed more than one byte");
            return bench;
        }
        try {
            final Bench b = bench;
            b.request(DockResult.Request.WRITE_CONFIGURATION, (m, w) -> b.protocol.writeConfiguration(edited, m, w));
            b.verify(edited, 1 - originalValue);
            System.out.println("Temporary setting read back");
        } catch (Exception e) {
            problems.add("write: " + e.getMessage());
        }
        // The restore runs whatever the write did: firmware can store a write whose result is lost.
        try {
            if (bench.lost != null) {
                bench.close();
                bench = new Bench(port);
                bench.open();
            }
            final Bench b = bench;
            b.request(DockResult.Request.WRITE_CONFIGURATION, (m, w) -> b.protocol.writeConfiguration(original, m, w));
            b.verify(original, originalValue);
            System.out.println("Original setting restored");
        } catch (Exception e) {
            problems.add("restore: " + e.getMessage() + "; check the unit's configuration by hand");
        }
        // A fresh link reads what the unit kept.
        try {
            bench.close();
            bench = new Bench(port);
            bench.open();
            bench.verify(original, originalValue);
            System.out.println("Fresh configuration read verified");
        } catch (Exception e) {
            problems.add("fresh read: " + e.getMessage());
        }
        return bench;
    }

    private void record(String id, List<String> problems, String passNote) {
        String status = problems.isEmpty() ? "pass" : "fail";
        String note = port + " usb: " + (problems.isEmpty() ? passNote : String.join("; ", problems));
        if (note.length() > 2000) note = note.substring(0, 2000);
        System.out.println(String.format("%-11s %s  %s", status.toUpperCase(Locale.ROOT), id, note));
        results.add(new String[] { id, status, note });
    }

    // --- The report: hil/SPEC.md's format -------------------------------------------------------

    /** Writes the report; whether anything failed. */
    private boolean report(long started) throws IOException {
        File root = new File(System.getProperty("shimmer.hil.root", "../..")).getCanonicalFile();
        File out = new File(root, "hil/out/" + new SimpleDateFormat("yyyyMMdd-HHmmss").format(new Date(started)) + "-java");
        if (!out.isDirectory() && !out.mkdirs()) throw new IOException("cannot make " + out);
        SimpleDateFormat utc = new SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss'Z'");
        utc.setTimeZone(TimeZone.getTimeZone("UTC"));
        String version;
        try {
            version = LogAndStreamProtocol.libraryVersion();
        } catch (Throwable t) {
            version = String.valueOf(t.getMessage());
        }
        results.sort((a, b) -> a[0].compareTo(b[0]));
        StringBuilder json = new StringBuilder();
        json.append("{\n")
                .append("  \"schema\": \"shimmer-host-core-hil-report/1\",\n")
                .append("  \"kind\": \"automated\",\n")
                .append("  \"binding\": \"java\",\n")
                .append("  \"subject\": \"shimmer-host-core: the Java binding's DockProtocol over USB\",\n")
                .append("  \"commit\": ").append(quote(commit(root))).append(",\n")
                .append("  \"library\": {\"version\": ").append(quote(version)).append(", \"abi\": ").append(String.valueOf(JavaClassicHil.abiVersion())).append("},\n")
                .append("  \"os\": ").append(quote(System.getProperty("os.name") + " " + System.getProperty("os.version"))).append(",\n")
                .append("  \"bench\": \"unnamed\",\n")
                .append("  \"operator\": \"\",\n")
                .append("  \"created\": ").append(quote(utc.format(new Date()))).append(",\n")
                .append("  \"duration_s\": ").append(Math.round((System.currentTimeMillis() - started) / 1000.0)).append(",\n")
                .append("  \"units\": [{\"name\": ").append(quote(port)).append(", \"platform\": ").append(quote(platform))
                .append(", \"transports\": [\"usb\"], \"identity\": ").append(identity == null ? "null" : quote(identity)).append("}],\n")
                .append("  \"results\": [");
        boolean failed = false;
        for (int i = 0; i < results.size(); i++) {
            String[] r = results.get(i);
            failed |= "fail".equals(r[1]);
            json.append(i == 0 ? "\n" : ",\n").append("    {\"id\": ").append(quote(r[0])).append(", \"status\": ")
                    .append(quote(r[1])).append(", \"runs\": 1, \"note\": ").append(quote(r[2])).append("}");
        }
        json.append("\n  ]\n}\n");
        File file = new File(out, "report.json");
        try (Writer w = new OutputStreamWriter(new FileOutputStream(file), StandardCharsets.UTF_8)) {
            w.write(json.toString());
        }
        System.out.println("report: " + file);
        return failed;
    }

    static String quote(String s) {
        StringBuilder b = new StringBuilder("\"");
        for (char c : s.toCharArray()) {
            if (c == '"' || c == '\\') b.append('\\').append(c);
            else if (c < 0x20) b.append(String.format("\\u%04x", (int) c));
            else b.append(c);
        }
        return b.append('"').toString();
    }

    private static String commit(File root) {
        try {
            String head = git(root, "rev-parse", "HEAD");
            return head + (git(root, "status", "--porcelain", "--untracked-files=no").isEmpty() ? "" : "+dirty");
        } catch (Exception e) {
            return "unknown";
        }
    }

    private static String git(File root, String... args) throws Exception {
        List<String> command = new ArrayList<String>(Arrays.asList("git", "-C", root.getPath()));
        command.addAll(Arrays.asList(args));
        Process p = new ProcessBuilder(command).redirectErrorStream(false).start();
        String out = new String(readAll(p.getInputStream()), StandardCharsets.UTF_8).trim();
        if (p.waitFor() != 0) throw new IOException("git " + args[0] + " failed");
        return out;
    }

    static byte[] readAll(InputStream stream) throws IOException {
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        byte[] buffer = new byte[1024];
        int n;
        while ((n = stream.read(buffer)) >= 0) all.write(buffer, 0, n);
        return all.toByteArray();
    }

    /**
     * The bytes that differ, leaving out the bit the firmware owns: hil/SPEC.md, the byte-230 rule.
     * Bytes of another length differ as a whole: [-1].
     */
    static List<Integer> writableDifferences(byte[] expected, byte[] actual) {
        List<Integer> changed = new ArrayList<Integer>();
        if (expected.length != actual.length) return Arrays.asList(-1);
        for (int i = 0; i < expected.length; i++) {
            int mask = i == 230 ? 0xFE : 0xFF;
            if (((expected[i] ^ actual[i]) & mask) != 0) changed.add(i);
        }
        return changed;
    }

    private interface DockCall { Output call(long monotonicMs, long wallMs); }

    private interface Check { boolean ok() throws Exception; }

    private static final class Bench implements AutoCloseable {
        private final String port;
        final DockProtocol protocol = new DockProtocol();
        private FileInputStream input;
        private FileOutputStream output;
        private final List<Event> events = new ArrayList<Event>();
        String identity;
        /** Why the link was lost, once it was. */
        String lost;
        private boolean closed;

        Bench(String port) { this.port = port; }

        void open() throws Exception {
            boolean mac = System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("mac");
            Process stty = new ProcessBuilder("stty", mac ? "-f" : "-F", port, "115200", "raw", "-echo")
                    .redirectErrorStream(true).start();
            byte[] message = readAll(stty.getInputStream());
            if (stty.waitFor() != 0) throw new IOException("stty could not set up the USB port: "
                    + new String(message, StandardCharsets.UTF_8).trim());
            input = new FileInputStream(port);
            output = new FileOutputStream(port);
            apply(protocol.connect(now(), System.currentTimeMillis()));
            runUntil(() -> protocol.getState() == State.READY, TIMEOUT_MS);
        }

        void request(DockResult.Request expected, DockCall call) throws Exception {
            int before = events.size();
            apply(call.call(now(), System.currentTimeMillis()));
            runUntil(() -> findResult(before, expected) != null, TIMEOUT_MS);
            DockResult result = findResult(before, expected);
            System.out.println(result);
            if (!result.isComplete()) throw new IOException(expected + " failed: " + result.message);
        }

        private DockResult findResult(int start, DockResult.Request expected) {
            for (int i = events.size() - 1; i >= start; i--) {
                DockResult result = DockResult.of(events.get(i));
                if (result != null && result.request == expected) return result;
            }
            return null;
        }

        private void runUntil(Check condition, int timeoutMs) throws Exception {
            long end = System.nanoTime() + timeoutMs * 1_000_000L;
            byte[] buffer = new byte[4096];
            File device = new File(port);
            while (!condition.ok()) {
                // A lost link: the port is gone, or reading it fails. Fail now, with the reason,
                // rather than wait out the timeout.
                int available;
                try {
                    available = input.available();
                } catch (IOException e) {
                    throw linkLost(e.getMessage());
                }
                if (available > 0) {
                    int n;
                    try {
                        n = input.read(buffer, 0, Math.min(available, buffer.length));
                    } catch (IOException e) {
                        throw linkLost(e.getMessage());
                    }
                    if (n < 0) throw linkLost("the port closed");
                    if (n > 0) apply(protocol.receive(Arrays.copyOf(buffer, n), now(), System.currentTimeMillis()));
                    continue;
                }
                if (!device.exists()) throw linkLost(port + " is gone");
                if (System.nanoTime() >= end) throw new IOException("no USB response in " + timeoutMs / 1000 + " s");
                long deadline = protocol.nextDeadline();
                if (deadline != Long.MAX_VALUE && now() >= deadline) {
                    apply(protocol.tick(now(), System.currentTimeMillis()));
                }
                if (protocol.getState() == State.FAILED) {
                    String reason = events.isEmpty() ? "unknown protocol error" : events.get(events.size() - 1).message;
                    throw new IOException("dock protocol failed: " + reason);
                }
                Thread.sleep(2);
            }
        }

        private IOException linkLost(String why) {
            lost = why;
            return new IOException("the USB link was lost: " + why);
        }

        private void apply(Output result) throws IOException {
            for (byte[] bytes : result.getWrites()) {
                try {
                    output.write(bytes);
                    output.flush();
                } catch (IOException e) {
                    throw linkLost(e.getMessage());
                }
            }
            events.addAll(result.getEvents());
            for (Event event : result.getEvents()) {
                if (event.type == Event.Type.INITIALISED) identity = event.message;
                if (event.type == Event.Type.ERROR) throw new IOException(event.message);
            }
        }

        void verify(byte[] expected, long value) throws Exception {
            List<Integer> differ = writableDifferences(expected, protocol.getConfiguration());
            if (!differ.isEmpty()) throw new IOException("the read-back differs at byte(s) " + differ);
            try (Configuration config = protocol.editConfiguration()) {
                if (config == null) throw new IOException("no configuration after the write");
                long got = config.get(SETTING);
                if (got != value) throw new IOException(SETTING + " reads back " + got + ", not " + value);
            }
        }

        @Override public void close() {
            if (closed) return;
            closed = true;
            try {
                if (input != null) input.close();
                if (output != null) output.close();
            } catch (IOException e) {
                System.err.println("while closing the link: " + e.getMessage());
            }
            protocol.close();
        }

        private static long now() { return System.nanoTime() / 1_000_000L; }
    }
}
