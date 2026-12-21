# C ABI 48: an Infineon test build's image, and the Bluetooth module's label (DEV-1812)

- **When:** 2026-12-21
- **Commit:** this change, from `main` at `e95b4945`, C ABI 48
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 on the GNU host (`x86_64-pc-windows-gnu`, GCC as the linker), the
  core built with `cargo build --release` and for `wasm32-unknown-unknown`; clippy from the same
  release's MSVC host, which needs no linker for a crate with no dependencies; Node 24.16.0; Python
  3.10.11; Temurin JDK 21.0.13; .NET SDK 10.0.405 (the tests on net8.0); the Android SDK, without
  the NDK build
- **Hardware:** none

Seven calls and one code are new, and no existing call changed:

- `logandstream_bluetooth_module_label` and `logandstream_dock_bluetooth_module_label` name the
  Bluetooth module from `read_bluetooth_module_version`'s text the way every app is to show it:
  `IF820 v1.4.18.18 test_249`, `RN4678 v1.23`.
- `if820_module_build` reads the Infineon test build an IF820 runs.
- `if820_update_offered` says whether an image is an update for the module, from its version, its
  build and the builds of its own version it replaces.
- `if820_update_installed` says when the module runs an image.
- `if820_unsupported_reason_for` and `if820_unsupported_for` refuse a test build's image to a
  Shimmer3R before LogAndStream v1.01.027: `SHIMMER_IF820_REASON_BUILD_NOT_REPORTED`, 5.

## Why

Infineon's test builds of the IF820 firmware all report the same EZ-Serial version: test_249,
test_250, test_251 and the public release all answer `app=v01.04.18.18`. From v1.01.027,
LogAndStream adds the name the module's boot banner gives to GET_BT_VERSION_STR's reply
(`…, hardware=0x50, build=test_249`, shimmer3r-firmware's `CYW20820.c`). Before this change the
library read only the version, so:

- **The update offer.** `if820_update_available` offers an image only to an older version, so an
  image of a test build is never offered to a module on another build of the same version. Offered
  by version alone, it would be offered again once it had run.
- **The done check.** A host that compares versions after an update counts the old build still
  running as the new one.
- **Before v1.01.027,** a module on a test build reads as the public release. A test build's image
  is refused to such a sensor, as a firmware update mends it.
- **The label.** Each host named the module its own way, and none showed the build.

The label's RN rows are the Java driver's table (`BluetoothModuleVersionDetails`). Two of the
driver's labels are wrong: it shows RN4678 V1.13.5 as "RN4678 v1.15.5", and V1.22 as "RN4678
v1.23". The library labels them by their banners, "RN4678 v1.13.5" and "RN4678 v1.22".

## What ran

| What | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 2,364 passed in 10 binaries, among them `every_module_has_one_label`, `a_same_version_module_is_offered_a_build_only_where_the_image_replaces_it`, `an_update_has_taken_when_the_module_runs_the_images_version_and_build`, `a_test_build_needs_a_sensor_that_names_the_build` and the C ABI's own `a_test_build_and_the_module_label_through_the_c_abi`. The first run failed `each_family_imports_only_common_and_what_it_is_allowed`: the label first lived in `logandstream` and called `if820`, which `logandstream` may not import. The reply's parsing moved into `logandstream::bluetooth_module`, `if820::module_version` and `module_build` call it, and the whole suite ran again |
| `cargo clippy --all-targets --profile test-release` | clean, once two `assert_eq!` with a literal bool in the new IF820 tests were made `assert!` |
| The WebAssembly build: `node conformance/run_traces.mjs` | 412 of 412 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 48 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 766 passed |
| React Native: `node scripts/generate-core.mjs --check`, `npm test` | the generated core is what the header makes, 710 functions; 71 passed |
| Python: `pytest` | 738 passed. The first run failed `test_abi_47.py`'s check that the reasons stop at 4; it was corrected and those tests run again |
| C#: `dotnet test` | the binding's 559, Capture's 55 and its headless window's 7 passed. The first run failed `ApiTests.TheAbi46CodesAreTheHeaders`, which held the header at ABI 47; it was corrected and the binding's tests run again |
| Java: `gradlew test captureTest checkJar` | `test` 578, `captureTest` 101; the jar alone loads the core at ABI 48 |
| Android: `gradlew :capture:testDebugUnitTest -PnativeDir=../../../target/release -x :cargoNdk` | 137 passed, none skipped. The AAR and the Capture APK were not built: no NDK build here |
| `python tools/check_docs.py` | no errors; no warning in a file this change touches |
| Dart | not run: no Dart here. `lib/src/native.dart`'s seven new declarations and its two constants were written by hand, in ffigen's order. CI regenerates the file and fails on any difference, and is the first run of the binding's tests |
| Swift | not run: no Swift here. CI is the first compile and the first run of its tests |

No hardware: nothing here reads a device. No Shimmer3R on v1.01.027 with a test build was read: the
tests' texts with `build=` are made in the firmware's format. No trace was added: the 412 replay as
before, and each binding's own tests call the new functions.
