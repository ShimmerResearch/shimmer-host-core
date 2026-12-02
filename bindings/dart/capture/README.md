# Shimmer Capture (Flutter)

Shimmer Capture on the Dart binding: what `bindings/CAPTURE.md` says every binding's Capture app
does, in Flutter, for macOS, Windows, Linux, iOS and Android. It connects Shimmer3 and Shimmer3R
units over BLE (`../ble`, over universal_ble), several at once, or a recorded sensor with no
hardware. The protocol, the decoding and the calibration are the library's, through
`ShimmerSession`.

It shows each device's figures and the chosen device's battery, status (with its two audio flags
where the firmware records audio), whether its firmware has the event markers and audio recording,
MAC, Bluetooth module, clock, factory test and clock drift. It also does the following:

- streams, plots and records to CSV;
- reads the battery and the status;
- writes the sampling rate;
- edits and writes the whole configuration (Configure...), with the firmware's own checks made on
  it first, and asks before writing an Audio Recording that keeps raw audio, which records speech.
  On a board with ExG the ExG card stands in for the ExG sensors and settings: Off and the board's
  modes, what the chips hold, the gain and resolution, and under Advanced the rest of the ExG
  settings and the two chips' register banks as editable hex. The sensors the board lacks and the
  settings the library holds back are shown greyed with the library's reason, and each enabled
  sensor's rate against the stream's;
- shows and writes each sensor's calibration (Calibration...), with the library's calibration
  warning where it has one;
- reads and writes the device's names (Names...) and arms its reboot on disconnect;
- turns a Shimmer3R's event markers on and off and lists them as they arrive, with the records the
  link lost, draws each button and TTL edge on the plot while it streams, saves the list as CSV,
  opens an event file, a WAV or a fingerprint file from disk and shows what the library read of it,
  and reads the event channel's and the audio recorder's status (Event markers and audio...), on
  firmware that has them, as the probes at READY found;
- browses a Shimmer3R's SD card over Bluetooth and downloads its files (SD card...), verified and in
  the layout Consensys imports, then deletes them from the card if asked; without that layout each
  data file brings its event file, WAV and fingerprint file, and with it they stay on the card and
  the view says how many;
- starts and stops SD logging, and updates the SD configuration file;
- reads and sets the clock, and toggles the red LED;
- runs the data-rate test, the factory self-test and a clock-drift measurement;
- updates a Shimmer3R's Bluetooth module with an image you choose (Bluetooth module update...).

## Running it

Flutter 3.38 or later, and rustup (the build hook compiles the core with cargo; see
`bindings/dart/README.md`, which also lists the Rust targets for iOS and Android):

```
cd bindings/dart/capture
flutter run -d macos          # or windows, linux, an iPhone, an Android phone
flutter build macos           # build/macos/Build/Products/Release/Shimmer Capture.app
```

macOS asks once whether Shimmer Capture may use Bluetooth. The macOS app is not sandboxed, so that
recordings go to `Shimmer Capture` in your Documents folder, as the Swift app's do. On iOS they go
to the app's Documents folder, which the Files app shows.

A **recorded sensor** is always in the list. It is a real Shimmer3R's side of a session, answered
from the conformance traces CAPTURE.md names, and answers as LogAndStream v1.01.026. It is the
core's recorded sensor (C ABI 25, the binding's `TraceSensor`), so it answers as every binding's
does, and keeps what a replay cannot give: a configuration written reads back as written, the clock
runs from when the handshake set it, and the red LED shows in the status. Each connection is a new
one, as the recordings left it. Its traces are copies in `assets/traces`, which a test keeps equal to
`conformance/traces`. The C ABI 25 binding it runs on was written on Windows and has not yet been
compiled or run.

## The check

The check CAPTURE.md asks for drives every command against the recorded sensor and fails on any
error. CI runs it:

```
cd bindings/dart/capture && flutter test
```

`test/check_test.dart` is the check (`lib/kit/check.dart`). `test/exg_card_test.dart` checks the
configuration editor's ExG card with no window, on the recorded sensor's configuration taken as an
SR47 board's: the modes it offers, the settings up front and under Advanced, the register banks as
hex and edited by hand, and a bank that is not hex refused. `test/markers_test.dart` checks the
event markers and audio view with no window: the list and its count of records lost, where each
marker is drawn on the plot, the CSV, each kind of file opened, the view as the recorded sensor
holds it, and the question before raw audio. `test/sd_card_test.dart` checks the SD card's companion
files against the recorded sensor, with Consensys backup layout on and off. `test/ui_test.dart`
drives the window itself: it connects, streams, records, and opens each view, failing on any layout
error. Set
`SHIMMER_CAPTURE_SHOTS` to a folder to save a screenshot of each step there.

## What is where

| Path | What it is |
|---|---|
| `lib/kit` | The devices, figures, files and the check, with no UI: `CaptureModel`, `Device` (one device over a `ShimmerSession`), `SdCard`, `NamesCard`, `figures.dart`, `markers.dart` (the event markers), `exg_card.dart` (the configuration editor's ExG card, held sensors and settings, and rate rows), `recording.dart`, `plot.dart`, `clock.dart`, `check.dart` |
| `lib/ui` | The window: the devices, the device table, the chosen device and its commands, the plot, the Reception chart and the log (`home.dart`, `device_panel.dart`, `charts.dart`, `log_view.dart`), and the views (`views/`) |
| `assets/traces` | The recorded sensor's traces |
| `test` | The check, the traces' copies, the event markers, the SD card's companion files, the ExG card, and the window |

## Not here yet

- **Physical BLE HIL.** `smoke.quick` and `link.reconnect_loop`, as `hil/SPEC.md` defines them for
  every runner, are available through `lib/hil.dart`. From this directory, run
  `flutter run -d macos -t lib/hil.dart --dart-define=HIL_UNIT=2F31` (or `BE69`). The smoke reads
  the battery and streams 5 s twice on one link; the loop streams for 5 s on five fresh links, with
  8 s between links. Reports go to `../../../hil/out/<time>-dart/report.json`.
- **Bluetooth Classic.** CAPTURE.md asks for the serial port of a paired device where the platform
  has one (Windows, macOS, Linux, Android). This app connects over BLE only for now.
- **USB and the bases.** The USB connection (a Shimmer3R's USB-C port, or a dock's) and the base
  view (a Base6's or a Base15's slots) are in the TypeScript app; they come here with the dock in
  this binding.
- **Link options.** The Link figure shows the transport and the MTU, but not the connection
  interval or the PHY.
- **The ExG card not yet run.** The ExG card, the held sensors and settings, the rate rows and the
  calibration warning were written on Windows and have not yet been analysed, compiled or run; the
  card has never been used on a real ExG board.
- **Checked by hand on macOS only.** The app has been run by hand only as a macOS app. It builds
  for the other platforms Flutter targets, but none of them has been checked.
