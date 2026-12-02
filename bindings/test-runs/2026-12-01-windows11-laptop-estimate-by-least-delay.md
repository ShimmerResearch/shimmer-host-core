# A Shimmer3's estimated RealTime, placed by the packet with the least delay in the first 500 ms

- **When:** 2026-12-01
- **Commit:** the commit that records this run, on main at `ccecefb` (C ABI 33)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`) and
    WinLibs gcc; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript as `bindings/typescript`'s lockfile has it
  - .NET SDK 10.0.404, the tests on .NET 8
  - JDK 21, and Gradle 9.9.2 (the wrapper)
  - Python 3.10.11, with bleak 3.0.2 for the units
- **Units:** Shimmer3-67A0 (Shimmer3 IMU, SR31-9-1, LogAndStream v1.01.013, RN4678 V1.00.5) and
  Shimmer3-A615 (Shimmer3 Bridge Amplifier+, SR49-3-1, v1.01.013, RN4678 V1.23), both in a Base6,
  over BLE.

## Why

The C ABI 32 bench check (`2026-12-01-windows11-laptop-c-abi-31-33-on-units.md`) found a Shimmer3's
estimated RealTime later than the device's clock by more than the uncertainty it states. On
Shimmer3-67A0 it was at least 31 to 37 ms late, in 3 of 3 runs, against a stated 14.5 to 22 ms.

The rule took the first packet's arrival as the moment it was sampled. Every packet arrives later
than it was sampled, by the link's delay, and a stream's first packets are the slowest. In five more
streams, three on 67A0 and two on A615, the first packet came 40 to 48 ms behind the fastest of the
next half-second, every time.

## What changed

**Placing.** An estimated stream is now placed by the earliest offset any of its packets gives in
the first 500 ms of arrivals (`ESTIMATE_WINDOW_MS`), which is the packet with the least delay.
- Each packet's offset is the clock read's ticks, less its counter, plus the host's time since the
  read's midpoint.
- The packet that closes the window counts.

**Holding.** Until the stream is placed, its samples are held, then given out together, moved by
the difference, and in the order they came. They are given out early when:
- a tick at `next_deadline` falls due (the window's end is one of its deadlines);
- anything else comes in the stream, such as a status, a battery reply, an event record or an ACK;
  dropped bytes don't count;
- the stream stops, or the link is lost.

`timeline` is null until the stream is placed.

**Unchanged:**
- **The uncertainty** stays half the read's round trip. The fastest packet's own delay adds to it,
  always later.
- **The other sources:** an exact (Shimmer3R) stream and a host-placed one are never held. The
  host-placed source stays the first packet's arrival, as System_Timestamp_Plot.
- **Interfaces:** no C ABI function or constant changed, so `ABI_VERSION` stays 33.

The doc comments that described the estimate change with it: the header, `src/ffi.rs`, the README,
and each binding's `TimelineSource` and README.

**Traces:**
- `timeline_shimmer3_estimated` changes on purpose:
  - the first four data notifications give no samples, and the deadline becomes the window's end;
  - the fifth gives the held samples together;
  - every RealTime moves 97.844 ms earlier, the recorded unit's first packet having been that much
    slower than the fastest in its first half-second;
  - the sample count is unchanged, at 414.
- `timeline_shimmer3_estimated_first_packets_late` is new: the same stream with its first data
  notification 60 ms late, placed by the ones on time.

**New tests:**
- the arithmetic, in `model.rs`'s `timeline_tests`;
- in `tests/timeline.rs`:
  - samples held, then given out in order;
  - a tick at the deadline gives them out;
  - a stop or a lost link in the window gives them out first.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 115 suites, 1,922 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 370 of 370 traces and 9 of 9 Verisense vector files replayed identically (ABI 33) |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | Typecheck and build clean, 539 of 539 |
| React Native, the package's tests | `node scripts/generate-core.mjs --check`, then `npm test` (in `bindings/typescript/react-native`) | Unchanged, 40 of 40 |
| Java | `gradlew -Dorg.gradle.java.home=<JDK 21> test checkJar captureTest hilTest` | 503 of 503, checkJar passed, Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 481 of 481, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 610 passed, on 3.10 |

Gradle 9.9 needs JDK 17 or later to run. A user-level `gradle.properties` that sets
`org.gradle.java.home` to an older JDK stops the build, so it was overridden on the command line.

## On the units

**How:** a Python `Session` over BLE with `sensor_clock_time=True`, then `read_real_time_clock()`,
then a stream of 15 s.
- **Arrival:** each sample's packet arrival is its `System_Timestamp`, the host's clock when it came.
  The callback isn't used, because held samples reach it late.
- **The floor on lateness:** (host − device, from the read) − half the round trip − the lowest
  (arrival − RealTime). The packets' delays are never negative, so RealTime can be no earlier than
  this floor allows.
- **Mid:** the floor plus half the round trip. It takes the read's offset at face value, and the
  fastest packet's delay as zero.

**Before:** the old rule, replayed on the same five streams' arrivals.

| Unit | Before: late by at least / mid | After: late by at least / mid | Stated uncertainty, after |
|---|---|---|---|
| Shimmer3-67A0, 3 runs | 31.8 / 45.9, 32.0 / 46.5, 33.5 / 48.4 ms | −12.2 / 3.2, −10.8 / 4.1, −14.0 / 1.7 ms | 14.0, 15.0, 15.5 ms |
| Shimmer3-A615, 2 runs | 18.3 / 40.0, 17.4 / 40.3 ms | −9.8 / 9.3, −28.6 / 7.5 ms | 19.0, 35.5 ms |

**After, in every run:**
- **Within the stated uncertainty.** Before, 67A0's three runs were all beyond it.
- **The hold:** the first sample reached the callback 500 to 513 ms after its packet arrived.
- **The first packet** was 43.7 to 61.5 ms slower than the fastest.
- **Spacing:**
  - Samples were one period apart: 19.531 ms at 51.2 Hz.
  - In one run, one step was a tick (0.03 ms) off.
  - In two more 67A0 runs, every RealTime step equalled the unit's own `Timestamp` step exactly,
    across the held and the live samples.

## Not run here, and why

| What | Why |
|---|---|
| Swift, and SwiftUI Capture; Dart, and Flutter Capture | No Mac, and no Dart or Flutter on this laptop. Only doc comments changed in them; the change is in the core they call |
| Android, instrumented | Not run. The AAR replays the traces through the Java binding's replay, which passed |
| A Shimmer3 over Bluetooth Classic, and a Shimmer3R | Not on units here. A Shimmer3R stream is exact and never held, as the tests check; Classic takes the same path as BLE in the core |
| TypeScript and the other bindings on units | Only Python ran on units. Every binding calls the same core, and replays the traces |
