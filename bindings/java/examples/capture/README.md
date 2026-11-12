# Java Shimmer Capture

Shimmer Capture on the Java binding, for the desktop (Windows, macOS, Linux), in Swing: what
`bindings/CAPTURE.md` says every binding's Capture app does, one device at a time. It connects a
Shimmer3 or Shimmer3R over Bluetooth Classic (the serial port the operating system makes for a
paired device) or over USB (a Shimmer3R's USB-C port or a Shimmer3's dock, through the dock
protocol), or the recorded sensor with no hardware, over either. It shows the device's figures,
streams, plots and records to CSV, reads the battery and the status, writes the sampling rate, runs
the data-rate test and the factory self-test (whose report it shows and saves), reads and sets the
clock and measures its drift, toggles the red LED, reads the Bluetooth module's version, starts and
stops SD logging and updates the SD configuration file, edits and writes the whole configuration,
shows and writes each sensor's calibration, reads and writes the device's names and arms its reboot
on disconnect, and browses a Shimmer3R's SD card, downloads its files (verified, in the layout
Consensys imports) and deletes what was verified. The protocol, the decoding and the calibration
are the library's.

It needs nothing beyond the JDK, the binding and jSerialComm. It is compiled for Java 8, as the
binding is, and has been built and run on Java 11 and 17.

## Running it

Build the core first, at the repository's root (`cargo build --release`), then:

```
cd bindings/java
./gradlew runCapture                         # the core from target/release
./gradlew runCapture -PnativeDir=<folder>    # or from another build's folder
```

The device list holds the recorded sensor, the recorded sensor on USB, then the serial ports the
operating system lists (Refresh lists them again), each marked `Classic` or `USB` by whether the
port has a USB vendor. Connect, then the tabs:

- **Stream:** Start, Stop, Record to CSV, and the plot (5, 10 or 30 s, calibrated or raw, Clear).
- **Device:** the commands, the chosen device's details (its battery, the nine status flags, MAC,
  Bluetooth module, clock, drift and last factory test) and the factory test's report, PASS, FAIL
  and WARNING picked out.
- **Configure**, **Calibration**, **Names**, **SD card:** the views of `CAPTURE.md`.

The figures (`CAPTURE.md`'s table, Data rate included) are on the left, and the log at the bottom.
Every command waits for the device's answer, one at a time; what the device cannot do (over USB:
streaming, the status, logging, the LED, the calibration's write, the SD card, the reboot on
disconnect) is greyed out, its tooltip saying why.

- **A paired Shimmer:** its serial port, a COM port on Windows (Bluetooth settings, More Bluetooth
  settings, COM Ports, the outgoing one), `/dev/cu.Shimmer3R-XXXX` on macOS, `/dev/rfcomm<n>` on
  Linux. Opening the port is what connects to the unit. A Shimmer holds one link at a time, so close
  Consensys and anything else connected to it first.
- **A Shimmer on USB:** its USB serial port, opened as `bindings/HOST.md`'s USB link says (115200
  8N1, RTS and DTR asserted).
- **The recorded sensor:** a real Shimmer3R's side of a session (GSR+, recorded on LogAndStream
  v1.01.016 and answering as v1.01.022, 51.2 Hz), answered from `conformance/traces`, which
  `runCapture` points it at; on USB it answers the dock protocol from `dock_capture_view`. It
  answers what was recorded: about 12 s of stream after a start, a sampling-rate write that reads
  back 51.2 Hz, a clock that reads the recorded time every time. It is not a unit and keeps no
  write: a configuration or calibration written to it is answered, then what was recorded is read
  back, so the change is not there. The list marks it `no hardware`, the log says so when it
  connects and after each write, and so does the Configure tab.

Recordings, reports, clock drifts and SD card downloads go to `Shimmer Capture` in Documents.

## The check

The check `CAPTURE.md` asks for ("Checked with no hardware") drives every command and fails on any
error: 37 steps over Bluetooth against the recorded sensor, then 19 over USB against the recorded
sensor on USB.

```
cd bindings/java
./gradlew captureTest                                                  # it, and the app's other tests
./gradlew runCapture -PcaptureArgs="--check recorded recorded-usb"     # it, with no window
./gradlew runCapture -PcaptureArgs="--check COM7 usb:COM5"             # on units: leaves out what changes them
```

On a real unit it leaves out the sampling-rate write, the configuration's and the calibration's
writes, SD logging and the configuration file, the names past their read, the SD card past its free
space and root, the factory test, setting the clock and the red LED. Its files go to
`Shimmer Capture/check`.

## Tests

`./gradlew captureTest` (part of `./gradlew check`) opens no window (`java.awt.headless=true`) and no
port: the channels' panels, row by row as `CAPTURE.md`'s table has them; the figures' arithmetic
(missing samples from gaps in the device's timestamps, reception, delay, Rx /s, Last sample); the
recording's numbers, cells, file name and two header rows; the words and file names; each command
against the recorded sensor; the configuration edited and written (the ExG registers first when
they changed); the calibration, names and SD card views; and the check.

## What is where

| Path | What it is |
|---|---|
| `ShimmerCapture` | The Swing window with its Stream tab, `main` and `--check` |
| `DeviceTab`, `ConfigureTab`, `CalibrationTab`, `NamesTab`, `SdCardTab` | The other tabs |
| `Device`, `Figures` | One device: its commands, and what it shows; no Swing |
| `Session` | A protocol on a link (LogAndStream or the dock's): bytes, ticks, and each command waiting for the event that ends it |
| `Link`, `SerialPortLink`, `RecordedSensor` | The links: a serial port (over the shared `SerialLink` in `src/serial`), and the recorded sensor |
| `NamesCard`, `SdCard` | The names and SD card views' state; no Swing |
| `Configure`, `Text`, `ClockDrift`, `ReceptionStats`, `Recording` | Words, numbers, the drift's fit, the figures' arithmetic, the CSV |
| `Panels`, `PlotView`, `PlotBuffer` | The plot |
| `CaptureCheck` | The check |

`Session` is the app's own rather than the binding's `LogAndStreamSession`: the app needs each
command's result before the next, the protocol's answers to its own questions (a name's preview,
where a download goes), and the same for the dock protocol, for which the binding has no session.

## Later

What `CAPTURE.md` asks for that this app does not do yet:

- **Several devices at once,** a row each, with Start, Stop and Disconnect on all, and Remove ended.
- **BLE,** and so the Bluetooth module's update (over BLE only). Desktop Java has no Bluetooth LE of
  its own; it needs a third-party library.
- **The multi-slot base** (Base6, Base15) view.
- **The Reception chart,** and the event log's filters, Save and Copy summary.
