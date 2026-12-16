# HIL, web: the configuration write over USB in Chrome on a Mac, on a Shimmer3 in its dock and a Shimmer3R, and the Web Serial runner's port picks fixed

- **When:** 2026-12-16
- **Commit:** `7390a9a6` with this PR's changes to `examples/capture/hil-serial.mjs`. The two
  failing runs before the fix were at `ea38d8e8`, whose runner is the same as `7390a9a6`'s.
- **Where:** a Mac mini (Apple M4), macOS 26.6.2
- **Toolchains:** the library 0.1.0 (ABI 44), built for WebAssembly; Chrome 159.0.8154.59; Node
  v26.13.0; Rust 1.99.0
- **Units:**
  - Shimmer3-BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, MAC D8478F04BE69, in
    a Shimmer3 basic dock (an FTDI FT2232H) on the Mac's USB, on the dock's second port
  - Shimmer3R-EB67: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, MAC E7E04EC1EB67,
    on its USB-C port

| What | Result |
|---|---|
| `usb.config_write` (web, USB), BE69 in its dock, after the fix | passed, 3 runs of 3, 11 of 11 each: `rtc_error_leds` 1 → 0 written and read back, restored to 1, and a fresh link after 8 s reads 1. `usb.connect`, `usb.reads` and `usb.greyed_out` passed in each |
| `usb.config_write` (web, USB), EB67, after the fix | passed, 1 run, 11 of 11: the same steps |
| The runner's offline tests: `node --test examples/capture/hil-serial.test.mjs` | 13 passed (4 new or changed) |
| `--mock --write` (the recorded sensor on USB) and `--mock` (the recorded Base6) | 11 of 11 and 10 of 10 not failed |
| `npm run typecheck` | clean |
| Before the fix, BE69 in its dock | **failed** `usb.config_write`: the write landed ("1 of 1 configuration chunk(s) written and read back"), the link dropped, and the reconnect to restore had no pick to replay ("pick 2 is not among the 2 ports this profile allows") |
| Before the fix, EB67 | **failed** `usb.connect`: the run opened BE69 ("its MAC is D8478F04BE69"), so nothing was written to EB67 |
| After the first fix, BE69 in its dock | **failed** `usb.config_write` once: the link dropped after the write again, and the page's own reconnect had greyed out Connect USB ("btnUsb is disabled") |

The commands, from `bindings/typescript`, after `cargo build --release --target
wasm32-unknown-unknown` and `npm run build`. Each `--allow` was run from Terminal, and the port was
picked by hand in Chrome's chooser; the runs after it open no chooser:

```
node examples/capture/hil-serial.mjs --transport usb --allow --profile <a new profile> --cdp 9355
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3-BE69 --write --profile <the same> --cdp 9355
node examples/capture/hil-serial.mjs --transport usb --allow --profile <another new profile> --cdp 9358
node examples/capture/hil-serial.mjs --transport usb --unit Shimmer3R-EB67 --write --profile <the same> --cdp 9358
```

## What was wrong with the runner, and the fix

- **A USB plan answered only one connect.** `--allow` records one pick for USB, and the script
  answering the page's `requestPort` refused the second. `--write` connects again whenever the link
  is down, to restore the setting, and again for its fresh-link check. So `usb.config_write` could
  not pass on any unit once the runner reconnected. A plan with one pick now answers every connect.
- **A run reused another profile's bench Chrome.** The runner reuses whatever Chrome holds its
  DevTools port (9355 for USB), and does not check the profile. EB67's run started four seconds
  after BE69's, attached to the Chrome that BE69's profile had left running, and replayed place 0
  of that profile's ports: the dock. The MAC check (PR #260) caught it before any write. The runner
  now records the Chrome it starts in the profile (`hil-serial-chrome.json`), and refuses a Chrome
  on the port that another profile, or a person, started.
- **A pick was only a place in `getPorts()`.** `getPorts()` lists the allowed ports that are
  plugged in, so a place can move onto another device. `--allow` now records each pick's USB vendor
  and product IDs too, and a run refuses a port whose IDs differ, or a plan recorded without them.
  Both of an FTDI chip's ports carry the same IDs, so this cannot tell a dock's two ports apart:
  BE69's dock showed as 2 allowed ports after one pick, at place 1 in the new profile, where the
  old profile had it at place 0.
- **The page's own reconnect greyed out Connect USB.** After a dropped link the page reconnects by
  itself, and the restore's Connect USB was disabled. The runner now cancels that reconnect with
  Disconnect, connects after an 8 s rest, checks the write on that link, then restores.

## Open

- **BE69's link dropped right after the write in 2 runs of 5** (17:41 and 17:50), and in neither
  was the write kept: the next run read `rtc_error_leds` 1, the original, though the page had
  reported the chunk "written and read back". In the 3 later runs the link held and the write was
  kept and read back. Python, Java, C# and Swift each passed the write on BE69 in its dock earlier
  the same day with no drop recorded. Why the link dropped and the write was lost is not known; the
  page's log from those runs was not kept.
- **The restore after a dropped link is untested on a unit:** no run after that change dropped the
  link, and `--mock` does not drop it.

## Not run

- Windows and Linux: this records a Mac only.
- A base (Base6 or Base15): no base was on this Mac.
