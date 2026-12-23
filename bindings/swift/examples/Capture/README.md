# Shimmer Capture (Swift)

Shimmer Capture on the Swift binding, for macOS 13 and iOS 16 on: what `bindings/CAPTURE.md` says
every binding's Capture app does, in SwiftUI. It connects Shimmer3 and Shimmer3R units over BLE
(CoreBluetooth), several at once, and on macOS over Bluetooth Classic through the serial ports of
paired devices, or a recorded sensor with no hardware. It shows each device's figures, streams and
plots, records to CSV, starts and stops logging to the SD card, reads the battery and the status,
writes the sampling rate, edits and writes the whole configuration (Configure...: every sensor and
setting the library lists; on a board with ExG the ExG card in place of the ExG sensors and settings:
Off and the board's modes, what the chips hold, the gain and resolution, and under Advanced the rest
of the ExG settings and the two chips' register banks as editable hex; the sensors the board lacks
and the settings the library holds back, each with the library's reason; each enabled sensor's rate
against the stream's; Write makes the firmware's own checks on the edit first, and asks before
writing an Audio Recording setting that keeps raw audio, which records speech), shows and writes
each sensor's calibration (Calibration..., with the library's calibration warning where it has
one), asks each device at READY whether its firmware has the
event markers and records audio, turns the event markers on and off and lists each button and TTL
record as it arrives, draws each button and TTL edge on the plot while it streams, saves the list
as CSV, opens an event file, a WAV or a fingerprint file from disk and shows what the library read
of it, and reads the event channel's and the audio recorder's status (Events and audio...), reads
and sets the device's clock, toggles the red LED, reads the Bluetooth module's version and shows it
by the library's label for it (`IF820 v1.4.18.18`; the log's line has the module's own text in
brackets after it), reads and writes
the device's names (Names...: each previewed as the device will show it, with `Written by:` and the
platform that wrote the record read) and arms its reboot on
disconnect, browses a
Shimmer3R's SD card and downloads its files (SD card...: verified, in the layout Consensys imports,
then deleted from the card if asked; without that layout each data file brings its event file, WAV
and fingerprint file, and with it they stay on the card and the view says how many), and runs the data-rate (throughput) test, the factory self-test (whose report it shows, copies and saves) and a
clock-drift measurement. The protocol, the decoding and the calibration are the library's.

## Running it

Build the binding's XCFramework first (`bindings/swift/build-xcframework.sh`), then:

```
bindings/swift/examples/Capture/build-app.sh                  # macOS: builds ShimmerCapture.app and opens it
open bindings/swift/examples/Capture/ShimmerCapture.xcodeproj  # iOS and macOS, from Xcode
```

**macOS from the script.** It wraps the build in an app with `Info.plist`, so that macOS asks once
whether Shimmer Capture may use Bluetooth, and starts it with `open`: run from a terminal or a tool,
a program is judged by the app that started it, and macOS ends it if that app does not say why it
uses Bluetooth. The signature names the app by its identifier alone, so the answer holds across
rebuilds.

**iOS from Xcode.** `ShimmerCapture.xcodeproj` has one target for iPhone, iPad and Mac, built from
the same app file and this package's `CaptureUI`. Choose your team under Signing & Capabilities to
run it on a device. The iOS platform has to be installed in Xcode (Settings > Components). iOS has no
Bluetooth Classic. Recordings go to the app's Documents folder, which the Files app shows.

Recordings go to `Shimmer Capture` in Documents. A **recorded sensor** is always in the list: a real
Shimmer3R's side of a session, answered from the conformance traces (`Sources/CaptureKit/Traces`,
copies a test keeps equal to `conformance/traces`), answering as LogAndStream v1.01.026, the first
release with the event markers and audio recording. It is the core's recorded sensor (C ABI 25,
`bindings/HOST.md`), the package's `RecordedSensor`, which CaptureKit's `RecordedSensor` is a link
over: it answers as every binding's does, and keeps what a replay cannot give, so a configuration
written reads back as written, the clock runs from when the handshake set it, the red LED shows in
the status, and each connection starts with no link checksum. Each connection from the device list
is a new one, as the recordings left it. **Module...**
updates a Shimmer3R's Bluetooth module with an image you choose (over BLE, on v1.01.022 or later);
once chosen, the image is named with its size and its CRC-32 (`if820.bin, 1.3 KB, CRC-32 5d8caf24`),
and where a firmware update would allow the update, the reason it is held ends
`: update the firmware first`;
the recorded sensor takes any image as a healthy module would, and restarts after it. The package's
recorded sensor and this link over it were written on Windows and have not yet been compiled or run.

## The check

The check `bindings/CAPTURE.md` asks for drives every command and fails on any error. CI runs it
against the recorded sensor:

```
cd bindings/swift/examples/Capture && swift test
```

The app runs it on real units with `--check`, opening no window, and leaves out what changes the
unit: the sampling-rate write, the configuration's and calibration's writes, SD logging, the names
past their read, the event markers and audio view past its probes and its two status reads, the SD
card past its free space and root, the factory test (which writes a file to its SD card), setting the
clock and the red LED:

```
bindings/swift/examples/Capture/build-app.sh --check recorded Shimmer3R-86F8-BLE Shimmer3-3E36
```

## What is where

| Path | What it is |
|---|---|
| `Sources/CaptureKit` | The devices, links, figures, files and the check, with no UI: `CaptureModel`, `DeviceSession`, `Links.swift` (BLE, Classic), `RecordedSensor.swift` (the link over the package's recorded sensor), `Figures.swift`, `Recording.swift`, `Plot.swift`, `EventsCard.swift` (the event markers and audio view), `ExgCard.swift` (the configuration editor's ExG card, held sensors and settings, and rate rows), `NamesCard.swift` (the names, and the platform that wrote the record), `ModuleCard.swift` (the Bluetooth module's label, a module image chosen and why the module may not be updated, in the app's words), `CaptureCheck.swift` |
| `Sources/CaptureUI` | The SwiftUI window: the devices, the chosen device and its commands (chosen in the list or by its row), the device table, the plot, the Reception chart and the log |
| `App` | The app: the window, or `--check` |
| `Tests/CaptureKitTests` | The check against the recorded sensor; the event markers and audio view, the files it opens, the SD card's companion files with the layout on and off, the editor's Write, the Bluetooth module's label, the platform that wrote the name record, and the ExG card with the recorded sensor's configuration taken as an SR47 board's, against it; the figures, files, panels and event markers (where each is drawn, its CSV) as the spec defines them |
| `ShimmerCapture.xcodeproj` | The app for iOS and macOS, from Xcode |

## Not here yet

- Link options: CoreBluetooth gives an app neither the connection interval nor the PHY, to set or
  to read, so the Link figure shows the transport and the MTU only.
- USB: the spec's USB connection (a Shimmer3R's USB-C port, or a dock's, over the dock protocol) is
  in the TypeScript and Python apps, not yet here. The binding has `DockProtocol`; the serial ports
  on macOS, a dock session in CaptureKit and the recorded sensor on USB are to come. iOS has none.
- A base: the spec's base view (a Base6's or a Base15's slots, each slot's Shimmer as a docked
  device) is in the TypeScript app, not yet here; it comes with the USB connection. The binding has
  `SmartDockProtocol`.
- The ExG card, the held sensors and settings, the rate rows and the calibration warning were
  written on Windows and have not yet been compiled or run; the card has never been used on a real
  ExG board. The same holds for the Bluetooth module's label, the Names card's `Written by:`, the
  module image's line with its CRC-32 and the refusal that ends `: update the firmware first`:
  written on Windows, not yet compiled or run.
