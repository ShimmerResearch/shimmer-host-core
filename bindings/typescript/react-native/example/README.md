# Shimmer Capture on React Native

The React Native package's example app is Shimmer Capture (`bindings/CAPTURE.md`), on the package
alone. It connects Shimmers found over BLE (`BlePlxLink`, `scanForShimmers`), several at once, or the
recorded sensor, which answers from the conformance traces, over Bluetooth or over USB. What it
computes and writes is the TypeScript binding's own (`@shimmerresearch/host-core/capture`), as the
web's Capture page's is. Its logic is laid out as the Flutter app's (`bindings/dart/capture/lib/kit`),
so that the two compare.

**What it does,** as `CAPTURE.md` says:
- **Several devices at once** (`CAPTURE.md` asks for one; this app holds several), a row each in the device table, with every figure `CAPTURE.md` names (Rate Hz, Rx /s, Samples, Missing, Reception, PRR, Delay ms, Last sample, Battery, Link lost, Errors, Data rate, Hardware / firmware). A device already connected is only chosen. Start all, Stop all, Disconnect all and Remove ended.
- **Reconnecting automatically** (`CAPTURE.md`, "Reconnecting automatically"): when a BLE link, or the recorded sensor's, drops without being asked to, the same row reconnects by itself, each try the connect the buttons run on the device the app kept, timed by the library (`startAutoReconnect`, C ABI 33). A banner says so, with the try and the next wait, and Cancel; Disconnect reads Cancel meanwhile, and the device's connect button is held. Once back, the status is read and the stream started again as the library plans (`planStreamResume`), and a recording that was open, saved whole when the link dropped, goes on in a new file. The setting, **Reconnect automatically if the link drops**, is on by default and kept in the app's folder (`shimmer-capture-settings.json`). The recorded sensor on USB is not reconnected, nor is the link the Bluetooth module's update drops. The recorded sensor is one device across its connections, and a test drops its link and has its next tries refused (`CaptureModel.dropRecorded`, `refuseRecordedTries`). Not yet run against a unit.
- **The chosen device:** its battery (volts, percent, the charger), its status's nine flags (and its two audio flags, where the firmware records audio), the red LED, whether the firmware has the event markers and records audio (yes, no, or not asked yet), the MAC address, the Bluetooth module's version, its clock against this host's, its last factory test, and the clock drift.
- **The commands:** start and stop; record to CSV; read battery and status; the sampling rate; the data-rate test (5, 10 or 30 s, with the steady rate from 1 s in); the factory test's four suites, its report with PASS, FAIL and WARNING picked out, copied or saved; read and set the clock; the clock drift (every 1, 10, 30 or 60 s, a new fit when this host's clock steps, saved as CSV); the red LED; the Bluetooth module; start and stop SD logging; the SD configuration file.
- **The plot:** the chosen device's channels in `CAPTURE.md`'s panels, over 5, 10 or 30 s, calibrated or raw, and Clear. Then the Reception chart: a point a second for each device, for up to ten minutes (the samples received, the reception and the worst delay).
- **Configure:** every sensor and setting the library lists, under the Java driver's labels made plain, with what each change also changed, the configuration's problems and the bytes it changes. A sensor the board does not carry is shown greyed with the library's reason (`sensorUnavailable`), and a setting the library holds back (the event channel's, audio's, the TCXO) with why (`settingGate`); each enabled sensor's own rate against the sampling rate (`rateRows`). On a board with ExG (`exgModes` not empty) the **ExG card** (`CAPTURE.md`, "The ExG card") stands for the ExG sensors and settings: Off and each of the board's modes, one at a time by the library's rules (custom shown only while the chips hold it), what the chips hold, the gain and resolution, and under Advanced the rest of the ExG settings and the two chips' register banks (configuration bytes 10-19 and 20-29) as editable hex. A bank edit sets the registers in the edit itself (`setExgRegisters`); hex that is not 10 bytes is refused, saying so, and changes nothing. The settings list leaves the ExG settings to the card. Write makes the firmware's own checks on the edit first (how many bytes they changed is shown), asks before an Audio Recording that keeps raw audio (unless the device's own keeps it already) and writes nothing on a no, then writes the ExG registers if they changed, then the configuration. Revert takes it afresh.
- **Read from device** (Configure): the configuration read again from the sensor on request (the library's `readConfiguration`, C ABI 34; over USB the dock's own read), the app's copy replaced and the edit taken again from it, with a line saying which bytes differ from what the app held (`configurationReadVerdict`). Where the edit has unsaved changes it asks first, and reads nothing on a no. It needs the device READY. Not yet run against a unit.
- **The configuration image** (Configure): the edit's bytes as it stands. **Save .bin** writes them to the app's folder under the name every app gives an image (`configurationImageName`); **Load .bin** takes a file you choose in the edit's place, to be edited and written like any other, and refuses one of another length than this sensor's configuration (`configurationImageProblem`); nothing reaches the sensor until Write. After a write that completed, what read back is compared with what was written, apart from the bytes the firmware rewrites (`readBackVerdict`), and the result shown and logged. Show the bytes lists the image as hex (`hexRows`), a byte that differs from the sensor's own in bold, and one the last Read from device found different underlined. Not yet run against a unit.
- **Event markers and audio:** the two probes, asked once as the device connects over Bluetooth; the event markers turned on and off, each record listed as it arrives (the newest first, the last 200: its sequence number, its time on the device's clock, and what it is), with the records the link lost and Clear; each press, TTL edge and loss of edges drawn on the plot while the device streams (a dashed line in its input's colour, labelled where it does not sit on the label before; the last 500, emptied by the plot's Clear); the list saved as CSV (every record since it was cleared, as `CAPTURE.md` names it, in the app's folder); an event file, a WAV or a fingerprint file opened from the phone (by its extension) and its header shown, an event file's records in place of the list until a live record arrives; the event status and the audio status read. Each command only where its probe said yes. The settings are in Configure.
- **Calibration:** each inertial sensor at each range (the range in use marked, and chosen first), the device's own or the defaults, edited and written. Put the defaults in, and Revert. The library's calibration warning (`calibrationWarnings`: a Shimmer3 still on the pre-2025 low-noise accelerometer default) is shown there, and logged once per connection.
- **The SD card:** a Shimmer3R's card over Bluetooth, its folders, the files ticked downloaded (the Consensys backup layout unless turned off), with progress, Abort and Resume. Where the device has the event markers or records audio, the folders of the files written beside each data file (`events/`, `audio/`) are listed first: without the layout, each data file is followed by its event file, WAV and fingerprint file; with it, they stay on the card, and the view says how many. Each file is verified (a file written beside a data file by its kind's parser), and the verified files are deleted from the card, with their empty folders under `data/`, `events/` and `audio/`, after a confirmation.
- **The names:** read, each name previewed as the device will make it or why it would not take it, written and read back, the stock names restored, and the reboot on disconnect armed. Once read, the view says which platform wrote the record (`Written by: Shimmer3R`).
- **The Bluetooth module:** shown by the library's label (`IF820 v1.4.18.18`). Its update takes an image you choose (nothing is bundled), shown with its size and CRC-32, after a confirmation, with progress and Cancel; where a firmware update would allow it, the reason it is held says so.
- **USB, the recorded sensor only:** the dock protocol's commands (the battery, the clock, the configuration, the names, the factory test, the Bluetooth module). What the dock protocol cannot do is greyed out, saying why.
- **The files:** the recording is written as it records, a few times a second, and closed when it stops, when the stream stops and when the link drops. The files go in `Shimmer Capture/`: on iOS in the app's Documents, which the Files app shows; on Android in the app's folder on external storage. Each can be shared from where it is made.
- **The event log:** filtered to errors, or to warnings and errors. It can be saved or copied, and Copy summary puts the devices' figures, the platform and the library's version on the clipboard.

**What it does not do, of `CAPTURE.md`:**
- **Bluetooth Classic:** iOS has none, and Android's needs a native module of its own (`../../REACT_NATIVE.md`, the open questions).
- **USB to a real device:** React Native has no serial port. iOS has none for a Shimmer, and Android needs a USB serial driver, as the Android app does.
- **A multi-slot dock (Base6, Base15):** the base view is to come. The binding has `SmartDockProtocol` (C ABI 18), and the test mode replays the smart dock traces.
- **Link options:** the connection priority and the PHY on Android. The Link figure shows the transport and the MTU.
- **Read from sensor** (Calibration): the calibrations are those the handshake read, taken afresh after a write; Revert goes back to them, not to the device.
- **The ExG card on a real ExG board:** its logic is tested on a configuration taken as an SR47 board's (`../test/exgCard.test.ts`), never on a unit.

**The test mode** opens as `hostcore://test`. It runs on the native core what the TypeScript binding's Node tests run on the WebAssembly one: every conformance trace and Verisense vector file, and the shared tests. Then it runs the native module's checks. Then it runs this app's check (`src/capture/check.ts`) through the same model and devices the screen drives, as `CAPTURE.md` asks:
- **Over Bluetooth:** connect and handshake, battery and status, a device already connected only chosen, and a stream recorded to CSV and checked (its names, units and rows). Then the plot's ring and the Reception chart. Then the event markers and audio view, as the recorded sensor holds it: both probes yes; Button Mode, Record TTL Input and Audio Recording set, the firmware's checks changing nothing, written and read back; a write that keeps raw audio asked about, declined, and nothing written; the markers on, the inputs' state and a press and its release listed, none lost, and none drawn on the plot (it is not streaming); both statuses read; the markers off; the list saved as CSV; a WAV, a fingerprint file, a file the library refuses and an event file opened. Then the sampling rate, the configuration edited and written, and a calibration written. Then SD logging and the SD configuration file, the names (read, the Acme names previewed and written, the reboot armed, the stock restored), and the SD card (down to a session, both files downloaded under `<stamp>/<MAC>/` and verified, the session's 2 event files left on the card, then deleted with their folders; then, with the backup layout off, another session's two files each with its event file, WAV and fingerprint file, eight verified at their paths on the card, deleted in that order with their folders under `data/`, `events/` and `audio/`). Then the data-rate test, the factory test's chips suite and its report saved, the Bluetooth module and the MAC, the clock read and set, the red LED twice, and the clock drift over 3 samples, saved. Last, the module's update with a 1300-byte image (the session ends as the module restarts), and connect again.
- **Over USB:** connect (the MAC, the rate from the configuration), and what the dock protocol cannot do greyed out, saying why (the event markers and audio among it). Then the battery, the clock read and set, the Bluetooth module, the configuration written, the names read, written and restored, the chips suite and its report, and the clock drift.
- **Reconnecting automatically:** the recorded sensor's link dropped while it streams; the same row back by itself, and the stream started again.
- **Two devices at once:** the recorded sensor over Bluetooth beside the one on USB, with Start all, Stop all, Disconnect all and Remove ended.

The test mode shows the result and logs it a line at a time, each starting `SHIMMER-REPLAY` (each Capture step by name). `scripts/replay-android.sh` and `replay-ios.sh` read those lines. The same check runs in Node too, on the WebAssembly core, with the app's files in memory (the package's `npm test`, `../test/`).

**The HIL mode** opens as `hostcore://hil?unit=Shimmer3R-2F31`. It runs the HIL suite's items
(`hil/README.md`) on a real Shimmer3 or Shimmer3R over BLE, through the TypeScript binding's
`ShimmerSession` over `BlePlxLink`, with the Python HIL's ids, definitions and limits (its checks are
ported in `src/hil/checks.ts`). It finds the unit by the start of its BLE name, rests 8 s between
links, logs each step as a `SHIMMER-HIL-LOG` line and the report as one `SHIMMER-HIL` line in the
Python HIL's format. Nothing in it runs unless the app is opened with that link.

```
npm run hil:android -- --unit Shimmer3R-2F31                    # the quick items: about 4 minutes, writes nothing
npm run hil:android -- --unit Shimmer3-3E36 --accel-tolerance 1.5 --items stream.rest
npm run hil:android -- --unit Shimmer3R-2F31 --write --long     # the opt-ins as well
```

`scripts/hil-android.mjs` opens the app, already installed on the one phone adb has (build and
install it as for `npm run replay:android`, which leaves the release build installed), with that
link; prints the app's progress; and writes the report, with this checkout's commit, to
`hil/out/<time>-react-native/report.json`. It exits 1 if an item failed, 2 if no report came. The
first run asks for Bluetooth on the phone: allow it there. The unit lies still, connected to nothing
else (close the other HILs and Consensys).

| Item | Runs | As in the Python suite |
|---|---|---|
| `smoke.quick` | always | One link: identity, battery, a 5 s stream, stop, another 5 s stream, disconnect; 20 % loss, 2 s silence |
| `stream.rest` | always | 20 s at the unit's own configuration: loss and rate by its timestamps, repeats, silence, accel at rest |
| `stream.in_stream` | always | The battery and the status read halfway through a 10 s stream |
| `link.data_rate` | always | The firmware's data-rate test, 5 s: complete, nothing missing or dropped |
| `link.reconnect_loop` | always | Connect, stream 5 s and close, five times |
| `config.sampling_rate` | `--write` | Each of 51.2, 256 and 512 Hz written, the link closed, verified on a fresh link; the unit's own rate restored the same way |
| `stream.rollover` | `--long` | 10 minutes, past the wrap of the unit's 3-byte timestamp; the library's unwrap checked |

Reported `not_covered`, saying why: `classic.idle_start` (no Bluetooth Classic link here),
`stream.in_stream_overlap` and `link.start_on_connected` (not yet ported), `soak.config_sessions`
(the Python suite's opt-in soak), and the opt-ins when not asked for. A unit not found in 30 s of
scanning makes every item `not_covered`. The launch link's parsing, the checks, the report and the
script's parsing are tested offline (`../test/hil.test.ts`), and `smoke.quick` runs there on the
recorded sensor.

Later: the HIL on iOS from a script (the link opens the mode there too, by hand); a unit that stops
answering found and blamed as the Python suite does; the rig file's per-unit keys (the data-rate
baseline, known issues); several units in one run; the items not yet ported.

**Running it on a Mac:** there is no macOS target. On Apple silicon, the iOS app runs as "Designed for iPad", with the Mac's Bluetooth: choose **My Mac (Designed for iPad)** as Xcode's destination, with a signing team. The iOS Simulator has no Bluetooth, so the scan there says BluetoothLE is unsupported. On a Mac the package's `BlePlxLink` has a Shimmer3R's first stream wait for the link's quiet spell (`onMac()`, `bindings/HOST.md`), and the HIL mode logs which it found. A link reaches the app on a Mac once it is open, not at launch: run it from Xcode, then `open -b shimmerresearch.hostcorereactnative.example "hostcore://hil?unit=Shimmer3R-2F31"`. A build made with `xcodebuild` alone does not launch on a Mac; Xcode's Run installs it.

How to build and run it: `../README.md`.
