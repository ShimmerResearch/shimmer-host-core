# The Capture apps' event markers on the plot and as CSV, event and audio files opened, and downloaded with their session: every test that runs on Windows, no hardware

- **When:** 2026-11-16
- **Commit:** `fe70233`, the branch with the spec (`bindings/CAPTURE.md`), the `sd_card_companions`
  trace and each app's change, release build
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC)
  - Node 24.16.0
  - Python 3.14.5 and 3.10.5
  - Java 11 (Amazon Corretto 11.0.23) and, for Android, 17 (Corretto 17.0.21), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces and the recorded sensor.

What changed: every Capture app draws the event markers on its plot, saves the marker list as CSV,
opens an event file, a WAV or a fingerprint file from disk, and in its SD card view takes the files
written beside a data file with their session (with Consensys backup layout off; with it on, they
stay on the card, counted). The C ABI is unchanged (23). One trace is new, `sd_card_companions`,
which every recorded sensor plays after `sd_card_browsed`; no existing trace changed.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release --no-fail-fast` | 1,672 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 330 of 330 traces and 9 of 9 Verisense vector files replayed identically (ABI 23) |
| Java | `./gradlew test checkJar captureTest hilTest --rerun-tasks -PnativeDir=<the release build>` | 431 passed; the HIL runners' 28 passed; Java Shimmer Capture's 58 passed (48 before), its check against the recorded sensor among them; the jar loads ABI 23 |
| Android, LogAndStream Capture | `./gradlew :capture:testDebugUnitTest --rerun-tasks -PnativeDir=<the release build> -x :cargoNdk` | 97 passed (84 before), the check against the recorded sensor among them |
| Python, LogAndStream Capture's tests among them | `python -m pytest -q`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 522 passed on 3.14.5, and 522 on 3.10.5 (503 before) |
| Python, the app's check | `python examples/capture --check recorded` | PASS on 3.14.5 and on 3.10.5, both SD card passes among its steps |
| C# | `dotnet test` of the binding's tests, Shimmer Capture's tests and its UI tests (headless) | 409, 27 and 4 passed (Capture's 18 and the UI's 3 before) |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck and build clean; 456 passed, 0 failed |
| React Native, the package | `npm test` | 39 of 39, the example app's check run in Node on the WebAssembly core among them |

Each app's tests hold it to the cases in CAPTURE.md's "Checked with no hardware": where a record is
drawn, and its CSV time. Each app's new code was broken once on purpose and its tests failed, then
restored: the placement's sign or its 24-bit wrap, two CSV columns swapped, and the order a session's
files are downloaded in. The recorded sensor answers a download in any order, so that order is held
by each app's own assertion on what it sent.

## Again after merging main

Main gained the Sound level panel (a panel of its own for a Shimmer3R's `Sound_Level` in every
Capture app). With it merged, at `666725c`, the same suites ran again on the same build of the
library, which the merge did not change:

| Suite | Result |
|---|---|
| Java | 431 passed; the HIL runners' 28; Java Shimmer Capture's 59, the panel's new test among them |
| Android, LogAndStream Capture | 97 passed, the panel's case among them; the app compiles with the panel |
| Python | 523 passed on 3.14.5, and 523 on 3.10.5, the panel's new test among them; the app's check PASS on both |
| C# | 409, Capture's 27 and its UI's 4 passed, in three of four runs of the solution and five of five of the UI tests alone. In the first run, `TheWindowConnectsStreamsPlotsAndOpensEveryView` failed (`ObjectDisposedException` on `LogAndStreamProtocol`, when the calibration view was opened after the factory test): the device had been closed by then, and the run ended early, 24 s against the usual 38 s. That run followed the build with the Java and Android builds just finished; the step is not one this branch changed, and why the device closed was not found |
| TypeScript | typecheck and build clean; 456 passed |
| React Native, the package | 39 of 39 |

## Again after the review's fixes

Four points a review of the branch found, fixed on `8ea4ac1` and not yet committed when these ran:
a marker's label exactly 40 pixels from the last is drawn (Flutter and Swift left it out); a file
written beside a data file that is ticked itself is taken once, read by its kind's parser, and stays
on the card with Consensys backup layout (`bindings/CAPTURE.md` now says so); and a file the library
does not read shows its name, then the refusal as the library words it, in every app. Only the
suites the fixes touch ran; the library was not changed.

| Suite | Result |
|---|---|
| TypeScript | typecheck clean; 456 passed. With the fix to `src/capture.ts` taken out, `test/capture.test.ts` fails on the new case (a companion ticked with its data file) |
| React Native, the package | 39 of 39 |
| Python | 524 passed on 3.14.5, the new test among them; the app's check PASS |
| Java Shimmer Capture | 60 passed (`captureTest`), the new test among them |
| Android, LogAndStream Capture | 98 passed (`:capture:testDebugUnitTest`), the new test among them |
| C#, Shimmer Capture's tests | 27 passed |

Not run: Rust, WebAssembly's traces, the Java binding's and the HIL runners' tests, the C# binding's
and the UI tests, and Python on 3.10.5, none of which the fixes touch; Swift and Flutter, as below,
whose fixes and two new tests each are again written on Windows and not compiled.

## Python's download order

A further review found the Python app took a file written beside a data file, ticked as well as
its data file, after the data file's other companions instead of straight after the data file
(ticking `data/` and `events/` at the card's root took the data file, its WAV, its fingerprint file,
then its event file). A new test, which drives the download against the recorded sensor, failed on
`a2415b6` as it stood, then passed with the fix. Only the Python suites ran; the library was not changed.

| Suite | Result |
|---|---|
| Python | 525 passed on 3.14.5, and 525 on 3.10.5, the new test among them; the app's check PASS on both |

## Not run here, and why

| What | Why |
|---|---|
| Swift and its Capture | no Mac. Written on Windows and not compiled; 7 tests added |
| Dart and Flutter Capture | no Dart toolchain on this machine. Written on Windows and not analyzed or run; 11 tests added |
| The web page's check (`verify.mjs`, headless Chrome) | run on the web app's own commit before the branches were joined, 29 of 29; not run again on `fe70233`, whose one later change to it (a companion folder the view holds not listed again) the TypeScript tests cover |
| The Python app's window (PySide6, pyqtgraph) | neither is installed in this sitting's environments: the markers drawn, Open and Save, and the self-test were not run; the logic under them was |
| The React Native app on a device, and the Android instrumented tests | no phone or emulator in this sitting; the instrumented tests compile |
| Anything over BLE, Bluetooth Classic or USB | no hardware in this sitting. A unit's button press has not yet come through any app's plot |
