# LSL stream clock, two-unit knock test (DEV-1685)

When: 2026-12-08. Commit: 807e0ea6 plus the uncommitted MAC-separator fix (`src/lsl.rs`).
Machine: Windows 11 laptop (BLE). Library: `cargo build --release --features lsl-outlet` (liblsl 1.17.7 static).
Python: 3.11 (Store), `bleak`, `pylsl`.

Units: Shimmer3R GSR+ (SR48-8-1, LogAndStream v1.01.025) and Shimmer3R ECG/EMG/Resp (SR47-8-1, v1.01.027),
strapped together, both over BLE, both at 512 Hz with the low-noise accelerometer on. Each unit's
configuration was read first and written back after (51.2 Hz and 128 Hz restored, read back complete).

What ran: each unit through `StreamDescription` / `StreamClock` (with the warm-up hold) / `LslOutlet`,
read back by a separate pylsl recorder process; every sample also logged raw (device time, arrival on the LSL
clock). 240 s: 30 s still, then three rounds of five firm taps two seconds apart (about 36, 116 and 196 s).
Tap time on each unit: first crossing of half the smaller peak, interpolated; the pair difference (unit A less
unit B) is what matters, because the sensors' own delays are a constant.

Results, two runs of 240 s (pair offset, unit A less unit B, ms; mis-detected taps dropped):

| Run | Stamping | Round 1 mean / SD | Rounds 2 and 3 mean / SD |
|---|---|---|---|
| 1 (15 taps) | device stamps through StreamClock | -1.6 / 3.2 | 14.6 / 1.6 |
| 1 | arrival stamps (as Consensys) | 20.0 / 6.4 | 20.3 / 4.8 |
| 2 (16 taps) | device stamps through StreamClock | 1.5 / 0.3 | 13.2 / 2.1 |
| 2 | arrival stamps | 21.6 / 8.4 | 17.5 / 9.4 |

Samples logged per unit: 122,839 and 122,489 (run 1), 122,839 and 122,909 (run 2); the recorder received
about 120,800 to 120,830 each (it starts after the streams resolve).

## The step, and what it is

Both runs: device-stamp pair offset steps by 12 to 16 ms, once. Replaying the raw logs offline through
`StreamClock` puts the step at 55 to 70 s, on one unit's offset (rising about 1 ms/s, the slew limit, from
about 60 s). The first-10-s window of that unit holds an arrival delay (arrival less device time) about 14 ms
lower than anything after (the units' connection interval is 15 ms); the other unit has no such outlier. The
clock's 60 s window keeps that one early packet as the lower envelope, then drops it at about 60 s and the
offset rises to the settled floor. So until 60 s that unit's stamps were about 14 ms early, one connection
interval, from a single lucky packet. This is the rule's behaviour, not tap detection or the units.

Open: whether the envelope should resist a single packet (a low percentile of the window, or a floor that
needs a second block near it). The relative scatter figures above hold either way; a shared offset against true
time still cannot be seen with this test.

## The envelope rule changed (same day), and run 3

`StreamClock` now leaves out one block alone that is lower than all the rest once five blocks are kept (the
second least stands in); tests/lsl.rs has a test for it (it fails on the old rule: stamps 14 ms early after
30 s). The clock trace was re-recorded: 1,462 stamp and offset values changed, none of drift or the
warm-up flag, by up to 1.35 ms; all four bindings replay it (core 1,989 passed; Python, Java and C# LSL tests
passed).

Run 3 (units as before, new rule): the replay of its raw log puts the 12 ms step at about 10 to 20 s, no longer
at 60 s, so a lone early packet now biases the stamps for about 15 s, not 60. No taps were made in this run,
so there is no tap-time pair offset for it. A run with taps is still wanted.

Run 4 (new rule, taps made, 17 taps both units saw, one mis-detected tap dropped, the start-up transient in the
first 10 s skipped): pair offset (6E24 less 5A9A), device stamps 14.3 / 0.19 ms (SD) in round 1, 14.9 / 0.38 in
rounds 2 and 3, 14.7 / 0.43 over all 16 taps: flat, no step. Arrival stamps: 16.6 / 6.4 in round 1, 15.6 / 5.7 in
rounds 2 and 3, 15.9 / 5.7 over all. Samples logged: 122,831 and 122,901. The constant 14.7 ms is the two units'
own delays (the same for both stampings, within the arrival's scatter), which the test cannot separate from a
shared offset against true time.

Not run: a stamp against true time (sync pulse); Shimmer3 (non-R); Bluetooth Classic.

## After merging main (C ABI 39), 2026-12-08

The branch took `main` (C ABI 38) and renumbered to C ABI 39; Dart's `native.dart` declares the seven-argument
`stream_clock_new_with_params`, `stream_clock_warmed_up`, the `lsl_outlet_*` calls and `lsl_local_clock`
(written by hand to match the header; `dart analyze` clean; ffigen not run, no libclang here, and the Dart
tests do not load on this machine). Core: 1,993 passed, 0 failed. Python: 671 passed, 7 skipped, 1 failed
(`test_a_serial_port_that_opens_after_its_link_was_closed_is_closed`, no `pyserial`; not this change). Java:
whole suite passed. C#: library 502, Capture 55, UI 7, all passed. Not run: Swift, TypeScript, Dart tests.

## A small step back is no longer a restart, 2026-12-08

`StreamClock` resets only when a sample's device time is more than a second before the last; a smaller step back
(a packet repeated or out of order) is stamped on the line as it is and keeps the fit and the warm-up. The trace
gained two stamps (a 5 ms regression and the sample after it, warmed up, offset unchanged): 1,613 stamps.
`tests/lsl.rs` has a new test for 5 ms and 900 ms back (kept) and a larger step (reset). Core: 1,994 passed,
0 failed. The Python, Java and C# LSL tests replay the trace and pass. No backward step has been seen on a unit,
so this is checked by test only.

## Settings check, and a recording through LabRecorder to .xdf, 2026-12-08

**Settings.** `StreamClockParams::check` (and `StreamClock::try_new`; the C ABI's `_new_with_params` uses it)
refuses settings that cannot fit: a block longer than the window or more than 1,000 to it (the fit compares
every pair of blocks each time one closes), a fit span longer than the window, a least baseline longer than the
span, a `max_drift` of 1 or more, plus the earlier finite/positive rules. The defaults and the trace's second
clock pass. New tests in `tests/lsl.rs` and `tests/abi.rs`; core 1,995 passed, 0 failed; the Python, Java and C#
LSL tests pass.

**.xdf.** One Shimmer3R GSR+ (LogAndStream v1.01.025) at 512 Hz, accel_ln on, over BLE, through
`bindings/python/examples/lsl_stream.py`, recorded by LabRecorderCLI (LabRecorder 1.14.0, liblsl 1.14.0; the
outlet is liblsl 1.17.7) and read back with pyxdf 1.16.8:

| | Recording 1 | Recording 2 |
|---|---|---|
| Stream | `Shimmer_6E24`, `Sensor_Data`, float32, 4 channels, nominal 512 Hz, source_id = the MAC | the same |
| Channels | Accel_LN_X/Y/Z `m/(s^2)` "Low-Noise Accelerometer"; Batt_Percentage `%` "Battery Voltage" | the same |
| desc/acquisition | Shimmer, Shimmer3R GSR+ (SR48-8-1), the MAC, LogAndStream v1.01.025 | the same |
| Samples | 12,873 over 25.1 s | 38,148 over 74.5 s |
| Effective rate | 512.00 Hz | 512.00 Hz |
| Sample spacing | 1.953 to 2.000 ms | 1.953 to 2.000 ms |
| Timestamps going back | 0 | 0 |
| Accelerometer magnitude, mean | 9.77 m/s^2 | not read |

Recording 1's footer counts 12,872 samples against 12,873 read (a difference of one, not looked into).
In recording 1 LabRecorder logged "Stream transmission broke off (Input stream error); re-connecting" 26.7 s
after it started, and the file holds 25.1 s. That is the end of the stream, not a drop: the example was run for
60 s, its outlet reported a consumer from second 35 to second 60 and was then closed, which is what the
recorder saw. Recording 2's outlet ran 100 s and the recorder was stopped at 75 s with no error. (Found
afterwards, by lining the example's per-second consumer flag up with the recorder's log; the first reading,
a dropped connection, was wrong.)
Not run: the XDF read by another tool than pyxdf; LabRecorder's GUI; a newer LabRecorder (liblsl 1.16 or later).

## What the drift slope does on these units, 2026-12-08

The raw logs of runs 1 to 4 (two Shimmer3Rs, 240 s each) replayed offline through `StreamClock` twice: as it is,
and with `max_drift` 0 (no slope; the line still follows the lowest arrival delay of the 60 s window).

| | With the slope less without, after 30 s (mean, range) | Fitted drift at the end |
|---|---|---|
| Unit 6E24, 4 runs | +0.25 to +0.31 ms, up to +0.72 ms | +4 to +9 ppm |
| Unit 5A9A, 4 runs | +0.10 to +0.13 ms, up to +0.28 ms | +2 to +4 ppm |

So on these units the slope moves the stamps by a few tenths of a millisecond (the bias it removes is at most
the drift times the 60 s window: 5 ppm is 0.3 ms), in line with the review's 1 to 2 ms at 20 to 30 ppm. The tap
test cannot see it: the pair offset's scatter with and without the slope is the same (SD 0.43 against 0.38 ms in
run 4; 1.6 against 1.6 and 2.0 against 2.0 in runs 1 and 2, where the tap picking is noisier), because tap timing is
good to a few tenths of a millisecond at best. Against true time it is still unmeasured.

## Two units in one recording, 2026-12-08

Both Shimmer3Rs (512 Hz, accel_ln) streamed at once by one process, two outlets, recorded by one LabRecorderCLI
(1.14.0) for 74.5 s and read with pyxdf: two streams, `Shimmer_5A9A` and `Shimmer_6E24`, each `Sensor_Data`,
4 channels, nominal 512 Hz, the model of each in `desc/acquisition`. 38,146 and 38,152 samples, effective 512.00 Hz,
no timestamp going back, sample spacing 1.953 ms throughout, first stamps 16 ms apart. Both units' configuration
written back (the same) afterwards. Also: `cargo clippy --release --workspace --all-targets --features lsl-outlet
-- -D warnings` clean (outlet crate included; needs CMake on PATH).

## The stamps against an event on the host's clock: a speaker, 2026-12-08

`bindings/python/examples/sync_speaker_test.py`. The laptop's speaker plays a 120 ms burst (100 Hz, 400 Hz and
1.5 kHz together, 2 ms attack) every 6 to 9 s; both Shimmer3Rs (512 Hz, low-noise accelerometer only), taped on
the chassis by the speaker grille, feel it. Each burst is timed on the host's clock by the speaker's own start
(PortAudio's DAC time for its first sample, mapped by the least local_clock minus PortAudio-clock difference
seen), and on each unit by its accelerometer's onset (the first time the 15 Hz high-passed magnitude, smoothed
over 5 samples, reaches 30 % of the burst's peak), stamped three ways. 900 s, 119 bursts, every one felt by both
units (peaks 5 to 7 times the background). The microphone heard 17 of 119, so it was not the reference.

d = the unit's stamp for the onset less the burst's host time; ms.

| | Stamping | n | Mean | SD | Trend | First third to last |
|---|---|---|---|---|---|---|
| 6E24 | arrival | 118 | 88.3 | 6.5 | +1.2 ppm | +0.3 |
| | core (StreamClock) | 118 | 77.4 | 2.1 | +1.0 ppm | +0.3 |
| | core, no slope | 118 | 77.1 | 2.1 | +0.9 ppm | +0.3 |
| 5A9A | arrival | 117 | 68.0 | 6.4 | +4.5 ppm | +2.5 |
| | core | 117 | 60.5 | 3.8 | +4.1 ppm | +2.0 |
| | core, no slope | 117 | 60.3 | 3.8 | +4.1 ppm | +1.9 |
| 6E24 less 5A9A | arrival | 118 | 20.3 | 8.0 | -2.7 ppm | -2.0 |
| | core | 117 | 16.8 | 2.5 | -2.1 ppm | -1.1 |
| | core, no slope | 117 | 16.6 | 2.5 | -2.1 ppm | -1.1 |

Read: the core's stamps scatter about three times less than stamps on arrival (pair SD 2.5 against 8.0 ms). The
trend and the step of the core's stamps are the arrival stamps' to within about 1 ppm and 1 ms, so the core
follows the host's clock as arrival does and adds no drift or step of its own over 15 minutes. What trend there
is (1 to 4 ppm for a unit) is shared by both stampings, so it is most likely the speaker's audio clock against
the host's; the pair, which the reference drift cancels from, trends -2.1 ppm. The drift slope changes the mean by
0.2 to 0.3 ms and the trend not at all: not visible at this accuracy. The pair's constant, 16.8 ms, is the knock
test's 14.7 ms to within 2 ms. The scatter of 2 to 4 ms is mostly the accelerometer onset's (a 100 Hz burst
at 512 Hz), not the clock's; the tap test resolved 0.4 ms.

Not shown: true time (the speaker's start has the output pipeline's latency and its own clock in it, and the
constants of 60 to 90 ms are that plus the sensors' and links' delays); a reconnect (the constant after one);
a unit alone for the drift slope's benefit (needs a faster-drifting device or a longer run).

## Half a clock read's round trip does not predict the pair constant, 2026-12-08

Question: can the LSL clock offset (the link's constant delay that the clock cannot see) be found
without a reference, from half the round trip of a clock read? Two Shimmer3Rs, 6E24 and 5A9A, over BLE one at a
time, 60 `read_real_time_clock` calls each, 150 ms apart, timed on the host's clock.

| Unit | Round trip, median | Half | Fastest read, halved |
|---|---|---|---|
| 6E24 | 29.6 ms | 14.8 ms | 10.7 ms |
| 5A9A | 29.5 ms | 14.8 ms | 11.9 ms |

Read: both units give 14.8 ms, and the speaker test puts 6E24 about 15 to 17 ms after 5A9A, so a half-round-trip
correction applies the same number to both and leaves their difference untouched. The difference is not in
the round trip: it is more likely the phase of the connection events or the packetising, which a round trip does
not see. Not shown: whether the common 14.8 ms is real (nothing here measures true time).

## Calibrating the offset against the speaker, and checking it on new connections, 2026-12-08

`sync_speaker_test.py` gained `calibrate` (3 minutes: each unit's median of core stamp less the speaker's start,
printed as the LSL clock offset to subtract, raw and aligned to the fastest unit) and `verify` (the same run with
`--offsets` applied through the library's `StreamClock.clock_offset_ms`, C ABI 40). Same bench as the
15-minute run: the two units taped by the speaker, 512 Hz, low-noise accelerometer only, 23 bursts a run, the
speaker's own start (the DAC time) as the reference, volume at maximum. Each run connects afresh.

The offline check first, on the 15-minute run's 119 bursts: the median of 6E24 was 76.7 and 77.7 ms in the two
halves and 76.5 ms in the first 3 minutes; of 5A9A 60.2, 61.0 and 59.7 ms. The means were far off (SD about 20 ms:
a few bursts land late), so the offset is the median. The pair's median was 16.7 ms.

Calibration run: 6E24 +79.50 ms, 5A9A +62.61 ms (raw; they hold the speaker's own latency), aligned 16.89 and 0.00 ms
(standard error 0.7 and 0.6 ms). Then four runs on new connections with the raw offsets applied; the residual is
the core's stamp less the reference after the offset:

| Run | 6E24 | 5A9A | 6E24 less 5A9A | Pair SD |
|---|---|---|---|---|
| 1 | -3.30 | +0.47 | -3.77 | 5.6 |
| 2 | -1.32 | +2.07 | -2.06 | 2.6 |
| 3 | +0.07 | +1.02 | -0.96 | 1.6 |
| 4 | -4.18 | +0.25 | -4.43 | 5.4 |
| Mean | -2.2 | +0.95 | -2.8 | |

Read: the pair's 16.9 ms is down to 1 to 4.4 ms (a mean of -2.8, about 83 % removed) on every new connection. 5A9A
is within 2.1 ms of zero each time; 6E24 runs about 2 ms early on average. In runs 1 and 4 the first third of
6E24's bursts was 6.5 and 8.3 ms early and the last third 1.1 ms: an early settling, not a constant (not
investigated: the clock's envelope still converging is the likely cause). Re-analysing run 1's saved data with the
library's offset set on the core's clocks gave the same numbers as subtracting it in the analysis (-3.30, +0.47,
-3.77).

Not shown: alignment to true time (the reference has the speaker's output latency in it, which only the
aligned offsets cancel); more than one pair of units; a per-model constant; the cause of 6E24's 3 ms shift.

## The LSL clock offset (C ABI 40), 2026-12-08

A number of milliseconds taken off every stamp, set on the clock (`StreamClock.clock_offset_ms`, ABI
`stream_clock_set_latency`) and on the description (`stream_description_set_clock_offset`), which the outlet
publishes as `desc/synchronization/offset_mean` in seconds when it is not 0. 0 to 10000 ms; earlier only, so a
stamp is still never after its arrival; the fit is untouched; a reset keeps it. The conformance trace is
unchanged (it replays 1,613 stamps with no offset).

| Check | Result |
|---|---|
| Core, `cargo test --release` | 1,998 passed, 0 failed |
| Core and the outlet, `--workspace --features lsl-outlet` | 2,001 passed, 0 failed (the outlet's loopback test reads `offset_mean` back through a liblsl inlet, and its absence at 0) |
| `cargo clippy --workspace --features lsl-outlet --all-targets -- -D warnings` | clean |
| Python, whole suite, Python 3.11 venv without pylsl | 672 passed, 7 skipped, 1 failed (the serial-port lifecycle test, as before) |
| Python, `test_lsl.py`, with pylsl | 9 of 9, the header read back through an inlet holds `offset_mean` |
| Java, JDK 21, Gradle | 527 of 527 |
| C#, .NET 10 (net8.0) | 503 + 55 + 7 passed, 0 failed |
| TypeScript, Node, after rebuilding the WebAssembly module (it was at ABI 37) | 611 of 611, typecheck clean |
| A real Shimmer3R (6E24), `lsl_stream.py ... --clock-offset-ms 16.9 --check`, 12 s | 6,079 samples through a pylsl inlet, no held samples |

What the new tests assert: every stamp is exactly the offset earlier and the fit, the drift and the warm-up are
not (core, Python, Java, C#); an invalid offset (negative, NaN, infinite, over 10 s) is refused and changes
nothing; a reset and a device restart keep it; a NULL handle is refused; the description carries it.

Not run: Swift and Dart (no Mac or Flutter here). `bindings/dart/lib/src/native.dart` was edited by hand to ABI 40
(four functions), so `dart run tool/ffigen.dart` is owed. TypeScript, Swift and Dart do not wrap the LSL calls.
