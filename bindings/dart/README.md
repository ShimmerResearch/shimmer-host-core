# shimmer-host-core for Dart and Flutter

The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R), the device
model behind it, and a Verisense's messages, configuration and data, from the shimmer-host-core
library. It is the same implementation every other language uses, called through its C ABI
(`include/shimmer_host_core.h`) with `dart:ffi`. It is a plain Dart package, so a Flutter app
and a Dart command-line program use it the same way.

Every call through C ABI 39 is here, and every conformance trace and Verisense vector file replays
identically: beside the protocol, the dock protocol (C ABI 17, `DockProtocol`), a multi-slot dock's
own protocol (C ABI 18, `SmartDockProtocol`, the Base6 and the Base15), SD sessions (`SdSession`),
the factory test report read test by test (`FactoryTestReport`) and streaming and logging together
(C ABI 19), a Verisense's session, firmware update, calibration blob and factory test report (C ABI
20), the link's checksum mode, the calibration dump applied again, memory by address, the dock's
clock set time, board identity and bootloader entry, and a Shimmer3 before LogAndStream v0.5.4
configured by its setting commands (C ABI 21), and the event channel and audio recording, the
firmware's checks on a configuration, and the event, WAV and fingerprint files written beside a
data file (C ABI 22, `FileRecords`), and a Verisense session's operations, the button mode in two
parts, a Verisense host's utilities (C ABI 23, `VerisenseUtilities`), the SR number (C ABI 24,
`srBoards`), the recorded sensor (C ABI 25, `RecordedSensor`), and the bytes the protocol last read
(C ABI 26: `calibrationDump` and `writeCalibrationDump`, `inquiryResponse` and `inquiryChannelIds`,
`statusBytes` and `statusPushed`, each null until read), and C ABI 27's (`setRealTimeClockAt`,
`autoClock`, `inquire`, `readCalibrationDump` and the factory test's report as it comes,
`EventType.factoryTestReportText`), and C ABI 28's (`handshakeCrcMode`), and C ABI 30's
(`calibrationWarnings`), and C ABI 31's (`DockProtocol.clockWithConfiguration`), and C ABI 32's
(`sensorClockTime` and `timeline`), and C ABI 33's (`Reconnector` and `planStreamResume`), and C ABI 34's (the
configuration views, `readConfiguration`), and C ABI 36's (`DockProtocol.calibrations`,
`calibrationWarnings` and `configRewrittenRanges`), C ABI 37's (`Timeline.skewMs`), C ABI 38's
(`keepAlive`) and C ABI 39's (`streamKeepAlive`). It also
has the link and session `bindings/HOST.md` defines: `Link`, `TraceSensor` (a link to the recorded
sensor) and `ShimmerSession`, whose commands return futures. Beside it:

| Path | What it is |
|---|---|
| `ble/` | A BLE link for Flutter apps (`shimmer_host_core_ble`), over universal_ble, with the Shimmer3R's module update channel |
| `capture/` | Shimmer Capture in Flutter (`bindings/CAPTURE.md`), for macOS, Windows, Linux, iOS and Android |

Where the build hook has been checked in a Flutter app (Flutter 3.47.9, on macOS, by hand): the
core built, bundled and called in a macOS app, and in an Android app (arm64 and x86_64 in the APK)
on an Android 16 arm64 emulator. Not yet on iOS, a device, Windows or Linux apps; `dart test` runs
in CI on Windows, macOS and Linux.

## Building

Nothing to build by hand. The package has a build hook (`hook/build.dart`) that compiles the core,
two directories up, with cargo for whatever the app is built for. `dart test`, `dart run`,
`flutter run` and `flutter build` all run the hook and bundle the library with the app. The hook
needs:

- rustup, with the toolchain `rust-toolchain.toml` pins, which cargo installs on first use;
- the Rust target for each platform: `rustup target add aarch64-apple-ios aarch64-apple-ios-sim`
  for iOS, `aarch64-linux-android armv7-linux-androideabi x86_64-linux-android` for Android;
- for Android, Flutter's NDK, whose clang the hook links with.

It needs Dart 3.10 or later (Flutter 3.38 or later), the first with build hooks.

```
cd bindings/dart
dart test          # replays every trace and Verisense vector file, and tests the API
```

An app depends on it by its path, or by git with the package's path. Because the hook builds the
core from this checkout, the package is not published to pub.dev.

```yaml
dependencies:
  shimmer_host_core:
    path: ../shimmer-host-core/bindings/dart
```

## Using it

The host owns the transport (a BLE plugin, say) and the clocks. The protocol only turns calls into
bytes to write and events to deliver:

```dart
import 'package:shimmer_host_core/shimmer_host_core.dart';

final p = LogAndStreamProtocol();
var out = p.connect();                     // once the link is open
out = p.receive(notification);             // every chunk of bytes from the device, in order
final deadline = p.nextDeadline;
if (deadline != null && monotonicMs() >= deadline) {
  out = p.tick();
}
for (final write in out.writes) {          // send each to the device, in order
  await rx.write(write, withoutResponse: true);
}
for (final e in out.events) {              // then deliver the events
  if (e.type == EventType.sample) {
    final ax = p.channelIndex('Accel_LN_X');
    if (ax != null) print(e.values[ax]);
  }
}
```

Every call takes the time on two clocks, `monotonicMs` (timeouts) and `wallMs` (the device's clock,
the samples' PC timestamps), and both default to now. Each call returns an `Output`. Ignoring one
means the device never gets bytes it needed. A protocol serves one link from one isolate, and is
synchronous: each call returns at once, with no I/O.

A device's configuration is edited with `Configuration`, as the Java driver changes it, then
written:

```dart
final c = p.editConfiguration();           // once READY; or Configuration(bytes, identity)
if (c != null) {
  c.set('gsr_range', 1);
  final notes = c.setSensorEnabled('gsr', true);   // what else the driver's rules changed
  out = p.writeConfiguration(c.bytes);
}
```

SD data files are read with `SdDataFile`, in chunks of any size. A file this library does not read
throws `SdDataFileException`. A Shimmer3R's Bluetooth module is updated with `If820Update`, and a
Verisense is spoken to with `VerisenseMessages`, `VerisenseOperationalConfig`,
`VerisenseDataStream` and `VerisenseDataFile`, calibrated with a `VerisenseCalibration` (its
calibration blob). A Verisense on one link is run by a `VerisenseSession`, with
`VerisenseConnectRetry` deciding whether to connect again, and updated by a `VerisenseDfu` (Nordic's
Secure DFU, over USB or BLE, or the buttonless entry), with `VerisenseDfuAttempts` deciding whether
to try again. Each is fed what the link reports and returns what to write, as the protocol is.
On a Pulse+ from revision 9 (C ABI 29), `VerisenseOperationalConfig.ppgNeedsAlgorithmHub` says
whether the PPG needs the algorithm hub (`algo_hub`) on, and `algorithmHubIssues()` lists what in the
configuration leaves the hub sending nothing, or the PPG empty or saturated, each a
`(key:, message:)` record for the user.

Calls throw a `LogAndStreamException`: `Refused` (a configuration change refused, with the core's
reason), `InvalidArgument` (an argument it cannot pass on), or `InternalFailure` (the core failing).
A protocol failure (a timeout, an unsupported device) is not thrown. It is an ERROR event and the
FAILED state, as in every binding.

Each object holds native memory, freed when it is garbage collected, or at once with `dispose()`.

## The session

`ShimmerSession` hosts the protocol over any `Link`. It drives the protocol from the link's bytes and
its own timers, and returns each command's result as a future:

```dart
final session = ShimmerSession(link, onSample: (values, s) => ..., onEnded: (why, s) => ...);
await session.start();                         // opens the link, then the handshake; READY
await session.startStreaming();
final battery = await session.readBattery();   // also while streaming
await session.stopStreaming();
await session.close();
```

A command that cannot finish fails with a `SessionException` saying why. That covers a lost link, a
failed protocol, and a timeout. The BLE link for Flutter is `ble/`.

The recorded sensor answers from the conformance traces, for trying a host with no hardware. It is
the core's (C ABI 25, `bindings/HOST.md`): this binding only keeps time and moves bytes.
`RecordedSensor` is one device, a Shimmer3 or Shimmer3R, a dock, a base or a Verisense as its traces
say (`protocol`), which lasts across the links a host opens to it; `link()` is a `TraceSensor`, a
`Link` for one connection. `TraceSensor(traces)` is a sensor and its one link, for a host that
connects once:

```dart
final sensor = RecordedSensor([shimmer3rSession, statusReadOnDemand]);   // each trace's text
final session = ShimmerSession(sensor.link());
await session.start();                         // opens at once: it has nothing to connect to
final hold = sensor.holdReplies([0x95]);       // GET_VBATT's answers held until released
final battery = session.readBattery();         // waits
hold.release();
await battery;
sensor.drop('switched off');                   // the link drops; onEnded hears why
```

What a replay cannot give, the device keeps across its links: the link's checksum mode (each link
starts with none), its memory read back as written, its clock (set by the handshake, and running),
its red LED in the status, and the Bluetooth module's version after an update
(`setVersionAfterUpdate`). Its test hooks, the device's and so kept across its links, are
`holdReplies` (a `HeldReplies`: `held`, `release()`), `failNext`, `push` and `drop`, each matching a
write by the bytes it starts with. A link's `moduleUpdate()` is the Bluetooth module's update channel
answering as a healthy IF820; `setUpdateOptions` makes it stall, write slowly, restart late or refuse
VERIFY. A write after the link has dropped or closed throws `StateError`.

## The C ABI in Dart

`lib/src/native.dart` is the header's declarations as `@Native` functions, generated by
`tool/ffigen.dart` (ffigen, with Xcode's libclang on macOS). Run it again whenever the header
changes; CI fails if the file differs from what it generates. The build hook names its library
after that file, so the functions find the core without naming it. It was last generated at C ABI 41, on
Windows with LLVM's libclang (`LIBCLANG`), which also needs the clang options `-ffreestanding` and `-resource-dir`
(LLVM's `lib/clang/<version>`) to find `stdint.h` where Visual Studio's headers are not installed
(`test-runs/2026-12-11-windows11-laptop-dart-native-regenerated.md`).

The binding is at C ABI 41 (`bindingAbiVersion`), and refuses a library of any other version: each
class that makes a handle in the core checks it first. Beside `LogAndStreamProtocol`,
`SdDataFile`, `If820Update` and the Verisense classes, it has:

- `DockProtocol`, the dock protocol over a Shimmer3R's USB-C port or a Shimmer3's dock (C ABI 17):
  the device's identity, battery, clock, configuration, expansion board memory and names, the
  Bluetooth module's version and the factory test;
- `SmartDockProtocol`, a multi-slot base's command port (Base6, Base15; C ABI 18): its occupancy,
  the slot routed, a slot selected with or without its SD card;
- `SdSession`, a session's SD files read as one recording, and `FactoryTestReport`, a factory test's
  report read test by test (C ABI 19);
- `startStreamingAndLogging` and `stopStreamingAndLogging` on `LogAndStreamProtocol` (C ABI 19);
- `VerisenseSession`, `VerisenseConnectRetry`, `VerisenseDfu`, `VerisenseDfuAttempts` and
  `VerisenseCalibration`, and `FactoryTestReport.parseVerisense` (C ABI 20);
- on `LogAndStreamProtocol`, `setCrcMode`, `updateCalibrationDump`, the memory by address
  (`readConfigurationMemory`, `writeConfigurationMemory`, `readExpansionBoardMemory`,
  `writeExpansionBoardMemory`, `memoryRead`), and `editOlderConfiguration` and `configure` for a
  Shimmer3 before LogAndStream v0.5.4; on `DockProtocol`, `readClockSetTime`,
  `writeExpansionBoardId` and `enterBootloader` (C ABI 21);
- the event channel and audio recording (C ABI 22). On `LogAndStreamProtocol`:
  - `probeEventChannel` and `probeAudio`, which ask the device whether its firmware has each, and
    `eventChannel` and `audio`, what it answered (null until asked);
  - `setEventStream`, which opts the link in to the button's and the TTL input's records, or out;
  - `readEventChannelStatus` and `readAudioStatus`.

  Their events are `EventType.eventStreamResult`, `eventRecord`, `eventChannelStatus`,
  `audioSupport` and `audioStatus`, each read by name with `Event.eventStream`, `eventRecord`,
  `eventChannelStatus`, `audioSupport` and `audioStatus`. `DeviceStatus` has `audioRecording` and
  `audioFault`, null where the firmware does not send them. `ShimmerSession` has the five calls
  as futures, and the two answers;
- configuration bytes 232 and 233 (C ABI 22). A device's `Configuration` offers their settings
  (`button_mode`, `log_triggers`, `ttl_input`; `audio_mode`, `sound_level`) once the device has
  said it has them, so probe first and then take the configuration. For bytes read some other way
  the host says so with `setEventChannel` and `setAudio`. `applyFirmwareRules(protocol)` makes the
  firmware's own checks on a configuration before it is written, and returns how many bytes it
  changed. `Configuration.audioModeRecordsSpeech` says whether an audio mode keeps raw audio,
  which records speech: ask the user before writing one;
- the files written beside a data file (C ABI 22). `FileRecords.parseEventFile`,
  `parseAudioWavHeader` and `parseAudioFingerprintFile` read each into records of named fields,
  and throw `Refused` with the reason for a file that does not read. `SdCompanionKind.all` lists
  the kinds and their extensions; `sdCompanionPath` and `sdDataPathForCompanion` on
  `LogAndStreamProtocol` give the paths either way. `SdDataFile` and `SdSession` have
  `buttonLogMode` and `audioMode`, the header's bytes 225 and 226;
- a Verisense session's operations (C ABI 23), on `VerisenseSession`, from READY and one at a
  time: `readCalibration` and `writeCalibration` (the calibration blob over the link),
  `max86xxxLedTest`, `debugCommand` (a `VerisenseDebugCommand` and its arguments) and
  `runFactoryTestReport` (given up after `quietMs` of quiet, `VerisenseSession.reportQuietMs` by
  default). Each ends with one `EventType.verisenseOperationResult`
  (`Event.verisenseOperationResult`), after its other events: `verisenseCalibration`,
  `verisensePpgLedTestFailed` (a `VerisensePpgLedTestFailure`: a PPG bus fault, a board without a
  MAX86xxx, no reply or not known; not "LEDs dead"), `verisenseDebugReply`,
  `verisensePayloadCrcErrors`, `verisenseFactoryTestReportText` and `verisenseFactoryTestReport`,
  each read by the `Event` getter of its name;
- the button mode in two parts (C ABI 23). `Configuration.splitButtonMode` reads configuration
  byte 232's `button_mode` as `ButtonModeParts`: whether every press is recorded, and what a press
  does to logging (`ButtonLogging`). `joinButtonMode` makes the mode (`ButtonMode`) from the two,
  null where the firmware has none; `canRecordPressesWith`, `withPressRecording` and
  `buttonLoggingOptions` go with them;
- a Verisense host's utilities (C ABI 23), `VerisenseUtilities`: the advertised name parsed and
  built and its MAC ID, the pairing PIN and the default passkey, the names of the files a host
  writes for what it syncs (the binary, calibration and parsed CSV files, the sensor's folders and
  the folders under it, a duplicate's " (n)", the device's file tag), a charger status's text and a
  firmware version's. A refusal throws `Refused` with the library's reason;
- the recorded sensor (C ABI 25), `RecordedSensor` and its links, `TraceSensor` (The session,
  above). Text that is not a trace throws `InvalidArgument`.

- the SR number, the board's identity (C ABI 24): `LogAndStreamProtocol.writeExpansionBoard` and
  `DockProtocol.writeExpansionBoard` program it as Consensys's factory build does, the whole page
  written and read back, an ID of 0 or 255 refused unsent; `srBoards(hardwareVersion)` lists the
  boards to offer (`SrBoard`: the SR number, its name and "ECG/EMG/Resp (SR47)").

- the factory test's text, the clock, and reading again (C ABI 27): `setRealTimeClockAt(atMs)`,
  the device's clock set to a time in milliseconds since the Unix epoch; `autoClock`, false to keep
  the library from setting the clock on its own at the handshake and before a logging start;
  `inquire()` and `readCalibrationDump()`, the inquiry and the calibration dump read again, each
  ending with one COMMAND_RESULT (0x01, 0x9A); and `EventType.factoryTestReportText`, the factory
  test's report as it comes. `ShimmerSession(link, autoClock: false)`, `setRealTimeClock([atMs])`,
  `inquire()`, `readCalibrationDump()` and `factoryTest(suite, onText: ...)` have them. Written on
  Windows without a Dart toolchain, `native.dart` by hand as `tool/ffigen.dart` would write it;
  not yet analyzed or run;
- the checksum mode the handshake turns on (C ABI 28): `handshakeCrcMode`, 0 none, 1 (the default)
  or 2 bytes, set before `connect` (`ShimmerSession(link, handshakeCrcMode: 2)`); a value outside
  0 to 2 throws a `RangeError`. Written the same way, not yet analyzed or run;
- what to tell a person about a device's calibrations (C ABI 30): `calibrationWarnings` on
  `LogAndStreamProtocol` and `ShimmerSession` (empty before the handshake) and on `SdDataFile`
  (empty until the header is read), each a `CalibrationWarning` with a stable `key` and a `message`
  for the user. Today there is one, `stale_ln_accel_default`: a Shimmer3 whose own low-noise accel
  calibration is the pre-2025 default record (offset 2253, sensitivity 92, the Kionix alignment),
  which reads about 17 % high, as the Java driver warns of it. The record stays in force, so decoded
  values are unchanged: show the warning once a connection. `SdSession` does not have it yet.
  Written the same way, `native.dart` by hand as `tool/ffigen.dart` would write it; not yet
  analyzed or run;
- the device's clock with a configuration written over the dock (C ABI 31):
  `DockProtocol.writeConfiguration` sets the device's clock to the wall clock first (WRITE
  RTC_CFG_TIME, stamped when sent), as Consensys writes a docked device's configuration, even when
  no chunk differs; a clock the device does not acknowledge ends the write with no chunk sent.
  `DockProtocol.clockWithConfiguration` (true by default) turns that off, and a write takes it as it
  is when called; setting it sends nothing. Written by hand on Windows without a Dart toolchain,
  `native.dart` as `tool/ffigen.dart` would write it; not compiled, analyzed or run;
- each streamed sample's time on the device's clock (C ABI 32), as log-and-stream-common's
  `docs/SHIMMER3_TIMEKEEPING.md` §7.1 places a stream on an absolute timeline: `sensorClockTime` on
  `LogAndStreamProtocol` and `ShimmerSession` (false by default; set it before `connect` or
  `start`, since it takes effect when the channels are next listed) gives a Bluetooth stream the
  `RealTime` channel, last of the channels, calibrated, in milliseconds since the Unix epoch. The
  last clock read before the stream (`readRealTimeClock`) anchors it, exact on a Shimmer3R,
  estimated on a Shimmer3, and on the first packet's arrival without one; samples are spaced by the
  device's counter, and wraps a gap hid are added back from the host's clock. `timeline` on both,
  null until a stream's first sample is placed, says how: a `Timeline` with its `TimelineSource`
  (`host`, `estimated`, `exact`), `firstSampleMs`, `uncertaintyMs`, `recoveredWraps`,
  `wrapMarginMs` and, from C ABI 37, `skewMs` (the device's clock minus the host's at the clock
  read, NaN on the host's clock). Written by hand on Windows without a Dart toolchain, `native.dart` as
  `tool/ffigen.dart` would write it; not compiled, analyzed or run;
- reconnecting after a lost link (C ABI 33): a `Reconnector`, made when the link is lost
  (`Reconnector(monotonicMs)` for the core's default policy: tries at 1 s, then 2, 4, 8 and every
  15 s after that, each allowed 30 s, until cancelled; or `Reconnector.withPolicy` with a
  `ReconnectPolicy`), is driven like the protocol: the host's monotonic time to every call, `tick`
  at `nextDeadline`, and `attemptSucceeded` or `attemptFailed` for each try it started; `cancel`
  stops it. Each returns the `ReconnectAction`s to do in order: `ReconnectStartAttempt` (a new link
  and a new protocol to the same device), `ReconnectAbandonAttempt` (it overran, or was cancelled:
  release it, then report it failed once it has unwound), `ReconnectAttemptFailed` (with the wait
  to the next try, null when giving up), `ReconnectCloseLateLink` (an abandoned try that connected
  anyway) and `ReconnectFinished` (`ReconnectOutcome.connected`, `cancelled` or `gaveUp`). Once
  back, `planStreamResume` says what to send (a `StreamResumeAction`): the firmware stops the stream
  on a lost link and leaves an SD log running, so a stream comes back as a stream, and as stream and
  log only when the status read after the reconnect says the log ended too; with no status it never
  starts a second log. Written by hand on Windows without a Dart toolchain, `native.dart` as
  `tool/ffigen.dart` would write it; not compiled, analyzed or run;
- the bytes the protocol last read (C ABI 26), for a host with its own device model:
  `LogAndStreamProtocol.calibrationDump`, the device's calibration dump as the handshake or the
  read-back after a configuration or dump write read it, and `writeCalibrationDump`, which writes
  one in that form; `inquiryResponse`, the last inquiry reply's payload after its opcode, and
  `inquiryChannelIds`, its channel IDs in packet order; `statusBytes`, the last status's bytes as
  received, and `statusPushed`, whether the firmware pushed it unasked or it answered a GET_STATUS
  the core sent. Each is null until read. Written on Windows, `native.dart` by hand as
  `tool/ffigen.dart` would write it, and not yet compiled or run.
There is no USB link or dock session for Dart yet: a host drives `DockProtocol` over a serial port
of its own.

## Tests

`test/traces_test.dart` replays every conformance trace (`conformance/`) through the binding, each a
case of its own, and must reproduce every line. `test/verisense_vectors_test.dart` does the same for
the Verisense vectors. `test/api_test.dart`, `test/abi_17_to_19_test.dart`, `test/abi_20_and_21_test.dart`,
`test/abi_22_test.dart`, `test/abi_23_test.dart`, `test/abi_26_test.dart` and `test/abi_34_test.dart` check what they do not, as the Swift and Python bindings' tests do. `test/session_test.dart`
runs `ShimmerSession` against the recorded sensor, and `test/recorded_sensor_test.dart` its test hooks
and the state it keeps across links. CI runs them on Windows, macOS and Linux.

C ABI 34 was written into `native.dart` by hand on Windows, as `tool/ffigen.dart` would write it, and has not been compiled or run
(no Dart SDK here): on `Configuration`,
`sensorUnavailable`, `exgModes`/`exgMode`/`setExgMode`, `rateRows` and `settingGate`.

C ABI 34 (`readConfiguration`, `configRewrittenRanges`, `sensorUnavailable`, `exgModes`, `rateRows`, `settingGate`) is in the same state: written by hand, not compiled.


C ABI 35 (`writeRunningSettings` on `LogAndStreamProtocol`) is in the same state: written by hand, not compiled.

C ABI 36 (`calibrations`, `calibrationWarnings` and `configRewrittenRanges` on `DockProtocol`, the docked device's as a
connection gives them; `test/abi_36_test.dart`) is in the same state: written by hand, not compiled.

C ABI 37 (`Timeline.skewMs`, the device's clock minus the host's at the clock read; the trace replay's
six timeline values) is in the same state: written by hand, not compiled.

C ABI 38 is too: a call made in a state that does not take it is refused unsent, a DISCARDED event
saying why, and the session goes on (it failed the protocol before; an argument a call does not take
still does), the session's future failing at once with a `SessionException` carrying that reason;
and `keepAlive` on `LogAndStreamProtocol`, false to turn off the status read that keeps a quiet READY
link awake, which `ShimmerSession(link, keepAlive: ...)` takes from the link if not given
(`KeepAliveLink`, true for a link that is not one; `BleLink` turns it off, since BLE does not slow
when left quiet). None is read while the device logs to its SD card.

C ABI 39 is too: `streamKeepAlive` on `LogAndStreamProtocol`, true to have the library write to the
device every 2 s while streaming (DUMMY_COMMAND where the firmware takes it unanswered, otherwise a
status read), off by default, for an Android Bluetooth Classic link, which Android puts into sniff
mode once the phone has written nothing for 5 s.

**The NeuroLynQ Span** (C ABI 40): `SpanProtocol()` is the USB dongle that polls NeuroLynQ's nodes
over an 802.15.4 radio, on its own serial port (230400 baud, RTS on, DTR off; `bindings/HOST.md`),
driven as `DockProtocol` is, and freed with `dispose()`. `connect()` identifies the Span and reads
its radio settings (`spanVersion`, `settings`: a SPAN_SETTINGS event, `Event.spanSettings`);
`readSettings()`, `writeSettings(SpanSettings(channel: …, group: …, address: …, windowTicks: …))`
and `spectrumScan()` (a SPECTRUM event, `Event.spectrum` in dBm from 2400 MHz, null where
unmeasured) go to the Span itself. `requestData`, `requestStatus`, `startRecording`,
`stopRecording`, `stopAll`, `testCommand` (`SpanTest`), `sync` and `send` go to one node by its
address or to every node (`SpanProtocol.broadcast`); a node's answer is a NODE_DATA
(`Event.nodeData`) or NODE_STATUS (`Event.nodeStatus`) event, any other frame a RADIO_FRAME, each
with its `Event.frame` (addresses, AM id, RSSI, the times and the payload). A command to every node
ends once the nodes' slots are over: `setSweep(windowTicks, highestAddress)` says how long. Every
call but `connect()` ends with one SPAN_RESULT (`Event.span`: a `SpanRequest` and a `SpanOutcome`);
one before READY, or with an argument not taken, ends NOT_SENT and sends nothing, and a value that
does not fit its field throws `RefusedCall`. The Span traces are in `conformance/traces/`, which
`test/traces_test.dart` replays; `test/span_test.dart` checks the typed events by name. There is no
Span session or Capture support.

C ABI 41 added a NeuroLynQ node over its own link and its files, a trial's plan and a serial port's
probe. `native.dart` has their functions, generated with the rest, but the binding has no classes
over them yet, and it does not replay `conformance/staged-traces/node/`.
