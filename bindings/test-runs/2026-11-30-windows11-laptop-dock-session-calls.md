# The TypeScript dock session answers through the Bluetooth session's calls

- **When:** 2026-11-30.
- **Commit:** `d27e384`, on branch `DEV-1602_dock_session_calls`, one commit on main at `c4b0cbe`. The
  WebAssembly was built from it in a fresh target directory.
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200.
- **Toolchains:**
  - Rust 1.99.0 from `rust-toolchain.toml`, on the MSVC host, and the `wasm32-unknown-unknown` target;
  - Node 24.16.0 and TypeScript 5.9.3;
  - Chrome 158 for the unit run.
- **Units:** for the binding's tests, none. For the unit run (below), Shimmer3R-3D0A: a Shimmer3R IMU
  (SR31-11-1), LogAndStream v1.01.029, CYW20820 v1.4.18.18 (`test_254`), docked on a USB hub, over its
  USB-C port.

## What changed

`DockSession` gains the calls `ShimmerSession` already has for what the dock also answers, with the same
signatures and results, so an application can drive either session through them without asking which
link it has:

- `readExpansionBoardMemory(offset, length)`, `writeExpansionBoardMemory(offset, data)` and
  `writeExpansionBoard(boardId, revision, specialRevision)`;
- `readConfigurationMemory(address, length)`: the dock reads the whole configuration, and this gives
  the range asked for;
- `setRealTimeClock(atMs?)`: the clock set to a given time as well as to now;
- `factoryTest(suite, { onText, signal })` and `whenFactoryTestIdle()`. The dock gives the report
  whole, so `onText` gets it once.

A call whose protocol call throws (an SR value that is not a byte) no longer leaves a wait behind it.
It used to stay queued and take the next call's result.

No library or C ABI change: the Rust, the header and every other binding's code are as on main. No
other binding has a dock session in its package. Python's capture example and Java Shimmer Capture
each have one of their own, which this does not change.

## The tests

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm run typecheck` and `npm test` in `bindings/typescript` | Typecheck clean, and 506 of 506 passed |

Two of the 506 are new, in `test/dock.test.ts`, each against the recorded sensor answering from dock
traces:

- **The expansion board memory, the SR number and the configuration read again**
  (`dock_expansion_board_memory`, `dock_expansion_board_written`, `dock_configuration_written`, one
  session each). Covered:
  - 300 bytes read at 0, a 128-byte write at 1800, and 1 byte read at 2031;
  - an SR number that reads back as written, one that does not, one with a value that is not a byte
    (thrown, nothing sent), and ID 0 (refused unsent);
  - the whole configuration read again, and a range past its end refused unsent.
- **The clock set to a given time, and the factory test's report and stop**
  (`dock_factory_test` with `dock_battery_and_clock`). Covered:
  - `onText` gets the report once;
  - a stop during the test rejects at once, `whenFactoryTestIdle` then resolves, and the next call (a
    battery read) is answered.

## On a unit, over USB-C

The binding as built at `d27e384`, driven by an application in Chrome over Web Serial (`UsbSerialLink`):
Shimmer Capture web, whose USB link calls `DockSession`'s new methods. No matrix row covers the binding
inside another application, so this run is recorded here only.

| What | Result |
|---|---|
| Connect | 9 commands: the MAC, the version, the ID page, the configuration (3 chunks), the Bluetooth module's version, the battery and the clock. The clock read within a second of the PC's (the page shows whole seconds) |
| `readConfigurationMemory(0, 384)` | The whole configuration read again: 3 chunks, as `connect()` reads it |
| `readExpansionBoardMemory(1936, 80)` | The name record, read and valid, twice |
| `factoryTest(2, { onText, signal })` | Stopped 1.5 s in: rejected at once; `whenFactoryTestIdle` resolved 3.4 s later, when the report ended; a battery and a clock read straight after were answered |
| Errors | None |

Not run on the unit: the expansion board memory and SR number writes (the tests above cover them against
the traces), and the clock set to a given time.

## Not run here, and why

| What | Why |
|---|---|
| Core (Rust), the other bindings, and the trace replays outside TypeScript | Nothing they build or run changed. The WebAssembly was built only for the TypeScript tests |
| React Native | It has no dock session |
| The web Capture page (`examples/capture`) | It drives the dock through `DockSession` but calls none of the new methods |
| A unit for the binding's tests | None is needed. The unit run above used another application |
| Bluetooth | The PC's Bluetooth was in use by another test on the bench |
