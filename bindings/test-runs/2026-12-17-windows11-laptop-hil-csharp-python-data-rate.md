# HIL, csharp, python: link.data_rate

- **When:** 2026-12-17
- **Commit:** `ac166da26bfed0f732848619975f5ba2fcadab55`
- **Where:** windows11-laptop, Microsoft Windows 10.0.26200, Windows-10
- **Toolchains:** the library 0.1.0 (ABI 44); Python 3.10.5, .NET SDK 10.0.301
- **Units:** D8478F04BE69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; s3-be69: Shimmer3 ECG/EMG/Resp (SR47-5-1), LogAndStream v1.01.015, 51.2 Hz, packet size 23; C41C09399A3F: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23; s3r-9a3f: Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, 51.2 Hz, packet size 23

| What | Result |
|---|---|
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 17111 bytes in 5000 ms, 3.34 KiB/s: 3422 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 469 bytes in 5001 ms, 0.09 KiB/s: 93 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 80068 bytes in 5000 ms, 15.64 KiB/s: 16013 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | failed, 1 run(s): D8478F04BE69 ble: 67351 bytes in 5000 ms, 13.15 KiB/s: 13469 packets, 32 missing, 3 bytes dropped; 67351 bytes in 5000 ms, 13.15 KiB/s: 13469 packets, 32 missing, 3 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 73788 bytes in 5000 ms, 14.41 KiB/s: 14757 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 51965 bytes in 5001 ms, 10.15 KiB/s: 10393 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 32968 bytes in 5000 ms, 6.44 KiB/s: 6593 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | failed, 1 run(s): D8478F04BE69 ble: 64525 bytes in 5000 ms, 12.60 KiB/s: 12904 packets, 32 missing, 3 bytes dropped; 64525 bytes in 5000 ms, 12.60 KiB/s: 12904 packets, 32 missing, 3 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 78027 bytes in 5000 ms, 15.24 KiB/s: 15605 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 77713 bytes in 5000 ms, 15.18 KiB/s: 15542 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 77242 bytes in 5000 ms, 15.09 KiB/s: 15448 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): D8478F04BE69 ble: 79911 bytes in 5000 ms, 15.61 KiB/s: 15982 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3-be69 ble: 78184 bytes in 5000 ms, 15.27 KiB/s: 15636 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 318561 bytes in 5001 ms, 62.21 KiB/s: 63712 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 308319 bytes in 5000 ms, 60.22 KiB/s: 61663 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 314120 bytes in 5000 ms, 61.35 KiB/s: 62824 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 321380 bytes in 5000 ms, 62.77 KiB/s: 64276 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 261262 bytes in 5000 ms, 51.03 KiB/s: 52252 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 279595 bytes in 5000 ms, 54.61 KiB/s: 55919 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 303422 bytes in 5001 ms, 59.25 KiB/s: 60684 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 262280 bytes in 5000 ms, 51.23 KiB/s: 52456 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 312831 bytes in 5000 ms, 61.10 KiB/s: 62566 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 315293 bytes in 5000 ms, 61.58 KiB/s: 63058 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 310962 bytes in 5001 ms, 60.72 KiB/s: 62192 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 324110 bytes in 5000 ms, 63.30 KiB/s: 64822 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 276344 bytes in 5002 ms, 53.95 KiB/s: 55268 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 320704 bytes in 5000 ms, 62.64 KiB/s: 64140 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 279373 bytes in 5001 ms, 54.55 KiB/s: 55874 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 262807 bytes in 5000 ms, 51.33 KiB/s: 52561 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 316225 bytes in 5001 ms, 61.75 KiB/s: 63245 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 313821 bytes in 5000 ms, 61.29 KiB/s: 62764 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (csharp, BLE) | passed, 1 run(s): C41C09399A3F ble: 319689 bytes in 5001 ms, 62.43 KiB/s: 63937 packets, 0 missing, 0 bytes dropped |
| `link.data_rate` (python, BLE) | passed, 1 run(s): s3r-9a3f ble: 317117 bytes in 5000 ms, 61.94 KiB/s: 63423 packets, 0 missing, 0 bytes dropped |

**Not run:** nothing named.

## Findings

The data-rate item alone, C# and Python in turn on one unit over BLE, each run on a link of its
own 8 s or more after the one before. It follows [the morning's run](2026-12-17-windows11-laptop-hil-csharp-python.md), where C# lost
packets in 2 of 5.

- **On Shimmer3-BE69, C# lost packets in 2 of 7 runs and Python in 0 of 6.** Both losses were 32
  packets and 3 bytes in one gap, at 13.15 and 12.60 KiB/s. The first row is a single C# run from
  earlier in the morning.
- **On Shimmer3R-9A3F, neither lost anything in 10 runs each**, at 51 to 63 KiB/s, four times the
  Shimmer3's rate.
- **The day's count on BE69 is 4 of 12 for C# and 0 of 12 for Python.** With 2026-12-16's runs on
  Shimmer3-BE92, a Shimmer3 over BLE from this machine stands at 5 of 16 for C# and 0 of 14 for
  Python.
- **Every loss is 157 bytes**: 32 packets of 5 bytes less the 3 bytes that arrived, or 33 less 8.
  That fits one BLE notification lost whole. By the framer's rule, two notifications arriving out
  of order would count about 64 missing, not 32; that is read from the code and was not run.
- **So the loss is in C# on a Shimmer3, and not in C# on a Shimmer3R or in Python on either.**
  Where it happens was not established, and nothing was changed. Not looked at: how many
  notifications the C# handler is given, and where in the five seconds the gap falls.
- **One C# run on BE69 passed on 93 packets** (0.09 KiB/s). It opened on its second try, and no
  ACK to the test's stop could be told apart. The item fails on missing packets or dropped bytes
  and has no floor on the rate.
- **The BE69 set was planned as 15 runs each and stopped being a measurement at the seventh.**
  From 09:41 the unit answered on neither link: C# "the device's services could not be read:
  Unreachable" and Python "answered on none of its links for 180 s", nine times each. Those 18
  runs are not in the table. At 11:01 its Bluetooth Classic port did not open either, and no scan
  heard it. Its last run before that was whole, with the battery at 4.08 V. Whether it is off or
  hung was not established; nobody was at the bench.
- **Nothing was written to a unit.**
