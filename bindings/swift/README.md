# shimmer-host-core for Swift

The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the device
model behind it, from the shimmer-host-core library: the same implementation as every other
language, linked as a static library through its C ABI (`include/shimmer_host_core.h`). A Swift
package for iOS 13 and macOS 11 on, with no dependencies.

## Building

The package's binary target is the core built for iOS, the iOS Simulator and macOS, as an
XCFramework. Build it first, from anywhere, and again whenever the core changes (it needs Xcode and
rustup; the toolchain is the one `rust-toolchain.toml` pins):

```
bindings/swift/build-xcframework.sh     # build/CShimmerHostCore.xcframework
cd bindings/swift && swift test         # replays every trace, and tests the API, on macOS
```

An app adds the package by its local path (Xcode: File > Add Package Dependencies > Add Local, or
`.package(path: ".../bindings/swift")`) and depends on the products for the devices it talks to
(below).

## Modules

The package is split by product family: one module for what every device shares, and one for each
family. A host depends on and imports `ShimmerHostCore` and the families of the devices it talks to:

| Product | Family module | Its main types |
|---|---|---|
| Shimmer3, Shimmer3R and their single docks | `ShimmerLogAndStream` | `LogAndStreamProtocol`, `DockProtocol`, `Configuration`, `SdDataFile`, `SdSession` |
| Consensys Base6 and Base15 | `ShimmerSmartDock` | `SmartDockProtocol` |
| Verisense | `ShimmerVerisense` | `VerisenseSession`, `VerisenseMessages`, `VerisenseDataFile`, `VerisenseDfu`, `VerisenseUtilities` |
| NeuroLynQ Span | `ShimmerNeuroLynq` | `SpanProtocol` |
| A Shimmer3R's Bluetooth module (IF820) update | `ShimmerIf820` | `If820Update`, `If820Service`, `RecordedUpdateChannel` |

`ShimmerHostCore` holds what they share: `Event`, `EventType`, `State`, `Output`,
`ShimmerLibraryError`, the clocks (`monotonicMs()`, `wallMs()`), the library's version, `Setting`,
`FieldRecord`, `FactoryTestReport`, `FileRecords`, `SdEntry`, `Reconnector`, `ClockDriftMonitor`
(with `ClockDriftEvent`, `ClockDriftEventKind` and `ClockDriftReading`) and `RecordedSensor`.
Each family module depends on it. The rule is the library's own: `ShimmerHostCore` names no
family's type, and a family's module names only `ShimmerHostCore`'s. Every device's events are the
one `Event`, and a family's module adds its accessors: `Event.sd` and `Event.status` come with
`ShimmerLogAndStream`, `Event.occupancy` with `ShimmerSmartDock`, `Event.spectrum` with
`ShimmerNeuroLynq`, `Event.verisenseResult` with `ShimmerVerisense`. The same way, the recorded
sensor is common, and its Bluetooth module update channel (`moduleUpdate()`, a
`RecordedUpdateChannel`) comes with `ShimmerIf820`. `ShimmerHostCoreBLE`, the CoreBluetooth link,
depends on none of them.

Before C ABI 44 everything was in `ShimmerHostCore`: code written then keeps that import and adds
its families'. These names changed with the split:
- `VerisenseRecord`, `VerisenseField` and `VerisenseValue` are `FieldRecord`, `Field` and
  `FieldValue`, the records that Verisense payloads, factory test reports and file records all read
  into.
- `LogAndStreamError` is `ShimmerLibraryError`, with the same cases: every module throws it.
- The smart dock's names say so: `BaseResult`, `BaseRequest`, `BaseOutcome` and `BaseVersion` are
  `SmartDockResult`, `SmartDockRequest`, `SmartDockOutcome` and `SmartDockVersion`; the events
  `.baseResult` and `.baseRestarted` are `.smartDockResult` and `.smartDockRestarted`;
  `Event.base` is `Event.smartDock`; and `SmartDockProtocol.baseVersion` is `smartDockVersion`.
  `ActiveSlot`, `SlotAccess` and `occupancy` keep their names.

`If820Update.Service` has a second name, `If820Service`, in the same module.

## Using it

The host owns the transport (CoreBluetooth, say) and the clocks; the protocol only turns calls into
bytes to write and events to deliver:

```swift
import ShimmerHostCore
import ShimmerLogAndStream

let p = LogAndStreamProtocol()
var out = try p.connect()                   // once the link is open
out = try p.receive(notification)           // every chunk of bytes from the device, in order
if let deadline = p.nextDeadline, monotonicMs() >= deadline {
    out = try p.tick()
}
for write in out.writes {                   // send each to the device, in order
    peripheral.writeValue(write, for: rx, type: .withoutResponse)
}
for e in out.events {                       // then deliver the events
    if e.type == .sample, let ax = p.channelIndex("Accel_LN_X") {
        print(e.values[ax])
    }
}
```

Every call takes the time on two clocks, `monotonicMs` (timeouts) and `wallMs` (the device's clock,
the samples' PC timestamps), and both default to now. A protocol serves one link and is not
thread-safe: call it from one queue or one actor, the one CoreBluetooth delivers on, for instance.
Each call returns an `Output`; ignoring one means bytes the device needed were never sent.

A device's configuration is edited with `Configuration`, as the Java driver changes it, then
written:

```swift
if let c = p.editConfiguration() {          // once READY; or Configuration(bytes, device: identity)
    try c.set("gsr_range", to: 1)
    let notes = try c.setSensorEnabled("gsr", true)   // what else the driver's rules changed
    out = try p.writeConfiguration(c.bytes)
}
```

SD data files are read with `SdDataFile`, in chunks of any size; a file this library does not read
throws `SdDataFileError`.

A logging session's files (`000`, `001`, ...) are read as one recording with `SdSession` (C ABI 19):
`SdSession.chooseFiles(_:)` puts the names in the session's folder in the order to read them, then
each file is started (`startFile(_:)`), fed (`receive(_:)`) and finished (`finishFile()`), and the
session ended (`finish()`). A file whose header is not the first's is refused with an ERROR event
naming it, and the session goes on. `FactoryTestReport.parse(_:)` reads the factory test's report
(a FACTORY_TEST_RESULT's message) test by test: the report's `fields`, each test's `number`,
`test`, `verdict`, `detail` and `fields`, and the tests that `failed`. `startFactoryTest(suite:)`
reads the device's status first, and does not send the test to a device that is sensing. And
`startStreamingAndLogging()` and `stopStreamingAndLogging()` start and stop streaming and SD
logging together.

A Verisense speaks its own protocol over BLE (`import ShimmerVerisense`). `VerisenseMessages` builds each request it takes
(`request(_:)`, and `writeTime(_:)`, `writeOperationalConfig(_:)` and the others that take
something), joins the messages it sends from its notifications (`receive(_:)`, and `reset()` as each
request is written), and reads every payload the same way, as named fields (`parsePayload(_:_:)`: a
`VerisensePayload`, its `fields` and `entries` records of numbers and text).
`VerisenseOperationalConfig` edits its operational configuration, on the board and firmware the
production configuration gives (`VerisenseBoard`); a request, payload or change refused throws
`ShimmerLibraryError.refused` with the core's reason. On a Pulse+ from revision 9 (C ABI 29),
`ppgNeedsAlgorithmHub` says whether the PPG needs the algorithm hub (`algo_hub`) on, and
`algorithmHubIssues()` lists what in the configuration leaves the hub sending nothing, or the PPG
empty or saturated, each a `(key, message)` for the user.

Its data comes as `VerisenseDataBlock`s of samples, each value calibrated with its sensor's default
calibration: a block's `fields` (its sensor, its last sample's time, whether it follows on from the
one before), its `channels` (names and units), and its samples in bulk, `times` and each channel's
`calibrated` and `raw` values as `[Double]` (`values(_:)` and `rawValues(_:)` by a channel's name).
`VerisenseDataStream(config)` decodes each STREAMING message's payload in turn (`decode(_:)`), with
the operational configuration's sensors; a payload it cannot decode throws
`ShimmerLibraryError.refused` with why. `VerisenseDataFile.read(_:)` reads a file the device logged
into its `payloads` (each with its `fields` and `blocks`) and its `problems`, and
`VerisenseDataFile.recoverRtc(_:)` reads one device's files together, giving the payloads stored
before its clock was set their real-world time.

The Verisense side's session, firmware update, calibration and factory test report (C ABI 20).
`VerisenseSession` drives a Verisense on one link, fed and drained as `LogAndStreamProtocol` is:
`connect`, `receive` and `tick` return the writes to make (`VerisenseWrite`, with response for a
stream's stop) and the events, the protocol's where they are the same thing and five of its own:
`.verisenseReady` (then `production`, the production configuration's fields, and `operational`, its
bytes), `.verisenseResult` (`startStreaming`, `stopStreaming`, `writeOperationalConfig`, with the
firmware's comms interlock and Bluetooth-off guard), `.verisenseStream`, and `sync()`'s
`.verisenseSyncData` and `.verisenseSyncResult`; `VerisenseConnectRetry` says whether to try a
connection again. `VerisenseDfu` updates its firmware with an application-only package, over the
bootloader's USB port or its BLE service, or enters the bootloader over BLE (`buttonless()`), each
returning the steps the link is to take; `VerisenseDfuAttempts` says whether to make another
attempt, and `VerisenseDfu.usbDfuRefused(header:)` reads the answer to `.writeDfuMode` over USB.
`VerisenseCalibration` reads the device's calibration blob (or the one its firmware seeds), and
`VerisenseDataStream.setCalibration(_:)` and `VerisenseDataFile.read(_:calibration:)` calibrate the
inertial sensors' samples with it. `FactoryTestReport.parseVerisense(_:)` reads a Verisense's factory
test report into the same shape as a Shimmer's.

C ABI 21's last small commands: `setCrcMode(_:)`, `crcMode` and `crcFailures` (the link's checksum
mode); `updateCalibrationDump()` (the calibration dump applied again);
`readConfigurationMemory(offset:length:)`, `writeConfigurationMemory(offset:_:)`,
`readExpansionBoardMemory(offset:length:)`, `writeExpansionBoardMemory(offset:_:)` and `memoryRead`
(memory by address, a `MemoryRead`); `configure(_:)` and `editOlderConfiguration()` for a Shimmer3
before LogAndStream v0.5.4, configured by its settings' own commands; and the dock's
`readClockSetTime()`, `clockSetTime`, `writeExpansionBoardId(offset:_:)` and
`enterBootloader(seconds:)`, with `DockRequest` 8 to 10 (`.readClockSetTime`,
`.writeExpansionBoardId`, `.enterBootloader`).

C ABI 22's event channel and audio recording. No version says whether a firmware has the event
channel, so a host asks: `probeEventChannel()`, then `eventChannel` (nil until the device has been
asked); `setEventStream(_:)` opts the link in to its records or out, and `readEventChannelStatus()`
reads its status. `probeAudio()` asks whether the firmware records audio, then `audio` (nil
likewise), and `readAudioStatus()` reads the recorder's status. Their events are
`.eventStreamResult` (`Event.eventStream`, an `EventStreamResult`: `complete`, `enabled`),
`.eventRecord` (`Event.eventRecord`, an `EventRecord`: `kind`, `flags`, `seq`, `ticks`, `channel`,
`state`, `dropped`), `.eventChannelStatus` (`Event.eventChannelStatus`), `.audioSupport`
(`Event.audioSupport`, its `supported` nil where the probe could not finish) and `.audioStatus`
(`Event.audioStatus`), each with its `message`; and a STATUS now carries the recorder,
`DeviceStatus.audioRecording` and `audioFault` (nil where the firmware does not say).

`editConfiguration()` offers configuration byte 232's settings (`button_mode`, `log_triggers`,
`ttl_input`) where the device had said it has the event channel, and byte 233's (`audio_mode`,
`sound_level`) where it had said it records audio: probe first, then take the configuration again.
`log_triggers` is held, not offered, while `button_mode` is "As before".
Bytes read some other way get them with `Configuration.setEventChannel(_:)` and `setAudio(_:)`.
`applyFirmwareRules(of:)` makes on a configuration the checks the connected device's firmware will
make, so that what is written is what reads back: call it before `writeConfiguration(_:)`.
`Configuration.audioModeRecordsSpeech(_:)` says whether an `audio_mode` keeps raw audio, which
records speech: ask the user before writing one. What the device does with them (C ABI 45):
`boardSupport` (a Shimmer3R's SR48-6-0 board neither records presses nor has the TTL input),
`buttonLogModeBehaviour` (what byte 232 does as the firmware reads it, nil without the event
channel) and `Configuration.soundLevelSupportedByReadback(written:readBack:)`; and
`defaultText(_:)`, the name an empty `device_name` or `trial_name` becomes, and `isBlank`, bytes
never written.

The files the firmware writes beside a data file: `SdCompanionKind.all` lists their kinds (`events`,
and `audio` with `.WAV` and `.AFP`), and `sdCompanionPath(_:kind:fileExtension:)` and
`sdDataPath(forCompanion:)` give the paths either way. `FileRecords.parseEventFile(_:)`,
`parseAudioWavHeader(_:fileLength:)` and `parseAudioFingerprintFile(_:)` read each into records of
named fields, its `header` first (a file that does not read throws `ShimmerLibraryError.refused` with
why). `SdDataFile` and `SdSession` have `buttonLogMode` and `audioMode`, configuration bytes 232 and
233 as the firmware acted on them for the file (nil until the header is read, and `audioMode` for a
Shimmer3).

C ABI 27's: `setRealTimeClockAt(_:)`, the device's clock set to a time in milliseconds since the
Unix epoch; `autoClock`, false to keep the library from setting the clock on its own at the
handshake and before a logging start; `inquire()` and `readCalibrationDump()`, the inquiry and the
calibration dump read again, each ending with one COMMAND_RESULT (0x01, 0x9A); and
`.factoryTestReportText`, the factory test's report as it comes. Written on Windows, not yet
compiled.

C ABI 28's: `setHandshakeCrcMode(_:)`, the checksum mode the handshake turns on, 0 none (SET_CRC
0 sent), 1 (the default) or 2 bytes, set before `connect`, and `handshakeCrcMode`, the setting; a
mode outside 0 to 2 throws `ShimmerLibraryError.invalidArgument`, as a refused setting throws
elsewhere in this binding. Written on Windows, not yet compiled.

C ABI 30's: what to tell a person about a device's calibrations, `calibrationWarnings` on
`LogAndStreamProtocol` (empty before the handshake) and on `SdDataFile` (empty until the header is
read), each a `CalibrationWarning` with a stable `key` and a `message` for the user. Today there is
one, `stale_ln_accel_default`: a Shimmer3 whose own low-noise accel calibration is the pre-2025
default record (offset 2253, sensitivity 92, the Kionix alignment), which reads about 17 % high, as
the Java driver warns of it. The record stays in force, so decoded values are unchanged: show the
warning once a connection. `SdSession` does not have it yet. Written on Windows, not yet compiled.

C ABI 31's: `DockProtocol.writeConfiguration(_:)` sets the device's clock to the wall clock first
(WRITE RTC_CFG_TIME, stamped when sent), as Consensys writes a docked device's configuration, even
when no chunk differs; a clock the device does not acknowledge ends the write with no chunk sent.
`DockProtocol.clockWithConfiguration` (true by default) turns that off, and a write takes it as it
is when called; setting it sends nothing. Written by hand on Windows, not compiled or run.

C ABI 32's: each streamed sample's time on the device's clock, as log-and-stream-common's
`docs/SHIMMER3_TIMEKEEPING.md` §7.1 places a stream on an absolute timeline.
`LogAndStreamProtocol.sensorClockTime` (false by default; set it before `connect`, since it takes
effect when the channels are next listed) gives a Bluetooth stream the `RealTime` channel, last of
the channels: calibrated, in milliseconds since the Unix epoch. The last clock read before the
stream (`readRealTimeClock`) anchors it, exact on a Shimmer3R, estimated on a Shimmer3, and on the
first packet's arrival without one; samples are spaced by the device's counter, and wraps a gap hid
are added back from the host's clock. `timeline`, nil until a stream's first sample is placed, says
how: a `Timeline` with its `TimelineSource` (`.host`, `.estimated`, `.exact`), `firstSampleMs`,
`uncertaintyMs`, `recoveredWraps`, `wrapMarginMs` and, from C ABI 37, `skewMs` (the device's clock
minus the host's at the clock read, NaN on the host's clock). Written by hand on Windows, not
compiled or run.

C ABI 33's: reconnecting after a lost link. A `Reconnector`, made when the link is lost
(`Reconnector(_:)` for the core's default policy: tries at 1 s, then 2, 4, 8 and every 15 s after
that, each allowed 30 s, until cancelled; or `Reconnector(policy:_:)` with a `Reconnector.Policy`),
is driven like the protocol: the host's monotonic time to every call, `tick(_:)` at `nextDeadline`,
and `attemptSucceeded(attempt:_:)` or `attemptFailed(attempt:_:)` for each try it started;
`cancel()` stops it. Each returns the `Reconnector.Action`s to do in order: `.startAttempt` (a new
link and a new protocol to the same device), `.abandonAttempt` (it overran, or was cancelled:
release it, then report it failed once it has unwound), `.attemptFailed` (with the wait to the next
try, nil when giving up), `.closeLateLink` (an abandoned try that connected anyway) and
`.finished` (`.connected`, `.cancelled` or `.gaveUp`). Once back, `planStreamResume(streamingBefore:
sdLoggingBefore:streamingAfter:sdLoggingAfter:)` says what to send (a `StreamResumeAction`): the
firmware stops the stream on a lost link and leaves an SD log running, so a stream comes back as a
stream, and as stream and log only when the status read after the reconnect says the log ended too;
with no status it never starts a second log. Written by hand on Windows, not compiled or run.

C ABI 50's: the clock drift, how fast a device's clock runs against this host's, measured over a
live link. The host reads the device's clock every so often and gives each reading to a
`ClockDriftMonitor`. `add(hostS:deviceS:roundTripMs:monotonicMs:)` takes this host's wall clock at
the middle of the read's round trip and the device's clock, both in seconds since the Unix epoch.
It also takes the round trip and this host's monotonic clock, both in milliseconds. `ppm` is the
least-squares slope of the device's clock less the host's against the host's time: positive for a
device that runs fast, nil until two readings at different times. `elapsedMinutes` is the time the
series spans. `add` returns a `ClockDriftEvent`: its `kind` is a `ClockDriftEventKind` (its
`rawValue` the C ABI's code) and its `stepS` the step's size in seconds. `.reading` is one more
reading. `.hostStep` is this host's wall clock set, seen as it and the monotonic clock disagreeing
by more than 0.5 s: the series starts again from this reading, and `hostSteps` counts it.
`.deviceStep` is the offset moving by more than 1 s, so the device's clock stepped: `deviceSteps`
counts it, and the reading stays in the series. `ClockDriftMonitor(deviceStepS:hostStepS:)` takes
other thresholds, in seconds. Call `rebaseline()` when the device's clock is written: the readings
go and the counts stay. `reset()` drops both. `readings` is the series, oldest first, each a
`ClockDriftReading`: `hostS`, `deviceS`, `roundTripMs`, `monotonicMs` and `offsetS`.
`csvRows(metadata:)` gives it as CSV rows without line endings: a `# name: value` row for each
`(name, value)` of `metadata` in its order, the names, then a row per reading. A monitor is freed
when it is released, as a `Reconnector` is. No I/O and no clock: the host owns the timer, the read
and both of its clocks.

*Added in C ABI 50 (DEV-1833). Tests: `Tests/ShimmerHostCoreTests/Abi50Tests.swift`. Not run on a
device: it needs none.*

C ABI 26's bytes the protocol last read, for a host with its own device model:
`LogAndStreamProtocol.calibrationDump`, the device's calibration dump as the handshake or the
read-back after a configuration or dump write read it (its two length bytes, then as many bytes as
they say), and `writeCalibrationDump(_:)`, which writes one in that form (chunks of 128 from address
0, then read back, ending as `writeCalibration` ends); `inquiryResponse`, the last inquiry reply's
payload after its opcode, and `inquiryChannelIds`, its channel IDs in packet order; `statusBytes`,
the last status's bytes as received, and `statusPushed`, whether the firmware pushed it unasked or
it answered a GET_STATUS the core sent, told by when it came. Each is nil until read. Written on
Windows and not compiled.

C ABI 24's SR number, the board's identity, programmed as Consensys's factory build does:
`LogAndStreamProtocol.writeExpansionBoard(boardId:revision:specialRevision:)` over Bluetooth (one
`.commandResult`, command 0x64, complete only if the board reads back as written) and
`DockProtocol.writeExpansionBoard(boardId:revision:specialRevision:)` over the dock (`.malformedReply`
where the page reads back otherwise), an ID of 0 or 255 refused unsent; and
`SrBoard.list(forHardwareVersion:)`, the boards to offer, "ECG/EMG/Resp (SR47)". Written on Windows
and not compiled.

C ABI 23's Verisense operations, button mode in two parts and host utilities. From READY a
`VerisenseSession` runs one operation at a time: `readCalibration()`, `writeCalibration(_:)`,
`max86xxxLedTest(_:)`, `debugCommand(_:arg0:arg1:)` (a `VerisenseDebugCommand`, with its library
`name`) and `runFactoryTestReport(hardwareMajor:hardwareMinor:hardwareInternal:suite:quietMs:)`
(given up after `VerisenseSession.reportQuietMs` of quiet by default). Each ends with one
`.verisenseOperationResult` (`Event.verisenseOperationResult`: a `VerisenseOperation`, the
`VerisenseDebugCommand` where it is one, `complete`, `message`); before it come
`.verisenseCalibration` (`Event.verisenseCalibration`: the block count, nil where the bytes do not
read as a blob, and the bytes), `.verisensePpgLedTestFailed` (`Event.ppgLedTestFailed`: a
`VerisensePpgLedTestFailure` and whether the board has a MAX86xxx, nil where it is not known; a
`.ppgComms` failure is a PPG that did not answer, not LEDs that are dead), `.verisenseDebugReply`
(`Event.verisenseDebugReply`), `.verisensePayloadCrcErrors` (`Event.payloadCrcErrors`, at most
`VerisenseSession.payloadCrcCheckMost`), `.verisenseFactoryTestReportText` (its `message`) and
`.verisenseFactoryTestReport` (`Event.verisenseFactoryTestReport`: a `FactoryTestOutcome` and the
report, for `FactoryTestReport.parseVerisense(_:)`).

`Configuration.splitButtonMode(_:)` reads a value of byte 232's `button_mode` as its two settings, a
`ButtonModeParts` (`recordsPresses`, and `logging`, a `ButtonLogging`), and
`joinButtonMode(recordsPresses:logging:)` gives the `ButtonMode` to set, nil where the firmware has
none for them together (`canRecordPressesWith(_:)`); `withPressRecording(_:userButtonEnable:)` turns
recording on in a value, and `buttonLoggingOptions()` lists the choices with their labels. A value
that is not a byte throws `ShimmerLibraryError.invalidArgument`.

`VerisenseUtilities` is what a host does around a Verisense: `pairingPin(_:)`,
`defaultPasskeyForId(_:)`, `parseAdvertisedName(_:)` (a `VerisenseAdvertisedName`),
`buildAdvertisedName(prefix:passkeyId:uniqueId:)`, `macIdFromName(_:)`, `deviceFileTag(_:)`;
`uploadBinaryFileName`, `calibrationFileName`, `parsedCsvFileName`, `sensorFolderSegments` (with the
folders `binaryFiles`, `calibrationParameters` and `sensorCalibration` under the sensor's),
`applyDuplicateSuffix(_:duplicateIndex:)` and `nextAvailableDuplicateFileName(_:existing:)`; and
`chargerStatusText` and `firmwareVersionText`. Where the library refuses, they throw
`ShimmerLibraryError.refused` with its reason; a number out of its field's range throws
`ShimmerLibraryError.invalidArgument`.

C ABI 25's recorded sensor, the core's (`bindings/HOST.md`): a Shimmer3 or Shimmer3R, a dock, a base
or a Verisense that answers from the conformance traces, for trying a host with no hardware.
`RecordedSensor(traces:name:minReplyMs:)` is one device (`answers`, a `RecordedProtocol`), which
lasts across the links a host opens to it; `link()` is a `TraceSensor` for one connection, opened
once (`open(onBytes:onLost:)`, `write(_:)`, `close()`), its bytes and its loss delivered on the
sensor's own serial queue. What a replay cannot give, the device keeps across its links: the link's
checksum mode (each link starts with none), its memory read back as written, its clock, its red LED
in the status, and the Bluetooth module's version after an update (`setVersionAfterUpdate(_:)`). Its
test hooks are the device's: `holdReplies(_:)` (a `HeldReplies`: `held`, `release()`),
`failNext(_:reply:)`, `push(_:)` and `drop(_:)`, each matching a write by the bytes it starts with or
its first byte. `moduleUpdate()` (`import ShimmerIf820`) is a `RecordedUpdateChannel`, the Bluetooth module's update channel
answering as a healthy IF820, shaped as `ModuleUpdateChannel` (which is in the BLE product, so the
package does not conform to it); `setUpdateOptions(_:)` makes it stall, write slowly, restart late or
refuse VERIFY. This binding only keeps time and moves bytes. It was written on Windows and has not
yet been compiled or run.

Calls throw `ShimmerLibraryError`: a configuration change refused (with the core's reason), an
argument it cannot pass on, or the core failing internally. A protocol failure (a timeout, an
unsupported device) is not thrown: it is an ERROR event and the FAILED state, as in every binding.

## Shimmer Capture

`examples/Capture` is Shimmer Capture on this binding, for macOS and iOS: the app every binding
ships (`bindings/CAPTURE.md`), in SwiftUI. See its README.

## BLE

The `ShimmerHostCoreBLE` product is a link over CoreBluetooth, as the Python binding's
`BleLink` is over bleak: it finds a unit by the start of its advertised name or its device name
(`ShimmerNames`, `bindings/HOST.md`: a Shimmer3 advertises `S3BLE-XXXX` while its device name is
`Shimmer3-XXXX`), finds its serial
service among those it offers (the Shimmer3R's IF820 CYSPP, or the Shimmer3's RN4678 transparent
UART), subscribes to it, and writes each protocol write in pieces the link carries.

```swift
import ShimmerHostCoreBLE

let link = BleLink()
try await link.open(name: "Shimmer3R-86F8",
                    onBytes: { chunk in /* to the protocol, on its queue */ },
                    onLost: { why in /* p.linkLost(reason: why) */ })
link.write(out.writes[0])
await link.close()
```

An app that uses it says why in its Info.plist (`NSBluetoothAlwaysUsageDescription`). It is what
the HIL through this binding runs on (`hil/swift-ble`).

`link.moduleUpdate()` is the Bluetooth module's update channel (`ModuleUpdateChannel`, Infineon's
OTA service beside the serial one: `bindings/HOST.md`), and `If820Update` (`import ShimmerIf820`)
the library's update to run over it. The package has no session yet: Shimmer Capture's
`DeviceSession.updateModule(image:)` runs one, with the refusals and the cancel `HOST.md` asks of a
session. The channel has only been compiled, not run on a device.

`DockProtocol` is the dock protocol (C ABI 17): what a Shimmer3R speaks over its USB-C port, and a
docked Shimmer3 over its dock's UART, driven as `LogAndStreamProtocol` is over a serial port the host
opens (`bindings/HOST.md`, the USB link). Each request ends with a `.dockResult` event (`Event.dock`,
a `DockRequest` and a `DockOutcome`); `editConfiguration()` edits what it read, and
`readNames(_:)` and `buildNames(_:)` read and build the name record in the expansion board's memory.
The binding has no USB link yet, and Shimmer Capture no USB connection (`examples/Capture/README.md`).

`SmartDockProtocol` is a multi-slot dock's own protocol (C ABI 18; `import ShimmerSmartDock`): a
Base6's or a Base15's command port, driven as `DockProtocol` is. `connect()` identifies the base
(`smartDockVersion`, `slotCount`); `readOccupancy()`, `readActiveSlot()`, `selectSlot(_:access:)`
(`.withoutSdCard` or `.withSdCard`) and `disconnectAllSlots()` each end with a `.smartDockResult`
event (`Event.smartDock`, a `SmartDockRequest` and a `SmartDockOutcome`), with `.occupancy`
(`Event.occupancy`), `.activeSlot` (`Event.activeSlot`) and `.smartDockRestarted` its own. Once a
select ends complete, after the slot has settled, the Shimmer's UART, the base's other port, is that
slot's: connect a new `DockProtocol` on it, and end it with
`linkLost(reason:)` before the next slot change (`bindings/HOST.md`). Shimmer Capture has no base
view yet.

## Tests

`Tests/ShimmerHostCoreTests/TraceReplayTests.swift` replays every conformance trace
(`conformance/`) through the binding, each a case of its own, the file records traces through
`FileRecords`, the button mode trace through `Configuration`'s button mode calls and the reconnect
traces through `Reconnector` and `planStreamResume`, and must
reproduce every line; `VerisenseVectorTests.swift` does the same for every Verisense vector file,
the host utilities' through `VerisenseUtilities`;
`APITests.swift` checks what the traces do not, as the Python binding's tests do, and
`RecordedSensorTests.swift` the recorded sensor's hooks, the state it keeps across links and its
update channel. CI runs them on
macOS, and compiles the package for iOS and its tests for the iOS Simulator, linked against the core.

C ABI 34: `LogAndStreamProtocol.configRewrittenRanges` (`RewrittenRange`). Written on Windows, not compiled.

C ABI 34: on `Configuration`, `sensorUnavailable(_:)`, `exgModes`/`exgMode`/`setExgMode(_:)`, `rateRows` and `settingGate(_:)`. Written on Windows, not compiled.

C ABI 34: `LogAndStreamProtocol.readConfiguration()`: a real re-read from the unit, replacing the held copy and ending with one `CommandResult` (0x8E, how many bytes differ from what was held). Written on Windows, not compiled.

C ABI 35: `LogAndStreamProtocol.writeRunningSettings(rateHz:sensors:gsrRange:internalExpPower:)`: the sampling rate, sensors, GSR range and internal expansion power set on the running device by their own commands, not a configuration write. Written on Windows, not compiled.

C ABI 36: `DockProtocol.calibrations`, `calibrationWarnings` and `configRewrittenRanges`: the docked device's calibrations (the configuration's blocks over the defaults), their warnings and the bytes its firmware rewrites, as `LogAndStreamProtocol` gives a connection's; empty before the configuration is read. Written on Windows, not compiled.

C ABI 37: `Timeline.skewMs`, the device's clock minus the host's at the clock read that anchored the stream (NaN on the host's clock), and the trace replay's six timeline values. Written on Windows, not compiled.

C ABI 38: a call made in a state that does not take it is refused unsent, a `.discarded` event saying why, and the protocol goes on (it failed the protocol before; an argument a call does not take still does); and `keepAlive`, false to turn off the status read that keeps a quiet READY link awake, as a host does for BLE, which does not slow when left quiet. None is read while the device logs to its SD card. Written on Windows, not compiled.

C ABI 39: `streamKeepAlive`, true to have the library write to the device every 2 s while streaming (DUMMY_COMMAND where the firmware takes it unanswered, otherwise a status read), off by default, for an Android Bluetooth Classic link, which Android puts into sniff mode once the phone has written nothing for 5 s. Written on Windows, not compiled.

C ABI 40: `firstStreamQuiet` on `LogAndStreamProtocol` has the first command after a Shimmer3R's handshake, whichever it is, wait until the host has written nothing to the device for 2.5 s; off by default. macOS reads a connected device's name by itself shortly after the app's writes stop, and a Shimmer3R that is busy then (streaming hard, sending an SD file, just after a logging start) often never answers it, after which no write leaves the Mac (DEV-1622). A command made 2.5 s or more after the handshake is not held, nor any command after a link's first, nor a Shimmer3; no event says a command is held, and the next deadline is when it goes. `BleLink.firstStreamQuiet` says whether a host turns it on: true on macOS, an iOS app run on a Mac included. Compiled and run on a Mac, and on a Shimmer3R (`bindings/TESTED.md`).

C ABI 41: `SpanProtocol()` (`import ShimmerNeuroLynq`), the NeuroLynQ Span, the USB dongle that polls NeuroLynQ's nodes over an 802.15.4 radio, on its own serial port (230400 baud, RTS on, DTR off; `bindings/HOST.md`), driven as `DockProtocol` is. `connect()` identifies the Span and reads its radio settings (`spanVersion`, `settings`: a `.spanSettings` event, `Event.spanSettings`); `readSettings()`, `writeSettings(SpanSettings(channel:group:address:windowTicks:))` and `spectrumScan()` (a `.spectrum` event, `Event.spectrum` in dBm from 2400 MHz, nil where unmeasured) go to the Span itself. `requestData`, `requestStatus`, `startRecording`, `stopRecording`, `stopAll`, `testCommand` (`SpanTest`), `sync` and `send` go to one node by its address or to every node (`SpanProtocol.broadcast`); a node's answer is a `.nodeData` (`Event.nodeData`) or `.nodeStatus` (`Event.nodeStatus`) event, any other frame a `.radioFrame`, each with its `Event.frame` (addresses, AM id, RSSI, the times and the payload). A command to every node ends once the nodes' slots are over: `setSweep(windowTicks:highestAddress:)` says how long. Every call but `connect()` ends with one `.spanResult` (`Event.span`: a `SpanRequest` and a `SpanOutcome`); one before READY, or with an argument not taken, ends `.notSent` and sends nothing, and a value that does not fit its field throws `ShimmerLibraryError.refusedCall`. `TraceReplayTests` replays the Span traces in `conformance/traces/` with the others, and `SpanTests` checks the typed events by name. There is no Span session or Capture support. Written on Windows, not compiled.
C ABI 42 added a NeuroLynQ node over its own link (`shimmer_host_core_neurolynq_node_*`), which this binding does not carry yet: it has no node type and does not replay `conformance/staged-traces/node/`.

C ABI 43 added no call. The core's recorded sensor answers writes in the order they were made, and hands a held answer over when the last reply before it is reported sent; `RecordedSensor` already carried out what that report returns.

C ABI 44 added no call either: every C name says its product family (`docs/C_ABI_RENAMES.md`), and the binding's calls use the new names. With it, the package split by product family (Modules, above), with `ShimmerHostCore` for what every device shares and `ShimmerLogAndStream`, `ShimmerSmartDock`, `ShimmerVerisense`, `ShimmerNeuroLynq` and `ShimmerIf820` for the families; the tests, Shimmer Capture and the Swift HILs import the families they use. Written on Windows, not compiled. Its test expects a library at C ABI 44.

C ABI 45: on `Configuration`, `boardSupport`, `buttonLogModeBehaviour`, `defaultText(_:)` and `isBlank`, and `Configuration.soundLevelSupportedByReadback(written:readBack:)`, what the configuration's device does with bytes 232 and 233, its default names, and whether its bytes were ever written. Written on Windows, not compiled.

C ABI 46: `CalibrationCodecs` (`import ShimmerLogAndStream`), calibrations apart from a device: `parseDump(_:)` and `dumpBytes(version:records:)` read and build a calibration dump, `parseRecord(_:sensitivityScale:)` and `record(_:sensitivityScale:)` an inertial sensor's 21-byte record, and `defaults(imu:sensorId:)` and `defaultCalibration(imu:sensorId:range:)` each sensor's defaults by `Imu`. `CalibrationCodecTests` checks them. Written on Windows, not compiled. Its test expects a library at C ABI 46.

C ABI 47: `Configuration.setExgRegisters(_:_:)` replaces one ExG chip's ten register bytes in the edit, which keeps the unit's calibrations and the button mode it was read in, where a `Configuration` made again from the bytes loses them; `if820Crc32(_:)` (`import ShimmerIf820`) is the CRC a module image is checked against; `if820UnsupportedReason` gives why a module may not be updated as an `If820Unsupported`; and `namesPlatform`, on the protocol and the dock, gives the `NamePlatform` that wrote the name record read.

C ABI 48: `bluetoothModuleLabel(_:)`, on the protocol and the dock, names the Bluetooth module as every app shows it (`IF820 v1.4.18.18 test_249`); `if820ModuleBuild(_:)` reads the Infineon test build the module runs; `if820UpdateOffered(banner:version:build:replaces:)` and `if820UpdateInstalled(banner:version:build:)` (`import ShimmerIf820`) say whether an image is an update for the module and when the module runs it; and `if820Unsupported(testBuild:)` and `if820UnsupportedReason(testBuild:)` refuse a test build's image to a Shimmer3R before LogAndStream v1.01.027 (`.buildNotReported`). `Abi48Tests` checks them. Written on Windows, not compiled.

C ABI 49: a docked unit's calibrations, which the dock does not give: they are on its card, in `/Calibration/calib_<the last four hex digits of its MAC>`. `Configuration.applyCalibrationDump(_:)` takes that file, so a range change writes the unit's own calibration for the new range; `setCalibrationForRange(sensorId:range:offset:sensitivity:alignment:calibTimeMs:)` types one for any range, which a file given later does not replace; and `calibrationDump`, nil until a dump was given, is the dump to write back to the same file after the configuration is written. `Abi49Tests` checks them on the recorded Shimmer3's dock, and `TraceReplayTests` replays the trace's `hostcalibrations` queries. Written on Windows, not compiled.

C ABI 51: `VerisenseSession.query(_:monotonicMs:)` (`import ShimmerVerisense`) asks a Verisense for its status, its clock or its BLE link's parameters, or for a faster BLE link, and `setTime(_:monotonicMs:)` sets its clock. Each ends with one query result. `Abi51Tests` checks them. Written on Windows, not compiled.

C ABI 53, a Verisense for production and service (`import ShimmerVerisense`): `VerisenseSession.writeProductionConfig(_:)` writes the unit's ID, name and passkey, as `VerisenseMessages.buildProductionConfig(verisenseId:hardwareMajor:...)` builds them; `runHardwareTest(_:hardwareMajor:hardwareMinor:hardwareInternal:)` runs one `VerisenseHardwareTest`, of which `.longTermFlash`, and so `.all`, erases a block of the logged data; `enterDfuMode(_:)` asks for the firmware update over the `VerisenseLink` given; `runThroughputTest(durationMs:)` measures the link (`Event.verisenseThroughput`); `uploadHubFirmware(_:link:)` gives a Pulse+'s algorithm hub a .msbl file, its old application erased at the start; and `stopFactoryTestReport()` stops the report under way. `VerisenseDebugCommand` has the erases of the operational and production configurations, the pending events and all the logged data, and `.retireFlashBlock`, which takes a block of its flash out of use for good; and `VerisenseQuery` the pending events, the event log (which reading empties), the record buffers, the clock's schedule, the flash lookup table, and either configuration read again. `Abi53Tests` checks them.
