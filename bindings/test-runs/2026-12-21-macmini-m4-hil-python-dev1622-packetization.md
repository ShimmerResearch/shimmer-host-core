# HIL, Python over BLE with the first-stream wait off, on a Shimmer3R test build (DEV-1622), from a Mac

- **When:** 2026-12-21
- **Commit:** `12e528ae` (main), the HIL run with a local pytest plugin that set `BleLink.first_stream_quiet = False` and logged each notification's size; nothing committed changed
- **Where:** a Mac mini (Apple M4), macOS 26.6.2; the connection interval was 30 ms (macOS's choice, from bluetoothd's log)
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.13.14 and bleak 3.1.0, run from Terminal.app; Rust 1.99.0
- **Units:** Shimmer3R-B26C: Shimmer3R PROTO3 Deluxe (SR38-4-0), LogAndStream v1.01.032 **with the 128-byte CYSPP packetization of shimmer3r-firmware#358, a test build, not a release**, IF820 v1.4.16.16, 256 Hz, packet size 9, MAC D726AE4CB26C. On USB for the first sitting, undocked and off USB for the second

| What | Result |
|---|---|
| `smoke.quick` (python, BLE) | passed: 2 streams at 256 Hz, 0 missing |
| `link.reconnect_loop` (python, BLE) | passed: 5 cycles connected, streamed 5 s and closed |
| `link.start_on_connected` (python, BLE) | passed: 2527 samples, 0 missing, 256.000 Hz |
| `stream.in_stream` (python, BLE) | passed: 2542 samples, 0 missing |
| `stream.in_stream_overlap` (python, BLE) | passed: 5107 samples, 0 missing |
| `stream.rest` (python, BLE) | passed: 5092 samples, 0 missing |
| `link.data_rate` (python, BLE) | **failed, 4 runs of 4:** the device did not stop the data-rate test within 2000 ms |
| `sd.abort` (python, BLE) | not covered on USB (the card unavailable); off USB, **failed, 1 run of 1:** after the first abort, no status reply within 6 s and no ACK to SD_FILE_READ within 5000 ms |

```
python -m pytest hil -p <plugin: first-stream wait off, notification sizes> --rig <rig naming s3r-b26c, ble> --unit s3r-b26c --transport ble -v   # from Terminal.app
python -m pytest hil <the same> -k sd_abort                  # B26C off USB
python -m pytest hil <the same> -k data_rate                 # three times
```

**Not run:** a released-firmware control on this Mac the same day (no such Shimmer3R in range); the
other items of a full sitting (`config.*`, logging) were not selected.

## Findings

- **macOS read the unit's GAP name about 1.2 to 1.8 s after each connection's last handshake
  write**, so with the wait off it landed in every stream, data-rate test and SD window
  (bluetoothd's log: "Reading GAP name characteristic value").
- **256 Hz streams: answered every time.** In all 11 stream connections the read landed about
  1.5 s into the stream, and every command after it was answered. The test build sends a median
  132 bytes per notification (the released firmware 11).
- **A saturated link: not answered.** In all 4 data-rate tests (512-byte notifications) and the
  SD download, nothing written after the read was answered, as on the released firmware
  (DEV-1622). The test build doesn't cover a saturated link; the module's own fix would.

## Notes

- **Not a binding result:** the wait was off on purpose, to test the firmware. No matrix cell
  claims this run.
- **The firmware side** is DEV-1622 and shimmer3r-firmware#358, where these results are also posted.
