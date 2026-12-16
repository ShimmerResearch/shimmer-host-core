# The LSL stream

Lab Streaming Layer (LSL) is how research tools such as LabRecorder and PsychoPy record streams
from many devices on one clock. The library gives a host what an LSL outlet needs for a Shimmer3
or Shimmer3R: the stream a device becomes, and the clock that stamps its samples. Those are rules,
so they live in the library, and every host publishes the same stream and stamps it the same way.

liblsl itself is a C++ networking library, so it stays out of the core. An optional crate gives a
build one outlet over it ([below](#the-outlet)). The clock and the description's data are in `src/common/lsl.rs`, the stream a Shimmer3 or
Shimmer3R becomes in `src/logandstream/lsl.rs`, and the C ABI in `src/ffi/common/lsl.rs` and
`src/ffi/logandstream/lsl.rs`.

## The stream

`logandstream::lsl::describe` gives the stream a connected device becomes. Through the C ABI it is
`shimmer_host_core_logandstream_stream_describe`, which returns null until the handshake has read the channel
list.

- **Its channels** are the device's calibrated channels, except the timing ones, which the stamps
  carry, and the host-side ones, which the device did not measure (`logandstream::lsl::EXCLUDED_CHANNELS`).
  `Clock 3_LSB` stays in, as it does in Consensys's Shimmer3R streams: a `Timestamp` channel in
  `Ticks`, the device's raw tick counter. It is 24 bits at 32,768 Hz, so it wraps about every 8.5
  minutes (float32 holds it exactly), and it is for lining a recording up with the unit's own SD
  log or checking for lost samples, not for analysis.
- **It describes the configuration it was made from.** The channel indices, the count and the
  nominal rate are fixed when the description is made. After a configuration write that changes
  the sensors or the rate, make a new description and open a new outlet.
- **Its name** is `Shimmer_XXXX`, from the last four hex digits of the MAC, and **its type** is
  `Sensor_Data`. These are the names Consensys gives its LSL streams, so consumers written for
  those find these. A host may give another name or type.
- **Its `source_id`** is the MAC, so a recorder finds the same device again after the stream drops.
- **Each channel** has a label (the Java driver's name), a unit and a type. The type is the GUI
  label of the channel's sensor, as Consensys types its LSL channels: "Low-Noise Accelerometer",
  "Gyroscope", "Battery Voltage". The outlet leaves the unit out for `no_units`.
- **Every ExG channel** takes the label of the chips' mode, a chip's status channel included:
  "ECG", "EMG", "ExG Test", "Respiration" (the ECG channels too) or "Custom". Consensys's recordings
  of a Shimmer3R in each of the four modes show it. The library reads the mode from the channel names.
- **`desc/acquisition`** holds the manufacturer, the model, the MAC as the serial number, and the
  firmware, each where it is known.

## The stamps

`StreamClock` maps each sample's time on the device's clock to a time on the host's, from the
times the samples arrived. A link delivers in bursts, so arrival times scatter by milliseconds; the
device's clock does not. In a knock test on two Shimmer3Rs over BLE, the gap between their stamps
of the same tap varied by 0.43 ms (SD over 16 taps), against 5.7 ms when stamped on arrival.

- **The offset is the lower envelope of the arrival delays.** The line is fitted again at each
  second of device time, through the least delay of each block in the last 60 s. So a stamp is
  never after its sample arrived.
- **One early packet does not hold the stamps early.** Once five blocks are kept, a block alone
  that is lower than all the rest is left out.
- **The drift is fitted once the blocks span 30 s**, as the median of the slopes between blocks at
  least 10 s apart. Until then the slope is 0. It follows a drift of up to 500 ppm.
- **A device clock that goes back by more than a second** is a restart, and starts the clock
  afresh. A smaller step back, such as a packet repeated, is not.
- **The warm-up** (`warmed_up`): an outlet holds each sample until the stream's first second of
  device time has passed. The stamp that ends it releases them all at the settled offset, no later
  than any of them arrived. After that, each sample goes out at its own stamp.

A host may give the clock settings of its own (`shimmer_host_core_stream_clock_new_with_params`).
Settings that cannot fit are refused. The defaults are what the bench runs used.

The one delay the clock cannot see is the link's shortest, and every stamp is late by it. The
clock offset takes it out.

## The clock offset

The LSL clock offset is a number of milliseconds taken off every stamp, to remove the link's
constant delay. The bindings take it in milliseconds, from 0 to 10000. The C ABI takes seconds:
`shimmer_host_core_stream_clock_set_latency`.

- **It moves stamps earlier only,** so a stamp is still never after its sample arrived.
- **The clock's fit is untouched,** and a reset keeps the offset.
- **The stamps already include it,** so the outlet does not publish it as
  `desc/synchronization/offset_mean`: LSL's convention is that a reader subtracts that value from
  the timestamps, and a stream that has applied the offset would be corrected twice.
- **The user measures it; the library does not find it.** Half a clock read's round trip is no
  measure of it: it was 14.8 ms on each of two Shimmer3Rs that a speaker test put 15 to 17 ms
  apart. `bindings/python/examples/sync_speaker_test.py calibrate` measures it against a speaker,
  and the [run record for 2026-12-08](../bindings/test-runs/2026-12-08-windows11-laptop-lsl-knock-two-units.md)
  has the results.

## The outlet

The outlet is the separate `lsl-outlet` crate, over liblsl v1.17.7 (the git submodule
`lsl-outlet/liblsl`). Only a build with `--features lsl-outlet` has it, and
[BUILDING.md](BUILDING.md#the-lsl-outlet) says how to make one. Without the feature, the outlet's
calls still exist and report that there is none.

- **`shimmer_host_core_lsl_outlet_available`** is 1 in a build with the outlet, else 0.
- **`shimmer_host_core_lsl_outlet_open`** opens it for a description: float32 channels with their
  labels, units and types, and `desc/acquisition`. The stream is announced on the network at once.
  Null without the feature.
- **`shimmer_host_core_lsl_outlet_push`** pushes one sample, stamped on liblsl's clock.
  `shimmer_host_core_lsl_local_clock` is that clock (NaN without the feature), and a host stamps a
  sample `local_clock - (its arrival - StreamClock's stamp)`.
- **`shimmer_host_core_lsl_outlet_has_consumers`** says whether an inlet is connected.

The outlet is tested on Windows, Linux and macOS. It builds for iOS, the iOS Simulator and Android
arm64.

## In the C ABI and the bindings

The C ABI's handles are `ShimmerStreamDescription`, `ShimmerStreamClock` and `ShimmerLslOutlet`.
The Python, Java and C# bindings wrap them as `StreamDescription`, `StreamClock` and `LslOutlet`
in their common package, and the describe call in their LogAndStream one (Python's
`describe_stream`, Java's `LslStream.describe`, C#'s `LslStream.Describe`). Android shares the Java
binding's classes. Python's `bindings/python/examples/lsl_stream.py`
publishes a Shimmer over BLE as a stream.

## Not yet supported

- **A Verisense's stream.**
- **The stream in the Swift, Dart and TypeScript bindings.** Dart declares the calls, but none of
  the three wraps them.
- **A settled clock rule.** The sync-pulse hardware test that gates it has not been run, so the
  rule may still change.

*Added in C ABI 45 (DEV-1685), wrapped by Python, Java and C#. Tests: `tests/library/stream_clock.rs`
holds the clock's rules and writes the library trace `lsl_stream_clock`, `tests/logandstream/lsl_stream.rs`
the stream's, and `tests/ffi/abi.rs`, Python's
`test_lsl.py`, Java's `LslTest` and C#'s `LslTests` replay. The trace does not carry the clock
offset, which the core's, the C ABI's and the bindings' tests hold. `lsl-outlet/tests/loopback.rs`
opens real outlets. Run on Shimmer3Rs over BLE and a Shimmer3 over Bluetooth Classic, and recorded
through LabRecorder ([bindings/TESTED.md](../bindings/TESTED.md)).*
