# Main at C ABI 33, every binding this machine can run, and the reconnect test's wait

- **When:** 2026-12-01
- **Commit:** main at `b35a556` (C ABI 33), after C ABI 30 to 33 and the Verisense and dock changes
  before them merged the same day, in a fresh checkout with its own target directory. Then the
  commit that records this run, which changes one test's wait.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the MSVC host from the Visual Studio Build
    Tools environment; `wasm32-unknown-unknown` for the WebAssembly build
  - Node 24.16.0, TypeScript 5.9.3
  - Python 3.10.5, in a fresh virtual environment (`pip install pytest -e .[capture]`)
  - JDK 21.0.4, through the Gradle wrapper
  - .NET SDK 10.0.301, the tests on .NET 8
- **Units:** none.

## Why

Each of the pull requests merged that day was tested on its own branch. This is the first run of
them together, on main.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 1,916 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, `node conformance/run_traces.mjs` | 369 of 369 traces and 9 of 9 Verisense vector files replayed identically, at ABI 33 |
| TypeScript | `npm ci`, `npm run typecheck`, `npm test` in `bindings/typescript` | Typecheck clean. 536 of 537 on main; 537 of 537 with the test's wait below |
| React Native (Node) | `node scripts/generate-core.mjs --check`, `npm test` in `bindings/typescript/react-native` | The generated core matches the header; 40 of 40 |
| Python | `python -m pytest -q` in `bindings/python`, the library from `target/release` | 608 passed |
| Java | `gradlew test checkJar captureTest` in `bindings/java`, the library from `target/release` | The binding's 502 and Java Shimmer Capture's 61 passed; checkJar passed |
| C# | `dotnet test` in `bindings/csharp` | 480, Capture 29, UI 4, all passed |

## The one failure: a fixed wait in the reconnect test

`test/reconnect.test.ts`, "a link dropped mid-stream is reconnected on a new link, and the stream
comes back", failed on main in the whole suite, and 3 times in 5 run on its own. Each time it was a
check that samples had arrived, made a fixed 300 ms after the stream started: once before the link
was dropped, twice after the reconnect ("samples again").

Timed on this machine, the recorded sensor's first samples arrived 306 to 329 ms after a stream
started, before the drop and after the reconnect alike. The library reconnects and the stream comes
back; the test waited a few milliseconds too little.

The test now waits until samples arrive, checking every 20 ms, for up to 5 s (`until`). With it,
the test passed 5 times in 5 on its own (14 of 14 in the file each time), and the TypeScript suite
537 of 537.

## Not run here, and why

| What | Why |
|---|---|
| Swift, Dart (and Flutter) | No Mac and no Dart SDK on this machine |
| Android: the AAR, the emulator, the app's JVM tests | Not part of this run |
| React Native on a device or Simulator | No Mac; the Node tests above only |
| Units | None in this run. The unit checks the day's pull requests left owed are a separate run on the bench |
