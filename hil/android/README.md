# The HIL through the Android binding (BLE, on a phone)

The items of the HIL suite (`hil/README.md`) that are short and change nothing on a unit, run
through the Android binding (`bindings/android`): its `LogAndStreamSession` over the Capture app's
`GattLink` (`bindings/android/capture`), on a phone, against real Shimmer3 and Shimmer3R units. The
checks are the Python suite's (`hil/checks.py`), ported with its limits and its words, and the
report is that suite's format, in `hil/out/<time>-android/report.json`.

It is an instrumented test of the Capture app, `HilTest`, which runs only when given a unit
(`-e hilUnit`). Without one it is skipped, so a normal `connectedAndroidTest` scans and connects to
nothing.

## Running it

Build the Capture app and its test APK (the core is built with cargo-ndk, as
`bindings/android/README.md` says), and install both on the phone:

```
cd bindings/android
./gradlew :capture:assembleDebug :capture:assembleDebugAndroidTest
adb install -r capture/build/outputs/apk/debug/capture-debug.apk
adb install -r -t capture/build/outputs/apk/androidTest/debug/capture-debug-androidTest.apk
```

Open the Capture app once and scan, so that it asks for the Bluetooth permissions (location up to
Android 11, with location on; Nearby devices from Android 12). The test runs in the app's process
with the app's permissions, and keeps the app's screen in front while it runs: with location
allowed only while in use, Android hands scan results only to an app in the foreground.

Then, with the units lying still and connected to nothing else:

```
adb shell am instrument -w -r -e class com.shimmerresearch.logandstream.capture.HilTest \
    -e hilUnit Shimmer3R-2F31,Shimmer3-3E36:2 -e hilCommit $(git rev-parse HEAD) \
    com.shimmerresearch.logandstream.capture.test/androidx.test.runner.AndroidJUnitRunner
hil/android/pull.sh
```

| Argument | What it says |
|---|---|
| `hilUnit` | The units, comma-separated, each by the start of either of its BLE names (`bindings/HOST.md`); after a colon, its `accel_tolerance_ms2` (the rig file's key, default 1), for one holding only its default calibration |
| `hilItems` | Only these items, comma-separated (default: all) |
| `hilCommit` | The commit under test, for the report (default `unknown`: the phone cannot read it) |

Each item prints PASS, FAIL or NOT_COVERED in logcat (tag `LogAndStreamHil`) and as an
`INSTRUMENTATION_STATUS` line, and the test fails if any item failed. The report and the log go to
the app's files (`files/hil/report.json`, `files/hil/log.txt`); `pull.sh` brings them to
`hil/out/<time>-android/` with `adb exec-out run-as`, which the debug build allows. Set
`ANDROID_SERIAL` when more than one phone is attached. Install with `adb install` rather than
Gradle's `connectedDebugAndroidTest`, which uninstalls the apps after each run, and the report
with them.

## What it covers

Each item opens a fresh link (MTU 517, notifications, high connection priority, the PHY the link
has) and closes it, and a unit rests 8 s between links, as the Python suite's `SETTLE_S`.

| Item | As in the Python suite |
|---|---|
| `smoke.quick` | Battery check, 5 s stream, stop, then another 5 s stream on the same link; 20 % loss and 2 s silence tolerated |
| `stream.rest` | 20 s at the unit's own configuration: loss and rate by its timestamps, repeats, silence, accel at rest |
| `stream.in_stream` | The battery and the status read halfway through a 10 s stream; then `stream.rest`'s checks |
| `link.data_rate` | The firmware's data-rate test, 5 s: complete, nothing missing or dropped |
| `link.reconnect_loop` | Connect, stream 5 s and close, five times |

Reported `not_covered`, with why:

| Item | Why |
|---|---|
| `classic.idle_start` | A Bluetooth Classic item; the Android binding's link here is BLE |
| `stream.in_stream_overlap`, `link.start_on_connected` | Not yet in this runner |
| `config.sampling_rate` | An opt-in configuration write; this runner has no write items yet |
| `stream.rollover` | An opt-in ten-minute run; this runner has no long items yet |
| `soak.config_sessions` | An opt-in soak; not yet in this runner |

Where it differs from the Python suite:

- **A unit is scanned for once,** by name, and each fresh link connects to the `BluetoothDevice`
  that scan found.
- **Arrival times are taken on the session's event thread,** as an app sees the samples, not as
  the bytes come off the radio. The silence check is a little looser for it.
- **The unit's platform comes from its handshake** (hardware version 10 is a Shimmer3R), not from a
  rig file; the report's units have their MAC, identity and firmware from the same handshake.
- **No baseline for `link.data_rate`,** and no recovery of a unit that stops answering: a link that
  will not open fails its item after three tries.

## Offline

The checks, the arguments and the report are plain Java (`bindings/android/capture/src/hil`),
compiled into the test APK and into JVM unit tests that need no phone:

```
cd bindings/android
./gradlew :capture:testDebugUnitTest
```

## Later

- The write and long items as explicit opt-ins, `-e hilWrite true` (`config.sampling_rate`) and
  `-e hilLong true` (`stream.rollover`), and `stream.in_stream_overlap` and
  `link.start_on_connected`.
- The rig file's per-unit keys (`data_rate_kib_s` baselines, `known_issues`) read from an argument.
- The Python suite's recovery: give a silent unit time, then blame the run before it.
- Arrival times taken in `GattLink`'s notification callback.
- A host script that starts the run and pulls the report in one step.
