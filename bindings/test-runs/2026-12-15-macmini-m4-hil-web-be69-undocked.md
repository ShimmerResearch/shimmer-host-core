# HIL, web: link.reconnect_loop, smoke.quick, web.battery_status, web.connect, web.data_rate, web.reconnect, web.stop, web.stream

- **When:** 2026-12-15
- **Commit:** `8085a8dd51b22f85db95c7d3944b2d74696674fb` (`main`), with only this PR's run records committed on top
- **Where:** macmini-m4, Darwin 25.6.0
- **Toolchains:** the library 0.1.0 (ABI 40); Chrome/159.0.8154.59; Node v26.13.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: cycle 1: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.92 m/s^2; cycle 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.92 m/s^2; cycle 3: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 9.92 m/s^2; cycle 4: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.92 m/s^2; cycle 5: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.92 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.70 V; stream 1: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.92 m/s^2; stream 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 154 ms, accel 9.92 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 3.69 V, 23 %; status: SD card in, SD error, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: Shimmer3-BE69 chosen 683 ms after the click, READY in 2.8 s: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 24490 bytes in 5001 ms, 4.78 KiB/s: 4898 packets, 0 missing, 0 bytes dropped; steady 4.64 KiB/s from 1 s in; Chrome delivered 25970 bytes in 166 notifications (largest 157); a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: disconnected, rested 8 s, and READY again in 2.8 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: READY 259 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 504 samples, 50.4 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 258 ms after Start. Chrome delivered 12600 bytes in 84 notifications (largest 150), 504 samples of 25 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

**Not run:** Bluetooth Classic and USB: as in the day's first run

## Findings

Nothing failed.

## What it means

- **The same unit, undocked, passed 8 of 8** at the same code as
  [the day's first run](2026-12-15-macmini-m4-hil-web.md), where it failed `smoke.quick`,
  `link.reconnect_loop` and `web.stream` twice while docked. Nothing else changed: the same Mac,
  Chrome, firmware and configuration (ECG/EMG/Resp at 51.2 Hz).
- **Its SD error was still set** (status: SD card in, SD error, clock set), so the card error was
  not the cause. The unit read 23 % and no longer "charger suspended".
- **Every stream was whole:** 0 missing in every stream and cycle, and Chrome was never silent for
  over 100 ms in `web.stream`, against 38 to 39 times while docked. The longest silence between
  samples was about 150 ms throughout, as on 2026-12-10 from this Mac in the Swift HIL.
- **So the loss came with the dock.** Why a docked Shimmer3 streaming ExG loses samples over BLE
  was not found; `web.data_rate` lost nothing while docked. Docked streaming is outside what the
  HIL is meant to test, and the rig's units should be off the dock for it.
