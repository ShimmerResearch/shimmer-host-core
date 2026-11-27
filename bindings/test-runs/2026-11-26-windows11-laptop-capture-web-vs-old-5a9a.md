# The Rust Capture web page against shimmer-capture-web: one recording each from the same unit, diffed (DEV-1542 row 18)

- **When:** 2026-11-26
- **Commit:** `3a8b61b` (DEV-1542 branch), release build of the module, the page served locally
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200; Chrome 158 (headless, driven over the DevTools protocol)
- **Unit:** 5A9A: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, 128 Hz, gyroscope only, packet size 9
- **Link:** BLE (Web Bluetooth), one page at a time
- **The old page:** the public shimmer-capture-web, used only to connect, stream, record a CSV and disconnect
- **How:** each page streamed the unit's configuration as found (nothing written), 3 s later started a
  CSV recording for 8 s, stopped it, stopped the stream. A save dialog cannot be answered headless, so
  the new page's save-as-you-go was switched off and both files were saved as downloads.

## Result: the two files are NOT byte-for-byte alike

Both: 1,026 data rows, CRLF throughout, a CRLF after the last row, no byte-order mark, a names row and a
units row first, file name `Shimmer3R_5A9A_<yyyymmdd_hhmmss>.csv`. Gyroscope calibrated values agree
(raw count divided by 114, offset applied, both pages). Everything else differs.

| | New (Rust) page | Old page |
|---|---|---|
| Columns | 18 | 10 |
| Column order | host time, ticks, `Clock 3_LSB_CAL`, `Clock 3_LSB_RAW`, `Timestamp_CAL`, then each channel as `_CAL` then `_RAW` (`Gyro_X_CAL`, `Gyro_X_RAW`, ...) | host time, ticks, `TIMESTAMP_CAL`, `Timestamp_Unix_CAL`, then all the `_RAW` columns, then all the `_CAL` columns |
| Channel names | `Gyro_X`, `Clock 3_LSB`, `Timestamp` (mixed case) | `GYRO_X`, `TIMESTAMP_CAL` (upper case) |
| Columns only the new file has | `Clock 3_LSB_CAL/_RAW`, `Batt_Percentage_CAL`, `Packet_Reception_Rate_Current_CAL`, `Packet_Reception_Rate_Trial_CAL`, `System_Timestamp_CAL`, `Event_Marker_CAL` (-1), `System_Timestamp_Plot_CAL`, `System_Timestamp_Plot_Zeroed_CAL` | |
| Columns only the old file has | | `Timestamp_Unix_CAL` (the sensor's own real-world clock, ms) |
| Units row | `ms,ticks,Ticks,Ticks,ms,deg/s,no_units,...,%,%,%,ms,no_units,ms,ms` | `ms,ticks,ms,ms,no_units x3,deg/s x3` |
| Device time | `Timestamp_CAL` is the device ticks / 32.768 | the same rule |
| Value formats | JS numbers, no rounding (`-0.605263157894737`, `1795684399062.25`) | the same style (`-0.7631578947368423`) |
| File size, 1,026 rows | 199,233 bytes | 132,290 bytes |

What the diff means for the swap: the names row and its order are the first thing a downstream script
would notice. The old `TIMESTAMP_CAL` is the new `Timestamp_CAL`; `Timestamp_Unix_CAL` has no
counterpart (the new page records the host clock at arrival, in `HostTime_ms` and `System_Timestamp_CAL`,
not the sensor's real-time clock); the battery, packet-reception and plot columns exist only in the new file.

## Also seen on the way (behaviour differences, not in the file)

- On connect the old page turns the event stream **on** (`Event stream on`) and reads the calibration
  dump; the new page turns it **off** (`event stream off: acknowledged`).
- The old page's Disconnect left the unit unavailable to another Chrome page in the same browser until
  the old tab was closed: a following Connect BLE listed nothing, then worked at once after closing the tab.
- The old page's sampling-rate Apply on this unit failed as the new page's did (see the matrix run): the
  first InfoMem write got no answer. The old page also derives the IMU rate and powers down the wide-range
  accelerometer in that write, and shows the 4-step plan before it asks.

## Not run

Shimmer3 b7ed (BLE and Bluetooth Classic): the unit was advertising at the start of the sitting and was
in no later scan (switched off, asleep, or held by another host), and Windows has no pairing for it, so
there is no Classic port. The comparison is for a Shimmer3R only; the Shimmer3 file-prefix difference
(`Shimmer3_` / `Shimmer3R_`) was not seen. Bluetooth Classic on the 5A9A: the port chooser cannot be
answered over DevTools.
