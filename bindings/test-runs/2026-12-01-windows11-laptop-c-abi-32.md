# C ABI 32: each streamed sample's time on the device's clock

- **When:** 2026-12-01
- **Commit:** the commit that records this run, on the C ABI 31 commit (`bd08dcf`)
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

A Bluetooth stream can now carry each sample's time on the device's clock: the `RealTime` channel,
in ms since 1970, the name the SD path already uses after the Java driver.
- **The setting:** `set_sensor_clock_time`. It is off by default, and with it off nothing changes.
  It takes effect when the channels are next listed, so a host sets it before `connect`.
- **The anchor:** the last clock read (`read_real_time_clock`) before the stream, as
  log-and-stream-common's `docs/SHIMMER3_TIMEKEEPING.md` §7.1 places a stream:
  - **Shimmer3R, exact.** The packet timestamp is the low 24 bits of the clock GET_RWC reads.
  - **Shimmer3, estimated.** Taken from the read's midpoint, with half its round trip as the
    uncertainty.
  - **The first packet's arrival on the host's clock** when there is no read since the clock was last
    set, or the status says the clock was never set.
- **Spacing:** samples are spaced by the device's counter.
- **A long gap:** one longer than half the counter's period has its hidden wraps added back from the
  host's clock.
- **`Timestamp`** is unchanged, as the Java driver computes it.

C ABI 32 adds `set_sensor_clock_time`, `sensor_clock_time` and `timeline_values`.
`timeline_values` gives five values: the source, the first sample's time, its uncertainty, the
wraps added back, and the exact anchor's wrap margin.

Every binding wraps them on the protocol and the session. Swift has no session, and its protocol
has it.

**Traces:**
- **New ops:** `sensorclocktime` and `timeline`.
- **New traces:** `timeline_shimmer3r_exact`, `timeline_shimmer3_estimated` and
  `timeline_host_with_a_missed_wrap`, written with `SHIMMER_UPDATE_TRACES=1` for
  `tests/timeline.rs` alone.
- **Unchanged:** every other trace. The setting is off in them.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 114 suites, 1,874 passed, 0 failed (6 new unit tests in `src/model.rs`, 4 in `tests/timeline.rs`); `--lib timeline_tests` again after a line-width tidy of two test lines, 6 of 6 |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 364 of 364 traces and 9 of 9 Verisense vector files replayed identically (ABI 32) |
| TypeScript | `npm run typecheck`, `npm run build`, `npm test` (in `bindings/typescript`) | Typecheck and build clean, 515 of 515 (the 3 new traces and 1 new session test among them) |
| React Native, the package's tests | `node scripts/generate-core.mjs`, `--check`, then `npm test` (in `bindings/typescript/react-native`) | `cpp/NativeCoreFunctions.cpp` regenerated (489 functions), 40 of 40 |
| Java | `gradlew test checkJar captureTest hilTest` | 483 of 483, checkJar passed (ABI 32), Java Shimmer Capture's tests 61 of 61, the HIL runners' tests 28 of 28 |
| C# | `dotnet test --configuration Release` (in `bindings/csharp`) | LogAndStream.Tests 461 of 461, ShimmerCapture.Tests 29 of 29, UiTests 4 of 4 |
| Python | `python -m pytest -q` (in `bindings/python`) | 586 passed, on 3.10 |

**Each binding's new mapping was broken once on purpose.** That covers Java, Python, C#,
TypeScript and the WebAssembly replay; the breaks were two of the timeline's values swapped, or the
setter inverted. The exact and estimated traces failed in each (and, for the setter, all three).
The host trace, whose swapped values are both NaN, could not catch that swap. Restored, every one
passed.

## Not run here, and why

| What | Why |
|---|---|
| Dart, and Flutter Capture | No Dart or Flutter on this laptop. `lib/src/native.dart` was edited by hand, as `tool/ffigen.dart` would write it; not compiled or run |
| Swift, and SwiftUI Capture | No Mac. Written, not compiled or run |
| Android, instrumented | Not run this time. The AAR replays the traces through the Java binding's replay, which passed |
| Python's offline HIL | Not run this time |
| Any unit | Not in this run. A Shimmer3R streaming over BLE after a clock read, its `RealTime` against the PC's clock: run 2026-12-02, below. A Shimmer3's: run the same day, below |

## The review's fix: a clock the library set anchors a stream, 2026-12-01

The anchor was dropped while the last status said the clock was never set, and only a status read
changed that. A unit straight after a power cycle is that case: the handshake's status says never
set, the library sets the clock after it, and a clock read then still placed the stream on the
host's clock. The protocol now takes the clock as set once the device acknowledges SET_RWC.

- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200; Rust 1.99.0 with the MSVC host from the
  Visual Studio Build Tools environment, in a fresh target directory; on main after C ABI 31 merged.
- **The new test first, on the code before the fix:** `tests/timeline.rs`,
  `a_clock_the_status_said_was_never_set_counts_once_the_library_sets_it`, failed (the source
  `Host`, not `Exact`); the other 4 passed.
- **With the fix:** `cargo test --release --test timeline`, 5 of 5; then
  `cargo test --release --no-fail-fast`, 1,910 passed, 0 failed. No trace changed.

Not run again: the bindings and the WebAssembly replay, which wait for the test pass after the open
pull requests are merged; and a unit.

## On the bench: a Shimmer3R over BLE, 2026-12-02

- **Commit:** main at `3e0d851` (C ABI 33, this change and its fix merged), the library built at
  `1282147`, which differs from it in docs and run records only (MSVC host)
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200; Python
  3.10.5 with bleak 3.1.0
- **Unit:** a Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.029, over BLE (its USB-C port powered,
  not opened), at 256 Hz
- **What ran:** a script through the Python binding's `Session.ble(..., sensor_clock_time=True)`:
  the handshake (which sets the clock, the default), a clock read, then 20 s of streaming, each
  sample's `RealTime` (the last channel) compared with the PC's clock when the sample reached the
  script.

| What | Result |
|---|---|
| The clock read before the stream | The device's clock 41 ms behind the PC's (the read's midpoint), the read's round trip 28 ms |
| The timeline | `EXACT`, uncertainty 0, no wraps recovered, wrap margin 256 s |
| Samples | 5,077 over 19.8 s |
| Arrival less `RealTime` | 33.1 to 76.5 ms, median 47.8 ms; no sample's `RealTime` after its arrival |
| `RealTime` from one sample to the next | 3.906 ms each (1/256 s); none backwards |
| Arrival less `RealTime` over the run | +2.82 ms a minute |

The stream is placed on the device's clock and spaced by its own counter; each sample's time comes
before its arrival by the link's delay, about 48 ms. The clock read 41 ms behind the PC's although
the handshake had just set it: the set is stamped when sent, so the device's clock lags by the time
the write takes to reach it, and `RealTime` with it. The slope is the two clocks' rates, about
47 ppm apart.

**Not run:** a gap long enough to hide a wrap (512 s). A Shimmer3: below.

## On the bench: a Shimmer3 over BLE, 2026-12-02

- **Commit, machine, toolchain:** as the Shimmer3R's run above (main at `587a093`; Python 3.10.5,
  bleak 3.1.0)
- **Unit:** a Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.013, over BLE, at 51.2 Hz (in a Base6
  slot, not selected)
- **What ran:** the same script: the handshake (which sets the clock), a clock read, 20 s of
  streaming, each sample's `RealTime` against the PC's clock at its arrival.

| What | Result |
|---|---|
| The clock read before the stream | The device's clock 45 ms behind the PC's, the read's round trip 30 ms |
| The timeline | `ESTIMATED`, uncertainty 15.5 ms (half the round trip), no wraps recovered |
| Samples | 1,015 over 19.7 s |
| `RealTime` from one sample to the next | 19.531 ms each (1/51.2 s); none backwards |
| Arrival less `RealTime` | -75.8 to +58.2 ms, median -9.1 ms; 605 of 1,015 samples with a `RealTime` after their arrival |
| Arrival less `RealTime` over the run | +6.11 ms a minute |

The source and the spacing are as designed. The placement is off by more than the uncertainty
reported: most samples' `RealTime` is later than they reached the PC, which no sample's time can
be. A Shimmer3 never sends its clock's offset from its counter, so the first packet's arrival is
taken as its sample's time, and the link's delay for that packet is in no figure: it moves the
whole stream later, and the reported uncertainty (half the clock read's round trip) leaves it out.
Over BLE here that was up to about 76 ms, where the Shimmer3R's exact source put every sample 33 to
77 ms before its arrival. Recorded as a finding, not changed: the stream's other host
implementations place a Shimmer3 the same way.
