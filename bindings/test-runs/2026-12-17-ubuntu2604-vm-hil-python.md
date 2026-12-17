# HIL, python: classic.idle_start, link.data_rate, link.reconnect_loop, link.start_on_connected, sd.abort, smoke.quick, stream.in_stream, stream.in_stream_overlap, stream.rest

- **When:** 2026-12-17
- **Commit:** `693182afc0aaa34a83880b3dfb465643b6e2e8e2`
- **Where:** ubuntu2604-vm, Linux-7.0.0-48-generic-x86_64-with-glibc2.43
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.14.4, pytest 9.2.0, bleak 3.1.0, dbus-fast 5.2.0, pyserial 3.5; BlueZ 5.85; Rust 1.99.0
- **Units:** s3r-9a3f: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; s3-be69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 295263 bytes in 5002 ms, 57.65 KiB/s: 59052 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: started on READY (31 channels, 51.2 Hz known); first sample 258 ms after; 502 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 100 ms, accel 9.72 m/s^2 |
| `sd.abort` (python, BLE) | not covered, 1 run(s): s3r-9a3f ble: no file of 65536 to 1048576 bytes in a session under data/ |
| `smoke.quick` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.89 V; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.89 V; stream 1: 247 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 34 ms, accel 9.71 m/s^2; stop returned READY; Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; battery 3.89 V; stream 2: 246 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 37 ms, accel 9.71 m/s^2; stop returned READY |
| `stream.in_stream` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 504 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 85 ms, accel 9.70 m/s^2; battery 3.88 V, 69 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 3 rounds of battery and status asked together; 1020 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 55 ms, accel 9.71 m/s^2 |
| `stream.rest` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 1014 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 43 ms, accel 9.71 m/s^2 |
| `classic.idle_start` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: START_STREAMING after 40 s idle took 75 ms |
| `link.data_rate` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 866791 bytes in 5001 ms, 169.26 KiB/s: 173358 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: started on READY (31 channels, 51.2 Hz known); first sample 302 ms after; 503 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 66 ms, accel 9.71 m/s^2 |
| `sd.abort` (python, Bluetooth Classic) | not covered, 1 run(s): s3r-9a3f classic: no file of 65536 to 1048576 bytes in a session under data/ |
| `stream.in_stream` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 507 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 101 ms, accel 9.70 m/s^2; battery 3.88 V, 69 %; status: sensing, RTC set, streaming, SD card present, USB not plugged in |
| `stream.in_stream_overlap` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 3 rounds of battery and status asked together; 1025 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 101 ms, accel 9.71 m/s^2 |
| `stream.rest` (python, Bluetooth Classic) | passed, 1 run(s): s3r-9a3f classic: 1015 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 101 ms, accel 9.71 m/s^2 |
| `classic.idle_start` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: START_STREAMING after 40 s idle took 94 ms |
| `link.data_rate` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 338521 bytes in 5001 ms, 66.10 KiB/s: 67704 packets, 0 missing, 0 bytes dropped |
| `link.reconnect_loop` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: started on READY (31 channels, 51.2 Hz known); first sample 252 ms after; 505 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 112 ms, accel 9.89 m/s^2 |
| `sd.abort` (python, Bluetooth Classic) | not covered, 1 run(s): s3-be69 classic: the card cannot be read: SD listing of data: not sent; a Shimmer3 has no SD file transfer: its firmware ignores the commands. The item needs a Shimmer3R, undocked, neither logging nor sensing |
| `stream.in_stream` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 506 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 58 ms, accel 9.94 m/s^2; battery 3.84 V, 61 %; status: sensing, RTC set, streaming, SD card present |
| `stream.in_stream_overlap` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 3 rounds of battery and status asked together; 1022 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 68 ms, accel 9.94 m/s^2 |
| `stream.rest` (python, Bluetooth Classic) | passed, 1 run(s): s3-be69 classic: 1018 samples, 0 missing (0.00 %), 51.200 Hz measured against 51.200, longest silence 59 ms, accel 9.94 m/s^2 |

**Not run:** not covered: `sd.abort` (python), `sd.abort` (python), `sd.abort` (python) (the reasons are in the table); A Shimmer3 over BLE: it does not connect from Linux (the 2026-12-15 run)

## Findings

The Python HIL's quick group again on Linux, on today's `main`, after
[the run at `python-v0.1.0`](2026-12-15-ubuntu2604-vm-hil-python.md). The same VirtualBox VM
(Ubuntu Server 26.04, 1 virtual CPU) and USB Bluetooth adapter; a fresh clone of the public
repository, built in the VM. The runner is unchanged: `classic_port` in the rig names each port.

- **Nothing failed: 7 of 7 covered on each of the three unit and link pairs.** Shimmer3R-9A3F over
  BLE and over Bluetooth Classic, Shimmer3-BE69 over Bluetooth Classic.
- **`sd.abort` was not covered.** 9A3F's card holds no file of the size the item needs, and a
  Shimmer3 has no SD file transfer.
- **A Shimmer3 over BLE was not tried again.** It did not connect from Linux on 2026-12-15, and
  nothing in the library has changed for it.
- **Pairing.** Each unit was found with `bluetoothctl scan bredr` and paired with `pair`, with no
  PIN asked. `sdptool browse` gave the serial port's channel: 2 on the Shimmer3R (`SPP SERVER`), 6
  on the Shimmer3 (`SerialPort`). `sudo rfcomm bind <n> <address> <channel>` made each port.
- **A port bound without the channel carries nothing.** `rfcomm bind` then takes channel 1. On
  BE69 that port opened, and `link.start_on_connected` through it failed: the unit answered
  nothing for 180 s. The same item on the port bound to channel 6 passed straight after.
  `bindings/python/README.md` and `hil/README.md` gave the command without the channel.
- **The steps a new user would take were followed in a new venv:** `pip install -e ".[capture]"`,
  then `python examples/capture --check recorded` passed. `python examples/stream_ble.py
  Shimmer3R-9A3F 10` streamed 10 s with 0 samples missing in 3 of 4 tries; the first try lost the
  link straight after connecting, before the handshake. `python examples/capture --self-test`
  with `QT_QPA_PLATFORM=offscreen` passed once `libegl1`, `libgl1`, `libxkbcommon0`,
  `libfontconfig1` and `libdbus-1-3` were installed; a server install has none of them, and the
  window's import failed without `libEGL.so.1`.
- **The VM did not freeze** in these runs, as it had on 2026-12-15.
- **Nothing was written to a unit.**
