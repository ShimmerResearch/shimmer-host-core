# A logging start over BLE from a Mac, by script, on two Shimmer3Rs

- **When:** 2026-12-15
- **Commit:** `a5bd99848999fbd98db6acfb956385322713783a`
- **Where:** macmini-m4, macOS-26.6.2
- **Toolchains:** the library 0.1.0 (ABI 40); Python 3.13.14, bleak 3.1.0, Rust 1.99.0; run from Terminal.app
- **Units:** s3r-2f31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.031, 51.2 Hz; battery 13 %.
  s3r-eb67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz; battery 11 %

Not a HIL item: no item starts a log. A script on the Python binding's `Session` and `BleLink`
connects, starts logging straight after READY, logs 10 s, stops, then reads the status and the
battery on the same link.

| What | 2F31 | EB67 |
|---|---|---|
| Logging start straight after READY | acknowledged, 2.55 s after READY: held for the link's quiet spell | acknowledged, 2.55 s after READY |
| Logging stop, 10 s later | acknowledged | acknowledged |
| Status, then battery, on the same link | answered: not logging, no SD error | answered: not logging, no SD error |

**Then on EB67, the lead tested:** the HIL's `sd.abort` (passed, six downloads cut short
mid-transfer; `hil/out` report at this commit), and 30 s after it the same script:

| What | EB67 after `sd.abort` |
|---|---|
| Logging start straight after READY | acknowledged, 2.55 s after READY |
| Logging stop, 12 s later | **no ACK** within 2 s |
| Status on the same link | **no reply** within 10 s; the link closed |
| New links, 1 min later | no reply to the handshake |
| A new link, 2 min after the stop | READY: **still logging, with the SD error flag set**; battery 5 % |
| Stop on that link | acknowledged; then status and SD free space unanswered |
| A new link, about 1.5 min later | READY: not logging, no SD error |

**Not run:** a status read while it logged before the stop; the same on 2F31 after `sd.abort`; the
same from Windows.

## Notes

- **Why:** on 2026-12-14 the same script on Shimmer3R-EB67 (ECG/EMG/Resp, the same firmware) had
  its logging start acknowledged, then the stop and the status read went unanswered. New links got
  no reply for about 2.5 min, and the unit was then still logging with the status's SD error flag
  set ([2026-12-14-macmini-m4-first-command-wait.md](2026-12-14-macmini-m4-first-command-wait.md)).
- **bluetoothd's log:** on 2F31, and on EB67 both days, the GAP Device Name was read 2.0 s after the
  handshake's last write, with the unit idle, and the logging start went 0.5 s after. Today EB67's
  link had a second read too, 0.2 s after the handshake, also with the unit idle. So on both days the
  read was answered before the unit was busy.
- **So the stall follows aborted SD downloads, not the unit or the Mac.** EB67 failed both times
  its logging start followed `sd.abort` (2026-12-14, and here), and passed when it followed only
  configuration writes. On the failing link today, as yesterday, macOS's GAP Device Name read came
  2.0 s after the handshake with the unit idle, its only read, so DEV-1622's read is ruled out.
  The SD error flag points at the firmware's card state after an aborted transfer, for example a
  file left open. That is a guess, not read from the firmware. Whether it happens from Windows too
  has not been tried; nothing in it is Mac-specific.
