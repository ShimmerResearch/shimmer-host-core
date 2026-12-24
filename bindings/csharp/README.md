# The C# binding

The Shimmer LogAndStream protocol and device model, the dock protocol, a multi-slot dock's own
protocol, SD data files and sessions, the files written beside a data file (the event file and the
audio files), the factory test's report and the Shimmer3R's Bluetooth
module update, a Verisense's session, firmware update, calibration blob, factory test report and
a host's utilities around it, and the policy for reconnecting after a lost link, from the
shimmer-host-core core through its C ABI (`include/shimmer_host_core.h`, ABI 34), by
P/Invoke. It is the way for .NET hosts, such as Consensys's C# tooling,
`Shimmer-C-API`'s users, and the LabVIEW wrapper that is moving onto the C# API, to move off
`Shimmer-C-API`'s own parser and onto the one core every binding shares.

| | |
|---|---|
| Package | `ShimmerResearch.HostCore` (`src/`): a namespace per product family, below |
| Targets | `netstandard2.0` (.NET Framework 4.6.1 on, Xamarin) and `net8.0`; a Unity package of it is in [`unity/`](unity/README.md), not yet run in Unity |
| Tests | `tests/`, xUnit on .NET 8 or later: every conformance trace, the Verisense utilities' vectors, and the API |

## Namespaces

One assembly, with a namespace for each product family. What more than one family uses is in
`ShimmerResearch.HostCore` itself. Each family's folder in `src/ShimmerResearch.HostCore/` has its
namespace's name.

| Product | Family | `using` |
|---|---|---|
| Shimmer3 and Shimmer3R, and their single docks | LogAndStream | `ShimmerResearch.HostCore.LogAndStream` |
| The Consensys Base6/Base15 dock | SmartDock | `ShimmerResearch.HostCore.SmartDock` |
| Verisense | Verisense | `ShimmerResearch.HostCore.Verisense` |
| NeuroLynQ's Span | NeuroLynQ | `ShimmerResearch.HostCore.NeuroLynq` |
| The Shimmer3R's Bluetooth module (IF820) update | IF820 | `ShimmerResearch.HostCore.If820` |

- **`ShimmerResearch.HostCore`:** `Library` and its exceptions; `Event`, `EventType`, `Output`,
  `State`, `Channel`, `Format` and `Battery`; `FactoryTestOutcome` and `FactoryTestVerdict`;
  `Setting` and `SettingOption`; the link (`ILink`, `IKeepAliveLink`, `SerialLink`) and its
  module update channel (`IUpdateChannel`, `UpdateChannelException`); `Reconnector`, its policy,
  actions and outcomes; `ClockDriftMonitor`, with `ClockDriftEvent`, `ClockDriftEventKind` and
  `ClockDriftReading`; the recorded sensor (`RecordedDevice`, `RecordedSensor`);
  `FactoryTestReport` and `ReportFields`; `FileRecords`.
- **`.LogAndStream`:** `LogAndStreamProtocol`; `ShimmerSession` and its results; `DockProtocol`;
  `Configuration`; `SdDataFile`, `SdSession` and `SdCompanionKind`; `StreamResume` and
  `StreamResumeAction`; `ShimmerGatt`, the Shimmer3's and Shimmer3R's BLE serial services; and
  what its events carry (`DeviceStatus`, `DataRate`, `NamesResult`, `SdResult`, `Calibration`,
  `Timeline` and the rest).
- **`.SmartDock`:** `SmartDockProtocol` and what its events carry (`SmartDockResult`, `ActiveSlot`).
- **`.Verisense`:** `VerisenseSession`, `VerisenseConnectRetry`, `VerisenseDfu`,
  `VerisenseDfuAttempts`, `VerisenseCalibration` and `VerisenseUtilities`, with their values.
- **`.NeuroLynq`:** `SpanProtocol` and what its events carry (`SpanSettings`, `RadioFrame`,
  `NodeData`, `NodeStatus`, `SpanResult`).
- **`.If820`:** `If820Update`, `ModuleUpdateOptions`, `If820Service`, and `If820Gatt`, the update
  service's UUIDs.
- **`.Interop`:** `Native` and `Abi`, the C ABI as declared.

Common names no family's type, and a family names only common: the crate's rule. The two exceptions
are the recorded sensor, which answers as any family's device, and the update channel, whose
`OpenAsync` and `ReconnectAsync` give an IF820 `If820Service`. So `Event` has no property of a
family's type: a family's values on an event are read through their type, `DeviceStatus.Of(e)`
for a status, `SmartDockResult.Of(e)` for a smart dock's result, `NodeData.Of(e)` for a node's reading.
`ShimmerResearch.HostCore.Ble` is a package of its own, as before, for a Shimmer3 or Shimmer3R, so
it uses `.LogAndStream`.

## What it has

| Class | The C ABI's |
|---|---|
| `LogAndStreamProtocol` | The protocol: every input call, the queries (state, deadline, channels, configuration bytes, identity, MAC, calibrations and what to warn of them, names, the module's update support, whether the firmware has the event channel and records audio, how a stream's RealTime values were placed), each call's writes and events as an `Output` |
| `DockProtocol` | The dock protocol, over a Shimmer3R's USB-C port or a Shimmer3's dock: identity, configuration (to edit with `Configuration`, written after the clock is set unless turned off), battery, clock, the expansion board's memory and the names in it, the Bluetooth module's version, the factory self-test; each request's `DockResult` as an event |
| `SmartDockProtocol` | A multi-slot dock's own protocol, over a Base6's or a Base15's command port: the base's version and slots, which slots hold a Shimmer, the slot routed to the Shimmer's UART, a slot selected with or without its SD card, and every slot released; each request's `SmartDockResult` as an event |
| `Configuration` | A configuration under edit: settings by name with their options, sensors with the driver's rules, problems, the connected device's firmware's own checks, the button mode in its two parts; a refusal is a `ShimmerRefusedException` with the core's reason |
| `SdDataFile` | A file logged to the SD card, read as Consensys imports it; a file it does not read is an `SdDataFileException` |
| `SdSession` | A logging session's files (000, 001, ...) read as one recording: `ChooseFiles` puts its folder's names in order, and a file refused is an `Error` event, the session going on |
| `FileRecords`, `SdCompanionKind` | A file written beside a data file, read from its bytes as records of named fields: an event file (`ParseEventFile`), an audio WAV's header (`ParseAudioWavHeader`) and an audio fingerprint file (`ParseAudioFingerprintFile`); one that does not read is a `ShimmerRefusedException` saying why. And the kinds of such files, with their roots on the card and their extensions |
| `FactoryTestReport` | The factory test's report read test by test (`Parse`, and a Verisense's with `ParseVerisense`): the report's fields, each test's number, test, verdict, detail and values, and the tests the firmware meant to fail |
| `VerisenseSession`, `VerisenseConnectRetry` | A Verisense on one link: its bootstrap, streaming, the operational configuration's write, the logged data's transfer and its operations (the calibration blob read and written, the PPG LED test, the debug commands, the factory test report's run), each write marked with or without response; and whether to try a connection again |
| `VerisenseUtilities` | What a host does around a Verisense: its advertised name split and built, its MAC ID, its pairing PIN and default passkey, the names of the files it syncs and their folders, a duplicate's name, and the words for its charger status and firmware version |
| `VerisenseDfu`, `VerisenseDfuAttempts` | A Verisense's firmware update (Secure DFU over USB or BLE, application-only packages only) and the buttonless entry into its bootloader, as steps for the link to take; and whether to make another attempt |
| `VerisenseCalibration` | A Verisense's calibration blob, read or seeded as the firmware seeds it: its header, blocks, each sensor's calibration at a range, its bytes and CRC |
| `If820Update` | A Shimmer3R's IF820 update over BLE, as steps for the link to take |
| `Reconnector`, `ReconnectPolicy` | Reconnecting after a lost link: when each try is due, when one has overrun, and when to give up, as actions for the host to take; and, once back, what to send to put back what was running (`StreamResume.Plan`, in `.LogAndStream`) |
| `ClockDriftMonitor` | The clock drift (C ABI 50): how fast a device's clock runs against the host's over a live link, fitted from the readings of the device's clock the host gives it, with the host's clock being set and the device's clock stepping told apart; the readings, and their CSV rows |
| `ShimmerSession` | The host (`bindings/HOST.md`'s session): one device on one link, every command a task that completes with its result |
| `ILink`, `IUpdateChannel` | The link a session runs over, and the Bluetooth module's update channel beside it (`bindings/HOST.md`) |
| `SerialLink` | Bluetooth Classic: the serial port the OS makes for a paired device (`System.IO.Ports`), or any byte stream |
| `BleLink`, `BleUpdateChannel` (`ShimmerResearch.HostCore.Ble`) | BLE: the device's serial service found among those it offers (the Shimmer3R's CYSPP, the Shimmer3's RN4678 UART), writes cut to the MTU, and the Shimmer3R's module update channel; over any GATT (`IBleCentral`) |
| `WinRtBle` (the same package, built for `net8.0-windows10.0.22621.0`) | Windows' own Bluetooth stack (Windows 10 2004 on): a scan for the Shimmers advertising, and connections, asking Windows 11 for a short connection interval |
| `RecordedDevice`, `RecordedSensor` | The recorded sensor, the core's (C ABI 25, `bindings/HOST.md`): a `RecordedDevice` answers from the conformance traces (a Shimmer, a dock, a base or a Verisense) across the links a host opens to it, each a `RecordedSensor`, and keeps what a device keeps; its test hooks, and a healthy IF820's update channel. `new RecordedSensor(traces)` is a device and its first link; `ForCapture` gives Shimmer Capture's (`bindings/CAPTURE.md`). Below |
| `Interop.Native` | Every function of ABI 34 declared, Verisense's and the recorded sensor's included, for anything the classes do not cover yet |

Shimmer Capture, the app every binding ships (`bindings/CAPTURE.md`), is in `examples/Capture`, on
Avalonia: see its README.

BLE is on Windows only: macOS and Linux would each need their own `IBleCentral` (CoreBluetooth, BlueZ). On a Mac, the Swift binding is the one for BLE; Bluetooth Classic to Shimmers there has not been reliable, so this binding does not claim it on macOS.

Not yet: the Verisense classes
(messages, operational configuration, stream and files; the functions are declared in `Native`) and
their vectors, but for `utilities.vectors`, which `VerisenseUtilities` replays.

## Use

```csharp
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

await using var session = new ShimmerSession(new SerialLink("COM5"));   // or RecordedSensor.ForCapture(traces)
session.Sample += values => Console.WriteLine(string.Join(", ", values));   // in session.Channels' order
session.Ended += why => Console.WriteLine($"ended: {why}");                // the link lost, or the protocol failed
await session.OpenAsync();                 // opens the link, then the handshake: READY
Console.WriteLine(session.Identity);       // "Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.022, 51.2 Hz, ..."
var battery = await session.ReadBatteryAsync();
await session.StartStreamingAsync();
await Task.Delay(10_000);
await session.StopStreamingAsync();
```

Each command completes when it is done, with its result, as `bindings/HOST.md` lists them: within
10 s, the writes within 20 s, the tests within their own time; a download has no limit of the
session's own. A command that cannot finish throws `ShimmerSessionException`, saying why. Once the
link is lost or the protocol has failed every command throws, and `Ended` has said why. A session is
safe to call from any thread; its events are raised inside it, on the link's thread, so handle them
quickly. Closing it stops a stream first, then closes the link.

C ABI 21 adds the protocol's last small commands: `SetCrcMode`, `CrcMode` and `CrcFailures` (the
link's checksum mode), `UpdateCalibrationDump` (the calibration dump applied again),
`ReadConfigurationMemory`, `WriteConfigurationMemory`, `ReadExpansionBoardMemory`,
`WriteExpansionBoardMemory` and `MemoryRead` (memory by address); `Configure` and
`EditOlderConfiguration`, for a Shimmer3 before LogAndStream v0.5.4, configured by its settings' own
commands; and the dock's `ReadClockSetTime`, `ClockSetTime`, `WriteExpansionBoardId` and
`EnterBootloader`, with `DockRequest` 8 to 10.

C ABI 22 adds the event channel and audio recording:

- **The protocol's calls,** each from READY: `ProbeEventChannel`, `SetEventStream` and
  `ReadEventChannelStatus`; `ProbeAudio` and `ReadAudioStatus`. `EventChannel` and `Audio` say what
  the device answered: true, false, or null until it has been asked.
- **Their events,** each read by name: `EventStreamResult` (`EventStreamResult.Of(e)`: complete, enabled,
  the message), `EventRecord` (`EventRecord.Of(e)`: kind, flags, sequence, ticks, channel, state,
  dropped, and what it is in words), `EventChannelStatus` (`EventChannelStatus.Of(e)`),
  `AudioSupport` (`AudioSupport.Of(e)`: supported, or null where the probe could not finish) and
  `AudioStatus` (`AudioStatus.Of(e)`). A read the library does not send, to a device that has not
  said it has what is read, gives a `Discarded` saying so.
- **The status** (`DeviceStatus`) has `AudioRecording` and `AudioFault`, null where the firmware
  does not send them.
- **The configuration:** `EditConfiguration` offers configuration byte 232's settings (the event
  channel's) and byte 233's (audio recording's) where the device had said it has them, so probe
  first and take it afresh after; `SetEventChannel` and `SetAudio` say so for bytes read some other
  way. `ApplyFirmwareRules(protocol)` makes the connected device's firmware's own checks before a
  write, and returns how many bytes they changed. `Configuration.AudioModeRecordsSpeech` says
  whether an audio mode keeps raw audio: ask the user before writing one that does.
- **What the configuration's device does with it (C ABI 45):** `BoardSupport` says whether the
  board records presses and has the TTL input (a Shimmer3R's SR48-6-0 has neither, and its firmware
  drops both from byte 232); `ButtonLogModeBehaviour` says what byte 232 does as the firmware reads
  it with Start Logging On Button Press and the board (a press toggles logging, a double press,
  presses recorded, an undock start, logging disabled, the button disabled), null without the event
  channel. `Configuration.SoundLevelSupportedByReadback(written, readBack)` says from byte 233 as
  written and as read back whether the firmware has the sound-level channel, null where the write
  asked nothing. `DefaultText(key)` is what an empty `device_name` (`Shimmer_` and the MAC address's
  last four hex digits) or `trial_name` (`DefaultTrial`) becomes, for the field's placeholder, and
  `IsBlank` says the bytes were never written (the first six 0xFF).
- **Calibrations apart from a device (C ABI 46):** `CalibrationCodecs.ParseDump` and `DumpBytes`
  read and build a calibration dump, `ParseRecord` and `Record` an inertial sensor's 21-byte record,
  and `Defaults(imu, sensorId)` and `Default(imu, sensorId, range)` give each sensor's defaults by
  `Imu`, for a host that edits calibrations with no device connected.
- **C ABI 47:** `Configuration.SetExgRegisters(chip, registers)` replaces one ExG chip's ten
  register bytes in the edit, which keeps the unit's calibrations and the button mode it was read
  in, where a `Configuration` made again from the bytes loses them; `If820Update.Crc32(data)` is the
  CRC a module image is checked against; `If820UnsupportedReason` gives why a module may not be
  updated as an `If820.Unsupported`; and `NamesPlatform`, on the protocol and the dock, gives the
  `NamePlatform` that wrote the name record read. `ShimmerSession` has `If820UnsupportedReason`
  and `NamesPlatform` too.
- **C ABI 48:** `BluetoothModuleLabel(text)`, on the protocol, the dock and `ShimmerSession`, names the Bluetooth
  module as every app shows it (`IF820 v1.4.18.18 test_249`); `If820ModuleBuild(banner)` reads the
  Infineon test build the module runs; `If820Update.UpdateOffered(banner, version, build,
  replaces)` and `UpdateInstalled(banner, version, build)` say whether an image is an update for the
  module and when the module runs it; and `If820UnsupportedFor(testBuild)` and
  `If820UnsupportedReasonFor(testBuild)` refuse a test build's image to a Shimmer3R before
  LogAndStream v1.01.027 (`BuildNotReported`).
- **C ABI 49:** a docked unit's calibrations, which the dock does not give: they are on its card, in
  `/Calibration/calib_<the last four hex digits of its MAC>`. `Configuration.ApplyCalibrationDump(dump)`
  takes that file, so a range change writes the unit's own calibration for the new range;
  `SetCalibrationForRange(sensorId, range, offset, sensitivity, alignment, calibTimeMs)` types one
  for any range, which a file given later does not replace; and `CalibrationDump`, null until a
  dump was given, is the dump to write back to the same file after the configuration is written.
  `Abi49Tests` checks them on the recorded Shimmer3's dock.
- **C ABI 51:** `VerisenseSession.Query(query, monotonicMs)` asks a Verisense for its status, its clock or its
  BLE link's parameters, or for a faster BLE link, and `SetTime(timeMs, monotonicMs)` sets its clock. Each ends
  with one VERISENSE_QUERY_RESULT.
- **C ABI 53:** `VerisenseSession`'s operations for production and service: `WriteProductionConfig` (built by
  `VerisenseUtilities.BuildProductionConfig`), `RunHardwareTest`, `EnterDfuMode`, `RunThroughputTest`,
  `UploadHubFirmware` for a Pulse+'s algorithm hub, and `StopFactoryTestReport`; the debug commands that erase
  the configurations, the pending events and the logged data, and that retire a block of its flash; and the
  queries for the pending events, the event log, the record buffers, the clock's schedule, the flash lookup
  table and either configuration again. Several erase what the unit holds:
  each one's docs say what.
- **The files beside a data file:** `FileRecords` reads an event file, an audio WAV's header (with
  the file's length, where the host knows it) and an audio fingerprint file. `SdCompanionKind.All`
  lists the kinds; the protocol's `SdCompanionPath` and `SdDataPathForCompanion` give a data path's
  companion and a companion's data path.
- **An SD header's bytes:** `SdDataFile` and `SdSession` have `ButtonLogMode` and `AudioMode`, the
  two configuration bytes as the firmware acted on them for the file; null until the header is
  read, and `AudioMode` for a Shimmer3.
- **The session** (`ShimmerSession`): `ProbeEventChannelAsync`, `SetEventStreamAsync`,
  `ReadEventChannelStatusAsync`, `ProbeAudioAsync` and `ReadAudioStatusAsync`, each completing with
  its result; `EventChannel` and `Audio`; `EventRecordReceived`, raised for each record;
  `ApplyFirmwareRules(configuration)`; `SdCompanionPath` and `SdDataPathForCompanion`. A status
  read the library does not send fails with the library's reason.

C ABI 27 adds `SetRealTimeClockAt(atMs)`, the device's clock set to a time in milliseconds since
the Unix epoch; `AutoClock`, false to keep the library from setting the clock on its own at the
handshake and before a logging start; `Inquire()` and `ReadCalibrationDump()`, the inquiry and the
calibration dump read again, each ending with one CommandResult (0x01, 0x9A); and
`EventType.FactoryTestReportText`, the factory test's report as it comes. The session has
`AutoClock`, `SetRealTimeClockAsync(atMs)`, `InquireAsync()` and `ReadCalibrationDumpAsync()` (each
completing with the bytes read, or failing with the result's message), and
`FactoryTestAsync(suite, onText)`.

C ABI 28 adds `HandshakeCrcMode`, on the protocol and the session: the checksum mode the handshake
turns on, 0 none, 1 (the default) or 2 bytes, set before connecting, for a host that wants its own
mode without a second `SetCrcMode` once READY. Anything else throws `ArgumentOutOfRangeException`.

C ABI 30 adds `CalibrationWarnings`, what to tell a person about the device's calibrations, on
`LogAndStreamProtocol` and `ShimmerSession` (found afresh from what the handshake read; empty before
it) and on `SdDataFile` (from the header; empty until it is read). Each is a `CalibrationWarning`:
a `Key`, stable for a host to tell them apart, and the `Message`. Today there is one,
`CalibrationWarning.StaleLowNoiseAccelDefault` (`"stale_ln_accel_default"`): a Shimmer3 whose own
low-noise accel calibration is the pre-2025 default record (offset 2253, sensitivity 92, the Kionix
alignment), which reads about 17 % high, as the Java driver warns of it. The record stays in force,
so decoded values are unchanged: show the warning once a connection, and the user recalibrates.

C ABI 31 sets the device's clock before a configuration write over the dock, as Consensys does
(BasicDock.CallableWriteConfig): `DockProtocol.WriteConfiguration` first sets the clock to the wall
clock (WRITE RTC_CFG_TIME, stamped when sent), even when no chunk differs, and sends no chunk if the
device does not acknowledge it; what the device holds is still read back. The result's message says
which, the chunks' account following "the clock set to the wall clock, then " or, after the clock's
failure, "the clock not set, so ". `DockProtocol.ClockWithConfiguration`, true by default, turns it
off; setting it sends nothing, and a write takes it as it is when the write is called. Over
Bluetooth nothing changes: the protocol's own clock setting is `AutoClock` (C ABI 27).

C ABI 32 adds each streamed sample's time on the device's clock, as log-and-stream-common's
`docs/SHIMMER3_TIMEKEEPING.md` §7.1 places a stream on an absolute timeline. `SensorClockTime`, on
`LogAndStreamProtocol` and `ShimmerSession`, false by default, gives a Bluetooth stream the
`RealTime` channel (calibrated, ms since the Unix epoch), last of the channels. Setting it sends
nothing, and it takes effect when the channels are next listed, so set it before connecting. The
last clock read before the stream (`ReadRealTimeClock`, or the session's `ReadRealTimeClockAsync`),
since the clock was last set, anchors it: exactly on a Shimmer3R, whose packet timestamp is the low
24 bits of the clock; estimated on a Shimmer3, from the read's midpoint against the packet with the
least delay in the stream's first 500 ms (its first samples held until then), half its round trip
the uncertainty; and with no such read, or a status saying the clock was never set, the first packet's
arrival on the host's clock, as System_Timestamp_Plot. Samples are spaced by the device's counter
in every case, and wraps a gap in the stream hid are added back from the host's clock. `Timeline`,
on both, says how the stream was placed: a `Timeline` record (`Source`, a `TimelineSource` of
`Host`, `Estimated` or `Exact`; `FirstSampleMs`; `UncertaintyMs`, NaN for the host's; `RecoveredWraps`;
`WrapMarginMs`, NaN unless exact; and, from C ABI 37, `SkewMs`, the device's clock minus the host's at
the clock read, NaN for the host's), or null before a stream's first sample and for a stream without
the channel.

C ABI 33 adds reconnecting after a lost link, as the core decides it (`bindings/HOST.md`). A
`Reconnector`, made when the link is lost (`new Reconnector(nowMs)` for the library's policy: tries
at 1 s, then 2, 4, 8 and every 15 s after that, each allowed 30 s, until cancelled; or
`new Reconnector(policy, nowMs)` with a `ReconnectPolicy`, whose defaults are the same), has no I/O
and no timers of its own: the host passes its monotonic time to every call, calls `Tick` at
`NextDeadline`, reports each try it started with `AttemptSucceeded` or `AttemptFailed`, and `Cancel`
stops it. Each call returns the actions to take, in order, as `ReconnectAction` records, their
`Kind` saying which: `StartAttempt` (a new link to the same device, by the platform's id over BLE or
the same serial port over Classic, and a new protocol or session on it); `AbandonAttempt` (release
the try, `Reason` `Timeout` or `Cancelled`, then report it failed once it has unwound);
`AttemptFailed` (`TimedOut`, and `NextDelayMs`, null when giving up); `CloseLateLink` (an abandoned
try connected anyway); and `Finished` (`Outcome` `Connected`, `Cancelled` or `GaveUp`). The policy's
limits (`MaxAttempts`, `MaxDurationMs`) are null for none; a negative time or limit throws
`ArgumentOutOfRangeException`, and what the library cannot use (a factor below 1, a try timeout of 0)
takes the default's, as in the core. Once back, `StreamResume.Plan(streamingBefore,
sdLoggingBefore, streamingAfter, sdLoggingAfter)` gives a `StreamResumeAction` (`None`,
`StartStreaming` or `StartStreamingAndLogging`): the firmware stops the stream on a lost link and
leaves an SD log running, so a stream comes back as a stream, and as stream and log only when the
status read after the reconnect says the log ended too; the "after" values are null where unknown,
and an overload takes the `DeviceStatus` read, null for none, when a second log is never started
on a guess. `ShimmerSession` does not reconnect on its own yet.

C ABI 50 adds the clock drift: how fast a device's clock runs against the host's, measured over a
live link. A `ClockDriftMonitor` has no I/O and no timers of its own: `new ClockDriftMonitor()`
takes the library's thresholds, and `new ClockDriftMonitor(deviceStepS, hostStepS)` the host's, in
seconds. The host reads the device's clock every so often and gives each reading to
`Add(hostS, deviceS, roundTripMs, monotonicMs)`. `hostS` is its wall clock at the middle of the
read's round trip and `deviceS` the device's clock, both in seconds since the Unix epoch.
`roundTripMs` is the read's round trip and `monotonicMs` its monotonic clock
(`Library.MonotonicMs`), both in milliseconds. `Ppm` is the least-squares slope of device less host
against the host's time, positive for a device that runs fast, and null until the series has two
readings at different times. `ElapsedMinutes` is the time the series spans. `Add` returns a
`ClockDriftEvent`: its `Kind`, a `ClockDriftEventKind`, says what the reading showed, and its
`StepS` by how many seconds, 0 for none. `Reading` is one more reading in the series. `HostStep` is
the host's wall clock being set (NTP), seen as it and the monotonic clock disagreeing about the
time since the last reading by more than 0.5 s. The series then starts again from that reading, and
`HostSteps` counts it. `DeviceStep` is the offset moving by more than 1 s between readings, so the
device's clock stepped: `DeviceSteps` counts it, and the reading stays in the series. A host that
writes the device's clock calls `Rebaseline`, which drops the readings and keeps the counts, as the
write moves the offset; `Reset` drops both, for a new measurement. `Readings` is the series, oldest
first, as `ClockDriftReading` records (`HostS`, `DeviceS`, `RoundTripMs`, `MonotonicMs`, and
`OffsetS`, device less host). `CsvRows(metadata)` gives it as the rows of a CSV file, without line
endings: a `# name: value` row for each pair of `metadata`, null for none, then the names, then a
row per reading. A metadata value is turned to text in the invariant culture, and its line breaks
become one space. `Dispose` frees the monitor, and a call after it throws
`ObjectDisposedException`.
*Added in C ABI 50 (DEV-1833). Tests: `tests/ShimmerResearch.HostCore.Tests/Abi50Tests.cs`. Not run
on a device: it needs none.*

C ABI 26 adds the bytes the protocol last read, for a host with its own device model:
`LogAndStreamProtocol.CalibrationDump`, the device's calibration dump as the handshake or the
read-back after a configuration or dump write read it (its two length bytes, then as many bytes as
they say), and `WriteCalibrationDump(data)`, which writes one in that form (chunks of 128 from
address 0, then read back, ending as `WriteCalibration` ends); `InquiryResponse`, the last inquiry
reply's payload after its opcode, and `InquiryChannelIds`, its channel IDs in packet order;
`StatusBytes`, the last status's bytes as received, and `StatusPushed`, whether the firmware pushed
it unasked or it answered a GET_STATUS the core sent, told by when it came. Each is null until read;
`CalibrationDump` is null too on a Shimmer3 before LogAndStream v0.6.7, while a write's read-back is
under way, and when the dump's length reads 0xFFFF (erased). The session has no call of its own for
them yet.

C ABI 24 adds the SR number, the board's identity, programmed as Consensys's factory build does:
`LogAndStreamProtocol.WriteExpansionBoard(boardId, revision, specialRevision)` over Bluetooth (a
`CommandResult` with command 0x64, complete only if the board reads back as written) and
`DockProtocol.WriteExpansionBoard` over the dock (the `WriteExpansionBoardId` request's result,
`MalformedReply` where the page reads back otherwise), each refusing an ID of 0 or 255 unsent; and
`SrBoard.ListFor(hardwareVersion)`, the boards to offer, "ECG/EMG/Resp (SR47)", a Shimmer3R's five
or the Shimmer3's sensor boards.

C ABI 23 adds a Verisense session's operations, the button mode in two parts, and a host's Verisense
utilities:

- **The session's operations** (`VerisenseSession`), each from READY, one at a time:
  `ReadCalibration`, `WriteCalibration(blob)`, `Max86xxxLedTest(start)`,
  `DebugCommand(command)` and `DebugCommand(command, arg0, arg1)` (a `VerisenseDebugCommand`), and
  `RunFactoryTestReport(hardwareMajor, hardwareMinor, hardwareInternal, suite)`, with a quiet period
  of its own or `ReportQuietMs` (at least `ReportQuietMinMs`). Each ends with an `OperationResult`
  (`VerisenseEvent.Operation`, `DebugCommand` for a debug command, `Complete` and the text), the
  state left as it was. Before it: `Calibration` (`Blocks`, null where the bytes do not read as a
  blob, and the bytes), `PpgLedTestFailed` (`PpgLedTestFailure` and `HasMax86xxx`: a
  `PpgComms` failure is a PPG bus fault, not dead LEDs), `DebugReply` (the command and its bytes),
  `PayloadCrcErrors` (`BankIndexes`, at most `PayloadCrcCheckMost`), `FactoryTestReportText` (the
  report as it comes) and `FactoryTestReport` (`Outcome`, a `FactoryTestOutcome`, and the whole
  report). `Name()` gives the library's name of an operation, a debug command or a failure
  (`led_test`, `ppg-comms`).
- **The button mode in two parts** (`Configuration`): `SplitButtonMode(raw)` gives
  `ButtonModeParts` (whether presses are recorded, and a `ButtonLogging`); `JoinButtonMode` gives
  the `ButtonMode` to set, or null where the firmware has none for the two together;
  `CanRecordPressesWith`, `WithPressRecording(raw, userButtonEnable)` and `ButtonLoggingOptions()`,
  the choices with their labels. A value that is not a byte throws `ShimmerLibraryException`.
- **A host's Verisense utilities** (`VerisenseUtilities`): `ParseAdvertisedName`,
  `BuildAdvertisedName` and `MacIdFromName`; `PairingPin` and `DefaultPasskeyForId`;
  `UploadBinaryFileName`, `CalibrationFileName`, `ParsedCsvFileName` and `DeviceFileTag`;
  `SensorFolderSegments`, with `BinaryFiles`, `CalibrationParameters` and `SensorCalibration` under
  the sensor's folder; `ApplyDuplicateSuffix` and `NextAvailableDuplicateFileName`; and
  `ChargerStatusText` and `FirmwareVersionText`. A refusal is a `ShimmerRefusedException` with the
  library's reason; a number out of its range, a `ShimmerLibraryException`.

C ABI 25 puts the recorded sensor in the core (`bindings/HOST.md`, the recorded sensor), so it is the
same device in every binding, and `RecordedSensor` only keeps time and moves bytes:

- **One device across links.** A `RecordedDevice` answers from its traces, the first taking
  precedence where two record a write (a trace with no first line is a protocol trace's writes and
  receives); `Protocol` says what it answers. Each connection is a link: `device.Link()`, or
  `sensor.Reconnect()` for the next link to a sensor's device. A link opens once; opening another
  ends the one open, with no `onLost`. `new RecordedSensor(traces)` is a device of its own and its
  first link, which disposes of the device with it; dispose of a `RecordedDevice` yourself.
- **What it keeps,** across links, as a LogAndStream device does: the link's checksum mode (a new
  link has none, so a STOP with no recording on a link that never asked for one gets a bare `ff`),
  its memory (the configuration, the calibration dump, the expansion board's memory and ID page) read
  back as written, its clock, running from when it was set (the handshake sets it), the red LED in its
  status, and the Bluetooth module's version after an update (`SetVersionAfterUpdate`). A write its
  state takes and no recording makes is acknowledged. The inquiry and the stream stay as recorded.
- **Its test hooks,** the device's, so they last across reconnects: `HoldReplies(match)` (`Held`, and
  `Release()`, which answers each held write on a link still open), `FailNext(match, reply)`,
  `Push(bytes)` and `Drop(reason)`. A match is a byte, the write's first, or the bytes it starts
  with; on LogAndStream a fail-next reply and a push are frames given without the link's checksum,
  which the device adds. Each is on the link too.
- **Its module update channel** (`ModuleUpdate()`) is a healthy IF820's; `SetUpdateOptions` makes it
  stall on a write over a length, write slowly, report the old version for one more link after its
  restart, or refuse every VERIFY.

```csharp
using var device = new RecordedDevice(traces);                 // the text of each trace
await using (var s = new ShimmerSession(device.Link()))
{
    await s.OpenAsync();
    await s.ToggleLedAsync();
}
var hold = device.HoldReplies(0x95);                           // GET_VBATT, held until hold.Release()
await using var again = new ShimmerSession(device.Link());   // the same device: its red LED still on
await again.OpenAsync();
```

### The protocol on its own

A host that moves the bytes itself drives `LogAndStreamProtocol` directly:

```csharp
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

using var protocol = new LogAndStreamProtocol();
void Send(Output output)
{
    foreach (var write in output.Writes) port.Write(write, 0, write.Length);   // one write each, in order
    foreach (var e in output.Events)
        if (e.Type == EventType.Sample)
            Console.WriteLine(string.Join(", ", e.Values!));                    // in protocol.Channels' order
}

Send(protocol.Connect());
// then: every chunk the device sends, in order
Send(protocol.Receive(bytes));
// and whenever protocol.NextDeadline (monotonic ms) is due
Send(protocol.Tick());
```

`StartStreamingAndLogging` and `StopStreamingAndLogging` start and stop streaming and logging to the
SD card together, as the Java driver's `ShimmerBluetooth.startDataLogAndStreaming` and
`stopStreamingAndLogging` do; from READY the stop stops logging alone, with one `LoggingResult`.
`StartFactoryTest` reads the device's status first, and does not send the test to a device that is
sensing: the test ends refused. `FactoryTestReport.Parse` reads the report its `FactoryTestResult`
carries, test by test. `ShimmerSession` has neither combined call yet.

A Verisense speaks its own protocol. `VerisenseSession` is driven as the protocol is, its output the
writes (a stream's stop made with response) and the events, its states the protocol's; across a
connection's attempts, a session each, `VerisenseConnectRetry` says whether to try again.
`VerisenseDfu` runs an update as `If820Update` does: over USB the unit is sent the request
`VerisenseDfu.WriteDfuModeRequest` first, and `UsbDfuRefused` reads a NACK that sends its update over
BLE instead. `VerisenseCalibration` reads the device's blob; calibrating a stream's or files' samples
with it waits for the Verisense data classes, which this binding does not have yet.

A device over USB (a Shimmer3R's USB-C port, or a Shimmer3 in its dock) speaks the dock protocol
instead: `DockProtocol` is driven the same way, over a serial port opened as `bindings/HOST.md`'s USB
link says, and each request ends with one `DockResult` event.

A multi-slot dock (a Base6 or a Base15) is two serial ports from one base: its command port, which
`SmartDockProtocol` drives the same way (C ABI 18), and the Shimmer's UART, which speaks the dock
protocol. Once `SelectSlot` has ended complete, its `SmartDockResult` complete, the Shimmer's UART is that
slot's Shimmer's: connect a new `DockProtocol` on it, and end that one with its `LinkLost` before the
next slot change. `bindings/HOST.md` says how to find which port is which.

Every call takes the time on two clocks, monotonic and wall, in milliseconds; both default to now
(`Library.MonotonicMs()`, `Library.WallMs()`). Nothing blocks, starts a thread or calls back. An
object is not thread-safe: call it from one thread at a time, and dispose of it when done.

## The native library

`shimmer_host_core.dll`, `libshimmer_host_core.dylib` or `libshimmer_host_core.so`, built
with `cargo build --release` at the repository's root. The binding loads it by its full path, never
by name, so that the system's search (the working folder, PATH) cannot supply another file of that
name. It looks:

1. where `SHIMMER_HOST_CORE_LIBRARY` says (the file, or its folder);
2. in the application's own native folders: those its `.deps.json` names (as for a package's
   `runtimes/<rid>/native/`), the assembly's folder and its `runtimes/<rid>/native/`, and the
   application's base folder;
3. in a checkout of this repository, `target/release`, found from the assembly's folder upwards to
   the folder holding the core's `Cargo.toml`, which is how the tests find it.

If none has it, the library is not found: .NET is not let go on to the system's search. This needs
.NET (Core) 3.0 or later; on .NET Framework, put the library beside the application, where the
system looks, with its own safe folders and never the working folder or PATH. On first use it checks that the library has ABI version 32.

## Build and test

```bash
cargo build --release
```

```bash
cd bindings/csharp && dotnet test
```

The tests run on .NET 8 or any later runtime installed (`RollForward` is `Major`). The session's
tests run against the recorded sensor at the pace it was recorded, a handshake taking about 2 s.

On real Shimmers, over BLE and Bluetooth Classic on Windows, the HIL runner in `hil/csharp`
(`hil/csharp/README.md`) runs the HIL suite's items through this binding's session.

C ABI 34: `LogAndStreamProtocol.ConfigRewrittenRanges` (`RewrittenRange(Start, Length, Mask)`): the configuration bytes the firmware rewrites on a write.

C ABI 34: on `Configuration` `SensorUnavailable`, `ExgModes`/`ExgMode`/`SetExgMode`, `RateRows` and `SettingGate`.

C ABI 34: `LogAndStreamProtocol.ReadConfiguration`: a real re-read from the unit, replacing the held copy (`Configuration`) and ending with one `CommandResult` (0x8E, how many bytes differ from what was held). Nothing is written.

C ABI 35: `LogAndStreamProtocol.WriteRunningSettings(rateHz, sensors, gsrRange, internalExpPower)`: the sampling rate, the three enabled-sensors bytes, the GSR range and internal expansion power set on the running device by their own commands, not a configuration write (READY only; one `ConfigurationResult`).

C ABI 36: `DockProtocol.Calibrations`, `CalibrationWarnings` and `ConfigRewrittenRanges`: the docked device's calibrations (the configuration's blocks for the ranges in use over each sensor's defaults, since the dock reads no calibration dump), what to tell a person about them and the bytes its firmware rewrites, as `LogAndStreamProtocol` gives a connection's. Empty before the configuration is read.

C ABI 37: `Timeline.SkewMs`, the device's clock minus the host's at the clock read that anchored the stream (the value read against the host's clock at the read's midpoint; NaN on the host's clock), and `Timeline.Values` six long.

C ABI 38: a call made in a state that does not take it is refused unsent, `EventType.Discarded` saying why, and the session goes on (it failed the protocol before; an argument a call does not take still does), and the session's task fails at once with a `ShimmerSessionException` carrying that reason. `LogAndStreamProtocol.KeepAlive`, false to turn off the status read that keeps a quiet READY link awake; the session takes it from its link (`IKeepAliveLink`, true for a link that is not one), and `BleLink` turns it off, since BLE does not slow when left quiet. None is read while the device logs to its SD card.

C ABI 39: `LogAndStreamProtocol.StreamKeepAlive`, true to have the library write to the device every 2 s while streaming (DUMMY_COMMAND where the firmware takes it unanswered, otherwise a status read), off by default. A host turns it on for an Android Bluetooth Classic link, which Android puts into sniff mode once the phone has written nothing for 5 s; Windows does not sniff a streaming link, and BLE has no sniff mode.

C ABI 40: `LogAndStreamProtocol.FirstStreamQuiet`, true, has the first command after a Shimmer3R's handshake, whichever it is, wait until the host has written nothing to the device for 2.5 s; off by default. macOS reads a connected device's name by itself shortly after the app's writes stop, and a Shimmer3R that is busy then (streaming hard, sending an SD file, just after a logging start) often never answers it, after which no write leaves the Mac (DEV-1622). A command made 2.5 s or more after the handshake is not held, nor any command after a link's first, nor a Shimmer3; no event says a command is held, and the next deadline is when it goes. A host turns it on for a BLE link on macOS; the BLE link here is Windows-only, where it stays off.

C ABI 41: `SpanProtocol`, the NeuroLynQ Span, the USB dongle that polls NeuroLynQ's nodes over an 802.15.4 radio, on its own serial port (230400 baud, RTS on, DTR off; `bindings/HOST.md`), driven as `DockProtocol` is. `Connect()` identifies the Span and reads its radio settings (`SpanVersion`, `Settings`: a SpanSettings event, `SpanSettings.Of(e)`); `ReadSettings()`, `WriteSettings(new SpanSettings(channel, group, address, windowTicks))` and `SpectrumScan()` (a Spectrum event, `Event.Spectrum` in dBm from 2400 MHz, null where unmeasured) go to the Span itself. `RequestData`, `RequestStatus`, `StartRecording`, `StopRecording`, `StopAll`, `TestCommand` (`SpanTest`), `Sync` and `Send` go to one node by its address or to every node (`SpanProtocol.Broadcast`); a node's answer is a NodeData (`NodeData.Of(e)`) or NodeStatus (`NodeStatus.Of(e)`) event, any other frame a RadioFrame, each with its frame, `RadioFrame.Of(e)` (addresses, AM id, RSSI, the times and the payload). A command to every node ends once the nodes' slots are over: `SetSweep(windowTicks, highestAddress)` says how long. Every call but `Connect()` ends with one SpanResult (`SpanResult.Of(e)`: a `SpanRequest` and a `SpanOutcome`); one before Ready, or with an argument not taken, ends NotSent and sends nothing; after `LinkLost` a call produces nothing. `SpanVersion` is a record of its own, not `SmartDockVersion`, which would name a Span as an unknown base. `TraceReplayTests` replays the Span traces in `conformance/traces/` with the others, and `SpanTests` checks the typed events by name and each of the header's `shimmer_host_core_neurolynq_span_*` functions against a P/Invoke.
