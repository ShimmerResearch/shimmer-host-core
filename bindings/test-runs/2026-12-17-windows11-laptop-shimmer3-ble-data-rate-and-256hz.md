# A Shimmer3 over BLE from Windows: the data-rate test soon after connecting, and streams at 256 Hz

- **When:** 2026-12-17
- **Commit:** `693182af`, the C# runner with three temporary switches (below); the library and
  the bindings are the commit's
- **Where:** windows11-laptop, Windows 11
- **Toolchains:** the library 0.1.0 (ABI 44); .NET SDK 10.0.301, Python 3.10.5
- **Unit:** Shimmer3-BE69, ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, an RN4678 module,
  undocked, over BLE

This follows [the morning's data-rate run](2026-12-17-windows11-laptop-hil-csharp-python-data-rate.md),
where `link.data_rate` lost one BLE notification in some C# runs on a Shimmer3 and in no Python
run. These runs look for what the loss depends on.

**The switches**, in `hil/csharp` in a scratch clone only, read from the environment and removed
afterwards. Reports made with them give the commit as `693182af+dirty`.

- The BLE central made with the short connection interval not asked for (`new WinRtBle(false)`).
- A wait before `link.data_rate` starts its test.
- A wait after each link reaches READY.

The Python runs used the rig's `ble_short_interval = false`.

## `link.data_rate`, 16 runs each, each on a link of its own

| Run | With a gap | Rate |
|---|---|---|
| C#, the short interval not asked for | 6 of 16: 32 packets missing and 3 bytes dropped in 5, 33 and 8 in 1 | 1.3 to 5.2 KiB/s |
| Python, the short interval not asked for | 0 of 16 | 0.9 to 5.1 KiB/s |
| C#, the short interval not asked for, the test started 6 s after READY | 0 of 16 | 4.1 to 5.1 KiB/s |

A C# run took a median 9 s, its test starting 2 to 3 s after the link opened; with the wait, 16 s.
A Python run took about 21 s.

## Streams, `smoke.quick` and `link.reconnect_loop` together, 8 sets each

Each set is 7 streams of 5 s, 6 of them the first thing on a new link. C# with its defaults.

| Sampling rate | Wait after READY | Streams with samples missing | Samples missing |
|---|---|---|---|
| 51.2 Hz | none | 0 of 56 | 0 |
| 256 Hz | none | 28 of 56 | 5,913 of 69,796 (8.5 %); 42 % in the worst stream |
| 256 Hz | 6 s | 29 of 56 | 7,775 of 69,774 (11.1 %) |

A link needed a second try to open 9 times in the 51.2 Hz sets, 5 in the 256 Hz sets and 7 in the
sets with the wait. Each opened on that try.

## Findings

- **The data-rate loss follows how soon after connecting the test starts.** With the test
  started 6 s after READY, C# lost nothing in 16 runs. Started as the runner does, 2 to 3 s after
  the link opens, it lost a notification in 6 of 16, and in 11 of 32 with the morning's and
  2026-12-16's runs. Python starts later and has lost nothing in 30.
- **Asking Windows for the short connection interval is not the cause.** The loss came at the
  same rate with it not asked for. The receive path in C# is not the cause either: the wait
  alone cured it.
- **Why the first seconds matter was not established.** No radio trace was taken. Windows changes
  the connection's parameters a few seconds after connecting, and the firmware's own tests wait
  6 s before a throughput test on this module for that reason.
- **At 51.2 Hz a stream started straight after connecting loses nothing.** 56 of 56.
- **At 256 Hz half the streams lose samples, and the wait changes nothing.** So this is not the
  data-rate loss: it does not depend on when the stream starts. A 256 Hz stream is about
  5.8 KiB/s. The data-rate test carried 13 to 15 KiB/s on this unit in the morning with the
  short interval asked for, as these streams had it, and 4 to 5 KiB/s here without it.
- **Not tried at 256 Hz:** Python, Bluetooth Classic, a Shimmer3R, and a second Shimmer3. So
  whether the loss is this binding's, Windows' or the module's is open.
- **The unit's silence in the morning's run.** After a power cycle it answered on both links with
  its battery at 3.94 V (78 %), against 4.08 V before it went silent. It had stayed on, so it had
  hung and was not off.
- **Two configuration writes, each put back.** 256 Hz was written over BLE before each 256 Hz
  set, and 51.2 Hz after it, each read back on a new link. The unit ended at 51.2 Hz.
