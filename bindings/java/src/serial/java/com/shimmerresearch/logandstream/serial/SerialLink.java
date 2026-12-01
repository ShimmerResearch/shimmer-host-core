package com.shimmerresearch.logandstream.serial;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

import com.fazecast.jSerialComm.SerialPort;

/**
 * A serial link: the port the operating system makes for a paired Shimmer over Bluetooth Classic
 * (COM7 on Windows, /dev/cu.Shimmer3R-86F8 on macOS), through jSerialComm. Shared by the HIL and
 * Java Shimmer Capture; the binding has no link, and its jar takes no serial dependency.
 */
public final class SerialLink {

    /** A serial port the operating system lists: its name, to open, its description, and whether it is a USB device's. */
    public static final class Port {
        public final String name;
        public final String description;
        /** It has a USB vendor: a USB serial port, not a Bluetooth one or a built-in UART. */
        public final boolean usb;

        Port(String name, String description, boolean usb) {
            this.name = name;
            this.description = description;
            this.usb = usb;
        }

        @Override
        public String toString() {
            return description.isEmpty() || description.equals(name) ? name : name + " (" + description + ")";
        }
    }

    private static final byte[] NOTHING = new byte[0];
    private static final int WRITE_TIMEOUT_MS = 2000;

    private final String name;
    // Volatile: a reader thread polls the port while another thread may close it.
    private volatile SerialPort port;

    private SerialLink(String name, SerialPort port) {
        this.name = name;
        this.port = port;
    }

    /** The serial ports the operating system lists now. Listing them opens none. */
    public static List<Port> ports() {
        List<Port> ports = new ArrayList<Port>();
        for (SerialPort p : SerialPort.getCommPorts()) {
            String description = p.getPortDescription();
            ports.add(new Port(p.getSystemPortName(), description == null ? "" : description.trim(), p.getVendorID() > 0));
        }
        return ports;
    }

    /** Opens the port: over Bluetooth Classic, opening it is what connects to the unit. */
    public static SerialLink open(String name) throws IOException {
        return open(name, false);
    }

    /**
     * Opens a USB serial port that speaks the dock protocol (a Shimmer3R's USB-C port, a Shimmer3's
     * dock, a base's ports), as bindings/HOST.md's USB link opens it: 115200 baud, 8N1, no flow
     * control, as Consensys opens a dock's port; RTS asserted; DTR as Consensys sets it, from the
     * port's USB vendor: deasserted on an FTDI port (a Shimmer3's dock, a base's), asserted otherwise
     * (a Shimmer3R's USB-C port).
     */
    public static SerialLink openUsb(String name) throws IOException {
        return open(name, true);
    }

    private static SerialLink open(String name, boolean usb) throws IOException {
        SerialPort port = SerialPort.getCommPort(name);
        // A Bluetooth serial port ignores the line settings; set as a cable would need them.
        port.setComPortParameters(115200, 8, SerialPort.ONE_STOP_BIT, SerialPort.NO_PARITY);
        port.setFlowControl(SerialPort.FLOW_CONTROL_DISABLED);
        port.setComPortTimeouts(SerialPort.TIMEOUT_NONBLOCKING | SerialPort.TIMEOUT_WRITE_BLOCKING, 0,
                WRITE_TIMEOUT_MS);
        if (usb) {
            // Set before opening: jSerialComm applies them as the port opens, so DTR is never raised,
            // even for a moment, on a port where Consensys leaves it down.
            port.setRTS();
            if (dockDataTerminalReady(port.getVendorID())) {
                port.setDTR();
            } else {
                port.clearDTR();
            }
        }
        if (!port.openPort()) {
            throw new IOException("could not open " + name + " (error " + port.getLastErrorCode() + ")");
        }
        return new SerialLink(name, port);
    }

    /** FTDI's USB vendor ID: a Shimmer3's dock (an FT2232, 0403:6010) and a base (an FT4232H, 0403:6011). */
    static final int FTDI_USB_VENDOR_ID = 0x0403;

    /**
     * Whether Consensys asserts DTR on a port that speaks the dock protocol, from its USB vendor (-1 if
     * the port gives none): not on an FTDI port, a Shimmer3's dock or a base's (SerialPortCommJssc's
     * default, and SmartDockUart's setParams); yes otherwise, a Shimmer3R's USB-C port
     * (BasicDock.initialiseDock, setDtrOnConnect for a Shimmer3R).
     */
    static boolean dockDataTerminalReady(int usbVendorId) {
        return usbVendorId != FTDI_USB_VENDOR_ID;
    }

    public void write(byte[] bytes) throws IOException {
        int n = port().writeBytes(bytes, bytes.length);
        if (n != bytes.length) {
            throw new IOException("the link was lost: " + name + " took " + n + " of " + bytes.length + " bytes");
        }
    }

    /** What has arrived, possibly nothing; throws if the link was lost. */
    public byte[] read() throws IOException {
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
    public void close() throws IOException {
        SerialPort p = port;
        port = null;
        if (p != null && !p.closePort()) {
            throw new IOException(name + " did not close (error " + p.getLastErrorCode() + ")");
        }
    }

    private SerialPort port() throws IOException {
        SerialPort p = port;
        if (p == null) {
            throw new IOException(name + " is closed");
        }
        return p;
    }
}
