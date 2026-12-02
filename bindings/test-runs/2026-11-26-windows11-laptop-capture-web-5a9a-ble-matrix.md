# The Rust Capture web page on a Shimmer3R over BLE: the DEV-1542 hardware matrix, with the reconnect and restore-after tests

- **When:** 2026-11-26
- **Commit:** `3a8b61b` (DEV-1542 branch), release build of the module, the page served locally (`?factory=1`, SD downloads into the browser's own storage with `?sdFolder=private`)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200; Chrome 158 (headless, DevTools protocol)
- **Unit:** 5A9A: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, CYW20820 module app v01.04.16.16, SD card in, found at 128 Hz, gyroscope only
- **Link:** BLE (Web Bluetooth)
- **How:** a script clicked the page's own buttons and read its `capture` handle. The browser's `confirm`
  was answered yes by the script (its text was recorded). A link drop was made by calling `gatt.disconnect()`
  on the page's device from the host side.

## Results

| Item | Result |
|---|---|
| Connect, handshake text, battery (3.97 V, 82 %), status | pass |
| Stream at 128 Hz, plot, 100 % received, 0 discarded | pass |
| Record CSV (held, saved at stop) | pass: 1,026 rows in 8 s |
| Clock read (+0.016 s) and Set from this computer (reads -0.003 s) | pass |
| Red LED toggle on and off, read back from the status | pass |
| Bluetooth module version, event status, audio status | pass |
| Configuration read (gyro; no problems) | pass |
| Calibration read (15 records, the sensor's own) | pass |
| SD free space (7.11 GB of 7.38 GB free) and listing, read-only | pass |
| SD logging 5 s, stop, the page waits for the stop | pass; the file was 5.8 KB |
| SD download of that file, verified (5,955 bytes, 0 re-reads) | pass |
| Throughput test, 5 s | pass: 71.6 KiB/s, 73,384 packets, 0 missing |
| Factory self-test, everything (35 s) | **FAIL (0x80200)**: `S3R_TEST_0010` temperature 41 degC over a 10-40 limit, and `S3R_TEST_0020` LIS2DW12 chip not detected. Unit-side, not the page; the rest passed |
| Sampling-rate write (51.2, 128, 256 Hz) | **fail**, all three, repeatably: the link drops, the page says `128 Hz, not all written`, the unit still reads 128 Hz after the reconnect. The old page's rate Apply on the same unit also failed (no answer to the first InfoMem write) |
| Reconnect, idle (the drop the rate write caused) | pass: 1 try, 2.8 s |
| Reconnect, streaming, drop | pass: try 1 failed (`GATT Server is disconnected`), try 2 at 6.8 s, the stream resumed |
| Reconnect, streaming and recording, drop | pass: the file saved at the drop (387 samples), a new file continued (4,238 samples) |
| Reconnect, SD log only, drop (two runs) | one pass (the log went on, the stop worked); one **fail**: the handshake got no answer to GET_SHIMMER_VERSION for 8 tries, the status then showed SD error and audio fault (`Could not make an audio directory or file`), and no session folder was written. A fresh connect worked; a later plain SD log was clean |
| Reconnect, stream and log, drop | pass: `the SD log went on through the drop`, the stream put back |
| Cancel during a reconnect | pass: Disconnect read Cancel, the banner went, no more tries |

## Destructive, each restored and read back on a fresh connection

| Test | Result |
|---|---|
| SR number | SR47-8-1 read; SR47-8-2 written, read back, and read again on a fresh link; SR47-8-1 written back and read on a fresh link. The page asked for confirmation naming both numbers |
| Calibration write | Magnetometer range 0 offset X 0 to 1: written, read back on a fresh link as 1; 0 written back and read on a fresh link as the original (offsets 0,0,0, sensitivity 667, alignment -1,0,0,0,-1,0,0,0,-1). The calibration date did not change |
| SD delete | the 5.8 KB data file downloaded and verified, then Delete verified: the file and its now-empty session folder were deleted and absent on the next listing. Nothing else deleted. The two files written beside it were left on the card |
| Apply configuration | Pressure and temperature on: the page listed the change and asked; written and read back (packet size 15); off again, written, packet size 9 on a fresh link |

Left on the card: sessions `Shimmer_5A9A-002`, `-003`, `-004` from this sitting's other SD-log runs (a few KB each) and their audio files.

## Not run

Shimmer3 b7ed, over BLE or Classic: not advertising for the later part of the sitting (see the comparison
run). Bluetooth Classic and USB-C on the 5A9A: the port chooser cannot be answered over DevTools and no
port was named. A power-cycle or walk-away drop: needs a person. The IF820 module update: no image, not run.
