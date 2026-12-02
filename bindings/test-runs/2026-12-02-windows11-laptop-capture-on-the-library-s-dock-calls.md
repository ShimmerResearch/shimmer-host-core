# Shimmer Capture (TypeScript) on the library's dock calls: the stale warning, the dock's calibrations and its rewritten bytes

- **When:** 2026-12-02
- **Commit:** the commit that records this run: the Capture app's parity work on main at `be9b2a6`
  (C ABI 36), with its own copies of three library rules replaced by the library's calls
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Business 10.0.26200
- **Toolchains:** Rust 1.99.0 for `wasm32-unknown-unknown`; Node 24.16.0, TypeScript 7.0.2; Chrome
  (headless) for the page
- **Units:** none: the recorded sensor and the recorded dock.

## What changed

The Capture module and app had their own copies of three rules the library has:

| The copy | Now |
|---|---|
| `isStaleLnAccelDefault`, the pre-2025 KXTC9-2050 default on a Shimmer3's low-noise accelerometer, with a 1e-6 tolerance where the library compares exactly | The library's warning, `calibrationWarnings` (C ABI 30 over Bluetooth, 36 over the dock), found by its key; the toast and the log take the library's message. `calibrationSummary` takes the session's warnings |
| `infoMemCalibrations`, the configuration image's calibration blocks decoded in TypeScript for the USB link | `DockSession.calibrations` (C ABI 36): the image's blocks for the ranges configured, over each sensor's defaults |
| `DOCK_READ_BACK_REWRITTEN`, the bytes the firmware rewrites, for a write over the dock | `DockSession.configRewrittenRanges` (C ABI 36) |

Over USB the Calibration tab now lists each sensor at each of its ranges, as over Bluetooth: the
image's block for the range the held configuration has (chosen, and marked in use), the sensor's
defaults for the others. The stale warning shows over USB as well.

## The tests

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm ci`, `npm run typecheck`, `npm run build`, `npm test` in `bindings/typescript` | Typecheck and build clean; 598 of 598 |
| The Capture page | `node examples/capture/serve.mjs`, headless Chrome, `node examples/capture/verify.mjs 9333` | 49 of 49 checks |

`test/capture-parity.test.ts` checks the warning found by its key and the summary marking only the
record it is about, then the library's warning on the recorded Shimmer3 (its stale default) and none
on the recorded Shimmer3R. `test/capture-polish.test.ts` checks the dock's calibrations against the
same unit's over Bluetooth at each configured range (the gyroscope's sensitivities as stored, times
100), and the defaults at the others. Two `verify.mjs` checks of the USB Calibration tab changed with
the list: more than four entries, the sensors in the library's order (the wide-range accelerometer
before the magnetometer, as over Bluetooth), and the gyroscope's range configured chosen.

## Not run here, and why

| What | Why |
|---|---|
| The other bindings | Nothing they build changed |
| Units | None in this run |
