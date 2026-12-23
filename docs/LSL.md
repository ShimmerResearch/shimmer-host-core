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
list, and where the MAC is unknown and the host gave no name.

- **Its channels** are the device's calibrated channels, except the timing ones, which the stamps
  carry, and the host-side ones, which the device did not measure (`logandstream::lsl::EXCLUDED_CHANNELS`).
  `Clock 3_LSB` stays in, as it does in Consensys's Shimmer3R streams: a `Timestamp` channel in
  `Ticks`, the device's raw tick counter. It is 24 bits at 32,768 Hz, so it wraps about every 8.5
  minutes (float32 holds it exactly), and it is for lining a recording up with the unit's own SD
  log or checking for lost samples, not for analysis.
- **It describes the configuration it was made from.** The channel indices, the count and the
  nominal rate are fixed when the description is made. After a configuration write that changes
  the sensors or the rate, make a new description and open a new outlet.
- **A connected inlet recovers a lost stream by name, type, `source_id`, channel count and
  format,** not by the rate or the labels (liblsl's rule). So a stream reopened after a
  configuration change, with the same name and the same number of channels, is taken by an inlet
  still connected for the old one, which keeps the labels it already read. A host that changes the
  configuration gives the new stream a new name, or restarts its recorders.
- **Its name** is `Shimmer_XXXX`, from the last four hex digits of the MAC, and **its type** is
  `Sensor_Data`. These are the names Consensys gives its LSL streams, so consumers written for
  those find these. A host may give another name or type. A name or type with a NUL character is
  refused: a C string would end at it, and two names that differ only after it would become one.
  One with an apostrophe or a line break is refused too. liblsl puts the name, type and `source_id`
  in single quotes in the one-line query that finds a stream again, and does not escape them. No
  inlet could find that stream by it. A name or type of only spaces is taken as not given, as an
  empty one is, because liblsl's discovery drops a text of only whitespace.
- **Its `source_id`** is the MAC, so a recorder finds the same device again after the stream drops.
- **A device whose MAC is unknown has no stream until the host names it.** The MAC is unknown
  when the configuration has not been read yet, or holds no address (all zeros or all ones). Two
  such streams would share a name and a `source_id`, and a recorder would take one for the other.
  The host's name then stands in for the MAC as the `source_id`, and `describe` refuses without
  one. The bindings raise an error that says so.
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
times the samples arrived. Both are in seconds, so a host divides the calibrated `Timestamp`
channel, which is in milliseconds, by 1000 first. A link delivers in bursts, so arrival times scatter by milliseconds; the
device's clock does not. In a knock test on two Shimmer3Rs over BLE, the gap between their stamps
of the same tap varied by 0.43 ms (SD over 16 taps), against 5.7 ms when stamped on arrival.

- **The offset is the lower envelope of the arrival delays.** The line is fitted again at each
  second of device time, through the least delay of each block in the last 60 s. So a stamp is
  never after its sample arrived.
- **One early packet does not hold the line early.** Once five blocks are kept, a block alone
  that is lower than all the rest is left out of the fit. The stamps themselves come back up only at
  the slew, 1 ms a second, so a packet that arrived 100 ms early leaves the stamps up to 100 ms
  early for about 100 s. A stamp is still never after its sample arrived.
- **Stamps are not guaranteed to rise.** The line may move up only at the slew, but a fit that finds
  the offset lower moves it down at once. If the link's delay falls fast, a stamp can then be a few
  milliseconds before the one before it (5 ms in a modelled step from 8 ms to 31 ms of delay followed
  by a 244 ppm fall). A host that needs them in order sorts its samples, or holds each stamp at the
  last one pushed.
- **The drift is fitted once the blocks span 30 s**, as the median of the slopes between blocks at
  least 10 s apart. Until then the slope is 0. It follows a drift of up to 500 ppm.
- **A device clock that goes back by more than a second** from the highest time stamped since the
  last reset is a restart, and starts the clock afresh. Small steps back add up: times of 100,
  99.4 and 98.8 s restart it at the third. A smaller step, such as a packet repeated, is not. A host
  that holds samples in the warm-up releases or drops them before it takes a restart's samples.
- **A pair of times the clock cannot use** gives NaN and teaches it nothing: a time that is not
  finite, or two so far apart that a `double` cannot keep the delay between them (1e20 and -1).
  Real times, seconds of a clock since it started, are never refused.
- **The warm-up** (`warmed_up`): an outlet holds each sample until the stream's first second of
  device time has passed. The stamp that ends it releases them all at the settled offset, each at the
  lesser of its device time plus that offset and its own arrival. The clamp matters when the offset
  has risen since the sample arrived: after a gap longer than the window, or with a warm-up of
  about five seconds or more, where the fit leaves a lone low block out. After that, each sample goes
  out at its own stamp.

A host may give the clock settings of its own (`shimmer_host_core_stream_clock_new_with_params`).
Settings that cannot fit are refused: among others, a window too short to hold the fit span and
two blocks more, which could never fit a drift. A block closes on the first sample after its end. So the
window the fit needs is the span, two blocks and two sample intervals. A device that gives a sample
every 0.48 s (15,600 ticks of 32,768 Hz) needs 33 s for a 30 s span and 1 s blocks. With 32 s the
clock measures no drift for ever. The defaults, a 60 s window, leave 30 s over. The defaults are what the bench runs used.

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

liblsl is MIT-licensed, and a library built with the outlet contains it and the libraries it builds
in. Whoever distributes such a library must include their copyright and permission notices, which
for liblsl itself is `lsl-outlet/liblsl/LICENSE`.

- **`shimmer_host_core_lsl_outlet_available`** is 1 in a build with the outlet, else 0.
- **`shimmer_host_core_lsl_outlet_open`** opens it for a description: float32 channels with their
  labels, units and types, and `desc/acquisition`. The stream is announced on the network at once.
  Null without the feature, and for a rate above 100 kHz: liblsl sizes its 360 s buffer from the
  rate, and from about 6 MHz that overflows its 32-bit integer.
- **`shimmer_host_core_lsl_outlet_push`** pushes one sample, stamped on liblsl's clock. A time that
  is not finite is refused, and so is -1, which liblsl replaces with one deduced from the last sample.
  `shimmer_host_core_lsl_local_clock` is that clock (NaN without the feature). A host reads it the
  moment a sample arrives and gives that as the arrival time to `StreamClock`'s stamp. The stamp is
  then on liblsl's clock, and goes to the outlet as it is, however long the sample waits.
- **`shimmer_host_core_lsl_outlet_has_consumers`** says whether an inlet is connected.

liblsl starts two threads when it opens an outlet, and if the system cannot start the second, liblsl
can end the process instead of returning an error (read in its source; not provoked). A host short of threads or memory has more to lose
than the stream.

Closing an outlet while inlets are connected wakes liblsl's transfer threads. In its pinned source, a
thread that wakes at the wrong moment can then wait for a sample that never comes. A host that opens and
closes streams over and over with recorders connected may so gather idle threads (read in the source; not
reproduced). Keep one outlet per stream for the life of the recording.

liblsl can be told, in its own configuration file (`lsl_api.cfg`, setting `ForceDefaultTimestamps` under
`[tuning]`), to ignore every timestamp it is given and use the time of the push. The outlet cannot
read that setting back, and a push still succeeds. A recording made under it holds the host's push
times, not the stamps, so a host that sets it gives up the clock's drift correction and the offset.
Leave it off, and check it before blaming the clock for timing that looks wrong.

The outlet is tested on Windows, Linux and macOS. It builds for iOS, the iOS Simulator and Android
arm64.

## In the C ABI and the bindings

The C ABI's handles are `ShimmerStreamDescription`, `ShimmerStreamClock` and `ShimmerLslOutlet`.
The Python, Java and C# bindings wrap them as `StreamDescription`, `StreamClock` and `LslOutlet`
in their common package, and the describe call in their LogAndStream one (Python's
`describe_stream`, Java's `LslStream.describe`, C#'s `LslStream.Describe`). Android shares the Java
binding's classes. Python's `bindings/python/examples/lsl_stream.py`
publishes a Shimmer over BLE as a stream.

A C ABI handle is for one thread at a time, and a host that shares one must say so itself. The
three bindings do: each wrapper's calls take turns, and `close` waits for a call in progress, so a
streaming callback and a shutdown may share a clock or an outlet. A Python wrapper owns its handle
and cannot be copied or pickled, because a copy would free it twice.

## Not yet supported

- **A Verisense's stream.**
- **The stream in the Swift, Dart and TypeScript bindings.** Dart declares the calls, but none of
  the three wraps them.
- **A settled clock rule.** The sync-pulse hardware test that gates it has not been run, so the
  rule may still change.

*Added in C ABI 51 (DEV-1685), wrapped by Python, Java and C#. Tests: `tests/library/stream_clock.rs`
holds the clock's rules and writes the library trace `lsl_stream_clock`, `tests/logandstream/lsl_stream.rs`
the stream's, and `tests/ffi/abi.rs`, Python's
`test_lsl.py`, Java's `LslTest` and C#'s `LslTests` replay, with the clock offset among its calls.
`lsl-outlet/tests/loopback.rs`
opens real outlets. Run on a device only through Python: on Shimmer3Rs over BLE and a Shimmer3 over
Bluetooth Classic, recorded through LabRecorder, at C ABI 40 and 45, and not yet at C ABI 51
([bindings/TESTED.md](../bindings/TESTED.md)).*
