# The Lab Streaming Layer outlet (DEV-1648)

- **When:** 2026-12-01
- **Commit:** the commit that records this run, on main at `1282147`. It ran on `ccecefb`; the one change on main between them is to the root README
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200, its Intel AX201 Bluetooth
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`) and
    WinLibs gcc, for the library the tests load
  - Python 3.10.11, in a virtual environment with pytest 9.2.0, pylsl 1.19.1 (liblsl 1.18.0 from
    its wheel), bleak 3.1.0 and pyserial 3.5; and the same Python without pylsl
- **Units:**
  - Shimmer3-D1E8, GSR+ (SR48-3-0), LogAndStream v1.01.013, RN42 v6.15, over Bluetooth Classic,
    in a Base6 slot
  - Shimmer3R-10E0, IMU (SR31-11-1), LogAndStream v1.01.029, IF820 v1.4.18.18 test_251, over
    Bluetooth Classic, docked on the bench's USB hub
  - Shimmer3R-5307, IMU (SR31-11-1), LogAndStream v1.01.029, IF820 v1.4.16.16, over BLE, docked on
    the bench's USB hub

  Each streamed as it was configured: D1E8 at 128 Hz (GSR and battery), the Shimmer3Rs at 51.2 Hz
  (accel, gyro, mag, battery; 5307 also an internal ADC channel). No configuration was written.

## What changed

`shimmer_logandstream.lsl` (`bindings/python`), behind a new `[lsl]` extra: a Lab Streaming Layer
outlet over a `Session`, one LSL stream per device, and `python -m shimmer_logandstream.lsl` to
stream devices over BLE or Bluetooth Classic. No change to the core or the C ABI.

- **`describe`:** the stream's name (`Shimmer_XXXX`), type (`Sensor_Data`), `source_id` (the MAC),
  nominal rate, and its channels: the calibrated ones without the timing and host-side channels,
  each with its label, unit and type, and `desc/acquisition`.
- **`SampleClock`:** each sample's time on the device's clock, mapped to the host's by the lower
  envelope of the arrival delays: a line through each second's least delay over the last minute,
  never after the sample arrived, rising no faster than 1 ms a second. Its slope (the drift) is
  the median of the slopes between closed blocks at least 10 s apart, and is fitted only once the
  blocks span 30 s.
- **`Outlet`:** pushes each sample with its stamp, holding the first second back and stamping it
  with the settled offset; or stamps on arrival (`timestamps="arrival"`), as Consensys does.
- **Finding a BLE device:** by a name its scan shows, or, for a Shimmer's name, by the MAC digits
  the name ends with (`ble_target_matches`).

Two of these came from the bench, below: the drift fit's 10 s pairs and 30 s span (the first
version swung between +203 and +20 ppm in a unit's first 30 s), and finding a device by its name's
digits (the first version found no `Shimmer3R-5307`).

## The tests

| Suite | Command | Result |
|---|---|---|
| Core, built for the tests | `cargo +1.99.0-x86_64-pc-windows-gnu build --release` | built; not tested here (unchanged) |
| The LSL outlet, with pylsl | `python -m pytest tests/test_lsl.py -q` (in `bindings/python`) | 41 of 41: 7 `SampleClock` tests on simulated links (jitter, 80 ppm drift over ten minutes, no drift fitted from blocks too close together, bursts of 8 at 512 Hz, a 3 s stall, 500 lost samples, a new stream), 15 channel types, 11 BLE name matches, the recorded Shimmer3R and Shimmer3 described, 5 outlet tests through a stand-in for pylsl, and a recorded Shimmer3R's stream read back through a real LSL inlet on this machine (its metadata, every value, the stamps 1/51.2 s apart) |
| The LSL outlet, without pylsl | the same, on the system Python | 40 passed, the inlet test skipped (pylsl not installed) |
| Python, the whole suite | `python -m pytest -q` (in `bindings/python`, with pylsl) | 650 passed, on 3.10 |
| The command | `python -m shimmer_logandstream.lsl --help`; `... COM99 --seconds 2`; `... COM98 COM99 --name X` | the help; "cannot open COM99", exit 1; "--name names one stream", exit 2 |

**The new code was broken on purpose five times,** in a copy, and the tests run against each:

| Break | Failed |
|---|---|
| The clock's line no longer drops to a sooner sample | 3: the jitter test, the stall test, the outlet's device-clock test |
| No warm-up hold | 2: the warm-up test, the real inlet's spacing |
| Timing and host channels not left out | 4: both descriptions, the outlet's metadata, the real inlet's |
| No drift fit | 1: the drift test |
| The drift fitted before the blocks span 30 s | 1: the early-drift test |

## On the bench

`python -m shimmer_logandstream.lsl COM78 COM68 Shimmer3R-5307`: D1E8 and 10E0 by their paired
serial ports, 5307 by its BLE name. A second process stood in for LabRecorder: it resolved the
three streams by type, opened an inlet on each, and recorded every sample with its LSL timestamp
and when it was pulled (every 5 ms).

| Run | What | Result |
|---|---|---|
| 13:11 | 30 s, the three units | D1E8 and 10E0 connected; "no BLE device named Shimmer3R-5307* found". A scan showed 5307 (IF820 v1.4.16.16) and 10E0 advertising no name a Windows scan sees, where the test_254 units advertise `Shimmer3R-XXXX-BLE`. Fixed: a Shimmer's name finds it by the MAC digits it ends with |
| 13:16 | 30 s, the three units | All three streamed; every sample arrived, none lost, every stamp after the one before. The drift estimates swung (D1E8: +203, +38, +20 ppm at 10, 20 and 30 s). Fixed: the slope from closed blocks at least 10 s apart, fitted once they span 30 s |
| 13:19 | 300 s, device stamps (the default) | Below. The command exited 0 |
| 13:25 | 120 s, `--timestamps arrival` (Consensys's stamps) | Below. The command exited 0 |

Every sample of both long runs arrived, in order (counts against the nominal rate over the
recorded span: 37,248 of 37,246; 14,886 of 14,886; 14,885 of 14,885; and 14,168, 5,654 and 5,652
in the arrival run). No sample was lost, so a sample's index is its place in time, and each stream's
stamps can be held against a straight line through them:

| Stream | Stamps | From the line (ms): SD, p1, p99, worst | Consecutive stamps (ms): SD, least, most |
|---|---|---|---|
| D1E8, Classic, 128 Hz | device | 1.37, -1.9, 4.4, 5.1 | 0.02, 5.34, 7.9 |
| 10E0, Classic, 51.2 Hz | device | 0.71, -1.5, 1.4, 1.9 | 0.02, 17.97, 19.6 |
| 5307, BLE, 51.2 Hz | device | 0.14, -0.2, 0.6, 0.6 | 0.00, 19.24, 19.6 |
| D1E8 | arrival | 18.5, -35.9, 41.0, 71.5 | 19.5, 0.002, 78.3 |
| 10E0 | arrival | 18.7, -33.6, 47.3, 76.5 | 27.1, 0.003, 126.0 |
| 5307 | arrival | 5.9, -8.3, 21.1, 54.8 | 8.1, 0.021, 78.0 |

- **After the first 30 s** of the device run: SD 1.09 ms and worst 2.49 ms (D1E8), 0.70 and 1.88
  (10E0), 0.12 and 0.32 (5307).
- **The first 20 s over D1E8's RN42** were about 3 ms late on average (the mean distance from the
  line per 20 s: +2.8, then within ±2 ms). Its deliveries vary by up to 100 ms (the command's
  "delay over its shortest": median 43 to 46 ms, most 105 ms), and the clock went on finding faster
  ones after the first second's hold. The README says so, with `--warmup 20`.
- **The drift each clock settled on,** at the end: D1E8 -41.5 ppm, 10E0 -16.0, 5307 -3.6.
- **Every stamp was after the one before** in both runs, and LSL's `time_correction` read 0 (one
  machine).
- **The line itself is not the truth:** a device whose clock wanders against the PC's would also
  stray from it. This run cannot tell that apart from the clock's own error. Over Classic, the
  ±1 to 2 ms after the first 30 s is one or the other.

The metadata the stand-in read for each stream: name `Shimmer_XXXX`, type `Sensor_Data`, the MAC as
`source_id`, the nominal rate, and each channel's label, unit and type (D1E8: `GSR_Range`,
`GSR_Skin_Resistance` [kOhms], `GSR_Skin_Conductance` [uS], `Batt_Percentage` [%]).

## Not run here, and why

| What | Why |
|---|---|
| LabRecorder, and XDF files | Not installed here; a second process with liblsl's own inlets stood in for it |
| Against a reference clock | No shared event between the units and the PC, so the stamps were checked for regularity (against a straight line), not against the true time of each sample. Two units moved together (as DEV-31's tests did), or a sync pulse, is the check owed |
| A lost link | Not run. The command ends a stream whose link is lost; restarting it, LabRecorder should pick the stream up again by its `source_id` |
| A Shimmer3 over BLE (RN4678), more than three units at once | Not run |
| macOS, Linux | No run. pylsl's own library loading on Linux was not checked, so CI does not install pylsl yet and the inlet test would skip there |
| The other bindings | Unchanged |
