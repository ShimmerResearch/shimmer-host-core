# Shimmer3 (813F) over BLE in the Capture page, and the same run on the web baseline (DEV-1542): one clean pass, then unit-side connect failures that the baseline shows too

- **When:** 2026-11-27
- **Commits:** `b487b29` (capture-parity branch, C ABI 26) for the new page; `48efe1d`'s checkout
  (`web-baseline-2026-11-25`) as the control
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, Chrome 158 (headless, own profile)
- **Unit:** Shimmer3 GSR+ (SR48-4-0), LogAndStream v1.01.009, Bluetooth module RN4678 V1.23, unit 813F.
  It advertises `S3BLE-813F` or `Shimmer3-813F` at different times. No configuration was written.

## Results
- `hil:capture` on `b487b29`, undocked: one run 8 of 8 (connect, battery, 10 s stream at 50.3 Hz with
  0 missing, stop, data rate, reconnect). Another run failed `web.stream` at 49.8 Hz against 51.2 Hz
  with 0 samples lost (the 10 s window ended 5 samples short); a repeat passed at 50.3 Hz.
- Later runs, undocked and then docked after a power cycle, failed at connect or in the 5-cycle
  reconnect loop (`GATT Server is disconnected`, `Connection attempt failed`, `expected response 0x99`,
  `expected response 0x25 ... got 0xFE`, `no ACK to GET_SHIMMER_VERSION`).
- **Control:** the same `hil:capture` on the baseline checkout, docked, same unit, same hour, failed the
  same way (reconnect loop at cycle 2; `web.connect` timed out at the handshake). So the failures are
  not from the DEV-1542 changes.
- Raw BLE connects with Python (bleak), 4 s apart: 7 of 7 opened in about 2.2 s; the 8th found the unit
  not advertising. The radio comes back; the failures are in the handshake after a close.
- A recording in the page (`selCsvLayout` = capture-web layout): 28 columns, 520 rows, CRLF, header and
  units rows as the capture-web layout for the Shimmer3's default sensors (low-noise accel, wide-range
  accel, magnetometer, gyro).

## Not done
- A CSV comparison with the live page: the live page's BLE chooser filters on the Shimmer3R serial
  service, so it never lists a Shimmer3 over BLE. The comparison needs Classic (Web Serial), which
  cannot be answered over DevTools.
- No Classic, USB-C or power-switch walk-away run.
- The `Shimmer3_` vs `Shimmer3R_` file prefix is left as it is.
