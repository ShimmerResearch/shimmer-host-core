# The NeuroLynQ Span's session and Web Serial port in TypeScript, and both kinds of Span driven live

- **When:** 2026-12-10
- **Commit:** this change, on the Span in the Java, Python and C# bindings with the order fix merged in (`bfd7c07`),
  which is on the C ABI 40 Span (`b31d2ca`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (the GNU host) and the `wasm32-unknown-unknown` target; Node 24.16.0, TypeScript
  7.0.2; Python 3.10.11 with pyserial; JDK 21.0.13 (Gradle); .NET SDK 10.0.404

What changed:

- **`SpanSession`** (TypeScript) runs a `SpanProtocol` over a `Link`: `start()` identifies the Span and reads its
  settings, and each command resolves with its result, the radio frames that came while it was under way, and when
  the port took its write. Calls made meanwhile wait their turn. A write the port has not taken within 2 s ends the
  session ("the Span is not reading its port"), and `close()` does not wait on it.
- **`/web`'s `SpanSerialLink`** opens a Span's port at 230400 8N1 with RTS on and DTR off; `requestSpanPort()` and
  `allowedSpanPorts()` go by an SR9's and the nRF52840 Span's USB ids; and the link refuses to open a Nordic port
  with another product ID, a Verisense's (`notASpanPort`). `bindings/HOST.md` says why.
- **The core** (on the C ABI 40 Span, before this change): a call not sent, made while another was under way, ended
  at once, before that call's result. It now ends in its turn, so results stay in the order made, which a session
  matching results to calls relies on. `span_node_commands` gained the case, so every binding's replay checks it.

## Tests

| Run | Result |
|---|---|
| `cargo test --release --test neurolynq_span --test abi` (after the order fix) | 33 and 53 passed |
| `cargo clippy --release --all-targets -- -D warnings`; the release and `wasm32-unknown-unknown` builds | clean; built |
| WebAssembly, `node conformance/run_traces.mjs` | 394 of 394 traces and 8 of 8 staged traces replayed identically (ABI 40) |
| TypeScript, `npm run typecheck`, `npm run build`, `npm test` | typecheck clean, built; 649 of 649 (640 before: `test/spanSession.test.ts`'s 9 are new) |
| React Native, `node scripts/generate-core.mjs --check` and `npm test` | the generated core is what the header makes; 70 of 70 |
| Java, `gradlew --no-daemon cleanTest cleanCaptureTest test checkJar captureTest` (JDK 21 by `-Dorg.gradle.java.home`) | 547 passed, the staged traces with the order fix's case among them; checkJar passed (ABI 40); Capture's tests 101 passed |
| Python 3.10.11, `python -m pytest -q` | 694 passed, 7 skipped (the Capture window tests, which need PySide6) |
| C#, `dotnet test` | library 526, Capture 55, Capture UI 7: all passed |

Java, Python, C# and React Native ran before the write bound was added to `SpanSession`, which is TypeScript only;
TypeScript ran again after it.

## On a unit

Two Spans, no node powered:

- **An SR9 Span:** its USB product string is `SHIMMER SPAN SR1-3.1 25/9/2015`; firmware 2.1.0, hardware 7, firmware
  identifier 11; on its second FT2232H port. Its settings: channel 19, group 0x8DFF, address 0x0000, window 131 ticks.
  None were changed.
- **An Ezurio BL654 USB adapter** (451-00004), new and in its factory bootloader (1915:521F). The nRF52840 Span's
  BL654 package was loaded with Nordic's `nrfutil dfu usb-serial`. That package is firmware 3.0.0: the CI build of
  the Span's sources on verisense-firmware's main, from a pull request whose one change, the SDK's SPIM abort, the
  Span does not compile. It came back as 1915:5210 `NeuroLynQ Span`, with hardware 7 and firmware identifier 11, at
  its defaults: channel 11, group 0x0022, address 0x0000, window 820 ticks. It sat on a managed hub, so it could be
  power-cycled.

**The Python binding's `SpanProtocol` over pyserial** (230400 8N1, RTS on, DTR off), its deadlines by
`time.monotonic`. Each Span answered every call the same way, and the SR9's settings were written back unchanged:

| Call | SR9 | BL654 |
|---|---|---|
| `connect` | READY, 2.1.0, 47 ms | READY, 3.0.0, 31 ms |
| `read_settings` | COMPLETE, 16 ms | COMPLETE, 15 ms |
| `write_settings`, the settings just read | COMPLETE, read back the same, 46 ms | COMPLETE, 110 ms |
| `spectrum_scan` | COMPLETE: 86 points from 2400 MHz, all measured, 63 ms | COMPLETE: 86 points, all measured, 31 ms |
| `request_status(SPAN_BROADCAST)`, 50 slots of 131 ticks | COMPLETE: 0 nodes within the 200 ms sweep | the same |
| `request_data(1)` | UNANSWERED after 2000 ms | the same |
| `request_status(SPAN_BROADCAST)`, then `test_command(SPAN_BROADCAST, 6)` while it was under way | the refusal waited: REQUEST_STATUS COMPLETE, then TEST_COMMAND NOT_SENT | the same |

**`SpanSession` in Node**, over a `Link` on a TCP socket to a bridge that held the port with pyserial (230400 8N1,
RTS on, DTR off), standing in for `SpanSerialLink`, which needs a browser. On each Span, before and after the write
bound was added:

| Call | SR9 | BL654 |
|---|---|---|
| `start()` | READY: `Span, firmware 2.1.0, channel 19, group 0x8DFF, address 0x0000, window 131 ticks (3.998 ms)`, 36-38 ms | READY: `Span, firmware 3.0.0, channel 11, group 0x0022, ...`, 38-42 ms |
| `readSettings()` | COMPLETE, sent, 13-15 ms | the same, 13-14 ms |
| `spectrumScan()` | COMPLETE; `spectrum` 86 points, 62-63 ms | the same, 30-31 ms |
| `requestStatus(SPAN_BROADCAST)`, 50 slots | COMPLETE: 0 nodes, no frames, 204-215 ms | the same, 201-215 ms |
| `requestData(1)` | UNANSWERED after 2000 ms | the same |
| `requestStatus(SPAN_BROADCAST)` with 2 slots, `testCommand(SPAN_BROADCAST, 6)` and `readSettings()`, made at once | resolved in the order made: COMPLETE, NOT_SENT (nothing sent), COMPLETE, 30-32 ms | the same |
| `close()` | the bridge saw the client go and closed the port | the same |

**One Span to the other, through the Python binding.** The BL654 was set to the SR9's channel and group at address
0x0001; the SR9 sent from 0x0000:

| Step | What the receiving library reported |
|---|---|
| SR9 `send(0x0001, …)`, a payload shaped as a node's RSP_STATUS (AM 0x9D, the captured status of node 1), six times | BL654: NODE_STATUS from 0x0000 to 0x0001 at -57 dBm, status 0, battery ADC 2555, charger 0xC0, 2240 KB free, each time |
| SR9 `request_status(0x0001)` | BL654: a RADIO_FRAME, AM 0x9C (GET_STATUS); the SR9's call UNANSWERED after 2000 ms, as the BL654 does not answer |
| BL654 `request_status(SPAN_BROADCAST)` | SR9: DISCARDED, `a radio frame from 0x0001 to 0xFFFF dropped: the Span is 0x0000` |
| SR9 `request_status(SPAN_BROADCAST)` | BL654: DISCARDED, `... from 0x0000 to 0xFFFF dropped: the Span is 0x0001` |

The BL654 answered READ SETTINGS after every step, and was put back to its defaults, then power-cycled, and came back
with them.

**The BL654 stops reading its port after a live settings write and a frame addressed to it (the Span firmware's
fault, DEV-1728).** This happened twice, and the steps before it were these:

1. The host wrote the BL654's settings while it ran: channel 11 to 19, group 0x0022 to 0x8DFF, address 0 to 1, window
   820 to 131.
2. The BL654 acknowledged them and read them back.
3. It went on answering READ SETTINGS at 0, 1 and 3 s.

Then the SR9 sent it one frame. The BL654 never passed that frame on, and never took another write. A blocking write
to its port did not end, and the process making it could not be stopped until the device was unplugged.

Booted with the same settings already stored, it received everything above without fault. So the fault follows the
live apply in the Span's firmware, not the settings themselves. A power cycle recovers it, with the new settings
kept. In the first run, `SpanSession` over the bridge saw only UNANSWERED results, because the bridge, not the port,
took its writes. That is why `SpanSession` now ends when the port has not taken a write within 2 s; a browser's
`SpanSerialLink` writes to the port itself.

## Not run

- **A node on the air.** No ShimmerGQ or Verisense-NeuroLynQ node was powered. A node's frames reached a library only
  as the SR9's imitation of one above; `test/spanSession.test.ts` covers them with bytes captured from nodes.
- **`SpanSerialLink` in a browser.** Web Serial needs a person to choose the port; the Node runs stood a TCP link in
  for it. Its settings and its refusal are checked over a fake port, and the write bound over a fake link.
- **The write bound on a unit:** the bridge takes writes the port does not, so a stalled Span does not show through
  it.
- Swift and Dart, which do not carry the Span yet; React Native on a device and the Android AAR (no NDK or
  `cargo-ndk` here).
