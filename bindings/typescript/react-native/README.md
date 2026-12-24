# The TypeScript binding on React Native

`@shimmerresearch/host-core-react-native`: the core as a native module, under the TypeScript
binding's classes. React Native's engine, Hermes, runs no WebAssembly (`../REACT_NATIVE.md`, spike
S1), so an app there gives `HostCore` this `Core` instead of `WasmCore`, and the rest of the
binding (`ShimmerSession`, `Configuration`, `SdDataFile`, the Verisense classes, `TraceSensor`, the
types) is the same code as on the web, from `@shimmerresearch/host-core` and its product families'
modules (`/logandstream`, `/smartdock`, `/neurolynq`, `/verisense`, `/if820`; `../README.md`).

```ts
import { BleManager } from 'react-native-ble-plx';
import { ShimmerSession } from '@shimmerresearch/host-core/logandstream';
import { BlePlxLink, loadNative, scanForShimmers } from '@shimmerresearch/host-core-react-native';

const lib = loadNative();          // new HostCore(nativeCore())
const stop = scanForShimmers(new BleManager(), (device) => found.push(device));
const session = new ShimmerSession(lib, new BlePlxLink(device));
await session.start();             // the link opened, then the handshake: READY
```

## The BLE link

`BlePlxLink` is a Shimmer3R's or a Shimmer3's serial service over `react-native-ble-plx`, as
`bindings/HOST.md` defines a link, with the Bluetooth module's update channel (`moduleUpdate()`, for
`session.updateModule()`). The rules are the TypeScript binding's shared link (`../src/gatt.ts`, the
package's `/gatt`), the same code the web's `BleLink` runs: the service found by its UUID, an
attempt that fails undone and tried again, `onLost` once and never after `close()`, one update at a
time per device. What is ble-plx's own:

- **MTU 517** asked for when it connects (Android; iOS settles the MTU itself), and shown in the Link
  figure (`BLE, MTU 247`). A write longer than the MTU's payload is cut, and the pieces of two writes
  never interleave.
- **Base64:** ble-plx gives each notification as base64, decoded once (`src/base64.ts`, which needs
  neither `atob` nor `Buffer`), and takes each write so.
- **The IF820's RX flow** (CA103) is subscribed to as well, best effort.
- **A connection already there is taken,** as ble-plx refuses a second connect: the update channel
  on the serial link's connection, or another link on the device.
- **ble-plx is not imported:** its `Device` and `BleManager` are taken as structural types, so the
  package does not depend on it at run time (an optional peer dependency) and a test double stands in.

`scanForShimmers(manager, onFound)` reports each Shimmer once, by `bindings/HOST.md`'s rule
(`isShimmer`, from `/logandstream`: either name starting `Shimmer` or `S3BLE`, or the Shimmer3R's advertised service). The app asks
for Bluetooth: Android's `BLUETOOTH_SCAN` and `BLUETOOTH_CONNECT` (location before Android 12), and
iOS's usage description, as `example/` has them. It has not yet run against a unit: that is spike
S2, on a phone (`../REACT_NATIVE.md`).

## The native core

A C++ Turbo Module (JSI), one source for iOS and Android, from `create-react-native-library`'s
template. React Native's codegen cannot type a `Uint8Array`, so the module has one method for the core,
`createCore()`, which makes the `Core` as a plain object of JSI functions, one for each function of
the C ABI. A second method, `onMac()`, says what only the platform knows: whether the app runs on
a Mac (an iOS app run there as "Designed for iPad", or Mac Catalyst; false on Android). The
package's `BlePlxLink` asks it, and on a Mac has a Shimmer3R's first command wait for the link's
quiet spell (`bindings/HOST.md`). Each of the core's functions takes and returns what `WasmCore`
does, so the classes see the same values:

- **Generated from the header.** `scripts/generate-core.mjs` writes `cpp/NativeCoreFunctions.cpp`
  from `include/shimmer_host_core.h`: each C function's name as `Core` has it, and its arguments
  and result converted by their C types (`cpp/NativeCoreSupport.h`). Run `npm run generate` when the
  header changes; `npm test` fails until it is.
- **Handles are numbers from a table, never pointers.** On Android arm64 a heap pointer carries a tag
  in its top byte, past what a JavaScript number holds exactly. A handle that is freed, of another
  kind, or from another core throws a `JSError` instead of reaching the core. A Verisense stream's or
  files' data block is lent, not owned: its handle ends when its lender decodes or reads again, or
  is freed. Whatever is still open when the runtime lets go of the core is freed then.
- **Arguments are checked.** A call with the wrong number of arguments, or one that is not what C
  takes (a `Uint8Array`, a string, a whole number for a 64-bit argument, `writeCalibration`'s 3, 3
  and 9 numbers), throws naming the function and the argument.
- **The core is linked statically,** on both platforms: on iOS the XCFramework
  (`bindings/swift/build-xcframework.sh`), on Android the static library for each ABI, built with
  cargo-ndk with the NDK React Native builds the app with. `scripts/build-core.sh` builds both, with
  the header, into `core/`, which is not committed: a published package would carry it.

| Path | What it is |
|---|---|
| `src/` | The JavaScript side: the codegen spec, `nativeCore()` and `loadNative()`; the BLE link (`blePlx.ts`) and base64 |
| `cpp/` | The native module: the Turbo Module, the support layer, and the generated functions |
| `android/CMakeLists.txt`, `react-native.config.js` | Android: the app's CMake build takes the module |
| `ios/OnLoad.mm`, `ShimmerHostCoreReactNative.podspec` | iOS: the module's registration, and its pod |
| `scripts/` | The generator, and the core's build |
| `test/core.test.ts` | The generated functions held to the header and to `Core` |
| `test/blePlx.test.ts` | The BLE link held to `bindings/HOST.md`'s rules, against a stand-in for a ble-plx device |
| `test/capture.*`, `test/stubs/` | The example app's Shimmer Capture model and its check on the recorded sensor, its files in memory |
| `test/configImage.test.ts` | The example app's configuration image on the recorded sensor: Read from device, the bytes that differ, and unsaved edits asked about first; Save .bin and Load .bin, and a write's read-back verdict |
| `test/reconnect.test.ts` | The example app's automatic reconnect on the recorded sensor: which drop is reconnected, the banner, the tries, Cancel, and what is put back |
| `test/clockDrift.test.ts` | The clock drift (C ABI 50) as an app imports it, on the WebAssembly core, and the native core's function for each of its calls |
| `example/` | The example app: for now, its test mode (below); Shimmer Capture is to come here |

## How it is checked

- **In Node** (`npm test`): the generated file is what the header makes, with one function for each of
  `Core`'s methods, by the same name, taking as many arguments. And the BLE link, against a stand-in
  for a ble-plx device of a Shimmer3R or a Shimmer3: the rules the web's `BleLink` is held to, and
  what is ble-plx's own (base64, the MTU and the writes cut to it, the RX flow, a connection already
  there, the scan), with the update run through `ShimmerSession` on the recorded Shimmer3R. And the
  example app's Shimmer Capture model (`example/src/capture`) on the recorded sensor, its file module
  and React Native's few calls stood in for (`test/stubs/`): the event markers on the plot, as CSV
  and from a file, the SD card's files written beside a data file, and the app's check whole. And
  the app's automatic reconnect (`test/reconnect.test.ts`): the recorded sensor's link dropped, its
  next tries refused, a try that overruns, Cancel, the policy giving up, and the stream and the
  recording put back. And its Read from device (`test/configImage.test.ts`): the configuration read
  again over Bluetooth and over the dock, a byte the device changed found, and unsaved edits asked
  about first; and its configuration image: saved, a file of another length refused, a loaded file
  written only by Write, and the read-back compared with what was written. And the clock drift as
  an app imports it (`test/clockDrift.test.ts`): the fit, each clock's step, and the CSV rows.
- **On a device** (`example/`, `npm run replay:android`): the example app, built for release (its
  JavaScript compiled to Hermes bytecode, as an app ships), runs at start what the Node tests run on
  the WebAssembly core, from the same source (`bindings/typescript/test/conformance`): every
  conformance trace and Verisense vector file, which must replay identically, line for line; and the
  shared tests of the API and the configuration editor. Then the native core's own rules: a freed
  handle, one of another kind or from another core, a lent block after its lender moved on, a call
  with the wrong arguments. It counts the calls each of the core's functions gets, and says which
  none called.

On an Android 16 emulator (arm64), at C ABI 16, every file replays identically, every shared test and
check holds, and every one of the 196 functions is called. C ABI 17 adds the dock (`dock_*`, a
handle of its own, Kind::Dock), so 232 functions; the shared replays and tests call all of them on
the WebAssembly core, with the dock traces among the files, but they have not yet run on a device.
C ABI 18 adds a multi-slot dock (`smart_dock_*`, Kind::SmartDock), the smart dock traces among the
files; C ABI 19 an SD session's reader and the factory test report (`sd_session_*`,
`factory_test_report_*`, Kind::SdSession and Kind::FactoryTestReport) and streaming and logging
together: 283 functions; C ABI 20 a Verisense's session, firmware update and calibration blob
(`verisense_session_*`, `verisense_connect_retry_*`, `verisense_dfu_*`, `verisense_calibration_*`,
five more Kinds) and its factory test report: 354 functions; C ABI 21 the last small commands, the
dock's last properties and an older Shimmer3's configuration (no new Kind): 370 functions; C ABI 22
the event channel, audio recording, the firmware's checks on a configuration and the files written
beside a data file (`file_records_*`, Kind::FileRecords): 401 functions; C ABI 23 a Verisense
session's operations, the button mode in two parts and a host's Verisense utilities (no new Kind):
428 functions; C ABI 24 the SR number (`write_expansion_board`, `dock_write_expansion_board` and
`sr_board_*`, no new Kind): 434 functions; C ABI 25 the recorded sensor (`recorded_*`,
Kind::RecordedSensor): 461 functions; C ABI 26 the bytes the protocol last read and the calibration
dump's write (`calibration_dump`, `write_calibration_dump`, `inquiry_response`,
`inquiry_channel_ids`, `status_bytes`, `status_pushed`, no new Kind): 467 functions; C ABI 27 the
clock set to a given time and left alone, and the inquiry and the calibration dump read again
(`set_real_time_clock_at`, `set_auto_clock`, `auto_clock`, `inquire`, `read_calibration_dump`, no new
Kind): 472 functions; C ABI 28 the checksum mode the handshake turns on (`set_handshake_crc_mode`,
`handshake_crc_mode`, no new Kind): 474 functions; C ABI 29 the Verisense algorithm hub's rules
(`verisense_config_ppg_needs_algorithm_hub`, `verisense_config_issue_count`, `verisense_config_issue_key`,
`verisense_config_issue`, no new Kind): 478 functions; C ABI 30 the calibration warnings of a
connection and of an SD data file (`calibration_warning_count`, `calibration_warning_key`,
`calibration_warning` and the same three of `sd_data_file_`, no new Kind): 484 functions; C ABI 31
the clock set before a configuration written over the dock, as Consensys does, on by default
(`dock_set_clock_with_configuration`, `dock_clock_with_configuration`, no new Kind): 486 functions;
C ABI 32 each streamed sample's time on the device's clock, the RealTime channel, anchored by a
clock read, and how the stream was placed (`set_sensor_clock_time`, `sensor_clock_time`,
`timeline_values`, no new Kind; the session's `sensorClockTime` option and `timeline`): 489
functions; C ABI 33 reconnecting after a lost link (`reconnector_*` and `plan_stream_resume`,
Kind::Reconnector; the binding's `Reconnector` and `ReconnectingSession`, the reconnect traces among
the files): 500 functions; C ABI 34 the Capture app's calls (`config_rewritten_range_*`,
`config_sensor_unavailable`, the ExG modes, rate rows and setting gate, `read_configuration`, no new
Kind): 514 functions; C ABI 35 the settings of a running device by their own commands
(`write_running_settings`, no new Kind): 515 functions; C ABI 36 the docked device's
calibrations, their warnings and the bytes its firmware rewrites (`dock_calibration_*`,
`dock_config_rewritten_range_*`, no new Kind): 528 functions; C ABI 37 the device's clock against
the host's, a 6th value of `timeline_values` (no new function or Kind): 528 functions; C ABI 38 the
keep-alive turned on or off (`set_keep_alive`, `keep_alive`, no new Kind): 530 functions; C ABI 39 the
streaming keep-alive turned on or off (`set_stream_keep_alive`, `stream_keep_alive`, no new Kind): 532
functions; C ABI 40 a Shimmer3R's first command held for the link's quiet spell
(`set_first_stream_quiet`, `first_stream_quiet`, no new Kind): 534 functions; C ABI 41 the
NeuroLynQ Span (`neurolynq_span_*`, Kind::Span): 562 functions; C ABI 42 a NeuroLynQ node, its files, a
trial's plan and the port probe (the rest of `neurolynq_*`): 674 functions; C ABI 44 the same
functions, each named for its product family (`logandstream_new`, `smartdock_new`; `Core`'s
`logandstreamNew`, `smartdockNew`); C ABI 45 what a configuration's device does with bytes 232 and
233, its default names and whether its bytes were written (`logandstream_config_board_support`,
`_button_log_mode_behaviour`, `_default_text`, `_blank`, `logandstream_sound_level_supported_by_readback`):
679 functions; C ABI 46 calibrations apart from a device, a dump's bytes, a 21-byte record and each
sensor's defaults (`logandstream_calibration_codec_*`, Kind::CalibrationCodec, and
`logandstream_default_calibration_ranges`, `_range`, `logandstream_calibration_sensitivity_scale`,
`_unit`): 698 functions; C ABI 47 an ExG bank set in the edit, a module image's CRC, why a module
may not be updated as a code, and the platform that wrote a name record
(`logandstream_config_set_exg_registers`, `if820_crc32`, `if820_unsupported_reason`,
`logandstream_names_platform`, `logandstream_dock_names_platform`): 703 functions; C ABI 48 an Infineon
test build's image and the module's label (`if820_unsupported_reason_for`, `if820_unsupported_for`,
`if820_module_build`, `if820_update_offered`, `if820_update_installed`,
`logandstream_bluetooth_module_label`, `logandstream_dock_bluetooth_module_label`): 710 functions; C ABI 49 a
configuration given a docked unit's calibration file, a calibration typed for a range, and the dump
to write back (`logandstream_config_apply_calibration_dump`, `_set_calibration_for_range`,
`_calibration_dump`): 713 functions; C ABI 50 the clock drift (`clock_drift_*`, Kind::ClockDrift;
the binding's `ClockDriftMonitor`): 728 functions; C ABI 51 a Verisense session's queries
(`verisense_session_query`): 729 functions; and C ABI 53 its operations for production and service:
736 functions. Each was regenerated with `node scripts/generate-core.mjs`
and checked by `npm test` against the header and `Core`; likewise called on the WebAssembly core only, not yet on a device. On
React Native a `ReconnectingSession` takes a factory of `BlePlxLink`s to the same device, each made
once `whenModuleUpdateIdle(device)` has resolved.
On the iOS 26.5 Simulator (arm64), at C ABI 17, every file replays identically, every shared test,
check and Capture step holds, and every one of the 232 functions is called (`npm run replay:ios`,
2026-11-05); ABI 18's to 24's functions have not run there yet. It does not run in CI, which is off for now.

**C ABI 50: the clock drift.** `ClockDriftMonitor`, from `@shimmerresearch/host-core`, is the same
class here, over the native core's `clockDrift*` functions; `new ClockDriftMonitor(lib, thresholds?)`
takes `loadNative()`'s library. It measures how fast a device's clock runs against the phone's:
no I/O and no timers, so the app owns the timer, the read and both of its clocks.
`add(hostS, deviceS, roundTripMs, monotonicMs)` takes each reading and returns a `ClockDriftEvent`,
`{ kind, stepS }`. Its `kind` is a `ClockDriftEventKind`: `READING`, `HOST_STEP` (the phone's clock
was set, and the series starts again) or `DEVICE_STEP` (the device's clock stepped, counted and
kept). `ppm` is the fit, null until two readings at different times; `elapsedMinutes`,
`deviceSteps` and `hostSteps` say what the series spans and how many steps it saw. `readings` gives
each `ClockDriftReading` (`hostS`, `deviceS`, `roundTripMs`, `monotonicMs`, `offsetS`), and
`csvRows(metadata?)` the series as a CSV file's rows. `rebaseline()` follows a write of the
device's clock, `reset()` starts a new measurement, and `close()` frees the monitor.
`thresholds` is `{ deviceStepS, hostStepS }`, both or neither. `../README.md` has each in full.
*Added in C ABI 50 (DEV-1833). Tests: `test/clockDrift.test.ts`, on the WebAssembly core; the native
core's functions are not yet built or called on a phone. Not run on a device: it needs none.*

## Building and running the example

```
cd bindings/typescript/react-native
npm run build:core            # the core into core/: android, ios, or all
npm test                      # the generated functions against the header and Core
cd example
npm ci
npm run typecheck             # the example, the package and the shared source, as React Native types them
npm run replay:android        # build for release, install on the one device adb has, replay
cd ios && pod install && cd .. && npm run replay:ios   # the same on the booted Simulator
npm run hil:android -- --unit Shimmer3R-2F31   # the HIL on a real unit over BLE, the app installed (example/README.md)
```

Android needs JDK 17, the Android SDK, the NDK React Native builds with (27.1.12297006), and
cargo-ndk with the Android Rust targets (`bindings/android/README.md`). iOS needs Xcode with an iOS
platform, and CocoaPods.
