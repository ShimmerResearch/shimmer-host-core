# Java Shimmer Capture

Shimmer Capture on the Java binding, for the desktop (Windows, macOS, Linux), in Swing: a first
version of what `bindings/CAPTURE.md` says every binding's Capture app does. It connects one
Shimmer3 or Shimmer3R at a time over Bluetooth Classic (the serial port the operating system makes
for a paired device), or the recorded sensor with no hardware. It shows the device's figures,
streams and plots it, and records the stream to CSV. The protocol, the decoding and the calibration
are the library's; the host is the binding's `LogAndStreamSession`, and the serial port is the same
`SerialLink` the Java HIL uses.

It needs nothing beyond the JDK, the binding and jSerialComm. It is compiled for Java 8, as the
binding is, and has been built and run on Java 11 and 17.

## Running it

Build the core first, at the repository's root (`cargo build --release`), then:

```
cd bindings/java
./gradlew runCapture                         # the core from target/release
./gradlew runCapture -PnativeDir=<folder>    # or from another build's folder
```

The window has the device list (the recorded sensor, then the serial ports the operating system
lists; Refresh lists them again), Connect, Start, Stop, Record to CSV and Disconnect. Under them are
the figures and the plot, and the log is at the bottom.

- **A paired Shimmer:** its serial port, a COM port on Windows (Bluetooth settings, More Bluetooth
  settings, COM Ports, the outgoing one), `/dev/cu.Shimmer3R-XXXX` on macOS, `/dev/rfcomm<n>` on
  Linux. Opening the port is what connects to the unit. A Shimmer holds one link at a time, so close
  Consensys and anything else connected to it first.
- **The recorded sensor:** a real Shimmer3R's side of a session (GSR+, recorded on LogAndStream
  v1.01.016 and answering as v1.01.022, 51.2 Hz), answered from `conformance/traces`, which
  `runCapture` points it at. It answers what was recorded: about 12 s of stream after a start.

Recordings go to `Shimmer Capture` in Documents.

## What it shows and does

- **Connect, Start, Stop, Disconnect.** Connect opens the link and runs the handshake; Disconnect
  stops a stream, tells the protocol the link is gone, and closes it. While a device is connected,
  Connect and the device list are greyed out.
- **The figures** of `CAPTURE.md`, a row each: Device (the port until the handshake, then the name
  the unit advertises, from its MAC: `Shimmer3R-2F31`), Link (`Classic, COM7` or `Recorded`), State,
  Rate Hz, Rx /s, Samples, Missing, Reception, PRR, Delay ms, Last sample, Battery, Link lost,
  Errors, Hardware / firmware. Data rate is left out, as the app has no data-rate test yet.
- **The plot** of `CAPTURE.md`: the channels in its panels, several to a panel, each in its own colour
  with a legend; a window of 5, 10 or 30 s; calibrated or raw values; Clear.
- **Record to CSV** while streaming: the recording of `CAPTURE.md` ("Files"), written as it records,
  and closed when Record to CSV is turned off, when the stream stops and when the link drops.

## Tests

```
cd bindings/java
./gradlew captureTest     # part of ./gradlew check
```

They open no window (`java.awt.headless=true`) and no port: the channels' panels, row by row as
`CAPTURE.md`'s table has them; the figures' arithmetic (missing samples from gaps in the device's
timestamps, reception, delay, Rx /s, Last sample); the recording's numbers, cells, file name and two
header rows, against the channels a trace declares; and a run against the recorded sensor that
connects, streams about half a second while recording, stops and disconnects.

## What is where

| Path | What it is |
|---|---|
| `ShimmerCapture` | The Swing window, and `main` |
| `Device` | One device: its link, the binding's `LogAndStreamSession`, the figures, the recording and the plot's samples; no Swing |
| `Link`, `SerialPortLink`, `RecordedSensor` | The links: a serial port (over the shared `SerialLink` in `src/serial`), and the recorded sensor |
| `Panels`, `PlotView`, `PlotBuffer` | The plot: the panels, the view, and the last 30 s of samples |
| `ReceptionStats` | The figures' arithmetic |
| `Recording` | The CSV recording |

## Later

What `CAPTURE.md` asks for that this first version does not do yet:

- **Several devices at once,** a row each, with Start, Stop and Disconnect on all, and Remove ended.
- **BLE.** Desktop Java has no Bluetooth LE of its own; it needs a third-party library.
- **USB:** a Shimmer3R's USB-C port or a Shimmer3's dock speaks the dock protocol
  (`DockProtocol`), not LogAndStream. The app lists every serial port, a USB one too, but connects
  each as Bluetooth Classic, so a docked device fails the handshake. Its Link figure is
  `Classic, <port>` for every port.
- **The multi-slot base** (Base6, Base15) view.
- **Commands:** Read battery and Read status, the sampling rate, the data-rate test (and so the Data
  rate figure), the factory self-test, the clock (read, set, drift), the red LED, the Bluetooth
  module's version and update, SD logging and the SD configuration file, the configuration editor,
  the calibration view, the SD card view and the names view.
- **The chosen device's details:** its battery and status flags, MAC address, clock and last factory
  test.
- **The Reception chart,** and the event log's filters, Save and Copy summary.
- **The check** that drives every command against the recorded sensor and on real units
  (`--check`), once the commands are in.
