# shimmer-host-core for Android

The Java binding (`../java`) as an Android library (AAR), with `libshimmer_host_core.so` built for
each Android ABI: `arm64-v8a`, `armeabi-v7a` and `x86_64`. It compiles the Java binding's own
sources, so Android and the desktop share one binding, and JNA loads the library as on the desktop,
through JNA's Android build.

Its packages are the Java binding's, one for each product family (`../java/README.md` has the
imports):

| Product | Package |
|---|---|
| Shimmer3, Shimmer3R, and a Shimmer in its dock | `com.shimmerresearch.hostcore.logandstream` |
| Consensys Base6, Base15 | `com.shimmerresearch.hostcore.smartdock` |
| Verisense | `com.shimmerresearch.hostcore.verisense` |
| NeuroLynQ: the Span and its nodes | `com.shimmerresearch.hostcore.neurolynq` |
| A Shimmer3R's Bluetooth module (IF820) | `com.shimmerresearch.hostcore.if820` |
| What more than one family uses (`Event`, `State`, `Reconnector`, `ClockDriftMonitor`, `RecordedDevice`, ...) | `com.shimmerresearch.hostcore` |

An event's family value comes from that family's class: `DeviceStatus.of(event)` for a STATUS,
`SdResult.of(event)` for an SD_RESULT, `SmartDockResult.of(event)`, `SpanResult.of(event)` and so on.
The smart dock's names say SmartDock, as the C ABI's do: `SmartDockResult`, `SmartDockVersion`,
`getSmartDockVersion()` and the `SMARTDOCK_RESULT` and `SMARTDOCK_RESTARTED` events were
`BaseResult`, `BaseVersion`, `getBaseVersion()`, `BASE_RESULT` and `BASE_RESTARTED`.

The transport is the app's: Android's own Bluetooth (`BluetoothGatt`, or a library over it) passes
each notification to `LogAndStreamSession.onBytes` and writes what the session asks it to write.

Android 7.0 (API 24) or later: `LogAndStreamSession` uses `java.util.function`.

## Build

Needs the Android SDK (`ANDROID_HOME`, or `sdk.dir` in `local.properties`) with NDK
`30.0.16248370`, JDK 17 or later, and cargo-ndk with the Android Rust targets:

```
cargo install cargo-ndk
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
./gradlew assembleRelease          # build/outputs/aar/shimmer-host-core-android-release.aar
```

`assembleRelease` runs cargo-ndk itself. The 64-bit libraries are linked for 16 KB pages, as
Google Play requires.

## Test

With an emulator or a device connected (`adb devices`):

```
./gradlew :connectedDebugAndroidTest
```

This replays every conformance trace and Verisense vector file (`../../conformance/traces` and
`../../conformance/verisense`, packaged as the test app's assets) through the binding on the device,
with the library built for its ABI, through the same replays as the desktop's `TraceReplayTest` and
`VerisenseVectorsTest`. The Java binding's Verisense classes (`VerisenseMessages`,
`VerisensePayload`, `VerisenseOperationalConfig`, and for its data `VerisenseDataStream`,
`VerisenseDataFile` and `VerisenseDataBlock`) come with it, as every other class does, C ABI 29's
`ppgNeedsAlgorithmHub()` and `algorithmHubIssues()` among them.

So do C ABI 19's: `SdSession`, which reads a logging session's files (`000`, `001`, ...) one after
another as one recording, `SdSession.chooseFiles` choosing them from the folder's names, and returns
a file refused as an ERROR event rather than throwing, since the session goes on;
`FactoryTestReport.parse`, which reads a FACTORY_TEST_RESULT's report test by test (the report's
fields, each test's number, test, verdict, detail and values, and the failed tests the mask the
firmware meant names); and `LogAndStreamProtocol.startStreamingAndLogging` and
`stopStreamingAndLogging`. `startFactoryTest` reads the device's status first, and does not send the
test to a device that is sensing. The instrumented tests replay the SD session and factory report
traces through the same `TraceReplayTest.replay`.

And C ABI 20's, for a Verisense: `VerisenseSession`, a Verisense on one link (its bootstrap, streaming,
the operational configuration's write with the comms interlock and the Bluetooth-off guard, and the
logged data's transfer), fed and drained as `LogAndStreamProtocol` is, each call returning its writes
(each with or without response) and events, with `VerisenseConnectRetry` deciding whether to try a
connection again; `VerisenseDfu`, the firmware update over the bootloader's USB port or BLE service
and the buttonless entry into it, drained of steps as `If820Update` is, with `VerisenseDfuAttempts`
and `VerisenseMessages.Request.WRITE_DFU_MODE` and `usbDfuRefused` for the way in;
`VerisenseCalibration`, the device's calibration blob, read or seeded, which
`VerisenseDataStream.setCalibration` and `VerisenseDataFile.read(file, calibration)` decode with; and
`FactoryTestReport.parseVerisense`, a Verisense's factory test report in the same shape as a
Shimmer's. The instrumented tests replay the Verisense session and DFU traces and the calibration
and firmware update vectors through the same replays.

And C ABI 21's, shared with the Java binding: `LogAndStreamProtocol.setCrcMode`, `getCrcMode` and
`getCrcFailures` (the link's checksum mode); `updateCalibrationDump` (the calibration dump applied
again); `readConfigurationMemory`, `writeConfigurationMemory`, `readExpansionBoardMemory`,
`writeExpansionBoardMemory` and `getMemoryRead` (memory by address, a `MemoryRead`); `configure` and
`editOlderConfiguration` (a Shimmer3 before LogAndStream v0.5.4, configured by its settings' own
commands); and `DockProtocol.readClockSetTime`, `getClockSetTime`, `writeExpansionBoardId` and
`enterBootloader`, with `DockResult.Request` 8 to 10. The instrumented tests replay their traces with
the rest.

And C ABI 22's, shared with the Java binding, for the event channel (the user button's and the TTL
input's edges, each with its own time) and a Shimmer3R's audio recording:

- **The calls:** `LogAndStreamProtocol.probeEventChannel`, `setEventStream` and
  `readEventChannelStatus`, and `probeAudio` and `readAudioStatus`. `getEventChannel` and `getAudio`
  say what the device answered, null until it has been asked. `LogAndStreamSession` has the same
  five calls and keeps the two answers.
- **Their events:** `EVENT_STREAM_RESULT` (`EventStreamResult.of(event)`), `EVENT_RECORD`
  (`EventRecord.of(event)`), `EVENT_CHANNEL_STATUS` (`EventChannelStatus.of(event)`),
  `AUDIO_SUPPORT` (`Event.audioSupport`, null if the probe could not finish) and `AUDIO_STATUS`
  (`AudioStatus.of(event)`). A STATUS has eleven values, and its
  `DeviceStatus` has `audioRecording` and `audioFault`, null where the firmware does not say.
- **Configuration bytes 232 and 233:** a connected device's `editConfiguration()` offers their
  settings once the device has said it has them, so probe first and take the configuration again.
  For bytes read some other way, `Configuration.setEventChannel` and `setAudio` say so.
  `Configuration.applyFirmwareRules(protocol)` makes the firmware's own checks before a write, and
  returns how many bytes it changed. Raw audio records speech: `Configuration.audioModeRecordsSpeech`
  says which modes keep it, so that an app asks the user before writing one. Shared with the Java
  binding, C ABI 45's: `boardSupport()` (a Shimmer3R's SR48-6-0 board neither records presses nor
  has the TTL input), `buttonLogModeBehaviour()` (what byte 232 does as the firmware reads it, null
  without the event channel), `Configuration.soundLevelSupportedByReadback(written, readBack)`,
  `defaultText(key)` (the name an empty `device_name` or `trial_name` becomes) and `isBlank()`.
- **Calibrations apart from a device (C ABI 46):** shared with the Java binding,
  `CalibrationCodecs.parseDump` and `dumpBytes` read and build a calibration dump, `parseRecord`
  and `record` an inertial sensor's 21-byte record, and `defaults(imu, sensorId)` and
  `defaultCalibration(imu, sensorId, range)` give each sensor's defaults by `CalibrationCodecs.Imu`.
- **C ABI 47,** shared with the Java binding: `Configuration.setExgRegisters(chip, registers)`
  replaces one ExG chip's ten register bytes in the edit; `If820Update.crc32(data)` is the CRC a
  module image is checked against; `getIf820UnsupportedReason()` gives why a module may not be
  updated as an `If820Unsupported`; and `getNamesPlatform()`, on the protocol and the dock, gives
  the `NamePlatform` that wrote the name record read.
- **C ABI 48,** shared with the Java binding: `bluetoothModuleLabel(text)`, on the protocol and the
  dock, names the Bluetooth module as every app shows it (`IF820 v1.4.18.18 test_249`);
  `if820ModuleBuild(banner)` reads the Infineon test build the module runs;
  `If820Update.updateOffered(banner, version, build, replaces...)` and `updateInstalled(banner,
  version, build)` say whether an image is an update for the module and when the module runs it;
  and `getIf820Unsupported(testBuild)` and `getIf820UnsupportedReason(testBuild)` refuse a test
  build's image to a Shimmer3R before LogAndStream v1.01.027 (`BUILD_NOT_REPORTED`).
- **C ABI 49,** shared with the Java binding: `Configuration.applyCalibrationDump(bytes)` gives a
  docked unit's configuration its card's calibration file (`Calibration/calib_<the MAC's last four
  hex digits>`), so a range change writes the unit's own calibration for the new range, and returns
  how many records it took; `setCalibrationForRange(sensorId, range, offset, sensitivity, alignment,
  calibTimeMs)` types a sensor's calibration for any of its ranges; and `getCalibrationDump()` is the
  dump to write back to the card after a docked write, null until one was given. Android has no USB
  link yet, so it has no docked configuration to give one to.
- **C ABI 50,** shared with the Java binding: `ClockDriftMonitor` measures how fast a device's
  clock runs against the phone's. `add(hostS, deviceS, roundTripMs, monotonicMs)` takes each
  reading of the device's clock and says whether it showed the phone's clock being set or the
  device's clock stepping; the fit is in ppm. `bindings/java/README.md` has the rest.
- **C ABI 51,** shared with the Java binding: `VerisenseSession.query(query, nowMs)` asks a Verisense
  for its status, its clock or its BLE link's parameters, or for a faster BLE link, and
  `setTime(timeMs, nowMs)` sets its clock. Each ends with one VERISENSE_QUERY_RESULT.
- **C ABI 53,** shared with the Java binding: what a bench or a service tool asks of a Verisense.
  `VerisenseSession.writeProductionConfig` writes the unit's identity, which
  `VerisenseMessages.buildProductionConfig` builds from its fields; `runHardwareTest`,
  `enterDfuMode`, `runThroughputTest` and `uploadHubFirmware` are operations too, each ending with
  an `OPERATION_RESULT`; and `stopFactoryTestReport` stops a report under way. There are five more
  debug commands and seven more queries. Several erase something, so ask the user first: the
  long-term flash's hardware test, and so `ALL`, erases a block of the logged data,
  `ERASE_LOGGED_DATA` all of it, `RETIRE_FLASH_BLOCK` takes a block of its flash out of use for good, `uploadHubFirmware` the algorithm hub's application until the
  upload finishes, and reading the event log empties it on the device.
- **The files written beside a data file:** `FileRecords.parseEventFile`, `parseAudioWavHeader`
  (with the whole file's length, where it is known) and `parseAudioFingerprintFile` give a file's
  records with their fields by key, or `getRefusal()` for a file that does not read.
  `SdCompanionKind.all()` lists the kinds and their extensions, and
  `LogAndStreamProtocol.sdCompanionPath` and `sdDataPathForCompanion` give the paths either way.
  `SdDataFile` and `SdSession` have `getButtonLogMode` and `getAudioMode`, the two bytes as the
  firmware acted on them for a file.

The instrumented tests replay their traces, the file records traces among them, with the rest.

And C ABI 27's, shared with the Java binding: `setRealTimeClockAt(atMs, ...)`, the device's clock
set to a time in milliseconds since the Unix epoch; `setAutoClock(false)` and `isAutoClock()`, the
library kept from setting the clock on its own at the handshake and before a logging start;
`inquire(...)` and `readCalibrationDump(...)`, the inquiry and the calibration dump read again, each
ending with one COMMAND_RESULT (0x01, 0x9A); and `Event.Type.FACTORY_TEST_REPORT_TEXT`, the factory
test's report as it comes. `LogAndStreamSession` has `setRealTimeClock(atMs)`, `setAutoClock`,
`inquire()` and `readCalibrationDump()`.

And C ABI 28's, shared with the Java binding: `setHandshakeCrcMode(mode)` and
`getHandshakeCrcMode()`, the checksum mode the handshake turns on (0 none, 1 the default, or 2
bytes), for an app that wants its own mode without a second `setCrcMode` once READY.
`LogAndStreamSession.setHandshakeCrcMode` before `connect`.

And C ABI 30's, shared with the Java binding: what to tell a person about the device's
calibrations. `LogAndStreamProtocol.getCalibrationWarnings()` lists them afresh from what the
handshake or the last write read (empty before the handshake), each a `CalibrationWarning` with a
stable `key` and the `message` to show; `LogAndStreamSession.getCalibrationWarnings()` keeps them
with the calibrations, and `SdDataFile.getCalibrationWarnings()` gives the same for a file's header
(empty until it is read). Today there is one, `CalibrationWarning.STALE_LN_ACCEL_DEFAULT`
(`stale_ln_accel_default`): a Shimmer3 whose own low-noise accel calibration is the pre-2025
default record (offset 2253, sensitivity 92, the Kionix alignment), which reads about 17 % high, as
the Java driver warns of it (SensorKionixAccel). The record stays in force, so decoded values are
unchanged: an app shows the warning, once a connection, and the user recalibrates. The
instrumented tests replay its traces with the rest.

And C ABI 31's, shared with the Java binding: `DockProtocol.writeConfiguration` now sets the
device's clock to the wall clock first (WRITE RTC_CFG_TIME, stamped when sent), as Consensys writes
a docked device's configuration (BasicDock.CallableWriteConfig), even when no chunk differs. If the
device does not acknowledge the clock, no chunk is sent. The result's message starts "the clock set
to the wall clock, then " or "the clock not set, so ". `DockProtocol.setClockWithConfiguration(false)`
turns that off, and `isClockWithConfiguration()` reads it. It is on by default, sends nothing, and a
write takes the setting as it is when called. The instrumented tests replay its traces with the
rest.

And C ABI 32's, shared with the Java binding: each streamed sample's time on the device's clock, as
log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md (section 7.1) places a stream on an absolute
timeline. `LogAndStreamProtocol.setSensorClockTime(true)` gives a Bluetooth stream the `RealTime`
channel (calibrated, ms since 1970), the last of the channels, and `isSensorClockTime()` reads it.
It is off by default, sends nothing, and takes effect when the channels are next listed, so an app
sets it before `connect`. The last clock read before the stream (`readRealTimeClock`) anchors it:
exactly on a Shimmer3R, whose packet timestamp is the low 24 bits of that clock; estimated on a
Shimmer3, from the read's midpoint against the packet with the least delay in the stream's first
500 ms (its first samples held until then), half its round trip the uncertainty; and, with no read since the
clock was last set or a clock never set, on the first packet's arrival on the host's clock. A gap
longer than half the counter's period has its hidden wraps added back from the host's clock, and
`Timestamp` is left as the Java driver computes it. `getTimeline()` says how the stream was placed:
a `Timeline` with its `source` (`TimelineSource.HOST`, `ESTIMATED` or `EXACT`), `firstSampleMs`,
`uncertaintyMs` (NaN for the host's clock), `recoveredWraps`, `wrapMarginMs` (exact only, NaN
otherwise) and, from C ABI 37, `skewMs` (the device's clock minus the host's at the clock read, NaN
for the host's clock), or null before a stream's first sample is placed. `LogAndStreamSession` has
`setSensorClockTime` and `getTimeline()`. The instrumented tests replay its traces with the rest.

And C ABI 33's, shared with the Java binding: reconnecting after a lost link. A `Reconnector`, made
when the link is lost (`new Reconnector(nowMs)` for the default policy: tries at 1 s, then 2, 4, 8
and every 15 s after that, each allowed 30 s, until cancelled; or `new Reconnector(policy, nowMs)`
with a `ReconnectPolicy`, whose `maxAttempts` and `maxDurationMs` are null for no limit), is driven
like the protocol, with the app's monotonic time to every call: `tick(nowMs)` at
`getNextDeadline()` (-1 when nothing is due), and `attemptSucceeded(attempt, nowMs)` or
`attemptFailed(attempt, nowMs)` for each try it started; `cancel()` stops it. Each call returns a
`List<ReconnectAction>`, to act on in order: its `kind` (`START_ATTEMPT`: open a new link to the
same device, by its BLE address or the same serial port, and run the handshake with a new
`LogAndStreamProtocol`; `ABANDON_ATTEMPT`: release that try, for its `reason`, `TIMEOUT` or
`CANCELLED`, and report it failed once it has unwound; `ATTEMPT_FAILED`, `timedOut` or not, with
`nextDelayMs` to the next try or -1 when giving up; `CLOSE_LATE_LINK`: close a link that connected
after its try was abandoned; and `FINISHED`, with its `outcome`, `CONNECTED`, `CANCELLED` or
`GAVE_UP`), and its `attempt`. Once back, `StreamResumeAction.plan(streamingBefore,
sdLoggingBefore, statusAfter)` says what to send, a `StreamResumeAction`: `NONE`,
`START_STREAMING`, or `START_STREAMING_AND_LOGGING`. The firmware stops the stream on a lost link
and leaves an SD log running, so a log is started again only when the status read once back
(`readStatus`) says it ended: never without one (`statusAfter` null, or `sdLoggingAfter` null in
the overload that takes the two values as `Boolean`s). `LogAndStreamSession` does not reconnect by
itself: a session whose link is lost stays ended, and an app that reconnects drives a `Reconnector`
and opens each try's link itself, as the example app does (below). The instrumented tests replay
the reconnect traces with the rest.

And C ABI 26's, shared with the Java binding: the bytes the protocol last read, for a host with its
own device model. `LogAndStreamProtocol.getCalibrationDump()` is the device's calibration dump as
the handshake or the read-back after a configuration or dump write read it (its two length bytes,
then as many bytes as they say), and `writeCalibrationDump(bytes, ...)` writes one in that form
(chunks of 128 from address 0, then read back, ending as `writeCalibration` ends);
`getInquiryResponse()` is the last inquiry reply's payload after its opcode, and
`getInquiryChannelIds()` its channel IDs in packet order; `getStatusBytes()` is the last status's
bytes as received, and `getStatusPushed()` whether the firmware pushed it unasked or it answered a
GET_STATUS the core sent, told by when it came. Each is null until read.

And C ABI 24's, shared with the Java binding: the SR number, the board's identity, programmed as
Consensys's factory build does. `LogAndStreamProtocol.writeExpansionBoard(boardId, revision,
specialRevision)` writes the whole 16-byte page over Bluetooth and reads it back (one
`COMMAND_RESULT`, command 0x64, complete only if the board reads back as written);
`DockProtocol.writeExpansionBoard` does it over the dock (`MALFORMED_REPLY` where the page reads
back otherwise). An ID of 0 or 255 is refused unsent. `SrBoard.listFor(hardwareVersion)` lists the
boards to offer, "ECG/EMG/Resp (SR47)".

And C ABI 23's, shared with the Java binding:

- **A Verisense session's operations:** from READY, one at a time, `VerisenseSession.readCalibration`,
  `writeCalibration`, `max86xxxLedTest`, `debugCommand` (a `VerisenseSession.DebugCommand`, with its
  arguments for the LED test and the power-consumption test) and `runFactoryTestReport` (the board's
  hardware version and the suite, given up after `REPORT_QUIET_MS` of quiet unless the host has
  another). Each ends with an `OPERATION_RESULT` (`operation`, an `Operation`, and `debugCommand`
  for a debug command); before it come `CALIBRATION` (`calibrationBlocks` and the blob's `bytes`),
  `PPG_LED_TEST_FAILED` (`ppgLedTestFailure` and `hasMax86xxx`: a `PPG_COMMS` failure is a PPG bus
  fault, not dead LEDs), `DEBUG_REPLY`, `PAYLOAD_CRC_ERRORS` (`bankIndexes`, at most
  `PAYLOAD_CRC_CHECK_MOST`), and `FACTORY_TEST_REPORT_TEXT` as the report comes, then
  `FACTORY_TEST_REPORT` (`factoryTestOutcome` and the whole report).
- **The button mode in two parts:** `Configuration.splitButtonMode` gives a value of byte 232 as
  whether presses are recorded and what a press does to logging (a `ButtonLogging`);
  `joinButtonMode` joins them into the mode to set (`BUTTON_MODE_LEGACY` to `BUTTON_MODE_RECORDED`),
  null where the firmware has none; `canRecordPressesWith`, `withPressRecording` and
  `buttonLoggingOptions` (the choices, with labels) are there for a settings screen.
- **A Verisense host's utilities:** `VerisenseUtilities`, for finding a unit by its advertised name
  (`parseAdvertisedName`, `buildAdvertisedName`, `macIdFromName`), pairing (`pairingPin`,
  `defaultPasskeyForId`), naming what it syncs (`uploadBinaryFileName`, `calibrationFileName`,
  `parsedCsvFileName`, `sensorFolderSegments` with `BINARY_FILES`, `CALIBRATION_PARAMETERS` and
  `SENSOR_CALIBRATION`, `applyDuplicateSuffix`, `nextAvailableDuplicateFileName`, `deviceFileTag`),
  `chargerStatusText` and `firmwareVersionText`. A refusal throws IllegalArgumentException with the
  library's reason.

The instrumented tests replay the operations' traces, the button mode trace and the utilities'
vectors with the rest.

And C ABI 25's, shared with the Java binding: `RecordedDevice`, the recorded sensor (`HOST.md`), a
device that answers from conformance traces given as texts, for trying a host with no hardware. It
is one device across the links a host opens to it (`link()`, a `RecordedDevice.Link`: `open` with a
`Receiver`, `write`, `close`), and keeps what a replay cannot give: the link's checksum mode, its
memory read back as written, its clock, its red LED, and the module's version after an update
(`setVersionAfterUpdate`). Its test hooks are `holdReplies` (a `Hold`: `held`, `release`),
`failNext`, `push` and `drop`; `Link.moduleUpdate()` is its module update channel, a healthy IF820
unless `setUpdateOptions` says otherwise. What it answers is the library's; the class keeps time,
on a thread of its own, and moves bytes. The desktop's `RecordedDeviceTest` reads the traces from
the checkout, so the instrumented tests leave it out.

## Shimmer Capture, the example app

`capture/` is an app over this library, doing what `bindings/CAPTURE.md` has every Capture app do,
for one device at a time: a Shimmer3 or Shimmer3R over Android's own Bluetooth (BLE), or the
recorded sensor. The library runs the protocol. The app's `GattLink` only moves bytes between
`BluetoothGatt` and the binding's `LogAndStreamSession`, and `Device` runs the session, waiting for
each command's result and keeping the figures, with no Android views, so that the check runs it as
the app does.

- **Devices and links:** a scan lists the Shimmers in range by `HOST.md`'s rule; connect asks for
  MTU 517, notifications, and the connection priority and PHY chosen on screen, which can change
  while connected. **The recorded sensor** is listed first: a Shimmer3R answered from the
  conformance traces `CAPTURE.md` names, for trying the app with nothing on the desk. It is the
  library's (the binding's `RecordedDevice`, C ABI 25, `HOST.md`); the app's `RecordedSensor` is a
  connection to it, and the app keeps one device across its connections (it carries the traces as
  assets). It keeps what a device keeps: a configuration, calibration or names written read back as
  written, its clock runs from when the handshake set it, its red LED shows in its status, and its
  link checksum is what the app asked for; the inquiry and the stream stay as recorded. Its module
  update channel answers as a healthy IF820. Connect on the device already connected only says so.
- **What each device shows:** every figure of `CAPTURE.md`'s table (the link with its MTU, interval
  and PHY, the state, the rate, Rx /s, samples, missing, reception, PRR, delay now and worst, the
  last sample and stalled, battery, link lost, errors, data rate, hardware and firmware), then the
  battery's volts, percent and charger, the status's flags, the red LED, whether the firmware has
  the event markers and audio recording (yes, no, or not asked yet), the status's two audio flags
  (Recording audio, Audio fault) where it records audio, the MAC, the Bluetooth module by the
  library's label for the text read (`bluetoothModuleLabel`: `IF820 v1.4.18.18`, or `not reported`
  for a module that gave none; the log's line has the module's own text after it, in brackets),
  the clock with its difference from the phone's, the drift and the last factory test.
- **Commands:** start and stop with the plot (each button or TTL edge and each loss of edges the
  device sends while it streams drawn on it as a dashed line in its input's colour, with the
  library's words for it, a label within 40 dp of the one before left out, the last 500 kept and
  emptied with the samples), read battery and status, the sampling rate, the
  data-rate test (5, 10 or 30 s, with the steady rate), the factory self-test with each suite (its
  report shown with PASS, FAIL and WARNING picked out, saved and shared), read and set the clock,
  the clock drift (every 1, 10, 30 or 60 s, saved as CSV), the red LED, the Bluetooth module's
  version, start and stop SD logging, and the SD configuration file. Commands run one at a time;
  the factory test holds the device, and the others wait.
- **Record to CSV**, as `CAPTURE.md`'s Files has it, into the app's own storage
  (`Android/data/com.shimmerresearch.hostcore.capture/files/`, which a computer also reaches
  over USB), each file shared from the app.
- **The configuration editor, calibration, the event markers and audio, the names and the SD
  card**, each a section of the screen, as `CAPTURE.md` describes them. Once the names are read,
  the names view says which platform wrote the record (`getNamesPlatform`: `Written by: Shimmer3R`),
  whether the record is valid or not. Write makes the firmware's
  own checks on the edit first and shows how many bytes they changed, and asks before writing an
  Audio Recording that keeps raw audio where the device's does not already. The firmware is asked
  at READY whether it has the event markers and records audio; where it has them the markers are
  turned on and off, each record listed the newest first (the last 200, with the count the link
  lost, and Clear), and the two statuses read. Save as CSV writes every record since the list was
  cleared as `events_<live or file>_<UTC time>.csv` into the app's storage and shares it; Open a
  file reads an event file (no extension), a WAV (`.WAV`) or a fingerprint file (`.AFP`), picked
  with the system's file picker and chosen by its extension in any case, and shows its header's
  fields (and a fingerprint file's CHUNK and LANDMARK counts) or the library's refusal, an event
  file's records then listed in place of the live ones until a live record arrives. The SD card's
  downloads go under `SD card/` in the app's storage; with Consensys backup layout off each data
  file brings the event file, WAV and fingerprint file written beside it, each verified and deleted
  with it, and with the layout on the view says how many stayed on the card.
- **The ExG card** (`CAPTURE.md`, "The ExG card"), on an ExG board, in place of the ExG sensors: Off
  and each of the board's modes as radio buttons (custom only while the chips hold it), what the
  chips hold, the gain and resolution, and under an **Advanced** header
  that expands when tapped the rest of the ExG settings and the two chips' register banks
  (configuration bytes 10-19 and 20-29) as editable hex, each with Set; a bank that is not 10 bytes
  of hex is refused and changes nothing. The settings list leaves the ExG settings to the card. The
  configuration editor also shows the sensors the board does not carry, greyed with the library's
  reason ("Not on this board"), the settings the library holds back with why ("Held back"), and each
  enabled sensor's rate against the sampling rate. The calibration section shows the library's
  calibration warning (a Shimmer3's low-noise accelerometer still on the pre-2025 default) while
  there is one, and the log says it once a connection. `ExgCard` and `FormRows` are the same classes
  as the Swing app's, with no Android views. The card has been exercised only by its JVM tests, on a
  configuration taken as an SR47 board's, never on a real ExG board or a phone.
- **Read from device**, in the configuration editor: the configuration read again from the sensor
  (the library's `readConfiguration`, C ABI 34), the app's copy and the edit replaced with it, and
  the bytes that differ from what the app held said (the first eight offsets, and how many more);
  with unsaved edits it asks first, and a no reads nothing. **Save .bin** writes the configuration
  as edited, not as the sensor holds it, to `<platform>_<MAC's last four>_config_<date>_<time>.bin`
  in the app's storage, and offers to share it. **Load .bin** takes a file picked with the system's
  file picker in place of the edit: one of another length than this sensor's configuration is
  refused and changes nothing, and a loaded image reaches the sensor only by Write, which asks
  first, naming the file. After a complete write the configuration read back is compared with what
  was written, apart from the bytes the firmware rewrites, which the library lists
  (`getConfigRewrittenRanges`: the MAC address and the configuration-file flag's bit), and the
  editor and the log say "Verified: ...", or how many bytes read back differently and the first
  one's offset. There is no hex view yet. `ConfigImage` holds the rules, the same class as the
  Swing app's, with no Android views. None of it has run on a phone: the file picker, the share
  sheet and the dialogs were compiled, not opened.
- **Reconnecting automatically** (`CAPTURE.md`, "Reconnecting automatically"): when the BLE link, or
  the recorded sensor's, drops without Disconnect, the app connects again by itself to the same
  device (the `BluetoothDevice` it connected, with no scan) and puts back what was running.
  **Reconnect automatically if the link drops**, under the link's state, is on unless turned off,
  and remembered (the activity's preferences). The tries are timed by the library's `Reconnector`:
  1 s after the drop, then 2, 4, 8 and every 15 s, each allowed 30 s; a try is the connect a
  device's row runs, and one that overruns or is cancelled has its link closed, which ends a
  connect that never settles, as has one that connects after that. A banner says what is happening
  ("The link dropped. Reconnecting over BLE (try 2)...", then the next wait after a failed try),
  with **Cancel**; Disconnect reads Cancel for the whole reconnect, and a device's row only says a
  reconnect is running. Once back, the status is read and the library's plan
  (`StreamResumeAction.plan`) says what to start: the stream, and the SD log too only if the
  status says the log ended with the link (the stream, then the log's own start, as the binding's
  session has no command for both at once). A recording that was open was saved when the link
  dropped, and goes on in a new file. A connection on which the Bluetooth module's update has run
  is not reconnected: the update drops the link itself. `AutoReconnect` is the same class as the
  Swing app's, with no Android views. It has run only against the recorded sensor on the JVM, whose
  link the tests drop; never on a phone, and never over BLE.
- **The Bluetooth module's update** over the app's BLE link: `GattLink` reaches the IF820's OTA
  service on the same connection, and `ModuleUpdate` runs the binding's `If820Update` over it. The
  image is picked with the system's file picker; nothing is bundled. Once picked it is shown by its
  name, its size and its CRC-32 (`If820Update.crc32`: `if820.bin, 1.3 KB, CRC-32 5d8caf24`), to
  check against the CRC the image's source gives. Where the library says the module may not be
  updated and a firmware update would allow it (`getIf820UnsupportedReason`: not LogAndStream, or
  LogAndStream too old), its reason ends `: update the firmware first`.

The app's `LogAndStreamSession` calls `query`, which asks the protocol on its own thread what the
session keeps no copy of: the name record and the platform that wrote it, a name's preview, an SD
file's backup path, the Bluetooth module's label, why the module may not be updated, a
configuration to edit, the firmware's checks made on one.

**Not here yet,** of what `CAPTURE.md` asks:

- **Bluetooth Classic and USB, and a multi-slot base:** the AAR has the dock protocol
  (`DockProtocol`, C ABI 17) and the base's (`SmartDockProtocol`, C ABI 18), their traces replayed
  by the instrumented tests, but reaching a Shimmer3R's USB-C port or a base needs a USB serial
  driver, which the app does not have yet; Classic needs an RFCOMM link of its own.
- **The configuration image's hex view,** with the bytes that differ from the sensor's marked.
- **The plot's window (5, 10 or 30 s), raw values and Clear,** and the **Reception** chart: the
  plot shows the last 1024 calibrated samples of the panel chosen.
- **The event log's filter and saving, and Copy summary:** the log shows the last 200 lines.
- **A Verisense**, which no app connects to yet.

```
./gradlew :capture:assembleDebug
adb install -r capture/build/outputs/apk/debug/capture-debug.apk
```

CI builds the same APK on every push (the `host-core-capture-apk` artifact). The app asks for
the Bluetooth permissions itself before it first scans: location up to Android 11 (with location
turned on), Nearby devices from Android 12. The recorded sensor needs none.

### Checked with no hardware

`CaptureCheck` drives every command against the recorded sensor, as `CAPTURE.md`'s "Checked with no
hardware" lists them, through the app's own `Device`, and fails on any error. It runs two ways:

```
# On a phone or an emulator, with no Bluetooth:
./gradlew :capture:connectedDebugAndroidTest -Pandroid.testInstrumentationRunnerArguments.class=com.shimmerresearch.hostcore.capture.CaptureCheckTest
# On the JVM, with a desktop build of the library (cargo build --release at the repository root; the folder is from capture/).
# -x :cargoNdk leaves the Android libraries unbuilt, which every task here would otherwise build first and this needs none of:
./gradlew :capture:testDebugUnitTest -PnativeDir=../../../target/release -x :cargoNdk
```

On the SD card the check downloads a session in Consensys' layout, the two event files beside it
left and counted, then, the layout off, a session with its eight files (each data file, its event
file, WAV and fingerprint file), each verified and deleted with their folders.

`ExgCardTest` checks the ExG card's logic and the held rows on a Shimmer3R's configuration taken
with an SR47 board and with a GSR+ board: the modes offered, the gain and resolution up front and
the rest under Advanced, the test signal's banks at gain 1, a bank edited to gain 6, a bank that is
not hex refused.

`ConfigImageTest` checks the configuration image's rules: the question before a read that replaces
unsaved edits, a read's verdict with the offsets that differ, an image's name, a file of another
length refused, and a write's read-back apart from the bytes and bits the firmware rewrites.
`ConfigImageDeviceJvmTest` reads the configuration again from the recorded sensor through the app's
`Device`: the two bytes that differ said, the editor's count moved, and a second read all the same;
then an image saved under its name and loaded in place of the edit, reaching the device only by a
write; a file of another length refused; a write's read-back verified; and an edit written without
the firmware's checks said to read back differently, with its first offset.

`AutoReconnectTest` runs the reconnect on a clock the test moves: the first try after 1 s, the
waits of 2, 4, 8 and 15 s and the banner's words for each, Cancel between tries and during one, a
try that overruns its 30 s released and the next made, a late link closed, and giving up at a
limit. `DeviceReconnectJvmTest` drops the recorded sensor's link while the app's `Device` streams
and records, has the next two tries refused, and checks that the recording was saved whole, the
third try connects, and the stream and a new recording come back; that a log the status says
ended is started again after the stream; and that neither Disconnect nor a handshake that never
finished is taken for a drop.

Without `-PnativeDir`, the JVM's check, `DeviceJvmTest`, `ConfigImageDeviceJvmTest`, `DeviceReconnectJvmTest`, the tests of
`AutoReconnectTest` that run a reconnect, `RecordedSensorTest` (the recorded
sensor's answers, which are the library's) and `ExgCardTest`'s tests on a configuration are skipped, and the app's other unit tests (its files,
figures, words, the event markers' placing on the plot and their CSV) run alone.

## On a real Shimmer

The HIL suite's short items (`hil/README.md`) run through this binding and the Capture app's
`GattLink` as `HilTest`, an instrumented test of the app that runs only when given a unit: see
`hil/android/README.md`.

`LiveDeviceTest` runs the library against a real Shimmer3 or Shimmer3R over Android's own
Bluetooth: it scans by name, connects with MTU 517, subscribes to notifications, asks for a
connection priority, and streams or runs the firmware's data-rate test. It runs only when asked for:

```
./gradlew assembleDebugAndroidTest
adb install -r -t build/outputs/apk/androidTest/debug/shimmer-host-core-android-debug-androidTest.apk
adb shell am instrument -w -r -e class com.shimmerresearch.hostcore.LiveDeviceTest -e device Shimmer3R-2F31 -e mode stream -e seconds 10 com.shimmerresearch.hostcore.test/androidx.test.runner.AndroidJUnitRunner
```

`mode` is `stream` or `rate`, `priority` is `high` (the default), `balanced` or `low_power`, and
`-e phy 2m` asks for the 2M PHY. `-e interval 7.5` asks for a connection interval in ms through
Android's hidden `requestLeConnectionUpdate`, below the 11.25-15 ms that high priority asks for.
The results come back as `INSTRUMENTATION_STATUS` lines, with the connection interval and the PHY
the link settled on. Install
with `adb install` rather than Gradle's `connectedDebugAndroidTest`, which uninstalls the test app
after every run.

The test app needs location (Android 11 and earlier, for scanning) or Nearby devices (Android 12
on), granted in its app info. While it scans it shows a screen, because with location allowed only
while in use, Android hands scan results only to an app in the foreground. On Xiaomi (MIUI), also:
Developer options > Install via USB, then Play Protect's More details > Install anyway, and the
app's Other permissions > Display pop-up windows while running in the background.

Measured on a Xiaomi Redmi Note 10 Pro (Android 11), 5 s data-rate tests:

| Device | Priority (connection interval), PHY | Data-rate test |
|---|---|---|
| Shimmer3R-2F31 (LogAndStream v1.01.018) | high (15 ms), 1M | 73.0 and 74.4 KiB/s, none missing |
| Shimmer3R-2F31 | high (15 ms), 2M asked for and given | 11.3 and 11.4 KiB/s, none missing |
| Shimmer3R-2F31 | 7.5 ms asked for and given, 1M | 55.9, 56.9 and 58.5 KiB/s, none missing |
| Shimmer3R-2F31 | 7.5 ms asked for and given, 2M | 22.0, 22.2 and 22.7 KiB/s, none missing |
| Shimmer3-3E36 (LogAndStream v1.01.005) | high (15 ms) | fails, 3 of 3 runs |
| Shimmer3-3E36 | balanced (45 ms) | 13.9 and 14.6 KiB/s, none missing |
| Shimmer3-3E36 | low_power (120 ms, latency 2) | 4.45 KiB/s, none missing |

At high priority the Shimmer3 sends at about 28 KiB/s, stops within 0.3-0.75 s with every packet
in sequence, and the link times out about 3.5 s later (GATT status 8). Streaming at 102.4 Hz is
clean at high priority (none missing in 10 s), as is the Shimmer3R at every rate it was tried.
So it is the Shimmer3 at a high sustained rate over a short connection interval: a question for
its firmware or its RN4678, not for the library.

On Windows the same Shimmer3R runs on the 2M PHY at a 7.5 ms interval (read from the live link
through WinRT, the stack Chrome, bleak and btleplug all use there), where it measures 80-88 KiB/s.
So the Shimmer3R handles 2M well, and the limit on this phone is the phone's. Matching Windows'
7.5 ms does not help: on 2M the phone takes about 170 bytes per connection event whatever the
interval, so halving it only doubles 11 KiB/s to 22, and on 1M it is slower at 7.5 ms than at 15.
Hinting a connection event as long as the interval (the hidden call's last two arguments) changed
nothing. High priority on 1M, the test's default, is this phone's fastest.

And C ABI 34's, shared with the Java binding: `getConfigRewrittenRanges` on `LogAndStreamProtocol` and `LogAndStreamSession`. The AAR was not built here.
And C ABI 34's, shared with the Java binding: on `Configuration`, `sensorUnavailable`, `getExgModes`, `getExgMode`, `setExgMode`, `getRateRows` and `settingGate` on `Configuration`. The AAR was not built here.

And C ABI 34's, shared with the Java binding: `readConfiguration` on `LogAndStreamProtocol` (a real re-read from the unit, replacing the held copy, one `COMMAND_RESULT`). The AAR was not built here.

And C ABI 35's, shared with the Java binding: `writeRunningSettings` on `LogAndStreamProtocol` (sampling rate, sensors, GSR range and internal expansion power set on the running device by their own commands, not a configuration write; READY only, one `CONFIGURATION_RESULT`). The AAR was not built here.

And C ABI 36's, shared with the Java binding: `getCalibrations`, `getCalibrationWarnings` and `getConfigRewrittenRanges` on `DockProtocol`, the docked device's calibrations (the configuration's blocks over the defaults), their warnings and the bytes its firmware rewrites, as `LogAndStreamProtocol` gives a connection's; empty before the configuration is read. The AAR was not built here.

And C ABI 37's, shared with the Java binding: `Timeline.skewMs`, the device's clock minus the host's at the clock read that anchored the stream (NaN on the host's clock). The AAR was not built here.

And C ABI 38's, shared with the Java binding: a call made in a state that does not take it is refused unsent, a `DISCARDED` event saying why, and the session goes on (it failed the protocol before; an argument a call does not take still does); `LogAndStreamSession`'s listener gets that DISCARDED like any other event. `setKeepAlive(false)` and `isKeepAlive()` turn off the status read that keeps a quiet READY link awake; `LogAndStreamSession` takes it from its transport (`Transport.keepAlive()`, true unless the transport says otherwise), and `GattLink` turns it off, since BLE does not slow when left quiet. None is read while the device logs to its SD card. The AAR was not built here.

And C ABI 39's, shared with the Java binding: the streaming keep-alive: `setStreamKeepAlive(true)` and `isStreamKeepAlive()` have the library write to the device every 2 s while streaming (DUMMY_COMMAND where the firmware takes it unanswered, otherwise a status read), off by default; `LogAndStreamSession` takes it from its transport (`Transport.streamKeepAlive()`, false unless the transport says otherwise), for an Android Bluetooth Classic link, which Android puts into sniff mode once the phone has written nothing for 5 s. The AAR was built here (2026-12-08).

And C ABI 40's, shared with the Java binding: `setFirstStreamQuiet(true)` and `isFirstStreamQuiet()`, the first command after a Shimmer3R's handshake held until the host has written nothing for 2.5 s, off by default; `LogAndStreamSession` takes it from its transport (`Transport.firstStreamQuiet()`, false unless the transport says otherwise). It is for a BLE link on macOS, and no Android transport turns it on.

And C ABI 41's, shared with the Java binding: `SpanProtocol`, the NeuroLynQ Span, the USB dongle that polls NeuroLynQ's nodes over an 802.15.4 radio, on its own serial port (230400 baud, RTS on, DTR off; `bindings/HOST.md`), driven as `DockProtocol` is. `connect()` identifies the Span and reads its radio settings (`getSpanVersion()`, `getSettings()`: a SPAN_SETTINGS event, `spanSettings`); `readSettings()`, `writeSettings(new SpanSettings(channel, group, address, windowTicks))` and `spectrumScan()` (a SPECTRUM event, `spectrum` in dBm from 2400 MHz, null where unmeasured) go to the Span itself. `requestData`, `requestStatus`, `startRecording`, `stopRecording`, `stopAll`, `testCommand` (`SpanProtocol.TEST_*`), `sync` and `send` go to one node by its address or to every node (`SpanProtocol.BROADCAST`); a node's answer is a NODE_DATA (`nodeData`) or NODE_STATUS (`nodeStatus`) event, any other frame a RADIO_FRAME, each with its `frame` (addresses, AM id, RSSI, the times and the payload). A command to every node ends once the nodes' slots are over: `setSweep(windowTicks, highestAddress)` says how long. Every call but `connect()` ends with one SPAN_RESULT (`span`: a `SpanResult.Request` and a `SpanResult.Outcome`); one before READY, or with an argument not taken, ends NOT_SENT and sends nothing. The desktop's `TraceReplayTest` replays the Span traces in `conformance/traces/` with the others and `SpanProtocolTest` checks the typed events by name; `AndroidTraceReplayTest` replays them with the others on a device, which has not been run with them yet. There is no Span session or Capture support.
