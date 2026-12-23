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
on disconnect, asks whether the firmware has the event markers and audio recording, turns the event
markers on and lists them, draws them on the plot and saves them as CSV, reads the event channel's
and the audio recorder's status, opens an event file, a WAV or a fingerprint file from disk, and
browses a Shimmer3R's SD card, downloads its files (verified, in the layout Consensys imports, or
as the card lays them out with the event and audio files written beside each) and deletes what was
verified. The protocol, the decoding and the calibration are the library's.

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
  While the device streams, each button or TTL edge and each loss of edges it sends is drawn on
  every panel as a dashed line in a colour for its input, with the library's words for it (a label
  closer than 40 pixels to the one before is left out); the last 500 are kept, and Clear empties
  them with the samples.
- **Device:** the commands, the chosen device's details (its battery, the nine status flags and,
  where the firmware records audio, Recording audio and Audio fault, MAC, Bluetooth module, whether
  the firmware has the event markers and audio recording, clock, drift and last factory test) and
  the factory test's report, PASS, FAIL and WARNING picked out. The Bluetooth module is shown by
  the library's label for the text read (`IF820 v1.4.18.18`, `RN4678 v1.23`), over Bluetooth and
  over USB, or `not reported` for a module that gave no text; the event log's line has the label,
  then the module's own text in brackets.
- **Configure**, **Calibration**, **Names**, **SD card:** the views of `CAPTURE.md`. Once the name
  record is read, valid or not, Names shows the platform that wrote it (`Written by: Shimmer3R`).
  Configure's Write makes the firmware's own checks on the edit first and shows how many bytes they
  changed; before an Audio Recording that keeps raw audio it asks ("Raw audio records speech"), and writes
  nothing if the answer is no. On an ExG board Configure shows the ExG card (`CAPTURE.md`, "The ExG
  card") in place of the ExG sensors: Off and each of the board's modes as radio buttons (custom
  only while the chips hold it), what the chips hold, the gain and
  resolution, and under Advanced the rest of the ExG settings and the two chips' register banks
  (configuration bytes 10-19 and 20-29) as editable hex; a bank that is not 10 bytes of hex is
  refused and changes nothing. The settings list leaves the ExG settings to the card. The sensors the
  board does not carry are shown greyed under "Not on this board", the library's reason as their
  tooltip; the settings the library holds back (the event channel's, audio's, the TCXO) under "Held
  back" with why; and each enabled sensor's rate against the sampling rate under "Sensor rates".
  Over USB, Configure has **Calibration file…** (C ABI 49): it takes the card's
  `Calibration/calib_<the MAC's last four hex digits>` file (the docked unit's card is a drive on
  the computer) and gives it to the edit, so a range change writes the unit's own calibration for
  the new range rather than the range's default. A calibration block of a range in use that the
  file's record differs from takes the record, and shows as an edit. The log says how many records
  it took, or that the file is not this device's dump, and warns if its name is not this unit's.
  The file is given again to each edit taken afresh (Revert, a write, Read from device) until
  another device connects.
  Nothing is written back to the card: the app types no calibration while the device is docked.
  Calibration shows the library's calibration warning (a Shimmer3's low-noise accelerometer still on
  the pre-2025 default) while there is one, and the log says it once a connection. The card has been
  exercised only on a configuration taken as an SR47 board's (its tests), never on a real ExG board.
  **Read from device** reads the configuration again from the sensor (the library's
  `readConfiguration`, C ABI 34; over USB the dock's own read), replaces the app's copy and the edit
  with it, and says which bytes differ from what the app held (the first eight offsets, and how many
  more); with unsaved edits it asks first, and a no reads nothing. What it found is shown above the
  editor, in the log and in the device's details ("Configuration image"). **Save .bin** writes the
  configuration as edited, not as the sensor holds it, to `<platform>_<MAC's last four>_config_<date>_<time>.bin`
  where recordings go. **Load .bin** takes a file in place of the edit: one of another length than
  this sensor's configuration is refused and changes nothing, and a loaded image reaches the sensor
  only by Write, which asks first, naming the file. After a complete write the configuration read
  back is compared with what was written, apart from the bytes the firmware rewrites, which the
  library lists (`getConfigRewrittenRanges`: the MAC address and the configuration-file flag's bit),
  and the verdict is shown in the same place: "Verified: ...", or how many bytes read back
  differently and the first one's offset. The recorded sensor on USB keeps no write, so its
  read-back says the bytes differ. There is no hex view yet.
- **Markers and audio:** the event markers and audio view of `CAPTURE.md`. The app asks the device
  once, when it connects over Bluetooth, whether its firmware records audio and whether it has the
  event markers, and the view shows what each said. Their settings (Button Mode, What Else Starts
  Logging, Record TTL Input, Audio Recording, Sound Level) are in Configure, where the device has
  them. Event markers on, Event markers off (off after connecting); each record listed as it
  arrives, the newest first, the last 200, with its sequence number, its time on the device's
  clock in seconds and what it is; how many records the link lost; Clear, which empties the list
  and that count; Read event status and Read audio status. Each command from READY, and only where
  its probe said yes. Save as CSV writes every record since the list was cleared, not just the 200
  listed, as `events_<live or file>_<UTC time>.csv` where a recording is saved. Open a file reads an
  event file (no extension), a WAV (`.WAV`) or a fingerprint file (`.AFP`), by its extension in any
  case, and shows its name and its header's fields (and a fingerprint file's CHUNK and LANDMARK
  counts), or the library's refusal; an event file's records then replace the list until a live
  record arrives.
- **SD card:** with Consensys backup layout off, each data file downloaded brings the event file,
  WAV and fingerprint file written beside it, where the device said it has them; with the layout
  on they stay on the card, and the view says how many.

The figures (`CAPTURE.md`'s table, Data rate included) are on the left, and the log at the bottom.
Every command waits for the device's answer, one at a time; what the device cannot do (over USB:
streaming, the status, logging, the LED, the calibration's write, the SD card, the reboot on
disconnect, the event markers and audio) is greyed out, its tooltip saying why.

- **A paired Shimmer:** its serial port, a COM port on Windows (Bluetooth settings, More Bluetooth
  settings, COM Ports, the outgoing one), `/dev/cu.Shimmer3R-XXXX` on macOS, `/dev/rfcomm<n>` on
  Linux. Opening the port is what connects to the unit. A Shimmer holds one link at a time, so close
  Consensys and anything else connected to it first.
- **A Shimmer on USB:** its USB serial port, opened as `bindings/HOST.md`'s USB link says (115200
  8N1, RTS and DTR asserted).
- **The recorded sensor:** a real Shimmer3R's side of a session (GSR+, recorded on LogAndStream
  v1.01.016 and answering as v1.01.026, 51.2 Hz), answered from `conformance/traces`, which
  `runCapture` points it at; on USB it answers the dock protocol from `dock_capture_view`. It is
  the library's (`RecordedDevice`, C ABI 25, `bindings/HOST.md`), and the app keeps one device
  across its connections. It answers what was recorded, about 12 s of stream after a start, and
  keeps what a device keeps: a configuration, calibration or names written to it read back as
  written, its clock runs from when the handshake set it (so its drift is nought), its red LED
  turns on and off in its status, and its link checksum is what the app asked for. The inquiry and
  the stream stay as recorded: a sampling-rate write reads back in the configuration but the rate
  stays 51.2 Hz, and a sensor turned on adds no channel. On USB it keeps no state yet: a
  configuration written is answered, then what was recorded is read back. The list marks it
  `no hardware`, the log says so when it connects and after each write, and so does the Configure
  tab. It has the event markers and records audio: with the markers on it sends the inputs' state,
  then a button press about 1.5 s later and its release. Its card has a session with two event
  files and no audio beside its data files (`DefaultTrial_1790927000`), and one with an event file,
  a WAV and a fingerprint file beside each (`Trial_00`), from `sd_card_companions`.

Recordings, reports, clock drifts, the event markers' CSV and SD card downloads go to
`Shimmer Capture` in Documents.

## Reconnecting automatically

`CAPTURE.md`'s "Reconnecting automatically". When a Bluetooth Classic link, or the recorded sensor's,
drops without Disconnect, the app connects again by itself to the same serial port (or the same
recorded sensor) and puts back what was running. **Reconnect automatically if the link drops**, beside
Disconnect, is on unless turned off, and remembered (the JDK's `Preferences`). A USB link is not
reconnected, and the log says why.

- The tries are timed by the library's `Reconnector` (C ABI 33): 1 s after the drop, then 2, 4, 8
  and every 15 s, each allowed 30 s. A try is the connect the Connect button runs. One that
  overruns, or is cancelled, is disconnected, and so is one that connects after that.
- A banner under the device row says what is happening ("The link dropped. Reconnecting over
  Classic, COM7 (try 2)...", then the next wait after a failed try), with **Cancel**. Disconnect
  reads Cancel for the whole reconnect, and Connect and the device list are held.
- Once back, the status is read and the library's plan (`StreamResumeAction.plan`) says what
  to start: the stream, and the SD log with it only if the status says the log ended with the link.
  A recording that was open was saved when the link dropped, and goes on in a new file.
- If the policy's limits run out (none by default), the banner says "The sensor did not come back.
  Connect again by hand."

Not run on a unit: checked against the recorded sensor only, whose link the tests drop.

## The check

The check `CAPTURE.md` asks for ("Checked with no hardware") drives every command and fails on any
error: 46 steps over Bluetooth against the recorded sensor, then 19 over USB against the recorded
sensor on USB. On the SD card it downloads a session in Consensys' layout, the two event files
beside it left and counted, then, the layout off, a session with its eight files (each data file,
its event file, WAV and fingerprint file), each verified and deleted with their folders.

```
cd bindings/java
./gradlew captureTest                                                  # it, and the app's other tests
./gradlew runCapture -PcaptureArgs="--check recorded recorded-usb"     # it, with no window
./gradlew runCapture -PcaptureArgs="--check COM7 usb:COM5"             # on units: leaves out what changes them
```

On a real unit it leaves out the sampling-rate write, the configuration's and the calibration's
writes, SD logging and the configuration file, the names past their read, the event markers and
audio view past its probes and its two status reads (each only where its probe said yes), the SD
card past its free space and root, the factory test, setting the clock and the red LED. Its files
go to `Shimmer Capture/check`.

## Tests

`./gradlew captureTest` (part of `./gradlew check`) opens no window (`java.awt.headless=true`) and no
port: the channels' panels, row by row as `CAPTURE.md`'s table has them; the figures' arithmetic
(missing samples from gaps in the device's timestamps, reception, delay, Rx /s, Last sample); the
recording's numbers, cells, file name and two header rows; the words and file names (the Bluetooth
module as shown and as logged, the platform that wrote a name record); each command against the
recorded sensor, the Bluetooth module by its label over Bluetooth and over USB; the configuration edited and written (the ExG registers first when
they changed); the ExG card's logic (`ExgCard`) and the held rows (`FormRows`) on the recorded
sensor's configuration taken as an SR47 board's: the modes offered, the gain and resolution up front
and the rest under Advanced, the test signal's banks at gain 1, a bank edited to gain 6, and a bank
that is not hex refused; the calibration, names and SD card views; the event markers and audio view (the
probes, the three settings written as the recorded view writes them, the records listed and those
lost counted from a gap, both statuses, and the raw-audio question: a no writes nothing, and a mode
that keeps no raw audio is not asked about); the configuration image's rules
(`ConfigImage`: the question before a read that replaces unsaved edits, a read's verdict with the
offsets that differ, an image's name, a file of another length refused, and a write's read-back
apart from the bytes and bits the firmware rewrites); the configuration read again from the
recorded sensor over Bluetooth and on USB, the bytes that differ said and the edit taken afresh;
the image saved under its name and loaded in place of the edit, reaching the device only by a
write, and a file of another length refused; a write's read-back verified over Bluetooth, and said
to differ on the recorded sensor on USB;
reconnecting automatically (`AutoReconnect` on a clock
the test moves: the first try after 1 s, the waits of 2, 4, 8 and 15 s and the banner's words for
each, Cancel between tries and during one, a try that overruns its 30 s released and the next made,
a late link closed, giving up at a limit; and the device against the recorded sensor, its link
dropped by the test while it streams and records and the next two tries refused: the recording
saved whole, the third try connected, the stream started again and the recording going on in a new
file, the stream and the SD log started together where the status says the log ended, and neither
Disconnect nor a connect that never finished taken for a drop); the records on the plot, held to `CAPTURE.md`'s two
tables of cases (where each is drawn, and its `unix_ms` and `time_utc`); the CSV's name, names and
rows; an event file, a WAV and a fingerprint file opened, each from the library's conformance
traces, and a refusal that leaves the list as it was; the SD card's files written beside a data
file, left and counted in Consensys' layout and downloaded, verified and deleted without it; and
the check.

## What is where

| Path | What it is |
|---|---|
| `ShimmerCapture` | The Swing window with its Stream tab, `main` and `--check` |
| `DeviceTab`, `ConfigureTab`, `CalibrationTab`, `NamesTab`, `MarkersTab`, `SdCardTab` | The other tabs |
| `Device`, `Figures` | One device: its commands, and what it shows; no Swing |
| `Session` | A protocol on a link (LogAndStream or the dock's): bytes, ticks, and each command waiting for the event that ends it |
| `Link`, `SerialPortLink`, `RecordedSensor` | The links: a serial port (over the shared `SerialLink` in `src/serial`), and a connection to the recorded sensor (the binding's `RecordedDevice`) |
| `NamesCard`, `SdCard`, `Markers` | The names and SD card views' state, and the event markers listed, placed and saved as CSV; no Swing |
| `OpenedFile` | An event file, a WAV or a fingerprint file opened from disk, as the library read it |
| `AutoReconnect` | Reconnecting automatically: the library's `Reconnector` run on a clock, the tries, and the rules and words beside it; no Swing, the same class as the Android app's |
| `ConfigImage` | The configuration image's rules: a read from the device against the app's copy, the image's name, a file that is not one, a write's read-back; no Swing, the same class as the Android app's |
| `ExgCard`, `FormRows` | The ExG card's logic, and the held sensors, held settings and rate rows; no Swing, the same classes as the Android app's |
| `Configure`, `Text`, `ClockDrift`, `ReceptionStats`, `Recording` | Words, numbers, the drift's fit, the figures' arithmetic, the CSV |
| `Panels`, `PlotView`, `PlotBuffer` | The plot |
| `CaptureCheck` | The check |

`Session` is the app's own rather than the binding's `LogAndStreamSession`: the app needs each
command's result before the next, the protocol's answers to its own questions (a name's preview,
where a download goes), and the same for the dock protocol, for which the binding has no session.

## Later

What `CAPTURE.md` asks for that this app does not do yet:

- **BLE,** and so the Bluetooth module's update (over BLE only), with the chosen image's name, size
  and CRC-32 and the refusal that a firmware update would mend. Desktop Java has no Bluetooth LE of
  its own; it needs a third-party library.
- **The multi-slot base** (Base6, Base15) view.
- **The configuration image's hex view,** with the bytes that differ from the sensor's marked.
- **The Reception chart,** and the event log's filters, Save and Copy summary.
- **The firmware's checks over USB:** Write makes them over Bluetooth only, since the binding makes
  them for a LogAndStream link's device.
