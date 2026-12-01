# The final DEV-1542 Capture web page on a Shimmer3R over BLE: the new features, SD download resume, and reconnect with a recording or an SD log

- **When:** 2026-11-26
- **Commit:** `f17870c` (DEV-1542 branch, the final Capture build), release build of the module, the page served locally (`?sdFolder=private`: SD downloads into the browser's own storage)
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200; Chrome 158 (headless, driven over the DevTools protocol)
- **Unit:** 5A9A: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, CYW20820 module app v01.04.16.16, SD card in, 128 Hz, gyroscope only, packet size 9
- **Link:** BLE (Web Bluetooth)
- **How:** a script clicked the page's own buttons and read its `capture` handle. A link drop was made by
  calling `gatt.disconnect()` on the page's device from the host side (`capture.dropLink()` is the recorded
  sensor's only). Nothing was written to the unit: no sampling-rate write, no Apply/Write, no SR number, no
  calibration write, no self-test, no module update, nothing deleted from the card.

## Results

| Item | Result |
|---|---|
| Connection strip: hidden above the Sensor link card, slides in when scrolled past it, shows the link, name (`Shimmer3R-5A9A-BLE`), battery (3.88 V, 68 %) and `streaming` | pass |
| Log raw bytes, streaming, `include data packets` off | pass: only `RX - 129 data packets not shown (tick "include data packets" to see them)` once a second (127 to 129) |
| Log raw bytes, `include data packets` on | pass: 303 RX lines in 3 s, each a 11-byte frame as lowercase hex (`00 f6 51 18 58 00 1b 00 03 00 e1`) |
| Log raw bytes, a command: battery read | pass: `TX 95` then `RX ff 8a 94 79 0a ff b7`, then `battery: 3.90 V, 72 %` |
| Log filter `TX / RX`, Download | pass: the filter listed `TX 72` / `RX ff 8a 71 24 00 bc` pairs (742 of 912 lines); the downloaded `shimmer-capture-log.txt` held 912 lines with TX and RX |
| Log Copy | not testable here: headless Chrome has no clipboard; the page said `The clipboard is not available here — use Download instead` |
| Stream clock line at stream start | pass: `stream clock: this host's clock, set from the first packet received; ... the sensor's real-time clock was 19 ms behind this host's when read 0 s ago` (15, 16, 17, 9, 8 ms on the other starts) |
| Calibration summary at stream start | pass: `calibration: gyroscope +/- 250dps (the device's own)` |
| Rates block | pass: `Gyroscope: 240 Hz, keeps up with the 128 Hz stream`. Note: with ECG picked (below) the block still listed only the gyroscope; the ExG rate is a setting (`exg_rate set to 1`), not a row |
| Configuration grouped grid | pass: Inertial 1 of 4 on, Environment and power 0 of 2, ExG off, External ADC 0 of 3; settings grid below |
| ExG mode picker on the SR47 board | pass: Off, ECG, EMG, Test signal, Respiration, Three unipolar inputs, Custom; Off picked at load. ECG picked: `12 bytes changed`, the notes named what the rules changed (`internal_exp_power turned on`, `exg_gain set to 4`, `exg_rate set to 1`, `exg_reference_electrode set to 13`, the four channel gains), sensors on `gyro, ecg`, 12 differing bytes marked in the hex view, no problems. The unit still read `128 Hz, packet size 9`. Write was not pressed. Revert: Off again, `no changes`, `384 bytes, none changed` |
| Configuration image: hex view, Save .bin | pass: 384 bytes, 16 to a row; `Shimmer3R_5A9A_config_<time>.bin`, 384 bytes |
| Load .bin: the saved file | pass: `384 bytes, none changed`, `no changes` |
| Load .bin: a 383-byte file | pass: refused (`this file holds 383 byte(s), and this sensor's configuration is 384: it is not a configuration image for this sensor`); the edit unchanged |
| Load .bin: the saved file with its last byte flipped | pass: `384 bytes, 1 changed`, `1 bytes changed`; Revert took the unit's own back (`none changed`) |
| Calibration Save to file | pass: JSON, 15 calibrations (`format shimmer-capture-calibration`, version 1, no address in it) |
| Calibration Load from file | pass: the saved file loaded (`loaded from cal-saved.json: not written`); an edit of it (gyroscope range 1 offset X 0 to 5) filled the card with 5,0,0, log `15 calibration(s) loaded onto the card. Nothing is written until Write`; Revert restored 0,0,0. Write was not pressed |
| Module version read on connect | pass: `Bluetooth module: CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1` in the log and the Sensor card with no button press, 2 to 3 s after the click |
| SD card list (read only) | pass: 7.11 GB free of 7.38 GB; `data/`, `testing/`, `audio/`, `Calibration/`, `sdlog.cfg`; there is no `test/` |
| SD download, clean, 147.1 KB in `testing/` | pass: `150666 bytes from byte 0, in 2 window(s), 0 re-read(s)`, verified, in about one second |
| SD download, link dropped from the host at 60,399 bytes in, automatic reconnect, Resume | pass: `SD download stopped at ... (57.5 KB of 147.1 KB held)`; reconnect: try 1 failed (`GATT Server is disconnected`), try 2 ready, 7.0 s after the drop; Resume read `91786 bytes from byte 58880, in 1 window(s), 0 re-read(s)`, verified. The saved file is 150,666 bytes, SHA-256 `44dbbeaf05d5c57256fc9e579c9ddf466aa88b4f5378d460aee67025efabd80c`, **byte-identical** to the clean download (same size, same hash) |
| The earlier `test/` folder problem | not met: the same folder, now `testing/`, listed, opened and downloaded without trouble. The card has no `test/` any more |
| Reconnect, streaming and recording, drop (3 runs, the first with 18-column library layout as the page had it remembered) | pass x3: the file saved whole at the drop (387, 387, 388 samples), try 1 failed with the `GATT Server is disconnected` artefact, try 2 at 6.8 to 7.0 s, the stream restarted, `recording goes on in a new file` (2,297, 1,909 samples to the stop), stopped cleanly |
| Reconnect, stream and SD log, drop (2 runs) | pass x2: try 1 failed with the same artefact, try 2 at 6.9 and 6.8 s, `restarting the stream; the SD log went on through the drop`, 1,950 and 1,952 samples, `stopped the stream and the log`, status afterwards clean |
| High-g panel, second magnetometer panel | not testable: this board has neither channel |

## Seen on the way (not failures)

- After a host-side drop the SD download's message says `the unit dropped the link while reading it. A damaged card or file can do this...`.
  The drop was ours; the page cannot tell. The wording is the library's single cause for a download ended by the link.
- After a reconnect that put a stream and log back, the Sensor card's status line showed `sensing, logging to SD, recording audio` without `streaming`
  (it was read before the stream restarted) while the page was streaming; the next read showed it.
- The in-use calibration records (low-noise accelerometer range 1, gyroscope range 1, wide-range accelerometer range 0, magnetometer range 0)
  all read `calibrated 26/11/2026, 20:11:28`, some six minutes before the first connection of this sitting. Nothing in this run writes a calibration.
  Whoever used the unit just before should say whether that was a write.
- The settings grid lists `Bluetooth Baud Rate` as `12 (not an option)`: the unit holds a value the list does not have.
- The unit's battery read 3.97 V, 82 % in the earlier run this day and 3.87 to 3.90 V, 66 to 72 % here.
- The Rust page's connect leaves the event stream off; the old page turns it on (see the comparison run).

## Left on the unit

Two new SD sessions (and their audio files) from the two stream and log runs, a few KB each. The configuration, the rate, the SR number, the calibration and the clock were not written; identity read at the end through the Python binding: `Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.027, 128 Hz, packet size 9`.

## Not run

Bluetooth Classic and USB-C on the 5A9A (the port chooser cannot be answered over DevTools). A power-cycle or walk-away drop (needs a person). Sampling-rate write, the factory self-test, the SR number, calibration and configuration writes, SD delete and the IF820 update (the unit's safety rules, or run in the earlier record). A second SD drop at another byte offset, and an SD file of several hundred KB.
