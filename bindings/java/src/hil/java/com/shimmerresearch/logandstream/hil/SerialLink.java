package com.shimmerresearch.logandstream.hil;

import java.io.IOException;
import java.util.Arrays;

import com.fazecast.jSerialComm.SerialPort;

/**
 * A Bluetooth Classic link: the serial port the operating system makes for a paired Shimmer
 * (COM7 on Windows, /dev/cu.Shimmer3R-86F8 on macOS), through jSerialComm. The HIL's own: the
 * binding has no link, and its jar takes no serial dependency.
 */
final class SerialLink {

    private static final byte[] NOTHING = new byte[0];
    private static final int WRITE_TIMEOUT_MS = 2000;

    private final String name;
    private SerialPort port;

    private SerialLink(String name, SerialPort port) {
        this.name = name;
        this.port = port;
    }

    /** Opens the port: over Bluetooth Classic, opening it is what connects to the unit. */
    static SerialLink open(String name) throws IOException {
        SerialPort port = SerialPort.getCommPort(name);
        // A Bluetooth serial port ignores the line settings; set as a cable would need them.
        port.setComPortParameters(115200, 8, SerialPort.ONE_STOP_BIT, SerialPort.NO_PARITY);
        port.setFlowControl(SerialPort.FLOW_CONTROL_DISABLED);
        port.setComPortTimeouts(SerialPort.TIMEOUT_NONBLOCKING | SerialPort.TIMEOUT_WRITE_BLOCKING, 0,
                WRITE_TIMEOUT_MS);
        if (!port.openPort()) {
            throw new IOException("could not open " + name + " (error " + port.getLastErrorCode() + ")");
        }
        return new SerialLink(name, port);
    }

    void write(byte[] bytes) throws IOException {
        int n = port().writeBytes(bytes, bytes.length);
        if (n != bytes.length) {
            throw new IOException("the link was lost: " + name + " took " + n + " of " + bytes.length + " bytes");
        }
    }

    /** What has arrived, possibly nothing; throws if the link was lost. */
    byte[] read() throws IOException {
        int available = port().bytesAvailable();
        if (available < 0) {
            throw new IOException("the link was lost: " + name + " closed");
        }
        if (available == 0) {
            return NOTHING;
        }
        byte[] buffer = new byte[available];
        int n = port().readBytes(buffer, buffer.length);
        if (n < 0) {
            throw new IOException("the link was lost: reading " + name + " failed");
        }
        return n == buffer.length ? buffer : Arrays.copyOf(buffer, n);
    }

    /** Closes the port, once; throws if it did not close cleanly. */
    void close() throws IOException {
        SerialPort p = port;
        port = null;
        if (p != null && !p.closePort()) {
            throw new IOException(name + " did not close (error " + p.getLastErrorCode() + ")");
        }
    }

    private SerialPort port() throws IOException {
        if (port == null) {
            throw new IOException(name + " is closed");
        }
        return port;
    }
}
