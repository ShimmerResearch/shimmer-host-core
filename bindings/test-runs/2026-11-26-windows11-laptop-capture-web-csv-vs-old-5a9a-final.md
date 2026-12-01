# The final Capture web page's CSV against shimmer-capture-web, from the same unit (DEV-1542, the layout option)

- **When:** 2026-11-26
- **Commit:** `f17870c` (DEV-1542 branch, the final Capture build), release build of the module, the page served locally
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200; Chrome 158 (headless, driven over the DevTools protocol)
- **Unit:** 5A9A: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, 128 Hz, gyroscope only, packet size 9, at rest on a desk
- **Link:** BLE (Web Bluetooth), one page at a time (the first tab was closed before the other connected)
- **The old page:** the public shimmer-capture-web, used only to connect, stream, record a CSV and disconnect
- **How:** each page streamed the unit's configuration as found (nothing written), 3 s later started a CSV
  recording for 10 s, stopped it, stopped the stream. A save dialog cannot be answered headless, so both
  files were saved as downloads. The new page's `CSV layout` was left at its default, `as shimmer-capture-web`;
  one more recording used `the library's`.

## Result: the default layout matches the old page's file, apart from the values that are measured

| | New page, `as shimmer-capture-web` | Old page |
|---|---|---|
| Names row and units row | byte-identical (`cmp` of the first two lines) | |
| Columns | 10: `HostTime_ms, TIMESTAMP, TIMESTAMP_CAL, Timestamp_Unix_CAL, GYRO_X_RAW, GYRO_Y_RAW, GYRO_Z_RAW, GYRO_X_CAL, GYRO_Y_CAL, GYRO_Z_CAL` | the same 10, same order, same names |
| Units | `ms,ticks,ms,ms,no_units,no_units,no_units,deg/s,deg/s,deg/s` | the same |
| Line ends | CRLF throughout, CRLF after the last row, no byte-order mark, no bare LF | the same |
| Per-column value formats, all rows | integers in `HostTime_ms`, `TIMESTAMP`, the three `_RAW`; decimals (up to 17 digits, no rounding) in the others; a calibrated value that is whole prints without a decimal point (145 rows of `GYRO_Z_CAL`) | the same pattern (166 such rows) |
| File name | `Shimmer3R_5A9A_<yyyymmdd_hhmmss>.csv` | the same |
| Data rows in 10 s | 1,282 (165,144 bytes) | 1,280 (161,995 bytes) |
| Sample spacing, `TIMESTAMP_CAL` | 7.8125 ms every row (128 Hz) | 7.8125 ms every row |
| Gyro at rest, mean X, Y, Z (deg/s) | -0.750, 0.242, -0.011 (sd 0.034, 0.044, 0.026) | -0.750, 0.242, -0.012 (sd 0.033, 0.039, 0.025) |
| `Timestamp_Unix_CAL`, first row, against the host's `Date.now()` as the Record button was clicked | 15.8 ms **before** it | 22.5 ms **before** it |
| `Timestamp_Unix_CAL` minus the same row's `HostTime_ms` | -22.8 ms | -28.5 ms |

Both are near the PC's clock and both sit before the host's arrival time, as a sample's own time should
(a BLE packet arrives some milliseconds after it was taken). Where they come from differs, and the page says
so: the old page logs `stream clock: the sensor's own real-world clock (exact)`; the new page logs `stream
clock: this host's clock, set from the first packet received ... the sensor's real-time clock was 19 ms behind
this host's when read 0 s ago`. The first rows' raw `TIMESTAMP` tick counts differ between the files (12,489,170
and 15,378,136) because each is a different connection to the unit.

## The library layout, for the record

`CSV layout = the library's` still gives 18 columns, 1,283 rows in 10 s: `HostTime_ms, TIMESTAMP, Clock 3_LSB_CAL,
Clock 3_LSB_RAW, Timestamp_CAL, Gyro_X_CAL, Gyro_X_RAW, Gyro_Y_CAL, Gyro_Y_RAW, Gyro_Z_CAL, Gyro_Z_RAW,
Batt_Percentage_CAL, Packet_Reception_Rate_Current_CAL, Packet_Reception_Rate_Trial_CAL, System_Timestamp_CAL,
Event_Marker_CAL, System_Timestamp_Plot_CAL, System_Timestamp_Plot_Zeroed_CAL`, with its own units row
(`ms,ticks,Ticks,Ticks,ms,deg/s,no_units,...,%,%,%,ms,no_units,ms,ms`). Identical to the layout the earlier run
(`3a8b61b`) recorded. The page logs which layout it records in: `recording to <file>: 10 columns, as
shimmer-capture-web writes them` / `18 columns, the library's`. The choice is remembered by the browser.

## Also seen

- The old page's own log says `recording 9 columns` while its file holds 10 (the host time is the extra one, in its names row too).
- The old page's Disconnect left the unit unavailable to the next page until its tab was closed; this sitting closed it.

## Not run

Shimmer3 (no unit advertising for this sitting): the Shimmer3 file prefix (`Shimmer3_` / `Shimmer3R_`) was not seen. A recording with more than the gyroscope on, so the names and order of other channels were not compared on hardware.
