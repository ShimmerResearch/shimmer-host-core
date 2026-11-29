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
| A unit | the core's rule was checked against a unit by the firmware's investigation (DEV-1610, an SR68-10 on v2.01.005, over SWD and USB), not through this library |
