# The web page over Web Serial on a docked Shimmer3R and a docked Shimmer3: connect, reads and greyed-out controls pass

- **When:** 2026-11-25
- **Commit:** `1bd574d`, with `bindings/typescript/src/core.ts` carrying the one-line fix for the duplicated `boardValues` (see the web run of 2026-11-24), not yet committed: not reproducible from this commit alone
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200; Chrome 158 headed, Web Serial, over the dock's FTDI ports
- **Toolchains:** Rust 1.99.0 (MSVC), the core built for `wasm32-unknown-unknown`; Node 24.16.0; TypeScript 5.9
- **Command:** `npm run hil:serial -- --transport usb` in `bindings/typescript`, after one `--allow` run to pick the port by hand
- **Units:** Shimmer3R 5A9A (SR47-8-1, LogAndStream v1.01.027, 1024 Hz) and Shimmer3 813F (SR48-4-0, LogAndStream v1.01.009, 128 Hz)

| Item | 5A9A | 813F |
|---|---|---|
| `usb.connect` | pass, READY in 0.2 s | pass, READY in 0.2 s |
| `usb.reads` | pass: battery 4.06 V, 91.1 %; clock +0.112 s from the computer (round trip 7 ms); configuration read | pass: battery 3.59 V, 0.0 %, charging; configuration read; clock see below |
| `usb.greyed_out` | pass, 22 of 22 controls | pass, 22 of 22 controls |
| `usb.config_write` | not run: opt-in, writes to the unit | not run: same |

Reports: `hil/out/20261125-015501-web-serial` (5A9A) and `hil/out/20261125-015815-web-serial` (813F). The first run, `20261125-015309-web-serial`, failed on COM15 and is not a result for the unit.

## What this sitting found, in order

- **The dock offers two ports and only one answers.** With 5A9A docked, the port picked first (COM15) opened but gave no reply to `READ MAIN_PROCESSOR MAC` within 500 ms, twice (the run above and the same message in the page's toast). The other port (COM16) connected at once. Same unit, same dock, so the unit is fine and COM15 is not the dock protocol's port. The Shimmer3 813F on COM16 passed the same way. Not looked up in the dock driver.
- **813F's clock reads 01/01/1970**, 20,782 days behind the computer. The unit's real-time clock has lost its time: the battery read 0.0 %, charging. The page reports it and carries on; the check passes because it only needs the read to work. The clock is a unit state, as the stale calibration was, and is not a library defect. Setting the clock writes to the unit and was not done.
- **The `--allow` message says "Allowed [object Object] ports"**: a cosmetic string bug in `examples/capture/hil-serial.mjs`. The real result is the "picks [n] saved" part. Not fixed here.

## Not run

| What | Why |
|---|---|
| `usb.config_write` | opt-in (`--write`); changes the unit |
| Streaming, reconnect, data rate, Classic | the dock protocol cannot stream; covered over BLE and Classic in the web run of 2026-11-24 |
| Bluetooth Classic through the browser | needs the port chosen by hand with `--allow-classic` |

## Recheck of 813F, 2026-11-25, after the recalibration

`hil/out/20261125-030005-web-serial`: 3 of 3 again. The battery is no longer a concern: 3.78 V, 45.1 %, charging (it read 0.0 % before; it had been run flat). The clock still reads 01/01/1970, 07:30, 20,782 days behind the computer, so neither Consensys's reset nor its calibration set it. The unit's own status flag said "clock set" over Bluetooth in the web run, so that flag does not mean the clock holds the right time. Setting the clock is a write to the unit and was not done; the library's checks do not depend on it.

## 813F's clock set over USB, 2026-11-25 (a write, asked for)

With a one-off script (not in the repository) on the Python capture session, over COM16: connect, read the clock, `set_real_time_clock` from this computer's, read it back, disconnect. Only the clock was written.

- Before: the device clock read 186,217 ms, that is about 3 minutes from its own start, 20,782 days behind this computer: its clock counts from 1970 at each power-up and had not been set. That is also why the clock read 07:30 on 1 January 1970 in the runs above.
- After: -0.017 s and -0.018 s from this computer's (round trips 95 ms and 31 ms).
- Whether it holds across a power cycle was not checked. If it reads 1970 again after one, the unit keeps no time while off.

### After a power cycle

Power-cycled and docked again, read only (same one-off script, no set): the clock reads 272,425 ms from its own start, 20,782 days behind this computer. The unit keeps no time while off, so the set above did not survive. Every power-up starts at 1970 until a host sets it; over Bluetooth the handshake does (`clock_read_and_set`), over USB the dock protocol only reads unless Set clock is pressed.
