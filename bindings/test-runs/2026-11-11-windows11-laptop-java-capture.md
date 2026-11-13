# Java Shimmer Capture, the first version: its tests, the Java binding's, and the app on the recorded sensor, no hardware

- **When:** 2026-11-11
- **Commit:** `7e3a5e3`, the Java Shimmer Capture branch on main at `2b0c105`
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust: cargo 1.99.0 (MSVC), the core built with `cargo build --release`
  - Java 11 (Amazon Corretto 11.0.23) and Java 17 (Amazon Corretto 17.0.21), Gradle 8.14.3
- **Units:** none. Everything here ran against the conformance traces and the recorded sensor; no
  serial port was opened.

## The tests

| Suite | Command | Java 11 | Java 17 |
|---|---|---|---|
| The Java binding | `./gradlew test checkJar --rerun-tasks -PnativeDir=<the release build>` | 359 run, 0 failures, 0 skipped; `checkJar` passed | 359 run, 0 failures, 0 skipped; `checkJar` passed |
| The HIL runners' offline tests (after `SerialLink` moved to `src/serial`) | `./gradlew hilTest` | 28 run, 0 failures | 28 run, 0 failures |
| Java Shimmer Capture | `./gradlew captureTest` | 15 run, 0 failures | 15 run, 0 failures |

Java Shimmer Capture's 15: the panels (3), the figures' arithmetic (7), the recording (4), and a run
against the recorded sensor with no window (1: connect, stream about 0.6 s while recording, stop,
disconnect; 0 missing, reception 100.0 %).

**Each test shown to fail.** Each mutation below was made alone, `captureTest` run, and the code
restored:

| Mutation | Caught by |
|---|---|
| `Accel_WR_*` drawn in the low-noise accel's panel | `PanelsTest` (the spec's table, row by row) |
| Missing counted as `round(step / period) - 2` | `ReceptionStatsTest`: the gap test and the jitter test |
| Reception with the missing counted twice | `ReceptionStatsTest`: the reception test and the gap test |
| The raw `Timestamp` also written as `Timestamp_RAW` | `RecordingTest`: the two header rows |
| A number from 1e-7 to 1e-6 written without its exponent | `RecordingTest`: the numbers |
| Both formats' channels in one panel | `RecordedSensorRunTest` |
| The recording left open when the stream stops | `RecordedSensorRunTest` |

## The app

| What | Result |
|---|---|
| `./gradlew runCapture`, Java 11 and Java 17 | The window opened (the recorded sensor and the operating system's serial ports listed; listing opens none), and closed from its close box, exiting 0 |
| The window driven against the recorded sensor, Java 11, by a scratch program outside the repository (Connect, Start, Record to CSV, Stop, Disconnect, as clicks) | 5 runs of 6 streamed and recorded: 159 to 166 rows a recording, 0 missing, reception 100.0 %, the plot in its panels; Disconnect left it DISCONNECTED. In the first run, the Start click did not start the stream (the device READY, Start enabled in the picture taken after it); the five runs after it started each time. Not explained. Three more runs could not load the core: the scratch program's classpath had lost it after a rebuild without `-PnativeDir`. The app dropped that error silently then; it now logs it, and `main` says so and exits |

## Not run here, and why

| What | Why |
|---|---|
| Anything over Bluetooth Classic or USB | no hardware in this sitting: the bench was in use, and no serial port was opened |
| BLE | the app has no BLE link (its README, "Later") |
| The Android build | the binding's own sources (`src/main`), which Android compiles, did not change |
| The core's own tests (`cargo test`) | the core did not change |
| macOS and Linux | no such machine in this sitting |
