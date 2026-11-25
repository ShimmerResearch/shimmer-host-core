# The web baseline candidate, main at `48efe1d`: every suite and the hardware runs on a Shimmer3R, a Shimmer3 and a Verisense IMU

- **When:** 2026-11-25
- **Commit:** `48efe1d` (main, after #146 fixed what the earlier runs of 2026-11-24 and 2026-11-25 found at `1bd574d`); nothing uncommitted
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, its own Bluetooth radio; Chrome 158
- **Toolchains:** Rust 1.99.0 (MSVC) and `wasm32-unknown-unknown`; Node 24.16.0; TypeScript 5.9; Python 3.11.9; .NET 8; Gradle, Java
- **Units:** Shimmer3R-5A9A (SR47-8-1, LogAndStream v1.01.027); Shimmer3 GSR+ 813F (SR48-4-0, LogAndStream v1.01.009, advertised as `S3BLE-813F`; its accelerometer calibration was redone in Consensys before these runs); Verisense-00-2601140185B8 (hardware 61.5, firmware 2.1.1)

## No hardware

| Suite | Result |
|---|---|
| `cargo test --release` | 1,770 passed |
| TypeScript (`npm run build`, `npm test`) | build clean, 470 passed |
| Python bindings | 545 passed |
| C# (solution): the binding, Shimmer Capture, its UI tests | 424, 29 and 4 passed |
| Java (`gradlew cleanTest test`) | 446 passed, 0 failed |

## Hardware

| Run | Shimmer3R 5A9A | Shimmer3 813F | Verisense 85B8 |
|---|---|---|---|
| Python quick suite, BLE and Classic (`hil -m quick`, strict) | 14 of 14 | 14 of 14 | – |
| Browser, Web Bluetooth (`hil:capture`) | 8 of 8 | 8 of 8, on the third run (below) | – |
| Browser, Web Serial over USB (`hil:serial --transport usb`) | 3 of 3 | 3 of 3 | – |
| The TypeScript Verisense session, Web Bluetooth | – | – | 4 of 4 |

Reports, under `hil/out/`: Python `20261125-112931-python` (28 tests, both units, one run), browser `20261125-043244-web` (5A9A), `20261125-044050-web` (813F), USB `20261125-044106-web-serial` (813F) and `20261125-071022-web-serial` (5A9A, over its USB-C port; battery 3.97 V, clock within 0.061 s of this computer, 22 of 22 controls greyed out).

## What was seen that the counts do not say

- **The browser run on 813F failed twice before it passed.** Run 1 and run 2 each failed `smoke.quick`, `link.reconnect_loop` and `web.connect` on opening the link ("no ACK to GET_SHIMMER_VERSION within 2000 ms", "GATT Server is disconnected", then "btnBle is disabled"); no value was wrong. The unit advertised at -60 dBm, and the third run, minutes later and with no change to the code, passed 8 of 8. The unit reported itself `docked` and charging in that run; it had been docked for the USB checks, and it is likely, not shown, that its link is unreliable while docked. Reports `20261125-043531-web` and `20261125-043702-web` kept.
- **A hardware chain was killed once** by the machine's low-memory guard (during the 5A9A browser run), and a rerun hung on a port left by it; both were cleaned up and the runs repeated whole. Only complete runs are counted above.
- **813F's clock** read 1970 over USB until a Bluetooth handshake set it: the unit keeps no time while powered off, and a host sets it (over Bluetooth the handshake does, over USB the Capture page's Set clock). After the browser runs it read within 0.033 s of this computer over USB.
- **One Verisense `discarded` event** (a message not asked for, header 0x4A) after the stop, as in the earlier run: the session carried on and the calibration read worked.

- **5A9A's USB run failed once before it passed, on the port pick, not the unit.** The first run (`20261125-070949-web-serial`) got no reply to `READ MAIN_PROCESSOR MAC` within 500 ms: the saved pick pointed at the 813F dock's port, not the Shimmer3R's COM port. The Python capture session on that port connected at once, and with the pick set to it the run passed 3 of 3. A pick made while a dock is also connected needs checking against the port list.

## Not run

| What | Why |
|---|---|
| `usb.config_write` and the other writing groups | opt-in, they write to a unit |
| Bluetooth Classic through the browser | needs the port chosen by hand (`--allow-classic`) |
| The Android, Dart, Swift and Flutter suites | not runnable on this machine |
| A Verisense sync, factory test, PPG LED test, debug commands, calibration write | not in this sitting |
