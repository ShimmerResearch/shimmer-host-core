# HIL, web, the wave 1 gate over BLE at `a185b8fb`: the second Shimmer3 rerun

- **When:** 2026-12-10
- **Commit:** `a185b8fb8c3ecd1996318988897bad1c0cfe678c`
- **Where:** windows11-laptop, Windows_NT 10.0.26200
- **Toolchains:** the library 0.1.0 (ABI 39); Chrome/158.0.8127.108
- **Units:** Shimmer3-3E36: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz, packet size 7

| What | Result |
|---|---|
| `web.connect` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: Shimmer3-3E36 chosen 3545 ms after the click, READY in 24.9 s after 1 failed attempt to open the link: Shimmer3 GSR+ (SR48-4-2), LogAndStream v1.01.015, 102.4 Hz |
| `web.stop` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: READY 261 ms after Stop |
| `web.stream` (web, BLE) | passed, 1 run(s): Shimmer3-3E36 ble: 1037 samples, 103.5 Hz over 10 s (configured 102.4 Hz), 100.0 % received, 0 discarded; STREAMING 514 ms after Start. Chrome delivered 9333 bytes in 61 notifications (largest 153), 1037 samples of 9 bytes, residual 0: every byte Chrome delivered became samples, so the 0 missing never reached the page; 0 gaps by the device's timestamps (none), 0 right after a silence; Chrome silent over 100 ms 50 times, longest 357 ms (37 samples' worth) |

**Not run:** nothing named.

## Findings

Nothing failed.

## What it means

- **The Shimmer3 passed the 3 items still to pass**, with the chooser given 60 s. It appeared after 3.5 s. Its first try to open the link failed and the second was READY at 24.9 s.
- **Over BLE, every item has now passed on both units at this commit.**
