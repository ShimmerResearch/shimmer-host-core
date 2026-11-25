# HIL, web: link.reconnect_loop, smoke.quick, web.battery_status, web.connect, web.data_rate, web.reconnect, web.stop, web.stream

- **When:** 2026-11-24
- **Commit:** `1bd574db81129859a9c321d59d82a738cd045601`, with uncommitted changes in the working tree: not reproducible from this commit
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 25); Chrome/158.0.8127.38; Node 24.16.0, Chrome 158 headless, TypeScript 5.9
- **Units:** Shimmer3R-5A9A: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, 1024 Hz, packet size 15; S3BLE-813F: Shimmer3 GSR+ (SR48-4-0), LogAndStream v1.01.009, 128 Hz, packet size 13

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: cycle 1: 5190 samples, 0 missing (0.00 %), 1024.000 Hz measured against 1024.000, longest silence 118 ms, accel 9.91 m/s^2; cycle 2: 5053 samples, 0 missing (0.00 %), 1024.000 Hz measured against 1024.000, longest silence 120 ms, accel 9.91 m/s^2; cycle 3: 5042 samples, 0 missing (0.00 %), 1024.000 Hz measured against 1024.000, longest silence 119 ms, accel 9.91 m/s^2; cycle 4: 5189 samples, 0 missing (0.00 %), 1024.000 Hz measured against 1024.000, longest silence 119 ms, accel 9.91 m/s^2; cycle 5: 5094 samples, 0 missing (0.00 %), 1024.000 Hz measured against 1024.000, longest silence 175 ms, accel 9.91 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, 1024 Hz, packet size 15; battery 4.13 V; stream 1: 5105 samples, 0 missing (0.00 %), 1024.000 Hz measured against 1024.000, longest silence 115 ms, accel 9.90 m/s^2; stream 2: 4935 samples, 0 missing (0.00 %), 1024.000 Hz measured against 1024.000, longest silence 228 ms, accel 9.91 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: 4.14 V, 97.7 %, unknown; status: SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: Shimmer3R-5A9A-BLE chosen 350 ms after the click, READY in 3.9 s: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, 1024 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: 152554 bytes in 5001 ms, 29.79 KiB/s: 30510 packets, 0 missing, 0 bytes dropped; steady 29.85 KiB/s from 1 s in; Chrome delivered 154783 bytes in 311 notifications (largest 512); a stream at 1024 Hz of 17-byte packets needs 17.0 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: disconnected, rested 8 s, and READY again in 4.2 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: READY 273 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3R-5A9A ble: 10146 samples, 1008.7 Hz over 10 s (configured 1024 Hz), 100.0 % received, 0 discarded; STREAMING 283 ms after Start. Chrome delivered 173553 bytes in 772 notifications (largest 512), 10146 samples of 17 bytes, residual 1071: 1071 bytes reached the page but did not become samples; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 9 times, longest 123 ms (126 samples' worth) |
| `link.reconnect_loop` (web, BLE) | failed, 1 run(s): S3BLE-813F ble: cycle 1: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 2: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 3: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 4: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 5: accel at rest is 7.56 m/s^2, more than 1 from 9.81 \| cycle 1: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 180 ms, accel 7.56 m/s^2; cycle 2: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 180 ms, accel 7.56 m/s^2; cycle 3: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 181 ms, accel 7.56 m/s^2; cycle 4: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 180 ms, accel 7.56 m/s^2; cycle 5: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 179 ms, accel 7.56 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): S3BLE-813F ble: Shimmer3 GSR+ (SR48-4-0), LogAndStream v1.01.009, 128 Hz, packet size 13; battery 3.66 V; stream 1: 630 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 182 ms, accel 7.56 m/s^2; stream 2: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 352 ms, accel 7.57 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): S3BLE-813F ble: 3.66 V, 14.1 %, unknown; status: SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): S3BLE-813F ble: S3BLE-813F chosen 140 ms after the click, READY in 2.9 s: Shimmer3 GSR+ (SR48-4-0), LogAndStream v1.01.009, 128 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): S3BLE-813F ble: 24961 bytes in 5001 ms, 4.87 KiB/s: 4992 packets, 0 missing, 0 bytes dropped; steady 4.87 KiB/s from 1 s in; Chrome delivered 26442 bytes in 169 notifications (largest 157); a stream at 128 Hz of 15-byte packets needs 1.9 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): S3BLE-813F ble: disconnected, rested 8 s, and READY again in 3.2 s |
| `web.stop` (web, BLE) | passed, 1 run(s): S3BLE-813F ble: READY 260 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): S3BLE-813F ble: 1290 samples, 127.8 Hz over 10 s (configured 128 Hz), 100.0 % received, 0 discarded; STREAMING 299 ms after Start. Chrome delivered 19200 bytes in 128 notifications (largest 157), 1280 samples of 15 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 16 times, longest 177 ms (23 samples' worth) |

**Not run:** Bluetooth Classic through the browser: the Web Serial port is picked by hand in a bench Chrome; USB and the base over Web Serial: the port is picked by hand

## Findings

- `link.reconnect_loop` (web): S3BLE-813F ble: cycle 1: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 2: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 3: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 4: accel at rest is 7.56 m/s^2, more than 1 from 9.81; cycle 5: accel at rest is 7.56 m/s^2, more than 1 from 9.81 \| cycle 1: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 180 ms, accel 7.56 m/s^2; cycle 2: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 180 ms, accel 7.56 m/s^2; cycle 3: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 181 ms, accel 7.56 m/s^2; cycle 4: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 180 ms, accel 7.56 m/s^2; cycle 5: 640 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 179 ms, accel 7.56 m/s^2

## What this sitting found, in order

- **The page did not build at 1bd574d.** `bindings/typescript/src/core.ts` declares `boardValues` twice (`TS2323`, `TS2393`): #124's branch carried #119's commits, #119 was squash-merged first, and the merge kept both copies. `npm run build`, and so `npm run hil:capture`, stopped there. The runs in this file used the checkout with that one duplicate removed (the working tree is why this file says "with uncommitted changes"). With it removed, `npm run typecheck` is clean and `npm test` passes, 470 of 470. The fix is not yet in a commit.
- **Shimmer3R-5A9A over Web Bluetooth:** 8 of 8 passed.
- **Shimmer3-813F over Web Bluetooth:** 7 of 8. `link.reconnect_loop` failed on the accel at rest, 7.56 m/s^2 against 9.81 (tolerance 1), the unit's stale calibration as in the Python record. Its own stream, stop, data rate and reconnect items passed.
- The library's WebAssembly build (`cargo build --release --target wasm32-unknown-unknown`) did not exist on this machine and was built first, as the TypeScript tests and the page need it.

## Rerun on 813F, 2026-11-25, after a reset in Consensys

`hil/out/20261125-022805-web`: 7 of 8 again. `link.reconnect_loop` fails on accel at rest, now 11.54 to 11.55 m/s^2 (more than 1 from 9.81), where it was 7.56 before the reset. `smoke.quick` passes (its accel check is looser) with 11.56. The other six pass. The unit's stored calibration is unchanged (offset 2253, sensitivity 92), so the reading moves with the unit's orientation; the reset did not fix it.

## Rerun on 813F, 2026-11-25, after the unit was recalibrated in Consensys

`hil/out/20261125-023655-web`: 8 of 8 on 813F. `link.reconnect_loop` passes with the accel at rest at 9.23 m/s^2 in every cycle (was 7.56, then 11.55 with the stale calibration). The unit now streams at 51.2 Hz, left so by Consensys, and the checks follow the unit's rate. This closes the 813F finding above.
