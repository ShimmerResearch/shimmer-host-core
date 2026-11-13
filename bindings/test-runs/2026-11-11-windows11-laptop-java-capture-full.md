# Java Shimmer Capture brought to CAPTURE.md's scope: its tests and its check, the Java binding's, and the window on the recorded sensor, no hardware

- **When:** 2026-11-11
- **Commit:** `d019732` (the app's code; the tests' last addition, `SessionTest`, is in the commit with this file), on main at `2b0c105`
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust: cargo 1.99.0 (MSVC), the core built with `cargo build --release`
  - Java 11 (Amazon Corretto 11.0.23) and Java 17 (Amazon Corretto 17.0.21), Gradle 8.14.3
- **Units:** none. Everything here ran against the conformance traces and the recorded sensor, over
  Bluetooth and on USB; no serial port was opened.

## The tests

| Suite | Command | Java 11 | Java 17 |
|---|---|---|---|
| The Java binding | `./gradlew test checkJar --rerun-tasks -PnativeDir=<the release build>` | 359 run, 0 failures, 0 skipped; `checkJar` passed | 359 run, 0 failures, 0 skipped; `checkJar` passed |
| The HIL runners' offline tests | `./gradlew hilTest` | 28 run, 0 failures | 28 run, 0 failures |
| Java Shimmer Capture | `./gradlew captureTest` | 41 run, 0 failures | 41 run, 0 failures |

Java Shimmer Capture's 41: the panels (3), the figures' arithmetic (7), the recording (4), a stream
run (1), each command against the recorded sensor (8), the words, file names, drift fit and report
(5), the configuration editor (5), the calibration, names and SD card views (4), a session ended by
an unanswered command (1), and the check (3).

**The check** (`CAPTURE.md`, "Checked with no hardware"), also run as
`./gradlew runCapture -PcaptureArgs="--check recorded recorded-usb"` on Java 11: over Bluetooth
against the recorded sensor, 37 steps of 37 passed (the module's update is not in it: it is BLE
only); over USB against the recorded sensor on USB, 19 of 19 passed, what the dock protocol cannot do
refused saying why. Its files were then deleted.

**Each new test shown to fail.** Each mutation below was made alone, the test named run, and the
code restored:

| Mutation | Caught by |
|---|---|
| A chips suite that passed summarised as FAIL | `DeviceCommandsTest` |
| Changed ExG registers not written first | `ConfigureTest`: the ExG test and the configuration write |
| A `<br>` in a label dropped rather than made a space | `ConfigureTest` |
| The stock names and the device's own swapped | `CardsTest` |
| Emptied folders inside `data/` left on the card | `CardsTest` |
| Dock frames matched by their opcode only, in the recorded sensor | `CaptureCheckTest`: over USB, and `--check` |
| The drift's slope with its sign turned | `TextTest` |
| A clock difference's minutes not two digits | `TextTest` |
| The red LED's flag shown the other way | `DeviceCommandsTest` |
| The status read not refused over USB | `CaptureCheckTest` |
| PASS and FAIL in the report coloured each as the other | `TextTest` |
| An ERROR from the protocol not ending the session | `SessionTest` (it survived at first: the test was added for it) |

## The app

| What | Result |
|---|---|
| The window driven against the recorded sensor, Java 11, by a scratch program outside the repository (clicks on its buttons and tabs) | Connect, Start, Record to CSV (135 rows), Stop; on the Device tab, read the battery, the status and the Bluetooth module, the factory test's chips suite (PASS, its report shown) and the clock; the Configure tab (a sensor turned off, what else it changed and the problems shown); the Calibration tab (the range in use marked); the Names tab read; the SD card read. On the recorded sensor on USB: connected, the battery and the clock read, the commands the dock cannot do greyed out. No errors |
| The Start click that did not start the stream in the first version's first window run | Not reproduced, and not explained: every Start since started (the five window runs after it in the first sitting, the one here, and every Start in the tests and the check). Start now waits for STREAMING and logs why if it does not come, where before it returned silently if the device was not READY |

## Not run here, and why

| What | Why |
|---|---|
| Anything over Bluetooth Classic or USB on a unit, `--check` on a port | no hardware in this sitting: the bench was in use, and no serial port was opened |
| BLE, the module's update, the multi-slot base | not in the app (its README, "Later") |
| The Android build | the binding's own sources (`src/main`), which Android compiles, did not change |
| The core's own tests (`cargo test`) | the core did not change |
| macOS and Linux | no such machine in this sitting |
