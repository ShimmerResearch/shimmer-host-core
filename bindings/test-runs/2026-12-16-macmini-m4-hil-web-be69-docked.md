# HIL, web: Shimmer3-BE69 over BLE in Chrome, docked, from a Mac

- **When:** 2026-12-16
- **Commit:** `87d5ddc2176a69cb70f5c44c17dd4950157a7d8f`
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 43); Chrome 159.0.8154.59, started from Terminal.app; Rust 1.99.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23, MAC D8478F04BE69; in its dock, charging

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: cycle 1: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; cycle 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; cycle 3: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; cycle 4: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; cycle 5: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 158 ms, accel 9.88 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.76 V; stream 1: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.88 m/s^2; stream 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.88 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 3.76 V, 41 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: Shimmer3-BE69 chosen 1880 ms after the click, READY in 4.6 s: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 22683 bytes in 5001 ms, 4.43 KiB/s: 4536 packets, 0 missing, 0 bytes dropped; steady 4.45 KiB/s from 1 s in; Chrome delivered 24478 bytes in 157 notifications (largest 157); a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: disconnected, rested 8 s, and READY again in 2.9 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: READY 258 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 510 samples, 51.0 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 259 ms after Start. Chrome delivered 12750 bytes in 85 notifications (largest 152), 510 samples of 25 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

```
cd bindings/typescript && npm run hil:capture -- --unit Shimmer3-BE69   # from Terminal.app
```

**Not run:** a Shimmer3R, and USB: this sitting was for BE69 over BLE.

## Findings

Nothing failed.

## Notes

- **Why:** on 2026-12-15 the same unit, docked, failed `smoke.quick`, `link.reconnect_loop` and
  `web.stream` twice at `8085a8d`, losing 40 to 60 % of its samples, and passed 8 of 8 off the dock
  ([2026-12-15-macmini-m4-hil-web.md](2026-12-15-macmini-m4-hil-web.md),
  [2026-12-15-macmini-m4-hil-web-be69-undocked.md](2026-12-15-macmini-m4-hil-web-be69-undocked.md)).
- **Today, docked, it passed 8 of 8 with 0 missing.** The Mac, the browser, the firmware and the
  dock were the same; the code had moved to `87d5ddc`, whose changes since (the recorded sensor, NeuroLynQ, the Web Serial
  runner) do not touch a Shimmer3's BLE stream.
- **What differed is the charger:** on 2026-12-15 the docked unit read "charger suspended"; today it
  read charging (3.76 V, 41 %). Python, Swift and Flutter also lost nothing on it docked this
  morning ([2026-12-16-macmini-m4-hil-shimmer3-be69-ble.md](2026-12-16-macmini-m4-hil-shimmer3-be69-ble.md)).
  So the loss followed the docked unit's charger state, not the dock alone or the web page. One
  failing state against one passing one; the firmware's behaviour with the charger suspended is
  not read from its source here.
