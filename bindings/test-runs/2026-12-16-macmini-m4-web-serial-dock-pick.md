# The Web Serial HIL on a Shimmer3 dock: a pick replayed only in the bench Chrome that made it, from a Mac

- **When:** 2026-12-16
- **Commit:** `e1874b1d` with this PR's change to `examples/capture/hil-serial.mjs`
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44), built for WebAssembly; Chrome 159.0.8154.59; Node
  v26.13.0; Rust 1.99.0
- **Unit:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC
  D8478F04BE69, in a Shimmer3 basic dock (an FTDI FT2232H) on the Mac's USB

Why: Chrome reports a dock's two ports identically, so a saved pick is a place in `getPorts()`, and a
newly started bench Chrome can list them in the other order. A run on 2026-12-16 most likely opened
the dock's first port that way ([run](2026-12-16-macmini-m4-hil-web-write-drop-repro.md)). Now a
pick that shares its USB IDs with another allowed port is replayed only in the bench Chrome
`--allow` made it in; in any other the run stops before opening a port.

| What | Result |
|---|---|
| A run on the profile's plan from before this change, in a newly started bench Chrome | refused, exit 2, before opening a port and with no report: "this bench Chrome is not the one --allow picked them in" |
| `--allow` from Terminal, the dock's second port picked by hand | allowed 2 ports; pick 1 recorded with its IDs and the bench Chrome |
| `--write` in that same bench Chrome | 11 of 11 not failed: `usb.config_write` passed, `rtc_error_leds` 1 → 0 → 1 and 1 on a fresh link |
| The bench Chrome closed, then a run, which starts a new one | refused, exit 2, before opening a port |
| `node --test examples/capture/hil-serial.test.mjs` | 14 passed (1 new: same IDs refused in another Chrome, held in the same one; a port told apart by its IDs replayed anywhere; a base's picks) |
| `--mock --write` (the recorded sensor on USB) and `--mock` (the recorded Base6) | 11 of 11 and 10 of 10 not failed |
| `npm run typecheck` | clean |

The commands, from `bindings/typescript`, each from Terminal:

```
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3-BE69 --write --profile <the profile> --cdp 9355
node examples/capture/hil-serial.mjs --transport usb --allow --profile <the profile> --cdp 9355
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3-BE69 --write --profile <the profile> --cdp 9355
(the bench Chrome closed)
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3-BE69 --write --profile <the profile> --cdp 9355
```

## Seen on the way

- **BE69's clock had been reset.** In the run that passed, `usb.reads` read the unit's clock as
  1970-01-01, where at 18:02 the same day it read the right time to within 0.04 s. So its real-time
  clock was reset between the two, most likely when the earlier run opened the dock's first port at
  18:02; not proven. The write in this run set the clock to the wall clock again.

## Not run

- A base (Base6 or Base15): no base was on this Mac. A base's picks share their IDs too, so the same
  rule applies to it, and the offline test covers that.
- The dock unplugged and plugged in again with the same bench Chrome running.
