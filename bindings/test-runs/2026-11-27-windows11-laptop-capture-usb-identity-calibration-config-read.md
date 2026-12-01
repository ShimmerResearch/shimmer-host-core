# Capture over USB: identity, calibration from the configuration image, and Read from device (DEV-1542): recorded sensor, Node only, no hardware

- **When:** 2026-11-27
- **Commit:** `3b7a1f9` (the capture-parity branch, C ABI 28) with the polish change applied
  (`DEV-1542_polish`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (MSVC) and the `wasm32-unknown-unknown` target (the core built, not
  changed), Node 24.16.0, TypeScript 5.9, Chrome 158 (headless) for the page's check
- **Units:** none. No link was opened. The page ran against the recorded sensor (`?mock=1`), over
  Bluetooth and over USB (`dock_capture_view`).

What changed, in the TypeScript Capture app only (no Rust, no C ABI call added):

- **Over USB, on connect:** the unit's own name (the configuration's `device_name`), the Bluetooth
  module's version, the battery with its charging state and the clock are read, each in its own
  try, and shown as over Bluetooth. A failed read is a log warning.
- **Over USB, the Calibration tab:** the configuration image's calibration blocks, read-only, with
  the banner and the store pill. The block offsets are the library's (`calibration_blocks`); the new
  `infoMemCalibrations` is tested against the library's own calibrations for the same bytes, for a
  recorded Shimmer3R (over Bluetooth and over the dock) and a recorded Shimmer3.
- **Configure, Read from device:** `ShimmerSession.readConfigurationMemory` (the library's
  `read_configuration_memory`, which leaves the held copy alone) and a hex view and banner naming the
  bytes that differ. The library has no call that replaces the held configuration over Bluetooth, so the
  page tells and the person reconnects.

## The tests

| Suite | Command | Result |
|---|---|---|
| TypeScript | `npm run typecheck`, `npm test` in `bindings/typescript` | typecheck clean; 549 passed, 0 failed (8 are `capture-polish.test.ts`) |
| Shimmer Capture (TypeScript), the page | `examples/capture/verify.mjs`, headless Chrome against `?mock=1&sdFolder=private&factory=1&stopLimitMs=3000&reconnectMs=50`, on ports of its own | all 46 checks passed (two new over USB and Read from device; the USB connect check extended) |

**Not run:**

| What | Why |
|---|---|
| Any unit over USB or Bluetooth | none used: the battery's charging text, the name and the module's version are the recorded sensor's, not a live unit's |
| The core, the other bindings and the trace replays | nothing in them changed |
