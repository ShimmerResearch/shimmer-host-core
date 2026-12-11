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
  wrong. The tests then use devices scripted after the firmware's handlers, and the firmware
  documents' own worked examples and known answers. Each device page says which reference applies.

[AGENTS.md](../AGENTS.md) has the rules for both: never edit reference data to make a test pass,
and carry a deliberate change in the driver through to the reference.

## The traces

Bindings, each replaying every trace identically, and the nine Verisense vector files ([VERISENSE.md](VERISENSE.md)).
At C ABI 39 there are 394 traces (263 of the protocol, 12 of SD data files, 3 of SD sessions, 14 of
the Bluetooth module's update, 5 of reconnects, 31 of the dock, 22 of the multi-slot docks, 14 of factory test
reports, 19 of Verisense sessions, 7 of Verisense firmware updates, 3 of file records and 1 of the
button mode), which the C ABI's own replay (`tests/abi.rs`), the WebAssembly interpreter and each
binding below replay, each at C ABI 39. Five more, of the Verisense session's queries, are in
`conformance/library-traces/`: the library has those calls and the C ABI does not yet, so no binding
replays them.

The trace format, every kind of trace, and the test that replays them in each binding are in
[conformance/README.md](../conformance/README.md).

## CI

**CI has been off since 2026-11-03:** `.github/workflows/ci.yml` is disabled by hand. The table
says where CI ran each binding while it was on. Since then every run is local and recorded in
`bindings/test-runs/`, and `bindings/TESTED.md` holds each binding's latest, platform by platform.

| Binding | Where CI ran it, while on |
|---|---|
| C ABI, called as a C host would (`tests/abi.rs`) | Windows, macOS, Linux |
| Java (JNA), also loaded from its jar alone | Windows, macOS, Linux |
| Python (ctypes), also installed from its wheel alone; 3.13, and 3.9 | Windows, macOS, Linux |
| WebAssembly, in Node (`conformance/run_traces.mjs`) | Linux |
| TypeScript, over the WebAssembly, in Node (`bindings/typescript`) | Linux |
| Android: the Java binding in the AAR, on an emulator (`bindings/android`) | Linux (Android 14, x86_64) |
| Swift, over the XCFramework (`bindings/swift`) | macOS |
| C# (P/Invoke), on .NET 8 (`bindings/csharp`): the traces and the `utilities` vectors, not yet the other Verisense vectors | Windows, macOS, Linux |
| Dart, over the shared library its build hook builds (`bindings/dart`) | Windows, macOS, Linux |

The Swift binding is also compiled for iOS, and its tests for the iOS Simulator, linked against the
core's static libraries; they ran on the iOS Simulator at C ABI 21 (2026-11-11, 44 passed, `bindings/TESTED.md`) and not
since, and not yet on a device. Locally, the AAR's protocol traces (the 28 there were before the
battery reads) also replay identically on an Android 16 (x86_64) emulator on Windows; the SD traces
have run there only in CI. The React Native package's native core replays every trace and Verisense
vector file identically on an Android 16 (arm64) emulator on macOS, locally, and is not in CI yet
(`bindings/typescript/react-native/README.md`).

## On real units

`hil/` holds the HIL runners: a pytest suite over the Python binding, and a runner for each other
binding. [hil/SPEC.md](../hil/SPEC.md) is the contract every runner meets: the items, their groups,
and the pass and fail rules. [hil/README.md](../hil/README.md) says how to set up a bench and run
each runner. Without a rig file a runner touches no hardware.

## The record

[bindings/TESTED.md](../bindings/TESTED.md) is the record of what has run where. It holds a matrix
of each binding and app by platform and link, and points to a file per run in
`bindings/test-runs/`. A run that touches a binding, an app or a unit adds its file and updates the
matrix in the same change. Failures are kept as they were.
