# C ABI 31: the clock set before a configuration write over the dock

- **When:** 2026-11-30 to 2026-12-01
- **Commit:** the commit that records this run, on the C ABI 30 commit (`98b5b5e`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`) and
    WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21, and Gradle 8.14.3
  - Python 3.10.11
- **Units:** none.

## What changed

The dock protocol's configuration write now sets the device's clock to the wall clock first, as
Consensys writes a docked device's configuration (BasicDock.CallableWriteConfig: the clock from
the PC's time, then the configuration).
- **Stamped when sent:** the clock write is WRITE RTC_CFG_TIME, stamped as `set_real_time_clock`'s is.
- **Always written:** even when no chunk differs.
- **No chunk after a failed clock:** if the device does not acknowledge the clock, no chunk is sent.
  What it holds is still read back, as after a refused chunk.
- **The result text** starts "the clock set to the wall clock, then", or "the clock not set, so".

C ABI 31 adds the setting: `dock_set_clock_with_configuration` and `dock_clock_with_configuration`.
- It is on by default.
- A write takes it as it is when the write is called.

Each binding wraps it:

| Binding | Where |
|---|---|
| TypeScript | `DockProtocol.clockWithConfiguration` and `setClockWithConfiguration`, and the same on `DockSession`. `DockSession.writeConfiguration(data, { setClock })` sets it for one write |
| Java | `setClockWithConfiguration` and `isClockWithConfiguration` |
| Python | `clock_with_configuration` and `set_clock_with_configuration` |
| C# | `ClockWithConfiguration` |
| Swift, Dart | `clockWithConfiguration` |

**Traces:**
- **Changed on purpose:** three existing dock traces now carry the clock write and its ACK before
  each configuration write, and the new result text: `dock_configuration_written`,
  `dock_configuration_chunk_refused` and `dock_capture_view`. They were rewritten with
  `SHIMMER_UPDATE_TRACES=1` for `tests/dock.rs` alone, and every diff line was read.
- **New:** `dock_configuration_clock_refused` (nothing written) and
  `dock_configuration_clock_off_then_on`.
- **Op:** dock traces have a new op, `clockwithconfig`.

**On the bench:** every USB configuration write now also sets the unit's clock to the PC's time,
as Consensys's does. That includes the HIL runners' write and restore.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 113 suites, 1,863 passed and 1 failed: `tests/smart_dock.rs`'s slot configuration write, which set the clock itself before the write and so expected one clock frame where there are now two. It now leaves the clock to the write, as Consensys's SmartDock does, and `--test smart_dock --test dock` then passed 46 of 46 and 83 of 83 (6 new); `tests/abi.rs` 46 of 46 |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 361 of 361 traces and 9 of 9 Verisense vector files replayed identically (ABI 31) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | Typecheck and build clean, 511 of 511 (the 2 new traces and 1 new DockSession test among them) |
| React Native, the package's tests | `node scripts/generate-core.mjs`, `--check`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated (486 functions), 40 of 40 |
| Java | `gradlew test checkJar captureTest hilTest` | 477 of 477, checkJar passed (ABI 31), Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 454 of 454, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 580 passed, on 3.10 |

**Each binding's new mapping was broken once on purpose.** That covers Java, Python, C#,
TypeScript and the WebAssembly replay. In each, the setter and getter were inverted together, so
the read-back still agreed. `dock_configuration_clock_off_then_on` then failed on its frames: a
clock write appeared where the trace has the chunk. Restored, every one passed.

## Not run here, and why

| What | Why |
|---|---|
| Dart, and Flutter Capture | No Dart or Flutter on this laptop. `lib/src/native.dart` was edited by hand, as `tool/ffigen.dart` would write it; not compiled or run |
| Swift, and SwiftUI Capture | No Mac. Written, not compiled or run |
| Android, instrumented | Not run this time. The AAR replays the traces through the Java binding's replay, which passed |
| Python's offline HIL | Not run this time |
| Any unit | Not in this run. A configuration write over USB-C on a Shimmer3R, with the clock read afterwards, is the check owed |
