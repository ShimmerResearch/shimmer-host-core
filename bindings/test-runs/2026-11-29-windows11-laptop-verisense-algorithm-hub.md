# The Verisense algorithm hub (DEV-1611, C ABI 26): the core and the bindings, no hardware

- **When:** 2026-11-29
- **Commit:** the `DEV-1611_algo_hub_defaults` branch, the commit that records this run (on main at `cc3a17c`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`; this machine's Visual Studio has no C++ workload, so no MSVC linker) and WinLibs gcc; the WebAssembly built with the same toolchain
  - Node 24.16.0
  - .NET SDK 10.0.404 (the tests on net8.0)
  - JDK 21 (OpenJDK 21.0.13)
  - Python 3.10.11
- **Units:** none.

What changed, in the core and the C ABI:
- **Turning `algo_hub` on** gives a second-generation Pulse+ (SR68-9 and later) report mode Basic (`algo_report_mode` 1) and the AFE's automatic exposure control (`algo_afe_enabled` 1) where each is 0, beside the WHRM operating mode it already gave, and turning it off turns all three off.
- **`algo_report_mode` 0** is an option, "Off (no samples)", no longer a reserved code. 3 is still reserved.
- **The rule and the check** (C ABI 26): `verisense_config_ppg_needs_algorithm_hub`, and `verisense_config_issue_count`, `_issue_key` and `_issue` (`ppg_without_algorithm_hub`, `algorithm_report_mode_off`, `algorithm_afe_off`). Each binding wraps them: `ppg_needs_algorithm_hub` and `algorithm_hub_issues()` in Python, `ppgNeedsAlgorithmHub()` and `algorithmHubIssues()` in Java, `ppgNeedsAlgorithmHub` and `algorithmHubIssues()` in TypeScript, Swift and Dart. C# declares them in `Interop.Native`; it has no Verisense configuration class yet.
- **Vectors.** `operational_config.vectors` was regenerated (`SHIMMER_UPDATE_TRACES=1`) and read line by line. 73 configurations changed only in bytes 79 and 80, as `algo_hub` on and off now set them. The report mode's options gained "Off (no samples)", and `algo_hub`'s notes gained the report mode's and the control's. Two new calls, `ppgneedshub` and `hubissues`, run on an SR68-10 at v2.01.005 and an SR68-9 of no known version, and on an SR68-8 and an SR61-5. No refusal changed.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --no-fail-fast` | 109 suites, 1,792 passed, 0 failed. The new `verisense_algorithm_hub` among them. Two older tests changed with the rule: `a_value_past_its_field_is_held_to_it` now refuses `algo_report_mode` 3, not -1 (held to 0, now an option), and `the_second_generation_block_is_bytes_72_to_91` expects bytes 79 and 80 as `algo_hub` on now leaves them |
| WebAssembly | `node conformance/run_traces.mjs <the .wasm>` | 336 of 336 traces and 9 of 9 Verisense vector files replayed identically (ABI 26) |
| TypeScript | `npm run typecheck`, `npm test` | typecheck clean, 471 of 471 |
| React Native (Node, the package's tests) | `node scripts/generate-core.mjs`, then `--check`, then `npm test` | the generated functions gained the four calls; `--check` clean; 40 of 40 |
| Java | `gradlew test -PnativeDir=<the GNU build>` | 448 of 448, `VerisenseVectorsTest` 9 of 9 |
| C# | `dotnet test tests/ShimmerResearch.LogAndStream.Tests` | 425 of 425 |
| Python | `python -m pytest -q tests` (in `bindings/python`) | 546 passed, on 3.10 |

**Not run:**

| What | Why |
|---|---|
| Swift, Dart (and Flutter), Android | no Swift, Dart or Android toolchain on this machine. Their wrappers and vector replays were written on Windows and not compiled; Dart's four `native.dart` entries were written by hand, as `tool/ffigen.dart` would write them |
| The Capture apps, the offline HIL | no change reaches them: none edits a Verisense's configuration |
| A unit | the core's rule was checked against a unit by the firmware's own investigation (an SR68-10 on v2.01.005, over SWD and USB), not through this library |

## Again with the review's fixes, 2026-11-30

- **Commit:** the same branch, the commit that records this section
- **Toolchains:** Rust 1.99.0 with the MSVC host (`x86_64-pc-windows-msvc`, Visual Studio Build Tools), the WebAssembly built with it; Node 24.16.0
- **Units:** none.

What changed:
- **The rule and the board agree.** `OperationalConfig::ppg_needs_algorithm_hub`, and with it `verisense_config_ppg_needs_algorithm_hub`, is now true only where the board offers `algo_hub` (a Pulse+ from revision 9 on firmware from v1.04.023). Before, it was also true for firmware before v1.04.023 and for a blank configuration's 0.0.0, where `algo_hub` cannot be turned on and `algorithm_hub_issues` finds nothing. The new test `a_configuration_needs_it_only_where_the_board_offers_the_hub` failed on the code before the fix (0.0.0: the rule said 1) and passes with it. The free function `ppg_needs_algorithm_hub` is the rule alone and is unchanged; its doc says so.
- **The C ABI's null and index cases.** `tests/abi.rs` checks the four new calls with a null handle (0 or null), an issue out of range and at `u32::MAX` (null), and an issue read before any count (null).
- **Wording.** The `algorithm_afe_off` message reads "any PPG channel on will read full scale", as the hub may be on with no PPG channel; `operational_config.vectors` changed in those two lines only. Comments and docs no longer name the firmware's internals, and the WHRM default's comment says what the bench run found rather than that the raw mode reads full scale.

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 109 suites, 1,793 passed, 0 failed; `verisense_algorithm_hub` 16 of 16 |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <the .wasm>` | 336 of 336 traces and 9 of 9 Verisense vector files replayed identically (ABI 26) |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` with `SHIMMER_LOGANDSTREAM_WASM` set to that build | typecheck and build clean, 471 of 471 |
| React Native | `node scripts/generate-core.mjs`, then `--check` | the generated file unchanged; `--check` clean |

**Not run:** Java, C#, Python, Swift, Dart, Android and the React Native package's tests. Each passes the C ABI's value through unchanged, and their own edits are doc comments. The rule's value changes only for an SR68-9 or later on firmware before v1.04.023 or at 0.0.0, which no vector file holds, so the vectors replayed the same.

## Again with main (C ABI 28) merged, as C ABI 29

- **When:** 2026-11-30
- **Commit:** the same branch at `2b85825`, the merge of main at `4469b32` (C ABI 26, 27 and 28 there); this section's own commit changes only this file and `TESTED.md`
- **Toolchains:** Rust 1.99.0 with the MSVC host (`x86_64-pc-windows-msvc`, Visual Studio Build Tools), the WebAssembly built with it; Node 24.16.0; .NET SDK 10.0.301 (the tests on net8.0); JDK 11 (Amazon Corretto 11.0.23) for the Java binding, JDK 17 (Amazon Corretto 17.0.21) for Android; Python 3.10.5
- **Units:** none.

What changed: main's C ABI 26 (the bytes the protocol last read), 27 (the factory test's text as it comes, the clock set to a given time or left alone, the inquiry and the calibration dump read again) and 28 (the checksum mode the handshake turns on) came in, so the algorithm hub's four calls (`verisense_config_ppg_needs_algorithm_hub`, `verisense_config_issue_count`, `_issue_key` and `_issue`) are now **C ABI 29**. Every binding's version constant and its tests say 29, and every binding declares main's calls and the hub's. The React Native package's `cpp/NativeCoreFunctions.cpp` was regenerated from the merged header: 478 functions, 474 of main's and the hub's four. No rule changed, and no trace or vector file.

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo test --release --no-fail-fast` | 112 suites, 1,843 passed, 0 failed; `verisense_algorithm_hub` 16 of 16, the 21 `verisense_*` targets 521 |
| C library | `cargo build --release` | built |
| WebAssembly | `cargo build --release --target wasm32-unknown-unknown`, then `node conformance/run_traces.mjs <the .wasm>` | 356 of 356 traces and 9 of 9 Verisense vector files replayed identically (ABI 29) |
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` with `SHIMMER_LOGANDSTREAM_WASM` set to that build | typecheck and build clean, 504 of 504 |
| React Native (Node, the package's tests) | `node scripts/generate-core.mjs`, then `--check`, then `npm test` with `SHIMMER_LOGANDSTREAM_WASM` set | the generated file regenerated (478 functions); `--check` clean; 40 of 40. `npm ci` refused: the package has no `package-lock.json` |
| Java | `gradlew test checkJar captureTest hilTest --rerun-tasks -PnativeDir=<the MSVC build>` | 469 of 469, `VerisenseVectorsTest` 9 of 9; `checkJar` passed; Capture's tests 61 of 61; the HIL runners' 28 of 28 |
| C# | `dotnet test` (in `bindings/csharp`) | 446 of 446; Capture 29 of 29, its UI tests 4 of 4 |
| Python | `python -m pytest -q -p no:cacheprovider` (in `bindings/python`) | 573 passed, on 3.10 |
| Android (Capture's JVM tests, the library built for Windows) | `gradlew :capture:testDebugUnitTest --rerun-tasks -PnativeDir=<the MSVC build> -x :cargoNdk` | 99 of 99 |

**Not run:**

| What | Why |
|---|---|
| Swift, Dart (and Flutter) | no Swift or Dart toolchain on this machine. Their version constants and tests say 29; `native.dart` was edited by hand, as `tool/ffigen.dart` would write it |
| Android, instrumented | no emulator or phone used |
| The Capture apps' checks against a device, the offline HIL in Python | nothing in the merge's resolution reaches them beyond the version number, which the suites above check |
| A unit | none needed: the merge changed no rule |

## Again with the hub PPG block's change merged (#158)

Main gained the hub PPG block read by firmware version. With it merged, at C ABI 29, the MSVC
toolchain, in this branch's own target directory:

| Suite | Result |
|---|---|
| Core (Rust) and the C ABI | 112 suites, 1,853 passed, 0 failed |
| WebAssembly | 356 of 356 traces and 9 of 9 Verisense vector files replayed identically (ABI 29) |
| TypeScript | typecheck and build clean; 504 passed |
| Python | 573 passed, on 3.10 |
