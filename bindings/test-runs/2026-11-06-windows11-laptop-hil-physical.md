# HIL on Windows: the browser, C# Capture and Python over BLE and Bluetooth Classic

Moved here from `TESTED.md`, where it was first recorded inline, unchanged in its results.

- **When:** 2026-11-06
- **Commits:** two, named in each row:
  - `8eb8d52d060566340cc6f3d6db51956b62c5e37d` **with uncommitted changes**: the TypeScript HIL's
    implementation under test was in the working tree, not in a commit. These runs are not
    reproducible from that commit.
  - `02639f6f08ed2606fcaed97f7b06fd79764152f7`, which committed that implementation: the later
    Shimmer3-BE69 runs and the C# reruns.
- **Where:** a laptop (Intel Core i7-12700H), Windows 11 build 26200.9711 (25H2).
- **Toolchains:** Chrome 157.0.8103.38; Node 24.16.0, npm 11.13.0, TypeScript 5.9; .NET SDK
  10.0.301; Python 3.14.5, pytest 9.1.1, bleak 3.0.2, pyserial 3.5.
- **Units:** Shimmer3R-2F31-BLE, GSR+ (SR48-8-1), LogAndStream v1.01.025, 256 Hz, CYW20820
  v01.04.16.16, paired on COM32; Shimmer3-BE69 (`S3BLE-BE69`), ECG/EMG/Resp (SR47-5-1),
  LogAndStream v1.01.009, 256 Hz, RN4678 v1.23, paired on COM25. BE69 was unavailable during the
  initial scan and advertised later for the follow-up runs.

`smoke.quick` here is the item as it was then: a stream, stop, then a disconnect and reconnect.
`hil/SPEC.md` now defines it as two streams on one link, and leaves reconnecting to
`link.reconnect_loop`.

| Physical run | Commit | Result |
|---|---|---|
| TypeScript build and checks: `npm run build`, `npm run typecheck`, `npm test`, and `node --check examples/capture/hil.mjs` | `8eb8d52`, uncommitted changes | Passed. The package test run passed all 310 tests. The native Rust build initially failed because this Visual Studio installation has only the OneCore C runtime library directory; rebuilding with that installed library directory and Windows SDK libraries passed. The WebAssembly release build passed. |
| Browser HIL implementation validation, before the missing-sample snapshot fix | `8eb8d52`, uncommitted changes | Invalid run retained: `smoke.quick` printed `undefined missing`; `link.reconnect_loop` reported wall-clock rate failures on cycles 1 and 4. The raw report is `hil/out/20261106-024756-web/report.json`. The runner was fixed to take missing count, median device-timestamp rate, host arrival silence and calibrated accel from `StreamFigures`; this run is not accepted as evidence. |
| Chrome Web Bluetooth `smoke.quick,link.reconnect_loop` on 2F31 | `8eb8d52`, uncommitted changes | Corrected run: smoke passed with battery 4.15 V, 2,558 samples, 0 missing, 256.000 Hz, 113 ms longest silence, accel 9.92 m/s², clean stop and reconnect. Reconnect cycles 1 and 2 streamed with 0 missing, then cycle 3 failed its fresh handshake after Chrome reported a disconnected GATT server and the retry did not finish within 60 s. Report: `hil/out/20261106-025158-web/report.json`. |
| Chrome Web Bluetooth `link.reconnect_loop` rerun on 2F31 | `8eb8d52`, uncommitted changes | Passed all five cycles. Each 5 s stream had 0 missing samples at 256.000 Hz; longest silence was 61–116 ms and accel 9.92 m/s². Report: `hil/out/20261106-025333-web/report.json`. The earlier handshake failure remains recorded. |
| C# Capture BLE baseline on 2F31 | `8eb8d52`, uncommitted changes | The first attempt failed before hardware because an ABI 3 DLL from another checkout had been copied in; this invalid setup run is retained here. After building the branch's ABI 18 DLL, the run connected and passed battery/status, 3 s stream (726 samples, 0 missing), CSV recording, stop, configuration/calibration/names, 54.88 KiB/s data-rate test (0 missing packets, 0 dropped bytes), module/MAC/clock/drift, disconnect and reconnect. It **failed overall** because firmware refused SD free-space while status said USB plugged in. No configuration was written. |
| Python BLE `smoke.quick` and `link.reconnect_loop` on 2F31 | `8eb8d52`, uncommitted changes | Passed both. Smoke: battery 4.17 V; 2,515 samples, 0 missing, 256.000 Hz, 29 ms longest silence, accel 9.92 m/s²; stop and reconnect READY. All five reconnect cycles connected, streamed 5 s and closed. Report: `hil/out/20261106-105624/report.json`. |
| Python Bluetooth Classic `classic.idle_start`, `stream.rest` and `link.reconnect_loop` on 2F31 | `8eb8d52`, uncommitted changes | Passed all three through COM32. START_STREAMING after 40 s idle took 62 ms. The 20 s stream delivered 5,092 samples, 0 missing, 256.000 Hz, 65 ms longest silence and accel 9.92 m/s². All five reconnect cycles passed. Report: `hil/out/20261106-105837/report.json`. |
| Chrome Web Bluetooth `smoke.quick,link.reconnect_loop` on BE69 | `02639f6` | Smoke passed: battery 4.15 V; 2,562 samples, 0 missing, 256.000 Hz, 236 ms longest silence, accel 9.62 m/s², clean stop and reconnect. Reconnect cycles 1–4 had 0 missing; cycle 5 failed with 154 missing of 1,309 due (11.76%). Report: `hil/out/20261106-044742-web/report.json`. |
| Chrome Web Bluetooth `link.reconnect_loop` rerun on BE69 | `02639f6` | Passed all five cycles. Every stream had 0 missing samples at 256.000 Hz; longest silence was 119–178 ms and accel 9.62 m/s². Report: `hil/out/20261106-044916-web/report.json`. The first run's cycle-5 loss remains recorded. |
| C# Capture BLE baseline on BE69, then 2F31 rerun | `02639f6` | Both passed. BE69: 756 samples with 0 missing, 15.11 KiB/s data-rate test with 0 missing packets and 0 dropped bytes, configuration/calibration/names/module/MAC/clock/drift, disconnect and reconnect all passed; SD transfer was correctly not sent because Shimmer3 firmware does not support it. 2F31, now with USB unplugged: 729 samples with 0 missing, SD free-space and root listing passed, 55.95 KiB/s with 0 missing packets and 0 dropped bytes, and every remaining check including reconnect passed. This resolves the earlier C# baseline failure, while retaining it above. |
| Python BLE `smoke.quick` and `link.reconnect_loop` on BE69 | `02639f6` | Passed both. The unit initially did not answer for 40 s and the HIL ran the smoke again once it answered: battery 4.14 V; 2,563 samples, 0 missing, 256.000 Hz, 75 ms longest silence, accel 9.61 m/s²; stop and reconnect READY. All five reconnect cycles passed. Report: `hil/out/20261106-125048/report.json`. |
| Python Bluetooth Classic `classic.idle_start`, `stream.rest` and `link.reconnect_loop` on BE69 | `02639f6` | Passed all three through COM25. START_STREAMING after 40 s idle took 58 ms. The 20 s stream delivered 5,121 samples, 0 missing, 256.000 Hz, 296 ms longest silence and accel 9.61 m/s². All five reconnect cycles passed. Report: `hil/out/20261106-125355/report.json`. |

**Not run:** Flutter Windows HIL: the project contains a Windows target and documents Windows BLE
support, but Flutter is not installed or on this machine's `PATH`. Android and React Native
physical HIL need mobile devices; none was available. Java has no BLE transport. No soak,
rollover, configuration writes or SD writes were run.

## Findings

- **The browser HIL's first figures were wrong** (`undefined missing`, a wall-clock rate): that run
  is kept above and not accepted. Its fix took the figures from the library's `StreamFigures`;
  they have since moved into the runner itself, over one interval (`hil/SPEC.md`).
- **2F31's third reconnect over Web Bluetooth failed its handshake** after Chrome reported a
  disconnected GATT server; the rerun passed all five.
- **BE69's fifth reconnect over Web Bluetooth lost 154 of 1,309 samples**; the rerun passed all
  five.
- **C# Capture failed on 2F31 at SD free-space**, which the firmware refused while the unit said
  USB was plugged in; with USB unplugged it passed.
