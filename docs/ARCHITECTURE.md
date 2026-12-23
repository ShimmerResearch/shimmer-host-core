# Architecture

How shimmer-host-core is put together: the protocol objects, how a host drives them, the C ABI
every language binds, and where each part lives. Read this first. The device pages in this folder
assume it.

## In one paragraph

The library is a set of protocol objects and file readers with no I/O. A host opens a link with
its own transport (a BLE stack, a serial port), creates the object for what is on the other end,
and feeds it: every chunk of bytes that arrives, and the time on two clocks. Each call returns the
bytes to write and the events to deliver. The device model behind the objects identifies the
device, holds its configuration and calibration, and turns packets into samples. Every language
reaches the same objects through one C interface, and every binding replays the same recorded runs
of them, so all of them behave alike.

## Design

- **An I/O-free state machine.** The host calls `connect`, `receive` with every chunk of bytes,
  `tick` when `next_deadline` is due, and `start_streaming`, `stop_streaming` and
  `start_data_rate_test`. Each call returns the bytes to write and the events to deliver. Nothing
  blocks or calls back into the host.
- **The host owns the files too.** The library never opens one. It gives the host the bytes and
  where they go (this file, at this offset), and the host writes them. So the same code runs in a
  browser (the File System Access API), in an iOS app's sandbox, through Android's storage access,
  and on a desktop.
- **Refusing is the library's job, not each app's.** A call the device's firmware cannot answer is
  refused by the library, by firmware version and hardware, before anything is sent, and the result
  says why ([FIRMWARE_SUPPORT.md](FIRMWARE_SUPPORT.md)).
- **One protocol, as the firmware has it.** Streaming and the data-rate test are two modes of the
  one LogAndStream session, as they are in the firmware's command handler
  (`Comms/shimmer_bt_uart.c` in log-and-stream-common). So `protocol.rs` lists their opcodes
  together. Only the way each mode's bytes are cut into packets is kept apart, in `framing.rs`.
- **Two clocks.** Every call takes a monotonic time, which the timeouts use, and the wall-clock
  time, which sets the device's clock and stamps each sample. So a change to the PC's clock cannot
  fire or stall a timeout.
- **Samples are numbers.** When the handshake completes, the library declares the channels, with
  the Java driver's names, units and order, each one calibrated and then raw. Each sample is then
  one double per channel, the same in every language.
- **One C ABI for every language,** `include/shimmer_host_core.h`. Writes and events are drained
  by polling, so there are no callbacks and no shared structs. Panics never cross it, lengths are
  `uint32_t` everywhere, and the ABI has a version ([below](#the-c-abi)).
- **Conformance traces** (`conformance/`) are recorded runs of the core: every call, and everything
  it produced. Every binding replays the same traces, on every OS, and must reproduce them exactly.

## The protocol objects

Each object serves one link, or one file, and is driven the same way. A Rust host uses the type
itself. Every other language uses the C ABI's handle, which its binding wraps.

| Object | Speaks to | Over | Code | C ABI handle |
|---|---|---|---|---|
| `LogAndStreamProtocol` | A Shimmer3 or Shimmer3R | Bluetooth Classic, BLE | `src/logandstream/protocol.rs` | `ShimmerLogAndStream` |
| `DockProtocol` | A Shimmer3R's USB-C port, or a Shimmer3 in its dock | Serial | `src/logandstream/dock.rs` | `ShimmerLogAndStreamDock` |
| `SmartDockProtocol` | A Base6 or Base15's command port | Serial | `src/smartdock/mod.rs` | `ShimmerSmartDock` |
| `If820Update` | A Shimmer3R's Bluetooth module, updating it | BLE (the module's update service) | `src/if820/mod.rs` | `ShimmerIf820Update` |
| `VerisenseSession` | A Verisense | BLE | `src/verisense/session.rs` | `ShimmerVerisenseSession` |
| `SecureDfu` | A Verisense's bootloader, updating its firmware | BLE, USB | `src/verisense/dfu.rs` | `ShimmerVerisenseDfu` |
| `Reconnector` | Nothing: when to try again after a lost link | The host's clock | `src/common/reconnect.rs` | `ShimmerReconnector` |
| `ClockDriftMonitor` | Nothing: how fast a device's clock runs against the host's | The readings the host gives it | `src/common/clock_drift.rs` | `ShimmerClockDrift` |
| `StreamDescription`, `StreamClock` | Nothing: a connected device's LSL stream, and the stamps of its samples ([LSL.md](LSL.md)) | The host's clock | `src/common/lsl.rs`, `src/logandstream/lsl.rs` | `ShimmerStreamDescription`, `ShimmerStreamClock`, and `ShimmerLslOutlet` in a build with the outlet |
| `SdDataFile`, `SdSession` | The files a Shimmer logs to its SD card | Bytes the host passes in | `src/logandstream/sd_data_file.rs`, `src/logandstream/sd_session.rs` | `ShimmerLogAndStreamSdDataFile`, `ShimmerLogAndStreamSdSession` |
| `Configuration` | A Shimmer's configuration bytes, under edit | Nothing | `src/logandstream/configure.rs` | `ShimmerLogAndStreamConfiguration` |
| `RecordedSensor` | A host, an app or a page, answering from the traces with no hardware | Any | `src/recorded/mod.rs` | `ShimmerRecordedSensor` |
| `SpanProtocol` | A NeuroLynQ Span, and through it the nodes on its channel | Serial | `src/neurolynq/span.rs` | `ShimmerNeuroLynqSpan` |
| `NodeProtocol` | A NeuroLynQ node over its own link: a docked ShimmerGQ, or a Verisense node over USB, and its storage | Serial | `src/neurolynq/node.rs` | `ShimmerNeuroLynqNode` |
| `PortProbe` | Whatever is on a serial port, before anything else speaks to it | Serial | `src/neurolynq/probe.rs` | `ShimmerNeuroLynqPortProbe` |
| `NodeBackupPlan`, `check_gq_file`; `TrialPlan`, `SpectrumAccumulator`, `SlotFit` | A node's download planned and checked; a NeuroLynQ trial's channels and pairing | Nothing | `src/neurolynq/` | `ShimmerNeuroLynqNodeBackupPlan`, `ShimmerNeuroLynqGqFile`; `ShimmerNeuroLynqTrialPlan`, `ShimmerNeuroLynqSpectrumSurvey`, `ShimmerNeuroLynqSlotFit` |

### A call, from the host's side

1. The host opens the link, creates the object, and calls `connect`.
2. It drains what the call produced: every write, each sent to the device as one write, then every
   event. In the C ABI that is `next_write` until it returns NULL, then `next_event` until it returns
   `SHIMMER_EVENT_NONE`.
3. It calls `receive` with every chunk of bytes the device sends, in order, and drains again.
4. It calls `tick` whenever `next_deadline` comes due, and drains again. That is how timeouts,
   retries and periodic reads happen, since the core has no clock of its own.
5. It calls the object's requests (`start_streaming`, `write_configuration`, `sd_download`, ...) and
   drains after each. Each request ends with exactly one result event saying how it ended:
   complete, refused (and why), unanswered or cut short.
6. If the link goes, the host calls `link_lost`. Every request in flight ends with its result, and
   the object stays DISCONNECTED: a new link takes a new object.

Every call takes the time on both clocks (`Time`). `monotonic_ms` is a clock that never jumps; the
timeouts and `next_deadline` use it. `wall_ms` is milliseconds since 1970; it sets the device's
clock and stamps each sample. A request the device's firmware lacks, or would get wrong, is refused
before anything is sent, with its result saying why ([FIRMWARE_SUPPORT.md](FIRMWARE_SUPPORT.md)).

### The LogAndStream session

`LogAndStreamProtocol`'s states, as `StateChanged` events and `SHIMMER_STATE_*` report them:

```mermaid
stateDiagram-v2
    [*] --> DISCONNECTED
    DISCONNECTED --> CONNECTING: connect
    CONNECTING --> READY: the handshake ends (INITIALISED)
    READY --> STARTING: start_streaming
    STARTING --> STREAMING
    STREAMING --> STOPPING: stop_streaming
    STOPPING --> READY
    READY --> TESTING: start_data_rate_test
    TESTING --> READY
    READY --> CONFIGURING: a configuration write, or a read again
    CONFIGURING --> READY
    READY --> FACTORY_TESTING: start_factory_test
    FACTORY_TESTING --> READY
    READY --> TRANSFERRING: sd_download
    TRANSFERRING --> READY
```

- **The handshake** starts only once the link has been quiet for a moment, so that a device an
  earlier session left streaming can be stopped, and its checksums turned off, first. It then
  identifies the device, reads its configuration and calibrations, and sets its clock unless the
  device is logging. It ends with INITIALISED, which declares the channels every sample will carry.
- **FAILED** follows any state when the protocol fails, such as a command that goes unanswered
  where the Java driver would drop the connection. An ERROR event says why. A failed object reads
  nothing more.
- **DISCONNECTED** follows any state once the host reports the link lost (`link_lost`).
- **Commands that do not change the state**, such as reading the battery or the status, toggling
  the LED, or logging to the SD card, go from READY, and some go while streaming. There the
  command's ACK is taken from between two data packets.

The [Bluetooth session](SHIMMER3_BLUETOOTH_SESSION.md) page has each command's rules.

## The C ABI

`include/shimmer_host_core.h` is the one interface every language binds, and `src/ffi.rs` and
`src/ffi/` implement it.

- **Each name says its family** (C ABI 44): `shimmer_host_core_logandstream_*`,
  `ShimmerLogAndStream*`, `SHIMMER_LOGANDSTREAM_*` and `SHIMMER_EVENT_LOGANDSTREAM_*` for a
  Shimmer3 or Shimmer3R; `smartdock`, `verisense`, `neurolynq` and `if820` likewise. What more
  than one family shares has no family in its name. [C_ABI_RENAMES.md](C_ABI_RENAMES.md) lists
  what C ABI 44 renamed. The pages here name a LogAndStream call as the header does, without
  `shimmer_host_core_logandstream_`: `dock_connect` is
  `shimmer_host_core_logandstream_dock_connect`.
- **No callbacks and no shared structs.** Writes and events are drained by polling, and each
  event's fields are read with accessors, so a binding needs nothing beyond calling C functions.
- **Errors are codes and events.** An input call returns `SHIMMER_OK` (0) or a negative code. A
  protocol failure, such as a timeout or an unsupported device, is not an error code: it is an
  ERROR event and the FAILED state.
- **No panic or exception crosses it.** `SHIMMER_ERROR_INTERNAL` means a bug in the core, and that
  handle then refuses every further call.
- **A handle owns everything it returns.** A returned pointer stays valid until the next call that
  replaces it, so a host copies what it keeps. Text is UTF-8.
- **A handle is not thread-safe.** A host calls it from one thread at a time. Separate handles are
  independent.
- **Lengths, counts and indices are `uint32_t`**, the same width on every platform.
- **It has a version.** `SHIMMER_HOST_CORE_ABI_VERSION` is bumped by each phase of work, which only
  adds calls. Each binding refuses a library at any version other than its own, which is why every
  package carries its own copy of the library. The pages here name the version a call first
  appeared in as "C ABI *n*".

The header's own preamble gives these rules in full, call by call. The rules a change to the header
must follow, and the files in which each binding checks the version, are in
[AGENTS.md](../AGENTS.md#the-c-abi).

## What the library is held to

The library is checked against references, never against itself:

- **The Java driver**, [Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API),
  wherever it has the feature. The tests require its results to the last bit, from reference
  data it produced (`tests/data/`).
- **The firmware**, where the driver has no such feature or is wrong: log-and-stream-common for a
  Shimmer3 and Shimmer3R, and verisense-firmware for a Verisense. The tests then assert the
  firmware's result beside the driver's.
- **Conformance traces**, recorded runs of the core that every binding replays exactly.

[TESTING.md](TESTING.md) says how each is used.

## Where things are

The code is grouped by product family, a folder each under `src/`. A family imports only
`common` and its own modules, with two exceptions: `neurolynq`'s port probe knows a Verisense
by its USB IDs and status, and `if820` knows the Shimmer3R whose module it updates.
`recorded`, which answers as any family from the traces, and `ffi`, the C ABI, sit over the
families. `tests/library/family_dependencies.rs` fails on an import that breaks the rule.

| Family | Devices |
|---|---|
| `logandstream` | A Shimmer3 or Shimmer3R, over Bluetooth or its dock: the LogAndStream firmware |
| `smartdock` | A Consensys Base6 or Base15's own command port |
| `verisense` | A Verisense |
| `neurolynq` | NeuroLynQ: the Span and the nodes it polls |
| `if820` | A Shimmer3R's Bluetooth module (IF820) |
| `common` | What more than one family uses: the checksum, the `$` frame, a device's state and clock, the battery, the inertial sensors' calibration maths, a setting's value, a factory test's verdict, a record of named fields, a file name a host can create, reconnecting, and the clock-drift monitor |

| Path | What it is |
|---|---|
| `src/common/` | What more than one family uses. `crc.rs`, the checksum; `frame.rs`, the dock protocol's `$` frame, which a NeuroLynQ Span and node speak too; `state.rs` and `time.rs`, a device's state and clock; `battery.rs`; `kinematic.rs`, the inertial sensors' calibration maths, which a Verisense's IMU uses too; `maths.rs`, arithmetic as the Java driver does it; `setting.rs`, a setting's value; `factory_test.rs`, a factory test's verdict; `record.rs`, a record of named fields; `file_name.rs`, the names a host can create a file by; `reconnect.rs`, reconnecting after a lost link; `clock_drift.rs`, how fast a device's clock runs against its host's. |
| `src/logandstream/protocol.rs` | The state machine: the handshake, commands and timeouts, a device left streaming, link loss, the data-rate test and the factory test. |
| `src/logandstream/factory_test.rs` | The firmware's factory self-test: its report as cut from the link, over the suites, the verdict and the failure mask that a Verisense's test shares (`src/common/factory_test.rs`). |
| `src/logandstream/factory_test_report.rs` | The Shimmer3's and Shimmer3R's factory test report, read test by test (C ABI 19). |
| `src/logandstream/dock.rs` | The dock protocol, over the `$` frame (`src/common/frame.rs`), a second protocol object beside the Bluetooth one, for a Shimmer3R over its USB-C port or a Shimmer3 in its dock. Identity, configuration, battery, clock, expansion board memory, the Bluetooth module's version and the factory test (C ABI 17). |
| `src/smartdock/mod.rs` | A multi-slot dock's own protocol (Base6, Base15), a third protocol object, on the base's command port. Its version and slots, and a slot routed to the Shimmer's UART, with or without its SD card, for a `DockProtocol` there (C ABI 18). |
| `src/logandstream/model.rs`, `src/logandstream/calibration.rs`, `src/logandstream/sensors.rs` | The device: identity and firmware rules, configuration, packet layout, calibration and decoding. |
| `src/logandstream/sd_data_file.rs` | The files the firmware logs to its SD card, read as Consensys imports them. |
| `src/logandstream/sd_session.rs` | A logging session's files (`000`, `001`, ...) read as one recording (C ABI 19). |
| `src/logandstream/event_channel.rs` | The Shimmer3's and Shimmer3R's event channel: configuration byte 232's rules, the records of the button and the TTL input, the event file and the Bluetooth frame (DEV-971; C ABI 22). |
| `src/logandstream/audio.rs` | A Shimmer3R's audio recording: configuration byte 233's rule, the recorder's status, and the WAV and fingerprint files it writes under `audio/` (DEV-99; C ABI 22). Also the sound-level channel 0x38, which bit 4 of byte 233 turns on (DEV-1413). |
| `src/common/lsl.rs`, `src/logandstream/lsl.rs` | The LSL stream: the clock that stamps a stream's samples and the description a stream carries (`common`), and the stream a Shimmer3 or Shimmer3R becomes (`logandstream`) (C ABI 51). |
| `src/common/reconnect.rs`, `src/logandstream/stream_resume.rs` | Reconnecting after a lost link: when to try and when to give up, the tries as a state machine on the host's clock, and what to send once a Shimmer3's or Shimmer3R's link is back (DEV-1484; in the C ABI from 33). |
| `src/common/clock_drift.rs` | The clock drift: readings of a device's clock against its host's, their least-squares fit in ppm, and the steps that would spoil it. A step of the host's wall clock against its monotonic one starts the fit again; a step of the device's clock is counted; a host that writes the device's clock asks for a new baseline. Also the readings as CSV (DEV-1833; in the C ABI from 50). |
| `src/logandstream/framing.rs`, `src/common/crc.rs` | The streams: data packets, the data-rate test's packets, checksums, and resynchronising after corruption. |
| `src/neurolynq/` | NeuroLynQ ([NEUROLYNQ.md](NEUROLYNQ.md)). `radio.rs`, the Span's radio commands and the nodes' replies, as bytes; `span.rs`, the Span (C ABI 41); `node.rs`, a node over its own link, and `node/storage_job.rs` its storage calls (C ABI 42); `storage.rs`, `gq_file.rs` and `backup.rs`, a node's storage, its files and the Backup tree; `channels.rs`, `pairing.rs` and `slots.rs`, a trial's plan; `probe.rs`, the port probe (C ABI 42). |
| `src/verisense/` | Verisense. Its BLE messages and their checksum. The payloads a host reads (status, production configuration, time, pending events, the debug reads), each as named fields. The operational configuration as named settings. The sensors' data blocks decoded into samples, and the binary files it logs read into samples and calibrated with its calibration blob. Its factory test report, read line by line. Its session on one link, and its firmware update, for application-only packages only (C ABI 11, 12 and 20). |
| `src/logandstream/configure.rs`, `src/logandstream/settings.rs`, `src/logandstream/sensor_rules.rs`, `src/logandstream/exg.rs` | A configuration under edit (`Configuration`): settings by name, sensors turned on and off by the Java driver's rules, and the ExG chips' registers. |
| `src/logandstream/setting_commands.rs` | A configuration written one setting per command, for a Shimmer3 release without configuration memory. |
| `src/logandstream/names.rs` | The device's names: the brand record in the expansion board's EEPROM. |
| `src/logandstream/expansion_board.rs` | The board's identity (its SR number), and the page that programs it. |
| `src/logandstream/sd_transfer.rs` | The SD card over Bluetooth: listing, downloading and deleting a Shimmer3R's files. |
| `src/if820/mod.rs` | Updating a Shimmer3R's Bluetooth module (IF820) over BLE. |
| `src/recorded/mod.rs` | The recorded sensor: a Shimmer, dock, base or Verisense that answers from the traces, for trying a host with no hardware. |
| `src/ffi.rs`, `src/ffi/`, `include/shimmer_host_core.h` | The C ABI: `ffi.rs` the handles, the strings and the library's own calls, and `ffi/` each family's calls, by family. |
| `lsl-outlet/` | The optional LSL outlet: a crate of its own over liblsl, a pinned submodule that CMake builds. Linked only with `--features lsl-outlet`. |
| `tests/` | Tests against the Java driver's output (`tests/data/`), and the tests that write the traces. One test binary per family, `tests/<family>/main.rs` with a module per file; `tests/library/` for the library as a whole and the `common` family's checksum; `tests/common/` the helpers they share. |
| `conformance/` | The traces and the Verisense vectors, their format, and the WebAssembly interpreter that replays them (`run_traces.mjs`). |
| `bindings/java/` | The Java binding (JNA), as Java 8 bytecode with the native libraries in its jar. Java Shimmer Capture, a Swing app over it (`examples/capture/`). |
| `bindings/python/` | The Python binding (ctypes), Python 3.9 on, a wheel per platform. A BLE link over bleak (`BleLink`), a synchronous host (`Session`), a bleak example, and Shimmer Capture (BLE and Bluetooth Classic). |
| `bindings/typescript/` | The TypeScript binding, over the core built as WebAssembly, for browsers and Node. A host over Web Bluetooth (`ShimmerSession`), and Shimmer Capture on that alone (`examples/capture/`). On React Native, over the core as a native module (`react-native/`). |
| `bindings/android/` | The Java binding as an Android library (AAR), Android 7.0 on, with the library for each ABI. Shimmer Capture, an example app (`capture/`). |
| `bindings/csharp/` | The C# binding (P/Invoke), .NET Standard 2.0 and .NET 8: the protocol, the dock protocol, configuration editing, SD data files and the Bluetooth module's update. A host with async/await (`ShimmerSession`) over a link (`SerialLink` for Bluetooth Classic, or `RecordedSensor`). A BLE link on Windows (`ShimmerResearch.HostCore.Ble`, over WinRT). Shimmer Capture on Avalonia (`examples/Capture`). For Verisense: the session, its firmware update, its calibration and its utilities, but not yet its messages, configuration, data or files classes. |
| `bindings/swift/` | The Swift binding: a Swift package over the core built as an XCFramework (`build-xcframework.sh`, for iOS, the iOS Simulator and macOS), iOS 13 and macOS 11 on. A BLE link over CoreBluetooth (`ShimmerHostCoreBLE`). Shimmer Capture for macOS and iOS (`examples/Capture`). |
| `bindings/dart/` | The Dart binding, for Dart and Flutter, over the core through `dart:ffi`. A build hook builds the core with cargo for each app's platform. The link and session (`ShimmerSession`, `TraceSensor`), a BLE link for Flutter (`ble/`, over universal_ble), and Shimmer Capture in Flutter (`capture/`). |
| `bindings/CAPTURE.md` | Shimmer Capture, the app every binding ships: what it does, the figures it shows and the files it writes, the same in each. |
| `bindings/HOST.md` | The link and the session every binding offers: the contract a transport and a host meet in each, and where each binding stands against it. |
| `tools/ble-device-test/` | A development tool: the core over BLE on Windows, with the Java driver's transport. |
| `tools/java-reference/` | The exporters that make the Java driver's reference data in `tests/data/`. |
| `hil/` | Hardware-in-the-loop tests on real Shimmer3 and Shimmer3R units, over BLE, Bluetooth Classic and USB, with a report per run (DEV-1259): a pytest suite over the Python binding, runners for the C#, Swift and Android bindings (`csharp`, `csharp-usb`, `swift-ble`, `swift-classic`, `swift-usb`, `android`), and `base_hil.py` for the multi-slot bases. `hil/SPEC.md` is their contract, and `hil/README.md` says how to run them. |
| `docs/` | These pages. [README.md](README.md) lists them. |
