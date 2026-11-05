package com.shimmerresearch.logandstream.hil;

import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import com.shimmerresearch.logandstream.Configuration;
import com.shimmerresearch.logandstream.DockProtocol;
import com.shimmerresearch.logandstream.DockResult;
import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.logandstream.Output;

/** Opt-in macOS USB HIL check for the Java binding's DockProtocol. */
public final class JavaUsbHil {
    private static final String SETTING = "rtc_error_leds";
    private static final int TIMEOUT_MS = 15000;

    public static void main(String[] args) throws Exception {
        if (args.length < 1 || args.length > 2 || (args.length == 2 && !"--write".equals(args[1]))) {
            System.err.println("Usage: JavaUsbHil <USB serial port> [--write]");
            System.exit(2);
        }
        try (Bench bench = new Bench(args[0])) {
            bench.open();
            System.out.println("READY: " + bench.protocol.getDeviceIdentity() + ", configuration "
                    + bench.protocol.getConfiguration().length + " bytes");
            bench.request(DockResult.Request.READ_BATTERY, bench.protocol::readBattery);
            bench.request(DockResult.Request.READ_REAL_TIME_CLOCK, bench.protocol::readRealTimeClock);
            bench.request(DockResult.Request.READ_BLUETOOTH_MODULE_VERSION, bench.protocol::readBluetoothModuleVersion);
            bench.request(DockResult.Request.READ_CONFIGURATION, bench.protocol::readConfiguration);
            System.out.println("USB reads passed");
            if (args.length == 2) bench.writeAndRestore();
        }
    }

    private interface DockCall { Output call(long monotonicMs, long wallMs); }

    private static final class Bench implements AutoCloseable {
        private final String port;
        private final DockProtocol protocol = new DockProtocol();
        private FileInputStream input;
        private FileOutputStream output;
        private final List<Event> events = new ArrayList<Event>();

        Bench(String port) { this.port = port; }

        void open() throws Exception {
            Process stty = new ProcessBuilder("/bin/stty", "-f", port, "115200", "raw", "-echo")
                    .redirectErrorStream(true).start();
            byte[] message = readAll(stty.getInputStream());
            if (stty.waitFor() != 0) throw new IOException("stty could not configure USB port: "
                    + new String(message, StandardCharsets.UTF_8));
            input = new FileInputStream(port);
            output = new FileOutputStream(port);
            apply(protocol.connect(now(), System.currentTimeMillis()));
            runUntil(() -> protocol.getState() == LogAndStreamProtocol.State.READY, TIMEOUT_MS);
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
                DockResult result = events.get(i).dock;
                if (result != null && result.request == expected) return result;
            }
            return null;
        }

        private void runUntil(Check condition, int timeoutMs) throws Exception {
            long end = System.nanoTime() + timeoutMs * 1_000_000L;
            byte[] buffer = new byte[4096];
            while (!condition.ok()) {
                if (System.nanoTime() >= end) throw new IOException("USB response timed out");
                int available = input.available();
                if (available > 0) {
                    int n = input.read(buffer, 0, Math.min(available, buffer.length));
                    if (n > 0) apply(protocol.receive(Arrays.copyOf(buffer, n), now(), System.currentTimeMillis()));
                }
                long deadline = protocol.nextDeadline();
                if (deadline != Long.MAX_VALUE && now() >= deadline) {
                    apply(protocol.tick(now(), System.currentTimeMillis()));
                }
                if (protocol.getState() == LogAndStreamProtocol.State.FAILED) {
                    String reason = events.isEmpty() ? "unknown protocol error" : events.get(events.size() - 1).message;
                    throw new IOException("dock protocol failed: " + reason);
                }
                Thread.sleep(2);
            }
        }

        private void apply(Output result) throws IOException {
            for (byte[] bytes : result.getWrites()) {
                output.write(bytes);
                output.flush();
            }
            events.addAll(result.getEvents());
            for (Event event : result.getEvents()) {
                if (event.type == Event.Type.ERROR) throw new IOException(event.message);
            }
        }

        void writeAndRestore() throws Exception {
            byte[] original = protocol.getConfiguration();
            long originalValue;
            byte[] edited;
            try (Configuration config = protocol.editConfiguration()) {
                if (config == null) throw new IOException("no editable configuration");
                originalValue = config.get(SETTING);
                if (originalValue != 0 && originalValue != 1) throw new IOException("unexpected setting value");
                config.set(SETTING, 1 - originalValue);
                edited = config.getBytes();
            }
            if (changedBytes(original, edited).size() != 1) throw new IOException("edit changed more than one byte");

            Exception writeFailure = null;
            try {
                request(DockResult.Request.WRITE_CONFIGURATION,
                        (m, w) -> protocol.writeConfiguration(edited, m, w));
                verify(edited, 1 - originalValue);
                System.out.println("Temporary setting read back");
            } catch (Exception e) {
                writeFailure = e;
            }
            request(DockResult.Request.WRITE_CONFIGURATION,
                    (m, w) -> protocol.writeConfiguration(original, m, w));
            verify(original, originalValue);
            System.out.println("Original setting restored");
            request(DockResult.Request.READ_CONFIGURATION, protocol::readConfiguration);
            verify(original, originalValue);
            System.out.println("Fresh configuration read verified");
            if (writeFailure != null) throw writeFailure;
        }

        private void verify(byte[] expected, long value) throws Exception {
            if (!changedBytes(expected, protocol.getConfiguration()).isEmpty()) {
                throw new IOException("configuration read-back differs");
            }
            try (Configuration config = protocol.editConfiguration()) {
                if (config == null || config.get(SETTING) != value) throw new IOException("setting read-back differs");
            }
        }

        private static List<Integer> changedBytes(byte[] expected, byte[] actual) {
            List<Integer> changed = new ArrayList<Integer>();
            if (expected.length != actual.length) return Arrays.asList(-1);
            for (int i = 0; i < expected.length; i++) {
                int mask = i == 230 ? 0xFE : 0xFF; // Firmware-owned configuration-file flag.
                if (((expected[i] ^ actual[i]) & mask) != 0) changed.add(i);
            }
            return changed;
        }

        @Override public void close() throws Exception {
            if (input != null) input.close();
            if (output != null) output.close();
            protocol.close();
        }

        private static long now() { return System.nanoTime() / 1_000_000L; }
        private static byte[] readAll(java.io.InputStream stream) throws IOException {
            byte[] buffer = new byte[1024];
            int n;
            while ((n = stream.read(buffer)) >= 0) { /* drain stty output */ }
            return new byte[0];
        }
    }

    private interface Check { boolean ok() throws Exception; }
}
