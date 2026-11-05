# The macOS jobs of CI, run by hand while CI is off

- **When:** 2026-11-05
- **Commit:** `5a8de3e` (main). Tested as `0a3f0af`, which is the same tree: #80 before its squash.
- **Where:** a Mac mini (Apple M4), macOS 26.6.2 (25G83)
- **Toolchains:**
  - Rust 1.99.0 and Xcode 26.6 (Swift 6.3.3)
  - .NET 10.0.403. CI uses 8.0; the tests ran on 10 with `DOTNET_ROLL_FORWARD=Major`.
  - Python 3.13.14, in a uv venv
  - Dart 3.13.7, Flutter 3.47.9, Node 26.13.0
- **Who:** a Claude Code session, at JongChern's request

The commands are `ci.yml`'s macOS steps, as written, unless the table says otherwise.

| Job | Result |
|---|---|
| Core: `cargo test --release`, then `cargo build --release` | 1,304 passed |
| C#: `dotnet test` (the binding) | 259 passed |
| C#: `dotnet test` (Shimmer Capture's check) | 14 passed |
| Python: `pytest -q` | 312 passed |
| HIL: `pytest hil -q` (no rig) | 12 passed, 9 skipped (they need a rig) |
| Python: the wheel, installed in a new venv and loaded | loads, ABI 17 |
| Python: `examples/capture --self-test`, off-screen | passed |
| Swift: `build-xcframework.sh`, iOS and Simulator builds, the HIL runner, Capture's `swift test` (16), its iOS build and its Xcode project | all passed |
| Swift: `swift test` | **failed:** 27 of 28 passed. See finding 1 |
| Swift: the tests **run** on the iOS 26.5 Simulator (`xcodebuild test -scheme ShimmerLogAndStream-Package`). CI only compiles them | 28 passed, once finding 1 was fixed |
| Dart: `dart analyze --fatal-infos` | **failed:** 997 issues. See finding 2 |
| Dart: `tool/ffigen.dart`, then `git diff --exit-code lib/src/native.dart` | **failed:** see finding 3 |
| Dart: `dart test` (run on its own, past the failures) | 228 passed |
| Flutter: the BLE link, `flutter analyze` | no issues |
| Flutter: Shimmer Capture, `flutter analyze` and `flutter test`, **on macOS** (CI runs it on Linux) | passed |
| Java: `./gradlew test checkJar` | **not run:** no JDK on this Mac |

## Findings

1. **Swift's test still asserts C ABI 16.** #68 brought the binding up to 17 (`Dock.swift`) but left
   `theLibraryIsTheVersionThisBindingWasBuiltFor` at 16. It's fixed on the branch that adds this
   record; all 28 tests pass with it.
2. **`dart analyze` from `bindings/dart` walks into the Flutter packages.** It goes into `ble/` and
   `capture/` (#67) without their Flutter dependencies resolved. All 997 issues are there; `lib`,
   `test`, `hook` and `tool` have none. The Flutter job analyses both packages itself.
3. **The Dart binding has no dock yet.** `lib/src/native.dart` was generated at ABI 16, so ffigen
   from today's header adds the dock's functions. This is known: `test/traces_test.dart` leaves out
   the 24 `dock_*` traces until the binding has the dock.
