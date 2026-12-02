# Every binding run on main, and clippy clean

**When:** 2026-12-02. **Commit:** the `DEV-1134_clippy_clean` branch on `main` at `8a3611e`
(C ABI 36), with the lint fixes below and nothing else. **Machine:** a Windows 11 laptop.
**Hardware:** none; the recorded sensor only.

## What changed

`cargo clippy --release --all-targets -- -D warnings` failed on `main`: four lints in the library
(`is_multiple_of`, two collapsible conditions, a field set after `Default::default()`) and seven in
its tests (five complex types allowed where they stand, a `vec!` that is an array, a clone that is a
slice of one). All are fixed with no change in behaviour. CI does not run clippy; this is so that
it can. `cargo fmt --check` still differs across the tree and is left alone.

## Toolchains

Rust as `rust-toolchain.toml` pins it, through the Visual Studio 18 Build Tools; Node 24; Python
3.10 with PySide6; JDK 17 for the Java binding, JDK 21 for Android (NDK 27); .NET 8; Chrome,
headless.

## Results

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release` | 1,968 passed, 0 failed |
| Lints | `cargo clippy --release --all-targets -- -D warnings` | clean |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 378 of 378 traces and 9 of 9 Verisense vector files replayed |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm run example:build`, `npm test` | typecheck clean; 609 of 609 |
| Shimmer Capture (Rust), the page | `node examples/capture/serve.mjs`, headless Chrome, `node examples/capture/verify.mjs 9333`, four times | 49 of 49 three times; once 48 of 49 (below) |
| React Native | `npm test`; the example's `npm run conformance` and `npm run typecheck` | 47 of 47; both clean |
| Python | `python -m pytest -q` in `bindings/python` | 628 passed |
| HIL suite, no rig file | `python -m pytest -q hil` | 68 passed, 9 skipped (they need a unit), 4 deselected (the soak) |
| Java | `gradlew test checkJar captureTest` in `bindings/java` | 517 passed, checkJar, captureTest 66 passed |
| C# | `dotnet test` of `ShimmerResearch.HostCore.Tests`, `ShimmerCapture.Tests`, `ShimmerCapture.UiTests` | 493, 33 and 5 passed |
| Android | `gradlew :capture:testDebugUnitTest assembleRelease :capture:assembleDebug` in `bindings/android` | 104 passed; the AAR and both APKs built |

## One page check failed once

The first of the four `verify.mjs` runs, straight after the Android build, failed one check: "Read
from sensor: the calibration dump asked for again ... the log says what was read". The next three
runs on the same build passed all 49. Not reproduced, cause open: most likely the check reads the
log before the line is written.

## Not run

- Swift and the iOS builds, and Dart and Flutter: no Xcode or Dart toolchain on this machine.
- Android's instrumented tests, and the React Native app's native builds.
- Any unit over a link. Everything merged on 2026-12-02 is still to be run on hardware, in one pass:
  the ExG card on a real ExG board (every app), a stream with the link's checksums off, and the
  TypeScript page's reconnect after a real drop.
