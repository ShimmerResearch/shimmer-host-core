# C ABI 23 (the Verisense session's operations and factory test report run, the button mode in two parts, a Verisense host's utilities): every test that runs on Windows, no hardware

- **When:** 2026-11-14
- **Commit:** the C ABI 23 branch, from `295e5cd` (the core, the header and the traces) on
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC)
  - Node 24.16.0
  - Python 3.14.5 and 3.10.5
  - Java 11 (Amazon Corretto 11.0.23) and, for Android, 17 (Corretto 17.0.21), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces and the vectors.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release` | 1,671 passed, 0 failed; no existing trace or vector changed (the operations' six traces moved from `library-traces/` unchanged) |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 329 of 329 traces and 9 of 9 Verisense vector files replayed identically (ABI 23) |
| Java | `./gradlew test hilTest captureTest checkJar -PnativeDir=<the release build>` | 430 passed (329 traces, 9 vector files); the HIL runners' 28 passed (offline, no port opened); Java Shimmer Capture's 48 passed; the jar loads ABI 23 |
| Android, LogAndStream Capture | `./gradlew :capture:testDebugUnitTest :compileDebugAndroidTestJavaWithJavac -PnativeDir=<the release build> -x :cargoNdk` | 84 passed, 0 failed; the instrumented tests compile |
| Python, LogAndStream Capture's tests among them | `python -m pytest -q`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 502 passed on 3.14.5, and 502 on 3.10.5; the new code also parses as Python 3.9 (`ast.parse`, `feature_version=(3, 9)`), which is not installed here |
| C# | `dotnet test` of the binding's tests, Shimmer Capture's tests and its UI tests (headless) | 408, 18 and 3 passed; the binding replays every trace and, of the Verisense vectors, `utilities` |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck and build clean; 445 passed, 0 failed |
| React Native, the package | `npm test` | 33 of 33: the regenerated native core written with LF, so its generated-file check passes on this checkout |

Each binding's new mapping was broken once on purpose and its replay failed, then restored:

| Binding | Broken | Caught by |
|---|---|---|
| Java | `runFactoryTestReport`'s hardware major and minor swapped | `verisense_session_factory_test_report`, `_given_up` and `_link_lost`, the call on line 29 (the start's request `...fe0944...`, not `...fe4409...`) |
| Python | the same | the same three traces, line 29 |
| C# | the single and double press codes swapped | `button_mode_parts`, the call on line 6 (`split 0 3`, not `split 0 2`) |
| TypeScript | the factory test report's major and minor swapped | the same three traces, line 29 |

Python's first button mode replay converted codes through the enum whose values are the codes, so
swapping two of them went unseen by the replay (the API tests caught it); the replay now converts
through tables of its own, and the swap fails `button_mode_parts` at line 6.

## Not run here, and why

| What | Why |
|---|---|
| Swift | no Mac. Written on Windows and not compiled; each mapping read against `tests/abi.rs` instead of a mutation run |
| Dart | no Dart toolchain on this machine. Written on Windows, `native.dart` by hand as `tool/ffigen.dart` would write it; not analyzed or run |
| The Capture apps' checks against the recorded sensor | no app changed in this sitting (no app connects to a Verisense yet); their tests ran above |
| The React Native native core on a device or simulator | not built in this sitting |
| Anything over BLE, Bluetooth Classic or USB | no hardware in this sitting |
