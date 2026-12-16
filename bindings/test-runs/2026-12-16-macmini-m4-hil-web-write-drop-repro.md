# HIL, web: trying to reproduce the dropped link after the configuration write over USB, on a Shimmer3 in its dock, from a Mac

- **When:** 2026-12-16
- **Commit:** `371a82ce` with this PR's change to `examples/capture/hil-serial.mjs` (the page's log
  kept beside each report)
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44), built for WebAssembly; Chrome 159.0.8154.59; Node
  v26.13.0; Rust 1.99.0
- **Unit:** Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC
  D8478F04BE69, in a Shimmer3 basic dock (an FTDI FT2232H) on the Mac's USB

The question: in 2 runs of 5 earlier the same day
([run](2026-12-16-macmini-m4-hil-web-serial-write.md)), the link dropped right after the write and
the write was not kept. Does it happen again, and what does the page's log say when it does?

| What | Result |
|---|---|
| `usb.config_write` (web, USB), 10 runs on one bench Chrome | passed, 10 of 10: `rtc_error_leds` 1 → 0 written and read back, restored to 1, and a fresh link after 8 s reads 1. The link held in every run |
| `usb.config_write` (web, USB), 5 runs, each on a newly started bench Chrome | passed, 4 of 4 that connected, the link held in each. The fifth **failed** `usb.connect`, so nothing was written: the port did not answer the dock protocol ("51 unexpected byte(s) dropped", then "no reply to READ MAIN_PROCESSOR MAC within 500 ms") |
| BE69 after the runs, read over the dock's second port with the Python binding | connected, `rtc_error_leds` 1, the original |
| `--mock --write` with the page's log kept | 11 of 11 not failed; `page-log.txt` written beside the report |

The command, from `bindings/typescript`, 15 times, 8 s apart, on the profile allowed in the run
before; before each of the last 5 the bench Chrome was closed, and the runner started a new one:

```
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3-BE69 --write --profile <the profile> --cdp 9355
```

## What it shows

- **The dropped link did not come back** in 14 writes. Each page log shows the clock set, the one
  chunk written, and the read-back verified, twice (the write and the restore). Why the link
  dropped in 2 of the 5 runs before is still not known, and nothing here distinguishes those runs.
- **The page did store the write before those drops.** Its result in both was "written and read
  back", with no byte stored otherwise: the unit read the new value back in the same session. So
  the write reached the unit, and the value was later lost. That points to the unit resetting with
  the link, and coming back with the old configuration; it was not checked in the firmware.
- **The fifth run most likely opened the dock's first port.** Chrome lists the dock's two ports
  with the same USB vendor and product IDs and nothing else that tells them apart (read from the
  bench Chrome's `getPorts()` and `getInfo()`, without opening either), so the plan names a place
  in that list. A newly started Chrome can list them in the other order: the first four new
  Chromes answered on the unit's port, the fifth did not. BE69 was not held stopped this time, and
  answered on the second port afterwards. The bench Chrome from that run was closed so that nothing
  replayed the plan on it again.

## Not run

- Whether `SerialPort.forget()` on one of the dock's two ports leaves the other allowed. A copy of
  the profile in a headless Chrome listed no allowed ports, so the test said nothing, and testing it
  on the bench profile risks opening the first port again.
- The firmware's handling of a reset after a configuration write over the dock: `log-and-stream-common`
  is not cloned on this Mac.
