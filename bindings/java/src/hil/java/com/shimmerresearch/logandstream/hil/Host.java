package com.shimmerresearch.logandstream.hil;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

import com.shimmerresearch.logandstream.Channel;
import com.shimmerresearch.logandstream.DeviceIdentity;
import com.shimmerresearch.logandstream.Event;
import com.shimmerresearch.logandstream.LogAndStreamProtocol;
import com.shimmerresearch.logandstream.LogAndStreamProtocol.State;
import com.shimmerresearch.logandstream.Output;
import com.shimmerresearch.logandstream.serial.SerialLink;

/**
 * The host: one Bluetooth Classic link to one unit, and the binding's LogAndStreamProtocol on it,
 * as the Python HIL's hil/host.py. The loop every host of the library runs: pass every received
 * chunk to the protocol, send what it writes, tick it at its deadline.
 */
final class Host {

    /** The unit, the link or the protocol did not do what the item needed. */
    static final class HostError extends Exception {
        private static final long serialVersionUID = 1L;

        HostError(String message) {
            super(message);
        }

        HostError(String message, Throwable cause) {
            super(message, cause);
        }
    }

    interface Log {
        void say(String line);
    }

    interface Condition {
        boolean ok();
    }

    interface Midway {
        void run(Host h) throws Exception;
    }

    final LogAndStreamProtocol p = new LogAndStreamProtocol();
    final List<Event> events = new ArrayList<Event>();
    /** The INITIALISED event's text, once the handshake is done. */
    String initialised;
    /** The stream being recorded, while streamFor runs; left set if it fails, for its partial figures. */
    Checks.Stream stream;

    private final String port;
    private final Log log;
    private SerialLink link;
    private int ts = -1;
    private int tsMs = -1;
    private int[] accel;

    Host(String port, Log log) {
        this.port = port;
        this.log = log;
    }

    static double now() {
        return System.nanoTime() / 1e9;
    }

    // --- The link ------------------------------------------------------------------------------

    /**
     * Opens the link, trying again after a pause if it does not open: right after another link to
     * the same unit closes, the operating system can still hold that one for a few seconds, and a
     * Shimmer takes one link at a time. Then the handshake.
     */
    void open(int attempts, double retryAfterS) throws HostError, InterruptedException {
        for (int attempt = 1; attempt <= attempts; attempt++) {
            try {
                link = SerialLink.open(port);
                break;
            } catch (IOException e) {
                if (attempt == attempts) {
                    throw new HostError("the classic link did not open in " + attempts + " tries: " + e.getMessage(), e);
                }
                log.say("the link did not open (" + e.getMessage() + "); again in " + Checks.g(retryAfterS) + " s");
                Thread.sleep((long) (retryAfterS * 1000));
            }
        }
        apply(p.connect(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
        if (!run(() -> p.getState() == State.READY, 30)) {
            throw new HostError("not READY after the handshake (state " + p.getState() + ")");
        }
        log.say("READY: " + initialised);
    }

    void open() throws HostError, InterruptedException {
        open(3, 3);
    }

    /**
     * Stops a stream and closes the link, whatever state open() reached: a link left open holds the
     * unit's port. Returns why the link did not close cleanly, or null if it did.
     */
    String close() {
        try {
            if (link != null && p.getState() == State.STREAMING) {
                apply(p.stopStreaming(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
                run(() -> p.getState() != State.STOPPING, 5);
            }
        } catch (Exception e) {
            log.say("while stopping: " + e.getMessage());
        }
        String problem = null;
        try {
            if (link != null) {
                link.close();
            }
        } catch (IOException e) {
            problem = e.getMessage();
            log.say("while closing the link: " + problem);
        } finally {
            link = null;
            p.close();
        }
        return problem;
    }

    /** The platform, as the Python HIL's rig names it, from the handshake's hardware version. */
    String platform() {
        DeviceIdentity id = p.getDeviceIdentity();
        return id != null && id.hardwareVersion == 10 ? "shimmer3r" : "shimmer3";
    }

    // --- The loop ------------------------------------------------------------------------------

    void apply(Output out) throws HostError {
        try {
            for (byte[] w : out.getWrites()) {
                link.write(w);
            }
        } catch (IOException e) {
            throw new HostError(e.getMessage(), e);
        }
        double now = now();
        for (Event e : out.getEvents()) {
            events.add(e);
            switch (e.type) {
            case SAMPLE:
                if (stream != null) {
                    stream.ticks.add(e.values[ts]);
                    stream.arrived.add(now);
                    if (accel != null) {
                        stream.accel.add(new double[] { e.values[accel[0]], e.values[accel[1]], e.values[accel[2]] });
                    }
                    if (tsMs >= 0) {
                        stream.calibratedMs.add(e.values[tsMs]);
                    }
                }
                break;
            case INITIALISED:
                initialised = e.message;
                ts = p.channelIndex("Timestamp", Channel.Format.RAW);
                tsMs = p.channelIndex("Timestamp", Channel.Format.CALIBRATED);
                accel = accelChannels();
                break;
            case ERROR:
            case DISCARDED:
            case BATTERY:
            case STATUS:
                log.say(e.type + ": " + e.message);
                break;
            default:
                break;
            }
        }
    }

    private int[] accelChannels() {
        for (String kind : new String[] { "LN", "WR" }) {
            int[] axes = new int[3];
            boolean all = true;
            for (int i = 0; i < 3; i++) {
                axes[i] = p.channelIndex("Accel_" + kind + "_" + "XYZ".charAt(i), Channel.Format.CALIBRATED);
                all &= axes[i] >= 0;
            }
            if (all) {
                return axes;
            }
        }
        return null;
    }

    /** Runs the loop until {@code until} or {@code seconds} pass; whether {@code until} came true. */
    boolean run(Condition until, double seconds) throws HostError, InterruptedException {
        double end = now() + seconds;
        while (!until.ok() && now() < end) {
            if (p.getState() == State.FAILED) {
                String last = "?";
                for (Event e : events) {
                    if (e.type == Event.Type.ERROR) {
                        last = e.message;
                    }
                }
                throw new HostError("the protocol failed: " + last);
            }
            byte[] data;
            try {
                data = link.read();
            } catch (IOException e) {
                throw new HostError(e.getMessage(), e);
            }
            if (data.length > 0) {
                apply(p.receive(data, LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
            }
            long deadline = p.nextDeadline();
            if (deadline != Long.MAX_VALUE && LogAndStreamProtocol.monotonicNowMs() >= deadline) {
                apply(p.tick(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
            }
            if (data.length == 0) {
                Thread.sleep(2);
            }
        }
        return until.ok();
    }

    // --- What the items do ---------------------------------------------------------------------

    /** Streams for {@code seconds}; {@code midway}, if given, runs halfway through. */
    Checks.Stream streamFor(double seconds, Midway midway) throws Exception {
        stream = new Checks.Stream(p.getSamplingRate());
        apply(p.startStreaming(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
        if (!run(() -> p.getState() == State.STREAMING, 5)) {
            throw new HostError("did not start streaming (state " + p.getState() + ")");
        }
        if (midway == null) {
            run(() -> false, seconds);
        } else {
            run(() -> false, seconds / 2);
            midway.run(this);
            run(() -> false, seconds / 2);
        }
        apply(p.stopStreaming(LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
        if (!run(() -> p.getState() == State.READY, 10)) {
            throw new HostError("did not stop streaming (state " + p.getState() + ")");
        }
        Checks.Stream done = stream;
        stream = null;
        return done;
    }

    Checks.Stream streamFor(double seconds) throws Exception {
        return streamFor(seconds, null);
    }

    /** The first event of {@code type} from {@code from} on, or null. */
    Event first(Event.Type type, int from) {
        for (int i = from; i < events.size(); i++) {
            if (events.get(i).type == type) {
                return events.get(i);
            }
        }
        return null;
    }

    /** The configuration result of a rate write: complete, the rate afterwards, and its message. */
    static final class Written {
        final boolean complete;
        final double rateHz;
        final String message;

        Written(boolean complete, double rateHz, String message) {
            this.complete = complete;
            this.rateHz = rateHz;
            this.message = message;
        }
    }

    Written setSamplingRate(double rateHz) throws HostError, InterruptedException {
        final int before = events.size();
        apply(p.setSamplingRate(rateHz, LogAndStreamProtocol.monotonicNowMs(), System.currentTimeMillis()));
        if (!run(() -> first(Event.Type.CONFIGURATION_RESULT, before) != null && p.getState() == State.READY, 20)) {
            throw new HostError(String.format(Locale.ROOT, "no configuration result within 20 s for %s Hz",
                    Checks.g(rateHz)));
        }
        Event last = null;
        for (int i = before; i < events.size(); i++) {
            if (events.get(i).type == Event.Type.CONFIGURATION_RESULT) {
                last = events.get(i);
            }
        }
        return new Written(last.values[0] != 0, last.values[1], last.message);
    }

    /** The channels' names, in order: what a rate write must leave alone. */
    List<String> channelNames() {
        List<String> names = new ArrayList<String>();
        for (Channel c : p.getChannels()) {
            names.add(c.name);
        }
        return names;
    }
}
