# C ABI 41, a NeuroLynQ node over its own link, and its TypeScript session driven on a docked ShimmerGQ

- **When:** 2026-12-10
- **Commit:** this change, on the NeuroLynQ node's state machine (`5537002f`), which is on the Span's TypeScript
  session (`fb766133`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (the GNU host) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript
  7.0.2; Python 3.10.11 with pyserial; JDK 21.0.13 (Gradle); .NET SDK 10.0.404

What changed:

- **`NodeProtocol`** (`src/neurolynq/node.rs`): a ShimmerGQ in its dock, or a Verisense running NeuroLynQ's node
  firmware over USB, spoken to with the dock protocol's `$` frames. It identifies the node (version, MAC, identity
  page, stored radio settings) and reads the battery and the clock, sets the clock, reads and writes InfoMem, reads
  the stored and live radio settings, writes them and reads them back, holds or releases the LED, and sends a
  Verisense node to its bootloader. Where a ShimmerGQ differs, the result says so.
- **C ABI 41:** `shimmer_host_core_node_*`, with three events of its own (NODE_INFOMEM 50, NODE_RADIO_SETTINGS 51,
  NODE_RESULT 52). Every binding's ABI constant moved to 41; only the TypeScript binding carries the node.
- **Ten node traces** in `conformance/staged-traces/node/`, replayed by `tests/abi.rs`, `run_traces.mjs` and the
  TypeScript binding. The Java, Python, C# and Android replays read only the top of `staged-traces/`, so they skip
  them.
- **TypeScript:** `NodeProtocol` (`LogAndStream.node()`), `NodeSession`, and `/web`'s `NodeSerialLink`, which opens
  a node's port at 115200 8N1 with DTR and RTS on. On a Verisense's port (Nordic's vendor ID) it sends the
  Verisense's own status read, `11 00 00`, first and refuses to open if it is answered, since a stock Verisense would
  read a `$` frame as a write to its configuration. React Native's generated core gained the node's functions.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --no-fail-fast` | 2,066 passed in 120 test binaries (2,027 before: `tests/neurolynq_node.rs`'s 37 and `tests/abi.rs`'s 2 node tests are new) |
| `cargo clippy --release --all-targets -- -D warnings`; the release and `wasm32-unknown-unknown` builds | clean; built |
| WebAssembly, `node conformance/run_traces.mjs` | 394 of 394 traces, 18 of 18 staged traces (8 of the Span, 10 of the node) and 9 of 9 Verisense vector files replayed identically (ABI 41) |
| TypeScript, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 667 of 667 (649 before: the 10 node traces and their count, and `test/nodeSession.test.ts`'s 7, are new) |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes; 70 of 70 |
| Java, `gradlew --no-daemon cleanTest cleanCaptureTest test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 547 passed, the node not in this binding yet; checkJar passed (the jar's library loads, at ABI 41); Capture's tests 101 passed |
| Python 3.10.11, `python -m pytest -q` | 694 passed, 7 skipped (the Capture window tests, which need PySide6) |
| C#, `dotnet test` | library 526, Capture 55, Capture UI 7: all passed |

The first full run found three tests still pinned at ABI 40 (`tests/abi.rs`, Java's `LogAndStreamProtocolTest`,
and two Dart tests), and the React Native check found the node's handle type missing from its kinds and two method
names that did not match the generator's (`nodeReadInfomem`, `nodeWriteInfomem`). Each was fixed and its suite run
again. The Dart and Swift suites were not run.

## On a unit

**A ShimmerGQ** (SR56, hardware 57, firmware identifier 9, firmware 1.1.1; identity page 57/2/0) in its single-slot
dock, on the dock's second FT2232H port. The TypeScript binding's `NodeSession` reached it through a TCP bridge to
that port (pyserial, 115200 8N1, DTR and RTS on), its deadlines on Node's clock. Every call answered as below:

| Call | Outcome | Time |
|---|---|---|
| `start` | READY: a ShimmerGQ, stored radio settings channel 19, window 131 ticks | 80 ms |
| `readBattery` | COMPLETE: 4.152 V, charger status 0x80 | 15 ms |
| `readRealTimeClock` | COMPLETE: the clock not yet set, counting from its start | 15 ms |
| `readClockSetTime` | COMPLETE: 0, not set since the node started | 16 ms |
| `readLiveRadioSettings`, `readRadioSettings` | COMPLETE: channel 19 both | 15 ms each |
| `readInfoMem(0, 384)` | COMPLETE: 384 bytes in three requests; the radio block at 0x100 and the MAC at 0xE0 as the stored settings and READ MAC gave them | 93 ms |
| `writeInfoMem(0, those 384 bytes)` | COMPLETE: three requests | 264 ms |
| `readInfoMem(0, 384)` again | COMPLETE: identical to the first read | 95 ms |
| `setRealTimeClock` | COMPLETE | 47 ms |
| `readRealTimeClock` | COMPLETE: 17 ms behind this computer's clock | |
| `readClockSetTime` | COMPLETE: the time the set request carried | 15 ms |
| `setLed` HOLD_ON, HOLD_OFF, RELEASE, 1.5 s apart | COMPLETE each: the GQ answered each write `CA B0` and read back as written | 61, 48, 31 ms |
| `writeRadioSettings`, channel 20 | COMPLETE: stored, "a ShimmerGQ runs on its old settings until it next starts" | 60 ms |
| `readLiveRadioSettings` | COMPLETE: channel 19 still, as a GQ does | 15 ms |
| `writeRadioSettings`, channel 19 | COMPLETE: stored | 77 ms |
| `readRadioSettings` | COMPLETE: channel 19 | 31 ms |
| `writeRadioSettings`, channel 10 | NOT_SENT: not an 802.15.4 channel; nothing written | 0 ms |
| `enterBootloader` | NOT_SENT: a ShimmerGQ has no bootloader entry over its dock; nothing written | 0 ms |

The GQ was left as found, its radio settings channel 19 and its LED released, apart from its clock, which is now
set. No Verisense node was run: the Verisense check in `NodeSerialLink` is tested against a scripted port only.
