# LSL at C ABI 45 on Linux, an Android phone and a Shimmer3R (DEV-1685)

When: 2026-12-17. Commit: the branch `DEV-1685_lsl_core_rules` with `main` merged in at `371a82ce`, plus the
change that types every ExG channel by the chips' mode (below). Machine: a Windows 11 laptop, Windows 11 Pro
10.0.26200, with WSL2 (Ubuntu 24.04.4 LTS, Linux 6.18) and a Samsung Galaxy A14 (SM-A145F, Android 15,
arm64-v8a) over USB.

Toolchains: Rust 1.99.0 (pinned) on both Windows and Linux, CMake for liblsl (Visual Studio 18's on Windows,
the distribution's on Linux), JDK 21 with Gradle 9.9, Android NDK 30.0.16248370 with cargo-ndk 4.1.2, .NET 8,
Python 3.11, Dart 3.14.

## Results

| What | Command | Result |
|---|---|---|
| Core on Linux | `cargo test --release --features lsl-outlet --workspace --no-fail-fast` in WSL2 | 2,338 passed, 0 failed, before the ExG change below (it touches `describe` only; Windows has the later count) |
| Core on Windows | the same | 2,340 passed, 0 failed, after the ExG change; clippy `-D warnings` clean |
| Android, a phone | `cargo ndk -t arm64-v8a`, then `./gradlew :connectedDebugAndroidTest -x cargoNdk` | `AndroidTraceReplayTest` 412 of 412 and `AndroidVerisenseVectorsTest` 9 of 9, 0 failures, 0 errors, 0 skipped; the library without the `lsl-outlet` feature, for arm64-v8a only |
| Python | `python -m pytest` in `bindings/python` | 713 passed, 7 skipped, 1 failed: `test_a_serial_port_that_opens_after_its_link_was_closed_is_closed` needs pyserial, which that environment does not have |
| Java | `./gradlew test` | 0 failures |
| C# | `dotnet test` on the binding's tests | 544 passed, 0 failed |
| Dart | `dart test`; `dart analyze --fatal-infos` | 551 passed; no issues |

## A Shimmer3R into the outlet

Unit 5A9A (Shimmer3R, ECG/EMG/Resp board SR47-8-1, LogAndStream v1.01.027), over BLE at a 15 ms connection
interval, 512 Hz: `lsl_stream.py Shimmer3R-5A9A-BLE 40 --check`. The outlet pushed 19,744 samples; a pylsl inlet in
the same process received 19,744 over 38.56 s on the LSL clock, so none was lost, and the stream arrived as
`Shimmer_5A9A`, type `Sensor_Data`, `source_id` the MAC, 8 channels. The core's drift fit settled at +6 to +9 ppm
after 30 s. One unit, one run, no reference: it checks the description and the delivery, not the stamps' place
on true time.

## The ExG channels' types against Consensys's recordings

Consensys recordings of a Shimmer3R in each ExG mode (ECG, EMG, ExG Test, respiration) show that Consensys types
every ExG channel with the mode's label, a chip's status channel included, and respiration's ECG channels too.
The library typed them by the channel's name, so a status channel read "ECG/EMG" and respiration's ECG channels
"ECG". `describe` now types every ExG channel by the mode its channel names show. Tests:
`tests/logandstream/lsl_stream.rs`, with the channel names of the four recordings. On unit 5A9A, set to the ExG
test signal, the stream's two status channels and four test channels are now all "ExG Test", as in Consensys's
recording from the same unit.

Two recordings with GSR and PPG (a Shimmer3R) agree on the library's labels and types: `GSR_*` "GSR", `PPG_A1`
and `PPG_A13` "PPG A1" and "PPG A13". Consensys adds channels the library does not produce and so the stream does
not carry (`PPGtoHR` and `PPG_IBI` "PPG-to-HR (with IBI)", `GSR_Trend` "GSR Metrics", the quaternions "6DOF" and
"9DOF"). Its `GSR_Range` unit is "no_units" in one recording and empty in another.

## A device with no MAC

`describe` now returns no stream where the MAC is unknown (a configuration not read yet, or holding all zeros or
all ones) and the host gave no name, instead of the name `Shimmer` for every such unit. The recorded Shimmer3R
trace, with its MAC replaced by zeros and by ones, was replayed in the core's C ABI test and in Python, Java and
C#: each refuses without a name and gives the stream the host's name, as `source_id` too, with one. Windows only:
core 2,342 passed and 0 failed with the outlet feature, clippy clean; Python `test_lsl.py` 10 passed; Java
`LslTest` 9 tests, 0 failures; C# `LslTests` 10 passed. Not run: Linux, Android and a unit with a blank
configuration (none was available).

## Not run

- Android's library with the `lsl-outlet` feature, and the other ABIs (armeabi-v7a, x86_64).
- Linux with a display or a Bluetooth link; the Linux run is the core's tests only.
- The Mac: Swift, the iOS Simulator, Dart's ffigen regeneration of `native.dart`.
- Unit 6E24 (flat battery) and B7ED (Shimmer3, Bluetooth Classic).
- A mixed ExG mode (one chip in ECG, the other in EMG): the types follow the first mode the names show; no
  recording of one was available.
