# The recorded Verisense: the core's tests, the TypeScript binding, no hardware

- **When:** 2026-11-21
- **Commit:** `15ee054`, branch `DEV-1535_recorded_verisense` on main at `99f964d`
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0 from `rust-toolchain.toml`, on the GNU host (`+1.99.0-x86_64-pc-windows-gnu`): this
    laptop has no Visual C++ workload for the MSVC linker;
  - the `wasm32-unknown-unknown` target;
  - Node 24.16.0 and TypeScript 5.9.3.
- **Units:** none.

What changed:

- **The Verisense session's queries** (`VerisenseSession::query`): STATUS, STATUS2, the clock read
  and set, and the BLE link's parameters read and optimisation asked for. Library only; the C ABI
  is unchanged at 23.
- **Their traces** in `conformance/library-traces/`. No binding replays these.
- **The TypeScript binding's `TraceSensor`:**
  - it answers from Verisense session traces;
  - it has the recorded sensor's test hooks (`RecordedSensorHooks`: hold, fail next, drop), for
    every protocol.

## The tests

| Suite | Command | Result |
|---|---|---|
| Core (Rust) and the C ABI | `cargo +1.99.0-x86_64-pc-windows-gnu test --release` | 103 suites, 1,688 passed, 0 failed. Run before an unused trait method in `tests/verisense_session_queries.rs` (a dead-code warning) was removed; that target alone was run again at `15ee054`, 15 passed, no warning |
| The queries' own tests | `cargo +1.99.0-x86_64-pc-windows-gnu test --release --test verisense_session_queries` | 15 passed, 0 failed. Their five library traces written with `SHIMMER_UPDATE_TRACES=1`, then checked without it |
| Every trace and Verisense vector file, through the WebAssembly | `node conformance/run_traces.mjs` | 330 of 330 traces and 9 of 9 vector files replayed identically (ABI 23) |
| TypeScript binding | `npm run typecheck`, `npm test` | typecheck clean; 462 passed, 0 failed |
| The recorded Verisense and its hooks | `node --test test/traceSensor.test.ts` | 6 of 6 passed, among the 462 above:<br>• the binding's `VerisenseSession` bootstrapped and its calibration read over `TraceSensor`;<br>• a request answered in turn, then by its header;<br>• a stream cut to whole messages, and a stop after the message in flight;<br>• the hooks on a Verisense;<br>• a hold across two connections;<br>• the hooks on the recorded Shimmer3R through `ShimmerSession` |

The console's page checks ran against this branch's `TraceSensor`, vendored into the Verisense
device console: 6 of 6. That run is recorded on the console's pull request, not here.

## Not run here, and why

| What | Why |
|---|---|
| Java, Android, Python, C#, Dart, Swift, React Native | Their code did not change. The C ABI is unchanged at 23, and no trace in `conformance/traces/` or vector file changed. None of their recorded sensors has the hooks or answers a Verisense yet (`bindings/HOST.md`) |
| A unit | None needed: nothing here talks to hardware. The queries' replies are scripted after the firmware's handlers (asm_payload_parse.c) and have not been read from a unit through the session |
