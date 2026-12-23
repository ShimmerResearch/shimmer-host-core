# Shimmer Capture (C#)

Shimmer Capture on the C# binding, on Avalonia: what `bindings/CAPTURE.md` says every binding's
Capture app does, for Windows, macOS and Linux. It connects Shimmer3 and Shimmer3R units over BLE on
Windows (Windows' own Bluetooth stack: Scan BLE), and over Bluetooth Classic (the serial port the
operating system makes for a paired device), several at once, or the recorded sensor with no hardware. It shows each device's figures, streams and plots, records
to CSV, starts and stops logging to the SD card, reads the battery and the status, writes the sampling
rate, edits and writes the whole configuration (Configure...: Write makes the firmware's own checks
on the edit first, and asks before writing an Audio Recording that keeps raw audio, which records
speech; on an ExG board the ExG card, as `bindings/CAPTURE.md` gives it: Off and each mode, what the
chips hold, the gain and resolution, and under Advanced the rest of the ExG settings and the two
chips' register banks as editable hex; the sensors the board lacks and the settings the library
holds back, greyed with its reasons; each enabled sensor's rate against the sampling rate), shows and
writes each sensor's calibration (Calibration..., with the library's warning of a pre-2025 default
calibration, which is also logged once per connection), asks once at READY whether the firmware has the event markers and
records audio, turns the event markers on and off, lists each button and TTL record as it arrives
and draws each edge on the plot, saves the list as CSV, opens an event file, a WAV or a fingerprint
file from this computer and reads the event channel's and the audio recorder's status (Event markers
and audio...), reads
and sets the device's clock, toggles the red LED, reads the
Bluetooth module's version and shows it by the library's label for it (`IF820 v1.4.18.18`, or
`not reported`; the log's line has the module's own text after the label, in brackets), reads and
writes the device's names (Names...: once the record is read, valid or not, `Written by:` gives the
platform that wrote it, `Shimmer3`, `Shimmer3R`, `Shimmer4 SDK` or `unknown`) and arms its reboot on
disconnect, browses a Shimmer3R's SD card and downloads its files (SD card...: verified, in the layout
Consensys imports, then deleted from the card if asked; without that layout, each data file with the
event file, WAV and fingerprint file written beside it), runs the data-rate test, the factory
self-test (whose report it shows, copies and saves) and a clock-drift measurement, and updates the
Bluetooth module (Module...: the image chosen is shown by its name, its size and its CRC-32, as
`if820.bin, 1.3 KB, CRC-32 5d8caf24`, to check against the CRC its source gives; those bytes are
what the update sends; where the library says the module may not be updated and a firmware update
would allow it, the reason ends `: update the firmware first`). The protocol, the decoding and the calibration are the library's; the
host is the binding's `ShimmerSession`.

## Running it

Build the core first, at the repository's root (`cargo build --release`); the app finds it there. On
Windows the app is built with Windows' Bluetooth stack, for BLE; elsewhere without it.

```bash
dotnet run --project bindings/csharp/examples/Capture/ShimmerCapture
```

Recordings, reports and downloads go to `Shimmer Capture` in Documents (Change... picks another
folder). The recorded sensor is always in the list: a real Shimmer3R's side of a session, answered from
the conformance traces, which the build copies beside the app from `conformance/traces`, answering as
LogAndStream v1.01.026: the event markers and audio view's trace (`events_and_audio_view`) is the
first it answers from, then the binding's list (`RecordedSensor.CaptureTraces`). It is the library's
recorded sensor (C ABI 25, the binding's `RecordedDevice`), which the app keeps as one device across
its connections (a `RecordedSensor` link each). It answers what was recorded, and keeps what a device
keeps: a configuration, a calibration or the names written read back as written; its clock runs from
when the handshake set it, so its drift is nought; its red LED turns on and off with the toggle, in its
status; and the link's checksum is what the app asked for. The inquiry and the stream stay as
recorded, so a sampling-rate write reads back in the configuration but the rate stays 51.2 Hz. Its
module update channel answers as a healthy IF820, and its restart drops the link: connect again.
Double-click a device to connect it.

## The check

The check `bindings/CAPTURE.md` asks for drives every command and fails on any error. Against the
recorded sensor:

```bash
cd bindings/csharp && dotnet test examples/Capture/ShimmerCapture.Tests
```

The app runs it too, without a window, on the recorded sensor or on real units over Bluetooth Classic,
where it leaves out what changes the unit (the sampling-rate write, the configuration's and
calibration's writes, SD logging, the names past their read, the event markers and audio view past its
probes and its two status reads, the SD card past its free space and root,
the factory test, setting the clock and the red LED). A device is `recorded`, a serial port, or on
Windows a BLE address. Its files go to `Shimmer Capture/check`:

```bash
dotnet run --project bindings/csharp/examples/Capture/ShimmerCapture -- --check recorded /dev/cu.Shimmer3R-2F31-BT
```

`ShimmerCapture.UiTests` renders the window headless (Avalonia.Headless, drawn with Skia), drives it
against the recorded sensor, and saves each view as a picture in its output's `Views/`.

## Reconnecting automatically

When a link drops without the user asking, the app connects to the same sensor again by itself and
puts back what was running, as `bindings/CAPTURE.md` says ("Reconnecting automatically"). The setting
is the box under the device list, **Reconnect automatically if the link drops**, on by default and
remembered (a file in the user's application data).

- **The policy is the library's** (the binding's `Reconnector`, C ABI 33): the first try 1 s after the
  drop, then 2, 4, 8 and every 15 s, each allowed 30 s, until the sensor is back or the user cancels.
  `AutoReconnect` (`ShimmerCapture.Core/Reconnect.cs`) runs it over timers.
- **A try is the connect the buttons run,** on the BLE address or the serial port the device was
  found by: a new device in the same row. A try that overruns is released by closing its link.
- **A banner on the chosen device** says the link dropped, which try is running and the wait after a
  failed one, with Cancel. Disconnect reads Cancel for the whole reconnect, Connect is held, and the
  device's state reads `reconnecting`. Cancel ends it for good.
- **What comes back** is the library's plan (`StreamResume.Plan`) from the status read
  once the handshake is done: a stream is started again, and the SD log too only if its status says
  it ended with the link (the log is started first, then the stream, as two commands: the binding's
  session has no single start for both). A recording that was open is saved whole when the link
  drops and goes on in a new file once the stream is back.
- **Not reconnected:** a disconnect the user asked for, a connect that never finished, and the link
  the Bluetooth module's update drops. The app has no USB link yet; when it has, a cable is not
  reconnected either (`Reconnecting.Reconnects`).
- **The recorded sensor reconnects too.** A test drops its link (`CaptureModel.DropRecorded`) and has
  its next tries refused (`RefuseRecorded`).
- A view open on the device (Configure..., SD card...) is over the session that ended: open it again
  on the device that came back.

It has run against the recorded sensor only, never on a unit: whether closing a BLE link ends a
connect that is still pending on Windows is not checked.

## Read from device, and the configuration image

In Configure..., beside Revert and Write (`bindings/CAPTURE.md`, the configuration):

- **Read from device** reads the configuration again from the sensor (the library's
  `ReadConfiguration`), which replaces the app's copy, takes the edit from it, and says which bytes
  differ from the copy held before: "1 byte differs from what the app held (at 10)". With an edit
  not written it asks first, and reads nothing on a no.
- **Save .bin...** saves the edit's bytes as they stand, as `Shimmer3R_2F31_config_20261103_142501.bin`.
- **Load .bin...** takes a file in place of the edit. A file of another length than the sensor's
  configuration is refused, saying so. Nothing reaches the sensor until Write.
- **After a write** the configuration read back is compared with what was written, apart from the
  bytes the firmware rewrites, which the library lists (`ConfigRewrittenRanges`: the MAC address and
  the configuration-file flag's bit): "Verified: ...", or how many bytes read back differently and
  where the first is.

There is no hex view of the image yet. The rules are `Configure.ReadVerdict`, `UnsavedQuestion`,
`ImageProblem` and `ReadBackVerdict`, and `Files.ConfigurationImageName`, in `Files.cs`.

## What is where

| Path | What it is |
|---|---|
| `ShimmerCapture.Core` | The devices, figures, files and the check, with no UI: `CaptureModel`, `Device` (over the binding's `ShimmerSession`), `Figures.cs`, `Files.cs` (the CSV, the file names, the configuration's words, and the verdicts of a read from the device and of a write's read-back), `Exg.cs` (the ExG card's modes, settings and register banks), `Reconnect.cs` (the automatic reconnect: its rules and words, and the run over the library's policy), `PlotAndClock.cs`, `Cards.cs` (the SD card, the names, the event markers, a file opened from this host, the module's image once chosen), `CaptureCheck`. The words for the Bluetooth module's label, the platform that wrote a name record, a module image and a module's refusal are `Text`'s, in `Figures.cs` |
| `ShimmerCapture` | The Avalonia app, its windows built in code: `MainWindow` (the devices, the table, the chosen device's commands, the plot, the Reception chart, the log), `Dialogs.cs`, `Charts.cs`; and `--check` |
| `ShimmerCapture.Tests` | The check against the recorded sensor; the figures, files and panels as the spec defines them |
| `ShimmerCapture.UiTests` | The window, headless, against the recorded sensor |

## Not here yet

- BLE on macOS and Linux: the binding's BLE link has a Windows stack only. On a Mac use the Swift
  Capture app for BLE; Bluetooth Classic to Shimmers on macOS has not been reliable.
- Run on a real unit over BLE: the Windows build compiles, and its link is tested against a stand-in
  for a Shimmer's GATT server, but has not yet met a unit.
- Link options: the connection interval is asked short on Windows 11 and shown; there is no choice of
  it in the window.
- A multi-slot dock (a Base6 or a Base15): the binding has `SmartDockProtocol` (C ABI 18), but the app
  has no base view yet.
