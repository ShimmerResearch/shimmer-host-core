# HIL, Python and the web page over BLE at C ABI 44, on Shimmer3-BE92 and Shimmer3R-EB67, from a Mac

- **When:** 2026-12-17
- **Commit:** `56a4e1d73579b53b14bfb130021e892983f158ec`
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.13.14 and bleak 3.1.0, run from Terminal.app; Chrome 159.0.8154.59, headless, started from Terminal.app; Node v26.13.0; Rust 1.99.0
- **Units:**
  - Shimmer3-BE92: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9, MAC D8478F04BE92; advertises as S3BLE-BE92; off its dock (the status read no dock), battery 3.97 V, 81 %. The rig names it `s3-be92`
  - Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23, MAC E7E04EC1EB67; USB not plugged in, battery 4.08 V, 90 %. The rig names it `s3r-eb67`; the web page picks it as Shimmer3R-EB67

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be92 ble: 33130 bytes in 5001 ms, 6.47 KiB/s: 6626 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | failed, 2 run(s): s3-be92 ble: the unit stopped answering after this run (on every link, for 180 s; it needs a power cycle); s3-be92 ble: s3-be92 stopped answering on every link after link.reconnect_loop over ble, and had not answered again 180 s later; it needs a power cycle |
| `link.start_on_connected` (python, BLE) | not covered, 1 run(s): s3-be92 ble: s3-be92 stopped answering on every link after link.reconnect_loop over ble, and had not answered again 180 s later; it needs a power cycle |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3-be92 ble: s3-be92 stopped answering on every link after link.reconnect_loop over ble, and had not answered again 180 s later; it needs a power cycle |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3-be92 ble: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.97 V; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.97 V; stream 1: 634 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 149 ms; stop returned READY; Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.00.012, 128 Hz, packet size 9; battery 3.97 V; stream 2: 631 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 150 ms; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3-be92 ble: 1280 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 149 ms; battery 3.97 V, 81 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3-be92 ble: 3 rounds of battery and status asked together; 2570 samples, 0 missing (0.00 %), 128.000 Hz measured against 128.000, longest silence 149 ms |
| `stream.rest` (python, BLE) | not covered, 1 run(s): s3-be92 ble: s3-be92 stopped answering on every link after link.reconnect_loop over ble, and had not answered again 180 s later; it needs a power cycle |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 153257 bytes in 5002 ms, 29.92 KiB/s: 30651 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: started on READY (31 channels, 51.2 Hz known); first sample 2699 ms after; 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 33 ms, accel 9.61 m/s^2 |
| `sd.abort` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: data/DefaultTrial_1796802653/Shimmer_EB67-000/000, 821806 bytes; 6 aborts: the closing frame first in 4, an ACK first in 2 |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.08 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.08 V; stream 1: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 32 ms, accel 9.61 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.08 V; stream 2: 248 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 49 ms, accel 9.61 m/s^2; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 32 ms, accel 9.61 m/s^2; battery 4.05 V, 90 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 3 rounds of battery and status asked together; 1018 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 45 ms, accel 9.61 m/s^2 |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3r-eb67 ble: 1016 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 32 ms, accel 9.61 m/s^2 |
| `link.reconnect_loop` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: cycle 1: 254 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 41 ms, accel 9.61 m/s^2; cycle 2: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 45 ms, accel 9.61 m/s^2; cycle 3: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 42 ms, accel 9.61 m/s^2; cycle 4: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 54 ms, accel 9.61 m/s^2; cycle 5: 254 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 44 ms, accel 9.61 m/s^2 |
| `smoke.quick` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 4.05 V; stream 1: 253 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 46 ms, accel 9.61 m/s^2; stream 2: 255 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 43 ms, accel 9.61 m/s^2 |
| `web.battery_status` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 4.06 V, 91 %; status: SD card in, clock set |
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: Shimmer3R-EB67-BLE chosen 363 ms after the click, READY in 6.0 s: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz |
| `web.data_rate` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 146578 bytes in 5000 ms, 28.63 KiB/s: 29315 packets, 0 missing, 0 bytes dropped; steady 28.72 KiB/s from 1 s in; Chrome delivered 148881 bytes in 306 notifications (largest 512); a stream at 51.2 Hz of 25-byte packets needs 1.3 KiB/s |
| `web.reconnect` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: disconnected, rested 8 s, and READY again in 5.7 s |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: READY 258 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3R-EB67 ble: 509 samples, 50.9 Hz over 10 s (configured 51.2 Hz), 100.0 % received, 0 discarded; STREAMING 261 ms after Start. Chrome delivered 12725 bytes in 992 notifications (largest 121), 509 samples of 25 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 0 times, longest 0 ms (0 samples' worth) |


```
python -m pytest hil --rig <rig naming s3-be92 and s3r-eb67, ble> --unit s3-be92 --transport ble -v   # from Terminal.app
python -m pytest hil --rig <the same> --unit s3r-eb67 --transport ble -v
cargo build --release --target wasm32-unknown-unknown
cd bindings/typescript && node examples/capture/hil.mjs --unit Shimmer3R-EB67   # after npm run build; from Terminal.app
```

**Not run:**

- **Shimmer3-BE92 after `link.reconnect_loop` (Python):** `link.start_on_connected`, `sd.abort` and
  `stream.rest` were not covered, as the table says. The web page was not run on it either: it was
  still not advertising after the Python run, and it was not power cycled this sitting.
- **React Native on Shimmer3R-EB67:** the example app built (`xcodebuild`, Release, My Mac,
  Designed for iPad). Opened outside Xcode, macOS held it at its check of a newly installed app,
  which needs a person at the Mac, and the screen was locked. The app was stopped and removed. So
  React Native's macOS BLE cell stays at C ABI 43.

## Findings

- **Shimmer3-BE92 (LogAndStream v1.00.012) stopped advertising over BLE during
  `link.reconnect_loop`.** Cycles 1 to 3 each connected, streamed 5 s with 0 missing samples at
  128 Hz, and closed. From the 4th connect on, macOS no longer found the unit (bleak:
  `BleakDeviceNotFoundError`). The runner probed for 180 s, and a scan about 10 minutes later still
  did not hear it. Shimmer3R-EB67 passed the same item right after, 5 cycles of 5, on the same
  Mac. Not explained, and not checked in the firmware.
  - **This unit's firmware is older than any Shimmer3 the matrix has run over BLE from a Mac:**
    v1.00.012, where Shimmer3-BE69 (v1.01.015) has passed `link.reconnect_loop` here for Python,
    Swift, Flutter and the web page. `docs/FIRMWARE_SUPPORT.md` supports every Shimmer3 release over
    Bluetooth.
  - Its other four items passed with 0 missing, so the library and the link work with this
    firmware until the unit goes quiet.

## Notes

- **The first BLE runs of Python and the web page on a Mac since the product-family restructure
  (C ABI 44).** Swift and Flutter had run over BLE at C ABI 44 on 2026-12-16; Python's and the web
  page's macOS BLE cells were at C ABI 43.
- **The run file record.py wrote** listed EB67 under "no handshake finished" in its units line,
  though EB67's `smoke.quick` names it; the units above were taken from the reports' notes.
- **EB67's SD card:** `sd.abort` left `data/DefaultTrial_1796802653/Shimmer_EB67-000/000`
  (821,806 bytes) on the card, as the item does.
