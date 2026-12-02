# Shimmer Capture (TypeScript): the ExG card

**When:** 2026-12-02. **Commit:** the `DEV-1542_capture_exg_card` branch on `main` at `72941dc`.
**Machine:** a Windows 11 laptop. **Hardware:** none; the recorded sensor, its edit taken as an
ECG/EMG/Resp (SR47) board's by `capture.useExgBoardForTest()`.

## What changed

The ExG group of the TypeScript app's configuration became the ExG card (`bindings/CAPTURE.md`,
"The ExG card"): Off and each mode, three unipolar inputs and custom only while held; what the chips
hold; the gain and resolution; under Advanced, the rest of the library's ExG settings and the two
chips' register banks as editable hex. The settings grid leaves the ExG settings to the card.

## Toolchains

Node 24; the WebAssembly core built from `main` at `72941dc`; Chrome, headless.

## Results

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm run typecheck`, `npm test` in `bindings/typescript` | typecheck clean; 598 of 598 |
| Shimmer Capture (Rust), the page | `node examples/capture/serve.mjs`, headless Chrome, `node examples/capture/verify.mjs` | 49 of 49. The ExG check: the modes are Off, ECG, EMG, the test signal and respiration; the gain and resolution on the card, the rate, reference electrode and respiration settings under Advanced, none in the grid; the card says the chips hold EMG; the test signal's banks hold 0x15 in CH1SET and CH2SET at gain 1; chip 1's bank edited to 0x05 makes the card's gain 6; a bank that is not 10 bytes of hex is refused and changes nothing |

Seen in the browser pane: the card with ECG picked, gain 4, 24-bit, Advanced open, the banks
`00 a8 10 40 40 2d 00 00 02 03` and `00 a0 10 40 47 00 00 00 02 01`.

## Not run

- A real ExG board, streaming in any ExG mode, and Write of an ExG configuration to a unit.
- The other apps, which have no ExG card yet.
