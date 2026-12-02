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

## Addendum: all three units, after a BLE open timeout was added
- `GattLink.open` now abandons one attempt that never returns after 20 s (`openTimeoutMs`) and begins
  the next; a late-finishing abandoned attempt is refused. Before it, a connect left pending by Windows
  held the open until the caller's own 60 s ran out with no retry (seen on a Shimmer3R, cycle 5).
  A stand-in test covers it (TypeScript 540 passed).
- Shimmer3R 5A9A (SR47-8-1, v1.01.027) over BLE, `hil:capture`: before the change one run failed
  `web.stream` at 123.8 Hz against 128 Hz (0 missing) and another stalled in the reconnect loop; after
  it, two runs passed 8 of 8.
- Shimmer3 813F and B7ED over BLE, after the change: still failing at the handshake or the reconnect
  loop. Control: the web baseline checkout run on B7ED the same hour failed the same way (no ACK to
  GET_SHIMMER_VERSION, `Connection attempt failed`), as it did on 813F. Shimmer3 BLE on this laptop is
  not dependable with either code; not a DEV-1542 regression.
- Android: not built. The disk holding the SDK had under 1 GB free; the NDK (several GB) would not
  unpack. The command-line tools, platform 35, build-tools 35, three Rust Android targets and cargo-ndk
  are installed; the NDK step is the one left.

## Addendum: the same Shimmer3 over Classic, the live page against this page (ac54287)
Two recordings of unit 813F over Bluetooth Classic, default CSV layout, one from each page, a person at
the browser:
- **Header row and units row: identical**, all 28 columns, in the same order (the raw gyro now follows the
  low-noise accel, as the live page writes it). Both files: CRLF throughout, no byte order mark.
- Cell formats match (long floats; `Timestamp_Unix_CAL` to four decimals).
- Sample spacing: the live page's file 19.70 ms mean with 6 gaps over 25 ms (the longest 97.7 ms, four
  packets) in 34.6 s; this page's file a constant 19.531 ms (51.2 Hz) with none in 18.2 s.
- `Timestamp_Unix_CAL` against `HostTime_ms`: the live page -398 ms at the first row and -147 ms at the
  last; this page -71.5 ms and -72.9 ms (steady).
- Values are not diffed: the unit was moved differently in each take.
- File name: the live page writes `Shimmer3R_813F_...` for this Shimmer3; this page `Shimmer3_813F_...`.
