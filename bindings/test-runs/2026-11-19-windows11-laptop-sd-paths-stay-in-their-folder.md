# SD card paths kept in the folder a host chose: every test that runs on Windows, no hardware

- **When:** 2026-11-19
- **Commit:** the branch that keeps a downloaded SD card file inside the folder a host chose, in the
  library and every Capture app, release build
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (MSVC)
  - Node 24.16.0
  - Python 3.14.5 and 3.10.5
  - Java 11 (Amazon Corretto 11.0.23) and, for Android, 17 (Corretto 17.0.21), Gradle 8.14.3
  - .NET SDK 10.0.301, the tests targeting net8.0
- **Units:** none. Everything here ran against the conformance traces and the recorded sensor.

What changed: a device that is not what it says could name a file on its card `../../x`, `C:x` or
the like, and every native Capture app would make that file outside the folder chosen for the
download, before asking the device for a byte. The library now refuses such a path: it has no
backup path (`sd_backup_path`, NULL through the C ABI, empty in every binding), a download or a
delete of it is not sent, and a listing flags an entry so named as one that cannot be opened by its
name, as it does a name the card cut at 64 characters, so that every app passes it over. Each app
also checks, before it makes anything on disk, that the library accepted the path and that the
file lies inside the folder. The C ABI's functions are unchanged (23). One trace is new,
`sd_host_paths_refused`; no existing trace changed.

## Shown failing first

On the code as it was, before any change:

- **The library** (a test against `backup_path`, a listing and `sd_download`): ten failures. Among
  them `backup_path("data/../../x")` gave `s/Unknown_Shimmer/data/../../x`; a session folder named
  `..-001`, with no MAC, gave `s/../data/T/..-001/000`; a listing passed `..`, `../../x`, `..\..\x`
  and `C:x` on as names that open; and `sd_download("data/../../x")` was sent.
- **The Python app:** a download of `../escaped` made the file `escaped` beside the folder chosen,
  before anything was asked of the device.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core and the C ABI | `cargo test --release --no-fail-fast` | 102 suites, 1,676 passed, 0 failed |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs` | 331 of 331 traces and 9 of 9 Verisense vector files replayed identically (ABI 23) |
| Java | `./gradlew test checkJar captureTest hilTest --rerun-tasks -PnativeDir=<the release build>` | 432 passed; the HIL runners' 28 passed; Java Shimmer Capture's 61 passed, the new test among them |
| Android, LogAndStream Capture | `./gradlew :capture:testDebugUnitTest --rerun-tasks -PnativeDir=<the release build> -x :cargoNdk` | 99 passed, the new test among them |
| Python, LogAndStream Capture's tests among them | `python -m pytest -q`, with `SHIMMER_LOGANDSTREAM_LIBRARY` set | 527 passed on 3.14.5, and 527 on 3.10.5 |
| Python, the app's check | `python examples/capture --check recorded` | PASS on 3.14.5 and on 3.10.5 |
| C# | `dotnet test` of the binding's tests, Shimmer Capture's tests and its UI tests (headless) | 410, 28 and 4 passed |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` | typecheck and build clean; 457 passed, 0 failed |
| React Native, the package | `npm test` | 40 of 40, the example app's check run in Node on the WebAssembly core among them |

Each binding replays the new trace, so its backup path comes back empty, and each listing's flag is
read through it. Each app's new test downloads paths that would leave the folder (`../escaped`,
`data/../../escaped`, `..\escaped`, `data//000` and, where the platform has one, a rooted path),
with the layout on and off, and finds nothing made outside the folder or in it; then it holds the
app's own folder check to the same paths, whatever the library says.

**Broken on purpose, then restored:** the library's rule (no name refused: the test fails, the four
names unflagged), and each app's folder check where its tests run here (Python, Java, Android, C#
and React Native: each always taking the path as inside). Every one of their tests failed, then
passed again once restored.

## Again after merging main

Main gained the recorded Verisense and the Verisense session's queries (#123), CI's Avalonia step and Dependabot (#121), and a docs change (#120). With them merged, on 2026-11-23:

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 103 suites, 1,691 passed, 0 failed |
| WebAssembly | `node conformance/run_traces.mjs` | 331 of 331 traces and 9 of 9 Verisense vector files replayed identically |
| TypeScript | typecheck, build, `npm test` | 463 passed |
| React Native, the package | `npm test` | 40 of 40 |

## Not run here, and why

| What | Why |
|---|---|
| Swift and its Capture | no Mac. The check and its test are written on Windows and not compiled |
| Dart and Flutter Capture | no Dart toolchain on this machine. Written on Windows and not analyzed or run |
| The web page's check (`verify.mjs`, headless Chrome) | not run. The page's one change, asking the library for the backup path before it makes a file, is the same call the other apps make; the browser's file API refuses `..`, `/` and `\` in a name besides |
| The React Native app's own typecheck | its `example` has no installed dependencies in this sitting; the package's tests import and run the changed files |
| Anything over BLE, Bluetooth Classic or USB | no hardware in this sitting. No unit has been asked for a path that would leave the folder: no FAT card holds one |
