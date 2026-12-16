# HIL, web, the release gate at `web-v0.1.0`: Shimmer3-BE69 over BLE in Chrome on a Mac

- **When:** 2026-12-16
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c` (the tag `web-v0.1.0`), the checkout clean
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome 159.0.8154.59, started from Terminal.app; Node v26.13.0; Rust 1.99.0
- **Units:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015 (the latest Shimmer3 release), 51.2 Hz, packet size 23, MAC D8478F04BE69; in its dock, charging

| What | Result |
|---|---|
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: cycle 1: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; cycle 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 151 ms, accel 9.88 m/s^2; cycle 3: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 151 ms, accel 9.88 m/s^2; cycle 4: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 150 ms, accel 9.88 m/s^2; cycle 5: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.88 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; battery 3.77 V; stream 1: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 148 ms, accel 9.88 m/s^2; stream 2: 252 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 149 ms, accel 9.88 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 3.77 V, 45 %, charging; status: docked, SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: Shimmer3-BE69 chosen 1586 ms after the click, READY in 4.3 s: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 23154 bytes in 5001 ms, 4.52 KiB/s: 4630 packets, 0 missing, 0 bytes dropped; steady 4.41 KiB/s from 1 s in; Chrome delivered 24792 bytes in 159 notifications (largest 157); a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: disconnected, rested 8 s, and READY again in 3.1 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: READY 274 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3-BE69 ble: 504 samples, 50.4 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 260 ms after Start. Chrome delivered 12600 bytes in 84 notifications (largest 150), 504 samples of 25 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |

```
git checkout web-v0.1.0 && cargo build --release --target wasm32-unknown-unknown
cd bindings/typescript && npm ci && npm run hil:capture -- --unit Shimmer3-BE69   # from Terminal.app
```

**Not run:**
- **USB at the tag on the Mac:** it passed on a Shimmer3R at `main` on 2026-12-15, not at the tag.
- **Bluetooth Classic on the Mac:** the ports open but don't connect; Classic is gated on Windows.
- **The gate's status:** `hostcore-hil (web)` was not posted on the commit for this run.

## Findings

Nothing failed.

## What it means for the gate

`docs/RELEASING.md`'s gate counts an item once it has passed at the release commit, over each link,
on each unit it covers.

- **macOS over BLE, at `web-v0.1.0`:** every item of the quick group has now passed on a Shimmer3R
  (Shimmer3R-EB67, v1.01.031, 8 of 8 on 2026-12-14,
  [2026-12-14-macmini-m4-hil-web.md](2026-12-14-macmini-m4-hil-web.md)) and here on a Shimmer3.
- **macOS over USB:** not at the tag yet.
- **Windows:** BLE, Classic and USB passed at the tag on 2026-12-10.
