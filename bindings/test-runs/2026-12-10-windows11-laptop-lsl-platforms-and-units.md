# LSL at C ABI 40: Linux, Android, Dart, and Shimmer3 and Shimmer3R units on one bench (DEV-1685)

When: 2026-12-10. Commit: `a58abf16` for the platform builds below, the branch as pushed that day for the
units. The bench scripts are `bindings/python/examples/sync_speaker_test.py`, `lsl_stream.py`, and a
two-to-three unit knock script that streams each unit through its own outlet (it is not in the repository;
`conformance/` and the earlier run record say what it does).

Machine: a Windows 11 laptop. Toolchains: Rust 1.99.0 (pinned), JDK 21, Gradle 9.9.3, Android NDK
30.0.16248370 with cargo-ndk, Dart 3.14.1, Python 3.11 with bleak, pylsl 1.20.1, pyxdf 1.16.8 and pyserial
(installed for the Classic link), LabRecorder's command-line recorder 1.14.0, WSL2 with Ubuntu 24.04
(CMake 3.28.3, gcc 13).

Units, all over their own links to the laptop: **6E24**, a Shimmer3R GSR+ (SR48-8-1), LogAndStream
v1.01.025, BLE; **5A9A**, a Shimmer3R ECG/EMG/Resp (SR47-8-1), v1.01.027, BLE; **B7ED**, a **Shimmer3**
ECG/EMG/Resp (SR47-5-1), v1.01.009, over **Bluetooth Classic** (its serial port). Each at 512 Hz with the
low-noise accelerometer on; each unit's configuration was read first and written back at the end.

## The platforms

| Platform | What ran | Result |
|---|---|---|
| Linux (WSL2, Ubuntu 24.04), a copy of the branch | `cargo test --release` | 1,998 passed, 0 failed |
| | `cargo test --release --workspace --features lsl-outlet` (liblsl built from source on Linux) | 2,001 passed, 0 failed |
| Android library | `./gradlew assembleRelease` (arm64-v8a, armeabi-v7a, x86_64) | built, 3 min 56 s, the AAR is 2,586,674 bytes, at ABI 40 |
| Android on a Samsung Galaxy A14 (SM-A145F), Android 15, arm64-v8a | `./gradlew :connectedDebugAndroidTest` | 389 tests, 0 failures: `AndroidTraceReplayTest` 380, `AndroidVerisenseVectorsTest` 9 |
| Android, the outlet | `cargo ndk -t arm64-v8a build --release --features lsl-outlet` | **failed:** `could not find native static library lsl`. `lsl-outlet/build.rs` called CMake without the NDK toolchain file; fixed in the next section, and built for arm64-v8a afterwards |
| Dart 3.14.1 | `dart test` as committed | **0 of 14 test files load:** `session.dart:105`, the getter `keepAlive` is not defined for `Link` |
| | the same with `(l as KeepAliveLink).keepAlive`, in the working copy only | 510 of 510 passed |
| | `dart run tool/ffigen.dart` | did not run: no libclang on this machine |

Not run: the outlet's own tests on Android (the phone ran only the Java binding's replays), iOS, macOS
and Swift (the Mac run records have them).

## The three units knocked together

A first attempt ended at once and recorded nothing: the script's path to the Classic link was wrong, so
B7ED did not open and no sample was logged (the bundle was tapped for nothing). Fixed, and a 5 s run opened
all three and streamed (2,737 samples from B7ED, against 2,649 and 2,713).

The run: 6E24, 5A9A and B7ED strapped together, 240 s, three rounds of five taps, about 123,000 samples
from each. Each pair's difference at each tap, with the core's stamps (a replay of `StreamClock` on the
logged device and arrival times) and with arrival times alone:

| Pair | Taps both saw | Core: mean | SD | Arrival: mean | SD |
|---|---|---|---|---|---|
| 6E24 less 5A9A (both BLE) | 18 | 14.31 ms | 1.42 | 15.98 | 14.05 |
| B7ED (Classic) less 5A9A | 16 | 22.00 ms | 1.31 | 120.81 | 39.02 |
| B7ED less 6E24 | 16 | 7.73 ms | 1.70 | 103.45 | 42.46 |

The three constants agree (14.31 + 7.73 = 22.04). The core's 14.3 ms for the two Shimmer3Rs is the earlier
knock's 14.7 ms and the speaker's 16.8 ms. On arrival alone a Classic unit's difference ranged over
166 ms; with the core's stamps it is 1.3 ms.

Taps of B7ED were weaker: peaks of 5 to 15 m/s², against 10 to 24 for the Shimmer3Rs; it missed two taps
that both Shimmer3Rs saw. Not shown: true time (the constants have each sensor's own delay in them).

## Why B7ED could not be timed against the speaker

Four preflights: B7ED felt 0 of 5 bursts each time. Its accelerometer works (gravity reads about 11 m/s²,
noise floor the same as the others', and firm hand taps reached 0.79 m/s² against a resting 0.02), and each
burst reached it at 1.9 to 2.6 times its noise, against 6 to 8 times for the Shimmer3Rs. That is too small for
an onset read at 30 % of the peak. Moving it onto the speaker grille did not help, and neither did a burst
of 100 Hz alone (`--burst bass`): the peak ratios did not change. The speaker test could not time B7ED; the
knock above is how it was timed.

## Two units in one LabRecorder .xdf: 5A9A (BLE) and B7ED (Classic)

150 s, both streams through their own outlets (`Shimmer_5A9A`, `Shimmer_B7ED`), recorded with
`LabRecorderCLI.exe out.xdf "type='Sensor_Data'"`. In the file: 68,354 samples (5A9A, span 133.50 s) and
68,421 (B7ED, 133.63 s); each an effective 512.0 Hz, no stamp out of order, every step 1.953 ms; each
stream's name, type, source_id, four channels and model (`Shimmer3R ECG/EMG/Resp (SR47-8-1)`, `Shimmer3
ECG/EMG/Resp (SR47-5-1)`).

Taps read from the file's own timestamps: 12 for 5A9A, 10 for B7ED, all 10 of B7ED's also 5A9A's. **B7ED
less 5A9A: median 19.22 ms, SD 4.11, from 14.3 to 25.7 ms**, falling from 21 to 26 ms in the first round of
taps to 14 to 16 ms in the second, 80 s later. The knock's replay gave 22.00 ms, SD 1.31: the median agrees
to 3 ms and the scatter is three times larger.

The link delays explain it. The shortest arrival delay in each 10 s block: **5A9A** 0.0 to 0.5 ms across
the run (and rising slowly, its drift), median delay 9 ms; **B7ED** 0 to 11 ms from block to block, median
delay about 108 ms. The core stamps from the shortest delay, so a Classic link, which buffers by about
100 ms and has a floor that moves, gives stamps that wobble by a few milliseconds: about plus or minus 5 ms
for a Shimmer3 over Classic. Not a defect of the rule; recorded as the limit.

## A link made again during a run: 6E24 and 5A9A against the speaker

360 s, 48 bursts, the speaker's start as the reference. At 120 s 6E24's session was closed (with the unit
left as it is) and opened again after 3 s, and streaming restarted; at 240 s the same for 5A9A. Each was
without samples for 7.7 s and 7.8 s. In both the device's clock went back (at sample 61,670 and 122,996),
the core restarted its clock as designed (a device time more than a second back), and the stamps carried on.
(Windows held 5A9A's BLE link, and the script used it.)

| | Before | After its own reconnect |
|---|---|---|
| 6E24, median stamp error against the speaker | 79.56 ms (16 bursts) | 77.95 ms (31) |
| 5A9A | 68.78 ms (32) | 71.41 ms (15) |

6E24 less 5A9A by the stretches between the reconnects: 9.51 ms (16 bursts), 11.24 (15), -2.34 (15).

What the table does not show, and was not expected:
- **A step in 6E24 with no reconnect of its own.** At about 230 s its error fell from 80.6 to 67.2 ms between
  two consecutive bursts and stayed there; 5A9A did not drop its link until 240 s. The lower envelope
  followed a real fall in 6E24's shortest link delay of about 13 ms. 6E24's battery was found flat later that
  day; whether a low battery changed its link is a guess.
- **The pair's constant on this connection began at about 10 ms**, not the 14 to 17 ms of every earlier
  connection. So 3 to 4 ms between connections (four fresh ones the day before) is not a guarantee: a calibrated
  offset is good to about 7 ms with an occasional step of 10 ms or more, from this run.
- A few bursts at the end read 100 to 300 ms on both units at once: the reference, not the units; the summary
  drops them as outliers. Not investigated.
- The script's "gaps in the stream" line for 6E24 read 0.0 s: it numbers the first sample after the restart,
  not the last before. The gap was 7.7 s (from the arrival times).

## A 25-minute run of 5A9A

A first attempt did not start: 6E24 was not advertising (flat battery), so the script stopped at the scan.
Then 5A9A alone, 1,500 s, 200 bursts: 768,440 samples, no gap over 1 s, no restart of the device's clock.
It felt only 9 of 200 bursts, so there is no timing against the speaker: the three units were still strapped
together in a bundle and no longer on it. The link delay needs no reference: the shortest delay in each 10 s
block rose smoothly from 0 to 5.6 ms over the run (a straight line of 3.9 ppm, the device clock's drift,
which the core's fit takes out) and **no block-to-block step over 4 ms appeared**. One unit, one run: it does
not say a step cannot happen, and it does not explain 6E24's.

## A link lost mid-stream: 5A9A into an outlet and LabRecorder

A first attempt tested nothing: the 150 s run was over before the unit was switched off (76,842 samples, 512
a second in every second of the log, no gap). The second: `lsl_stream.py` for 300 s, a voice asking for the
unit off after 60 s and on after 100 s. The script ended about 63 s in with `SessionError: the BLE link was
lost`, and the outlet went with the process. The .xdf holds 32,079 samples over 62.7 s at 512.0 Hz, no gap,
no stamp out of order, and a written footer (`sample_count` 32,078); nothing resumed when the unit came back,
because nothing was running. So: **a lost link ends the stream cleanly and loudly; reconnecting is the host's
job** (`lsl_stream.py` has no reconnect loop). Whether LabRecorder keeps recording across a returning outlet
was not tried.

## Not run

Hardware: a Shimmer3 over BLE (none here), 6E24 for the last runs (flat battery), a Shimmer3R over Classic,
LabRecorder's GUI or a newer release, a long run of a unit pair against the speaker (the 25 minutes timed
only the link delay), more than the units named. Software: iOS, macOS and Swift (see the Mac records); the
outlet on Android (does not build, above); `ffigen` on Windows (no libclang).

## After `main` was merged in (C ABI 40 on top of the keep-alive's 39)

`main` had taken C ABI 39 for the streaming keep-alive, so the LSL stream, its clock, its outlet and
the clock offset are one step, C ABI 40. 19 files conflicted, nearly all on the number. One test needed
a change: `the_header_declares_every_lsl_call` matched the keep-alive's `stream_keep_alive` as an LSL
call, and now leaves it out. Rerun on Windows afterwards: `cargo test --release --workspace --features
lsl-outlet -j 3` 2,018 passed, 0 failed (a first run without `-j` failed to link when the disk was
full, which says nothing about the code); Python 687 passed, 8 skipped, 1 deselected (needs pyserial);
Java no failing test file; C# 517 + 55 + 7 passed; Dart 524 passed; TypeScript 625 of 625, with the
WebAssembly module rebuilt, and 394 of 394 traces and 9 of 9 Verisense vector files replayed. Not rerun
after the merge: Linux, the Android phone, and the Mac checks.
