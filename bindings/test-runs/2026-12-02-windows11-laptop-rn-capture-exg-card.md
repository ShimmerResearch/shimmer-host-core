# Shimmer Capture (React Native): the ExG card

**When:** 2026-12-02. **Commit:** the `DEV-1542_rn_capture_exg` branch on `main` at `a5fc8bd`.
**Machine:** a Windows 11 laptop. **Hardware:** none; the recorded sensor, and a configuration taken
as an ECG/EMG/Resp (SR47-8-1) board's.

## What changed

The React Native example's configuration editor caught up with the TypeScript app's (`CAPTURE.md`,
"The configuration" and "The ExG card"):

- On a board with ExG (`exgModes` not empty) the ExG card stands for the ExG sensors and settings:
  Off and each of the board's modes (three unipolar inputs and custom only while held), "The chips
  hold: ...", the gain and resolution up front, and under Advanced the rest of the ExG settings and
  the two chips' register banks (configuration bytes 10-19 and 20-29) as editable hex. A bank edit
  takes the configuration again from the edited bytes and the device's identity
  (`LogAndStream.configuration`); hex that is not 10 bytes is refused, saying so, and changes
  nothing. The settings list leaves the ExG settings to the card.
- A sensor the board does not carry is shown greyed with `sensorUnavailable`'s reason; a setting
  the library holds back with `settingGate`'s; each enabled sensor's rate with `rateRows`.
- The library's calibration warning (`calibrationWarnings`) is shown on the calibration view and
  logged once per connection.
- The card's logic is a module of its own (`example/src/capture/exgCard.ts`), tested in Node.
- The example's README says what the editor does, and that the app has no automatic reconnect, no
  Read from device or Read from sensor, and no configuration image view; `CAPTURE.md`'s gap row 21
  says the React Native app has the card.

## Toolchains

Node 24; the TypeScript binding built with `npm ci` and `npm run build`; the WebAssembly core
prebuilt from the same Rust source (`SHIMMER_HOST_CORE_WASM`), not rebuilt here.

## Results

| Suite | Command | Result |
|---|---|---|
| React Native | `npm test` in `bindings/typescript/react-native` | 47 of 47: the 40 before, `exgCard.test.ts`'s 6 and one more in `capture.test.ts`. The card on the SR47 configuration: the modes Off, ECG, EMG, the test signal and respiration; the gain and resolution up front, the rate, reference electrode and respiration settings under Advanced, none in the list; ECG then EMG, the chips holding EMG; the test signal's banks with 0x15 at bytes 3 and 4 of each, gain "1"; chip 1's bytes 3 and 4 set to 0x05, gain "6", chip 2 unchanged; bad hex refused, the bytes unchanged. On the GSR+ board's own configuration: no card, ECG held naming both boards, the event channel's and audio's settings held with why, the gyroscope's rate row keeping up at 51.2 Hz and not at 102.4 Hz. Through the app's `Device` on the recorded sensor: its identity, no calibration warning, a bank edited |
| React Native example | `npm ci --ignore-scripts --no-audit --no-fund`, `npm run conformance`, `npm run typecheck` in `bindings/typescript/react-native/example` | 378 traces and 9 Verisense vector files bundled; typecheck clean |

## Not run

- The app's native builds (Android, iOS) and its test mode on a phone or simulator: the screen
  itself was not seen.
- A real ExG board, streaming in any ExG mode, and Write of an ExG configuration to a unit.
