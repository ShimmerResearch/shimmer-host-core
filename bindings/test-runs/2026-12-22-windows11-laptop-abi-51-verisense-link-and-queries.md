# C ABI 51: a Verisense session's queries, and a Verisense's links in TypeScript (DEV-1842)

- **When:** 2026-12-22
- **Commit:** this change, from `main` at `94b844ac`, C ABI 51
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 on the GNU host (`x86_64-pc-windows-gnu`, GCC as the linker), the
  core built with `cargo build --release` and for `wasm32-unknown-unknown`; clippy from the same
  release's MSVC host; Node 24.16.0; Python 3.10.11; Temurin JDK 21.0.13; .NET SDK 10.0.405 (the
  tests on net8.0); Dart 3.13.7; the Android SDK, without the NDK build; Chrome 159.0.8154.113
- **Hardware:** two second-generation Verisense units, docked on USB power:
  - Verisense-00-26011401CB9F, an SR61-6 (IMU), firmware v2.01.006, no passkey
  - Verisense-01-26090302D727, an SR68-10 (Pulse+), firmware v2.02.000, the default passkey, already
    paired with this laptop

One call and one event kind are new, and no existing call changed: `verisense_session_query`, and
`SHIMMER_EVENT_VERISENSE_QUERY_RESULT` (62). TypeScript has a Verisense's Bluetooth and USB links and
a host over them, `VerisenseConnection`.

## No hardware

| What | Result |
|---|---|
| `cargo test --profile test-release` | 2,378 passed in 10 binaries |
| `cargo clippy --all-targets --profile test-release` | clean |
| The WebAssembly build: `node conformance/run_traces.mjs` | 417 of 417 traces, 16 of 16 staged traces and 9 of 9 Verisense vector files replayed identically, at ABI 51 |
| TypeScript: `npm run typecheck`, `npm test` | clean; 793 passed |
| React Native: `node scripts/generate-core.mjs --check`, `npm test` | the generated core is what the header makes, 711 functions; 72 passed, among them the link given a Verisense's services |
| Python: `pytest` | 747 passed |
| C#: `dotnet test` | the binding's 568, Capture's 55 and its headless window's 7 passed |
| Java: `gradlew test captureTest` | `test` 587, `captureTest` 101 |
| Android: `gradlew :capture:testDebugUnitTest -x :cargoNdk`, the library built for Windows | 137 passed, none skipped. The AAR and the Capture APK were not built: no NDK build here |
| Dart: `dart test`, `dart analyze`, the core built with the GNU host | 581 passed; no issues |
| Swift | not run: no Swift here |
| `python tools/check_docs.py` | no errors |

A debug build of the C ABI's tests (`cargo test --test ffi`) stops in
`every_trace_replays_identically_through_the_c_abi`: a helper of the LogAndStream replay makes a
slice from a null pointer when an event has no values, which only a debug build checks. The helper
is older than this change and is left as it is. The optimised builds, which CI runs, pass.

## Over Bluetooth, in Chrome

`examples/verisense-hil.mjs`, which runs `examples/browser/verisense.html` in Chrome and answers its
Bluetooth chooser. Each connection reads both configurations, asks STATUS2, STATUS, the clock and the
BLE link's parameters, asks for a faster link, streams, decodes, stops, asks STATUS2 again and closes.
Nothing is written to the unit.

| Unit | Connections | Result |
|---|---|---|
| SR68-10 (D727) | 1, streaming 10 s | Connected in 2.1 s, every query answered. 501 payloads: GSR at 128 Hz with no gap, PPG 262 samples. The 244 payloads of sensor 8, the algorithm hub's heart rate, have no decoder yet |
| SR61-6 (CB9F) | 1, streaming 10 s | Connected in 2.0 s, every query answered. 100 payloads, 144,305 bytes, all decoded |
| SR68-10 (D727) | 4, streaming 5 s each | 4 of 4, connecting in 0.4 to 0.7 s |
| SR61-6 (CB9F) | 4, streaming 5 s each | **3 of 4.** The third failed: the GATT server disconnected, then the link did not open within 20 s, then it disconnected again |
| SR61-6 (CB9F) | 14, streaming 1 s each, 3 s apart | 14 of 14, connecting in 0.6 to 1.1 s |

- **The failed connection's cause is not known.** Another program on the laptop was using the same
  units that afternoon, so these runs do not say how reliable the link is.
- **Later runs are not counted.** Some connected to both units at once, and most of those connections
  opened, but the other program was changing the units' firmware by then.
- **After some closes the unit could not be found for a time.** Windows held the link open, and a
  unit that is connected does not advertise. The other program may have been why.
- **A PPG sample's time jitters.** The library reports 49 to 50 gaps in 5 s of the SR68-10's PPG,
  about one sample to a data block. Its rule is the Java driver's, a gap where the rate between two
  blocks is out by more than 10%, and no sample was missing.

## Not run

- **USB** (`VerisenseUsbLink`, Web Serial): not on a unit yet.
- **Pairing from unpaired:** the unit with a passkey was already paired.
- **The clock set** (`setTime`), and every request that writes to a unit.
- **Any other browser or operating system.**
