# C ABI 49: a docked unit's calibrations, given by the host (DEV-1801)

- **When:** 2026-12-21
- **Commit:** this change, on DEV-1801's branch from `a41b96bc` (`main` at `e95b4945`, C ABI 47,
  merged in), C ABI 49
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 (GNU host: the laptop has no MSVC linker), the core built with `cargo build
    --release` and for `wasm32-unknown-unknown`;
  - Node 24.16.0, Python 3.10.11, OpenJDK 21.0.13, .NET SDK 10.0.405 (the tests on net8.0);
  - Dart 3.13.7, its build hook switched to the GNU toolchain for the run and restored after.
- **Hardware:** none

These calls were numbered C ABI 48 on the branch when this ran. `main` then took 48 for the
Bluetooth module's label (DEV-1812), so they are C ABI 49, and this record says 49 throughout.
The run after that merge is
[the 22 December record](2026-12-22-windows11-laptop-abi-49-merged-with-main.md).

Three calls are new, and no existing call changed:

- `logandstream_config_apply_calibration_dump` gives a configuration a unit's calibration dump: the
  card's `/Calibration/calib_<XXXX>` file, or a GET_CALIB_DUMP reply. It replaces the
  configuration's calibrations for every range the file holds. The blocks for the ranges in use
  take the file's records, as Consensys's configuration does.
- `logandstream_config_set_calibration_for_range` holds a calibration typed for any range, dated
  with the host's clock. A file given later does not replace it.
- `logandstream_config_calibration_dump` gives the dump to write back to the card: none until a
  file was given.

A Shimmer3's LSM303DLHC mag block is now filed under the mag range set, as the firmware files it,
where the Java driver files range 1's.

The Java, Python and TypeScript Capture apps gain **Calibration file…** for a docked device. The
C#, Swift, Dart and Android apps have no USB link yet.

## What the recorded units show

- **The recorded Shimmer3R** (LogAndStream v1.01.016): its file holds the default for every range
  of the low-noise accel, the gyro and the wide-range accel that it is not using. A range change
  writes the same block with the file as without it. The C ABI 47 run left this unchecked; it is
  now checked, and it is why the new trace is a Shimmer3's.
- **The recorded Shimmer3** (LogAndStream v1.01.003): its file gives 10 records, and the
  wide-range accel's range 2 differs from the default. The trace
  `dock_range_change_with_the_cards_calibration_file` changes that range without the file (the
  default goes in, no dump to write back) and with it (the unit's own record goes in). It also
  holds a gyro calibration typed for a third range, then writes the configuration through the
  dock.
- **Both units' blocks for the ranges in use already equal their files' records,** so giving the
  file changes no byte on either. `tests/logandstream/calibration_from_host.rs` changes one
  block's offset by 16 counts and shows the block taking the file's record back.

## What ran

| What | Result |
|---|---|
| `cargo test --release` | 2,366 passed in 10 binaries, among them `calibration_from_host`'s and `calibration_writes`' new and changed tests, `dock::a_docked_range_change_with_the_cards_calibration_file_is_traced`, and `abi::a_host_gives_a_docked_configuration_the_cards_calibration_file` |
| `cargo clippy --release --all-targets -- -D warnings` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 413 of 413 traces (the new one included), 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 49 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 768 passed |
| The TypeScript Capture page: `examples/capture/verify.mjs` in headless Chrome on the recorded sensor | 50 of 50, the new USB check of **Calibration file…** among them |
| React Native: `node scripts/generate-core.mjs --check`, `npm test` | the generated core is what the header makes, 706 functions; 71 passed |
| Python: `pytest`, with `QT_QPA_PLATFORM=offscreen` | 737 passed; the Capture app's `--self-test` passed |
| C#: `dotnet test` | the binding's 557, Capture's 55 and its headless window's 7 passed |
| Java: `gradlew test captureTest` | `test` 576 (413 trace replays), `captureTest` 103 |
| Android: `gradlew compileDebugAndroidTestJavaWithJavac -x cargoNdk` | compiled. The app's JVM tests and the instrumented tests were not run: the latter need an emulator or a phone |
| Dart: `dart test` | 571 passed. `lib/src/native.dart` was made by `dart run tool/ffigen.dart` from the header |
| Swift | not run: no Swift here. The binding, its ABI 49 tests and its replay of the new trace were written without a compiler. CI is their first compile and first run |

The bindings' tests ran on the core as committed in this change; C#, Java, Python and Dart were
run again after the last core change. The Capture apps' **Calibration file…** buttons were not
clicked by hand. Their helpers, and the Python and TypeScript apps' windows on the recorded
sensor, are tested.

## Not run

- **On a device: nothing.** No unit was docked, and no card's file was read from a real card.
- **The RAM calibration flag** is not handled. It is set when a calibration is written over
  Bluetooth while the unit is docked, and the firmware then writes that calibration over the card's
  file at undock. The dock protocol does not report the flag, and the library guesses nothing
  about it. `docs/SHIMMER3_CONFIGURATION.md` says so.
