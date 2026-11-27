# The TypeScript Capture app against shimmer-capture-web's differences (DEV-1542): recorded sensor and Node only, no hardware

- **When:** 2026-11-26.
- **Commit:** `cc3a17c` (main with #143 and #148; first run at the `web-baseline-2026-11-25` tag `48efe1d`, rerun here: 482 tests, 336 traces, verify 34 of 34) with the DEV-1542 changes in the working
  tree, branch `DEV-1542_capture_parity`, not committed when these ran.
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200.
- **Toolchains:** Node 24.16.0 and TypeScript 5.9.3; headless Chrome 158.0.8127.38. The core's
  WebAssembly was the one built from `48efe1d` (no Rust and no C ABI change in this work, so it
  was not rebuilt).
- **Units:** none. **Nothing ran against hardware, over Bluetooth, USB or a dock.** Every result below
  is the recorded sensor (`?mock=1`, `TraceSensor`) or a Node test.

## What changed

The TypeScript binding and its Capture page only (`bindings/typescript`): session wrappers for
streaming and logging together, the SR number (`ShimmerSession` and `DockSession`) and the link's
checksum mode; `src/capture.ts` rules for the clock's hold, why a log would not start, the stale
KXTC9 calibration, platform advice, the battery's text, and the Apply and recording-failure
messages; and the page's use of them. `bindings/CAPTURE.md` and the example's README were corrected.

## The tests

| Suite | Command | Before | After |
|---|---|---|---|
| TypeScript, typecheck | `npm run typecheck` | clean | clean |
| TypeScript, Node | `npm test` | 470 of 470 | 481 of 481 (3 in `session.test.ts`, 1 in `dock.test.ts`, 7 in the new `capture-parity.test.ts`) |
| Every trace and Verisense vector file, through the WebAssembly | `node conformance/run_traces.mjs` | not run | 335 of 335 traces, 9 of 9 vector files (no trace changed) |
| The page against the recorded sensor | `node examples/capture/verify.mjs 9333` (the page at `?mock=1&sdFolder=private&factory=1&stopLimitMs=3000`) | failed at check 11 of 29: the calibration check (see below) | all 34 checks passed |
| The Web Serial HIL, no hardware | `node examples/capture/hil-serial.mjs --transport usb --mock` | not run | 11 of 11 not failed (3 passed, 8 not covered by design) |
| The same, with the configuration write | `... --transport usb --mock --write` | not run | 11 of 11 not failed |
| The same, on the recorded base | `... --transport base --mock` | not run | 10 of 10 not failed |

**The baseline's `verify.mjs` was already failing, before any change here.** Since the recorded sensor
became stateful (the core's `recorded_*`, C ABI 25), what one check writes reads back in the next, and
three checks still assumed the old replay: the configure check left the gyro at range 2 (the
calibration check expected range 1), the General tab's clock set left the recorded clock running
(the drift check expected a clock standing still), and a later SR number write changes which
calibrations the sensor has. `verify.mjs` now puts the gyro range back, asserts a finite drift fit,
and puts the SR number back. No assertion was loosened beyond the drift fit.

`hil.mjs` (BLE and Classic) needs a unit and was not run. `hil-serial.mjs` now answers the page's
new Write confirmation itself, as it would otherwise wait on a native dialog for ever.

## What the page checks cover, and what they do not

Covered by the recorded sensor in the page: the clock held while the status says it logs, and
released; the four reasons a log would not start, each from the status; a stop's wait ending
without a "still sensing" warning; stream and log together and their stop; the battery as volts and
percent, Refresh all, and a read interval; the checksum mode set to 2 bytes and back; the SR number's
boards, the sensor's own number, one programmed and read back, and refused while it logs; a
recording whose file throws on write; the configuration Write's confirmation and its change list;
Cancel while connecting.

Not covered, and why:

- **The stop wait's 15 s give-up warning:** the recorded sensor always says it has stopped.
- **The stale KXTC9 warning in the page:** the recorded sensor is a Shimmer3R. The rule is tested in
  Node (`capture-parity.test.ts`) and the recorded older Shimmer3 trace's own accelerometer (offset
  2040, sensitivity 82) is correctly not flagged.
- **Platform advice in a real iOS or Android browser:** the rule is a Node test of the user agents;
  the page only shows its result.
- **A Shimmer3's SR number, a dock's, and every real write:** recorded only.
- **Cancel before the link has opened** (the Bluetooth chooser, a BLE retry): no session exists to
  cancel, and the recorded sensor opens at once.
- **Apply stopped part-way:** the recorded sensor never refuses a write.

## Merged with the automatic reconnect (C ABI 26)

The parity changes and the reconnect branch merged on `main` at `cc3a17c`, 2026-11-26. Recorded
sensor and Node only, no hardware: typecheck clean; 506 tests passed; 348 of 348 traces and 9 of 9
Verisense vector files replayed identically; the recorded-sensor check (`verify.mjs`, headless
Chrome, `?mock=1&reconnectMs=50`) 37 of 37, three of them the reconnect's. Two checks changed with
the merge: the module update now ends with the page connecting again by itself, and Disconnect
reads Cancel during a reconnect as well as while connecting.

## After the merge: the remaining gaps, one commit each (branch `DEV-1542_capture_parity`)

Recorded sensor and Node only, no hardware, no Bluetooth, no USB. Each entry says what ran.

- **SD download dropped by the unit:** `npm test` 508 of 508 (one test added, in `capture-parity.test.ts`); `verify.mjs` 39 of 39 (one check added: the library's line once, one line naming the file and the cause, Resume usable after the automatic reconnect and asking from the bytes held). **Unverified:** a resumed download running to the end after a drop: the recorded sensor answers a read from the start of a file only, so the library discards its misplaced window. Resume's end needs a unit.
- **SD refusal wording:** `npm test` 510 of 510 (two tests added); `verify.mjs` 39 of 39, with the refusal checked in the page for a Shimmer3's and two old Shimmer3R firmwares' identities, fed by a test hook (the recorded sensor is a Shimmer3R). A real Shimmer3 and a real old firmware: not run.
- **Connection strip and the module's version on connect:** page-only changes, so no Node test; `verify.mjs` 39 of 39, with checks added to the connect step (the module read with no button, the strip mirroring the pill, name and battery) and the reconnect step (the strip's reconnect note, then its activity). Whether the strip slides in is a layout effect (an IntersectionObserver) not asserted in headless Chrome; not looked at by eye.
- **Raw byte log (link tap):** `npm test` 516 of 516 (six tests added in `linkTap.test.ts`, one of them a session over the recorded Shimmer3R, tapped and untapped); `verify.mjs` 40 of 40 (one group added: off at first, TX and RX hex after the tick, the TX / RX filter, streaming frames counted then listed, off again). Over a real BLE or serial link: not run.
- **Configuration image:** `npm test` 520 of 520 (four tests added in `capture-parity.test.ts`: the hex rows, the file name and length, the read-back verdict with the MAC and flag excluded, and the recorded Shimmer3R's edit written and read back); `verify.mjs` 41 of 41 (one group added: the hex view, the verified banner after a write, changed bytes marked, Save .bin's name and bytes, a wrong-length file refused, Load .bin, Revert). A read-back **mismatch** is tested in Node only: the recorded sensor stores what it is given. On a real unit the rewritten bytes (MAC, flag) have not been seen: not run.
- **Calibration file (JSON, not the raw `.bin`):** `npm test` 521 of 521 (one test added: the file written, read back whole, each refusal, and the recorded Shimmer3R's 15 calibrations through it); `verify.mjs` 42 of 42 (one group added: Save's name and 15 entries, Load putting a changed value on the card with nothing written, a bad file refused, Write asking for loaded values and a no writing nothing, a write of the card's own values asking nothing, Revert). The raw `.bin` is not done: no library call. A write of a loaded calibration to a real unit: not run.
- **High-g and second-magnetometer panels:** `npm test` 523 of 523 (two tests added, `plot.test.mjs`, now in the `test` script); `verify.mjs` not rerun for this change alone (the recorded sensor has neither channel). Never drawn: no unit with the board.
- **Stream clock line:** recorded sensor / Node only, no hardware. `npm test` 525 of 525 (two tests added); `verify.mjs` 42 of 42 (a check in the stream step: the line, saying no clock had been read). With a clock read first: Node only.
- **Configuration form (grouped grid, banners, ExG picker, rates):** recorded sensor / Node only, no hardware. `npm test` 528 of 528 (three tests: the groups, the picker's logic, the rate helper); `verify.mjs` 43 of 43 with the picker (a group; the edit taken as an SR47 board's through a test hook, nothing written) and the grid's checks, and the rates check after it. Not run: a real ExG board, and the rule banners with a conflict (the recorded board has none to trigger).
- **CSV layout as shimmer-capture-web, and `Timestamp_Unix_CAL`:** recorded sensor / Node only, no hardware, COM port or Bluetooth. `npm test` 534 of 534 (six tests added in `capture-parity.test.ts`: a gyroscope-only stream's header and units rows equal to a real shimmer-capture-web recording's, the recorded Shimmer3R's and Shimmer3's, the platform's ADC names with GSR, pressure and ExG, the setting, and `Timestamp_Unix_CAL` for a Shimmer3R from the real recording's first rows and a Shimmer3's); `verify.mjs` 43 of 43 (the recording check now reads the default layout, then the library's layout from the card with its choice remembered; the held file after a reconnect checked for the header; the stream clock line now says the clock was read). Not run: a real recording in a multi-sensor layout (GSR, ADCs, pressure, ExG): those names and the order of the raw columns are from the SDK's source, not diffed.
