# How the library is tested

The library is checked in three layers, and a binding is released only when all three pass at the
same commit ([RELEASING.md](RELEASING.md)):

1. **The core against references.** `cargo test --release` holds the core to the Java driver's
   results, to the last bit, and to the firmware's specification where the driver has no such
   feature.
2. **Every binding against the core.** Every binding replays the same conformance traces through
   its own API, on every OS, and must reproduce every line.
3. **Real units.** Each binding's hardware-in-the-loop (HIL) runner drives Shimmer3 and Shimmer3R
   units over each link it claims.

## The references

- **The Java driver's output** is in `tests/data/`. Every file there was recorded from a real unit,
  or produced by the driver through the exporters in `tools/java-reference/`.
  [tests/data/README.md](../tests/data/README.md) says which, against which driver commit, and how
  to make each file again. A failing comparison means the core is wrong, unless the driver itself
  has changed.
- **The firmware's specification** is the reference where the driver has no such feature: the
  SD card over Bluetooth, the device's names, the event channel, audio and the sound level, the
  factory test, and a Verisense's calibration blob. It is also the reference where the driver is
  wrong. The tests then use devices scripted after the firmware's handlers, which answer as the
  firmware would, and the firmware documents' own worked examples and known answers. Each device
  page says which reference applies.

[AGENTS.md](../AGENTS.md) has the rules for both: never edit reference data to make a test pass,
and carry a deliberate change in the driver through to the reference.

## The traces

A conformance trace records a run through the library: every call made into it, and everything
each call produced. Every binding replays every trace identically, and the nine Verisense vector
files too ([VERISENSE.md](VERISENSE.md)).

At C ABI 45 there are 412 traces. The C ABI's own replay (`tests/ffi/abi.rs`), the WebAssembly
interpreter and each binding below replay them all, each at C ABI 45.

| Traces of | Count |
|---|---|
| The protocol | 273 |
| SD data files | 12 |
| SD sessions | 3 |
| The Bluetooth module's update | 14 |
| Reconnects | 5 |
| The dock | 31 |
| The multi-slot docks | 22 |
| Factory test reports | 14 |
| Verisense sessions | 19 |
| Verisense firmware updates | 7 |
| File records | 3 |
| The button mode | 1 |
| The NeuroLynQ Span | 8 |

Six more traces are in `conformance/library-traces/`:

- **Five, of the Verisense session's queries.** The library has those calls but the C ABI does not
  yet, so no binding replays them.
- **`lsl_stream_clock`, the LSL stream's clock** ([LSL.md](LSL.md)). The C ABI carries its calls
  (C ABI 45), and `tests/ffi/abi.rs`, Python's `test_lsl.py`, Java's `LslTest` and C#'s `LslTests`
  replay it. It moves to `traces/` once every binding does.

### Staged traces

A staged trace is one of calls the C ABI carries that not every binding has yet. It is kept in
`conformance/staged-traces/`, and replayed by the C ABI's own replay, the WebAssembly interpreter
and each binding that has its calls. It moves to `conformance/traces/<family>/` once every binding does, as
the NeuroLynQ Span's eight did.

There are 16 staged traces now, of a NeuroLynQ node over its own link (C ABI 42), in
`conformance/staged-traces/node/`. The C ABI's replay, the WebAssembly interpreter and the
TypeScript binding replay them ([NEUROLYNQ.md](NEUROLYNQ.md#a-node-over-its-own-link)).

The trace format, every kind of trace, and the test that replays them in each binding are in
[conformance/README.md](../conformance/README.md).

## CI

**CI is on again since 2026-12-14,** after it was off from 2026-11-03 for its cost. A PR runs only
what its change reaches, on Linux and Windows, with macOS only for Swift and Dart's generated
bindings, where the change is what has changed since the PR's last run that passed. The whole table
runs on main on weekday nights (`AGENTS.md` has the rules). Runs CI does not make (an app on a Mac
or a phone, the iOS Simulator, a unit) are local and recorded in `bindings/test-runs/`, and
`bindings/TESTED.md` holds each binding's latest, platform by platform.

| Binding | Where CI runs it in the whole matrix |
|---|---|
| C ABI, called as a C host would (`tests/ffi/abi.rs`) | Windows, macOS, Linux |
| Java (JNA), also loaded from its jar alone | Windows, macOS, Linux |
| Python (ctypes) 3.13 and 3.9, also installed from its wheel alone | Windows, macOS, Linux |
| WebAssembly, in Node (`conformance/run_traces.mjs`) | Linux |
| TypeScript, over the WebAssembly, in Node (`bindings/typescript`) | Linux |
| Android: the Java binding in the AAR, on an emulator (`bindings/android`) | Linux (Android 14, x86_64) |
| Swift, over the XCFramework (`bindings/swift`) | macOS |
| C# (P/Invoke), on .NET 8 (`bindings/csharp`). It replays the traces and the `utilities` vectors, not yet the other Verisense vectors | Windows, macOS, Linux |
| Dart, over the shared library its build hook builds (`bindings/dart`) | Windows, macOS, Linux |

Three more runs fall outside the table:

- **Swift on iOS.** The Swift binding is also compiled for iOS, and its tests for the iOS
  Simulator, linked against the core's static libraries. The tests ran on the iOS Simulator at
  C ABI 21 (2026-11-11, 44 passed, `bindings/TESTED.md`). They have not run there since, and not
  yet on a device.
- **The AAR on Windows.** Locally, the AAR's protocol traces also replay identically on an
  Android 16 (x86_64) emulator on Windows: the 28 there were before the battery reads. The SD
  traces have run there only in CI.
- **React Native.** The React Native package's native core replays every trace and Verisense vector
  file identically on an Android 16 (arm64) emulator on macOS, locally. It is not in CI yet
  (`bindings/typescript/react-native/README.md`).

## On real units

`hil/` holds the HIL runners: a pytest suite over the Python binding, and a runner for each other
binding. [hil/SPEC.md](../hil/SPEC.md) is the contract every runner meets: the items, their groups,
and the pass and fail rules. [hil/README.md](../hil/README.md) says how to set up a bench and run
each runner. Without a rig file, a runner touches no hardware.

## The record

[bindings/TESTED.md](../bindings/TESTED.md) is the record of what has run where. It holds a matrix
of each binding and app by platform and link, and points to a file per run in
`bindings/test-runs/`. A run that touches a binding, an app or a unit adds its file and updates the
matrix in the same change. Failures are kept as they were.
