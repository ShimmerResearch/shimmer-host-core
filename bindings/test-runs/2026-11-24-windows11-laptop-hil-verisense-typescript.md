# The TypeScript Verisense session on a Verisense IMU: connected, streamed, stopped and read its calibration, over Web Bluetooth in Chrome

- **When:** 2026-11-24
- **Commit:** `1bd574d`, with `bindings/typescript/src/core.ts` carrying the one-line fix for the duplicated `boardValues` (see the web run of the same day), not yet committed: not reproducible from this commit alone
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, its own Bluetooth radio; Chrome 158 headless
- **Toolchains:** Rust 1.99.0 (MSVC), the core built for `wasm32-unknown-unknown`; Node 24.16.0; TypeScript 5.9; the binding built from the checkout (`dist/`)
- **Unit:** Verisense-00-2601140185B8 (85B8), hardware 61.5, firmware 2.1.1, advertised as `Verisense-00-2601140185B8`, passkey ID `00`

What was run: a one-off page (not in the repository) that loads the binding's WebAssembly core, makes a `VerisenseSession` with `LogAndStream.verisenseSession()`, and runs it as `bindings/HOST.md` says a host does: every notification to `receive`, each write made with or without response as the session says, `tick` at `nextDeadline`, `linkLost` on a drop. Chrome's Web Bluetooth link to the unit was written for the run, because no binding has a Verisense BLE link yet (`bindings/HOST.md`): service `6E400001-B5A3-F393-E0A9-E50E24DCCA9E`, write `…0002…`, notify `…0003…`, the UUIDs ASM_BaseStation's Verisense app uses. A DevTools script answered Chrome's device chooser. The run was made twice, 5 s apart; both passed, and the figures below are from the second where they differ.

| Step | Result |
|---|---|
| Connect and bootstrap | READY in about 2.9 s; the production configuration read (hardware 61.5, firmware 2.1.1, passkey ID `00`, advertised name as above) |
| Stream 10 s | STREAMING; 3 data blocks, 4,144 bytes in the second run (3 blocks, 4,330 bytes in the first), no errors |
| Stop streaming | READY at once; "the stream stopped; its ACK is not waited for" |
| Read the calibration | 1,020 bytes, 14 blocks, "the calibration read: 1020 bytes, 14 blocks" |

## What was seen that the steps do not say

- **One `discarded` event after the stop:** "a message not asked for (header 0x4A)", about 20 ms after the stop. The session dropped it and carried on; the next operation, the calibration read, worked. It looks like the last stream block arriving after the stop, which the stop's own note says is not waited for. Not investigated further.
- **The block count is low for 10 s** (3 blocks): the unit sends its samples in large blocks at its configured rate, so it says little about loss. Samples were not decoded or counted in this run.
- **No pairing prompt** came up in headless Chrome, and the unit needed no passkey (`00`).

## Not run

| What | Why |
|---|---|
| A sync of logged data, the factory test report, the PPG LED test, the debug commands, a calibration write | not in this sitting; the calibration write changes the unit |
| Decoding the stream's samples, their rate and gaps | only blocks and bytes were counted |
| The page on a phone, or the other bindings' Verisense sessions on this unit | this sitting was the TypeScript session only |
| The Verisense DFU | not part of DEV-1543 |
