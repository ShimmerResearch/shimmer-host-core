# C ABI 31 to 33 on units: the clock on a dock configuration write, RealTime, and reconnecting

- **When:** 2026-12-01
- **Commit:** main at `ccecefb` (C ABI 33). The native library was built from it with the GNU host
  (`cargo +1.99.0-x86_64-pc-windows-gnu build --release`), and the Python binding was used from the
  same tree.
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200; Python 3.10.11 with pyserial 3.5 and
  bleak 3.0.2; the laptop's own Bluetooth.
- **Units:**
  - Shimmer3R-3D0A: Shimmer3R IMU (SR31-11-1), LogAndStream v1.01.029, on its USB-C port and over
    BLE.
  - Shimmer3R-15BC: Shimmer3R GSR+ (SR48-8-2), v1.01.025, on its battery, over BLE.
  - Shimmer3-6217: Shimmer3 IMU (SR31-9-1), v1.01.011, in a single-slot dock.
  - Shimmer3-67A0: Shimmer3 IMU (SR31-9-1), v1.01.013, RN4678 V1.00.5, in a Base6, over BLE.
  - Shimmer3-A615: Shimmer3 Bridge Amplifier+ (SR49-3-1), v1.01.013, RN4678 V1.23, in a Base6, over
    BLE.

These are the hardware checks the three pull requests left owed: #166 (DEV-1642), #167 (DEV-1643)
and #168 (DEV-1484). Each was a short script over the Python binding.

## The clock on a dock configuration write (C ABI 31, DEV-1642)

**How:** through `DockProtocol` over the unit's dock port, driven by hand (connect, then each
request to its result).
1. Set the clock an hour behind the host's (`set_real_time_clock` with the wall clock less
   3,600,000 ms), and read it back.
2. Write the configuration the connect read, unchanged. No chunk differs, so nothing is written to
   the configuration.
3. Read the clock.
4. Repeat steps 1 to 3 with `set_clock_with_configuration(False)`.
5. Set the clock to the host's, and read it.

The device's clock less the host's is read from the REAL_TIME_CLOCK event against the host's clock
when it arrived.

| Unit | Port | Behind, before the write | Write's result | After the write | With the setting off, after the write |
|---|---|---|---|---|---|
| Shimmer3R-3D0A | USB-C (0483:5710), DTR asserted | −3600.001 s | `COMPLETE`: "the clock set to the wall clock, then already the device's; nothing written" | −0.001 s | −3600.001 s ("already the device's; nothing written") |
| Shimmer3-6217 | Single dock (FT2232), DTR deasserted | −3600.016 s | The same | −0.016 s | −3600.017 s |

The setting reads `True` by default on both. Each unit was left with its clock set to the host's
(−0.002 s and −0.017 s). Shimmer3-6217's clock had not been set before; it read 1,539 s since 1970.

## RealTime from the device's clock (C ABI 32, DEV-1643)

**How:** a `Session` over BLE with `sensor_clock_time=True` and the clock set at the handshake
(`auto_clock`, the default). Each unit was run twice:
- **Run A:** `read_real_time_clock()`, then stream for 10 s.
- **Run B:** a new session, then stream for 5 s with no clock read.

Each sample's RealTime is compared with the host's clock when it arrived. A sample arrives at its
device time, plus the device's offset from the host, plus the link's latency, which is never
negative. The clock read gives that offset to within half its round trip. So the lowest value of
(arrival − RealTime) gives a floor on how much later than the device's clock the RealTime values
are:

    RealTime late by at least = (host − device, from the clock read) − (round trip / 2) − min(arrival − RealTime)

| Unit, run A | Source | Stated uncertainty | Host − device at the read (round trip) | min / median (arrival − RealTime) | Late by at least |
|---|---|---|---|---|---|
| Shimmer3R-3D0A | EXACT | 0 | +34.2 ms (29 ms) | 35.0 / 42.9 ms | −15.3 ms: consistent with 0 |
| Shimmer3R-3D0A | EXACT | 0 | +18.2 ms (30 ms) | 18.4 / 26.5 ms | −15.4 ms: consistent with 0 |
| Shimmer3-67A0 | ESTIMATED | 22.0 ms | +51.2 ms (45 ms) | −8.0 / 21.1 ms | **36.7 ms** |
| Shimmer3-67A0 | ESTIMATED | 14.5 ms | +17.9 ms (29 ms) | −28.1 / 1.4 ms | **31.4 ms** |
| Shimmer3-67A0 | ESTIMATED | 15.0 ms | +18.5 ms (30 ms) | −27.7 / 3.5 ms | **31.3 ms** |
| Shimmer3-A615 | ESTIMATED | 22.5 ms | +53.2 ms (45 ms) | 12.3 / 39.8 ms | 18.6 ms (a floor only) |

**What held, in every run:**
- **Spacing:** samples were exactly one period apart (19.531 ms at 51.2 Hz), and RealTime never went
  backwards.
- **First sample:** the first RealTime equalled the timeline's `first_sample_ms`.
- **Shimmer3R:** placed EXACT, with a wrap margin of 256 s.
- **Shimmer3:** placed ESTIMATED.
- **Run B:** with no clock read since the handshake set the clock, every unit was placed on the HOST
  source, with NaN uncertainty.

**What did not hold.** On Shimmer3-67A0, all three run As placed RealTime later than the device's
clock by more than the stated uncertainty: by at least 31 to 37 ms, against 14.5 to 22 ms.
- **Why:** the estimated rule (log-and-stream-common `docs/SHIMMER3_TIMEKEEPING.md` §7.1) takes
  the first packet's arrival as the moment it was sampled. The rule carries half the clock read's
  round trip as the uncertainty. But the first packet's own delay, buffering at the stream's start
  included, adds to it, always in the same direction: later.
- **How big:** on these runs that delay was at least 31 to 37 ms beyond the stated uncertainty.
- **The firmware's own doc** names this delay for the host-anchored source, not for the estimated
  one.
- **Status:** the library follows the rule as written. What to change, the rule or the uncertainty
  it states, is open.

**The stale LN accel default warning (C ABI 30, DEV-1527) on units.**
- Shimmer3-67A0 and Shimmer3-A615 each gave `stale_ln_accel_default` at the handshake over BLE:
  both hold offset 2253 and sensitivity 92.
- Shimmer3R-3D0A gave none.

## Reconnecting after a lost link (C ABI 33, DEV-1484)

**How:**
1. Shimmer3R-15BC streamed at 128 Hz over BLE through a `Session`.
2. It was switched off by hand, left about ten seconds, and switched on.
3. A script drove a `Reconnector` with the default policy (tries at 1, 2, 4 and 8 s, then every 15 s,
   each allowed 30 s). Each try was a new `BleLink` and a new `Session`, allowed 20 s to open and 8 s
   for the handshake.
4. Once back, it read the status and sent what `plan_stream_resume` said.

| After the loss | What happened |
|---|---|
| 0 s | The link was lost: `LINK_LOST`, "the BLE link was lost", after 8,096 samples |
| 1.1 s | `START_ATTEMPT` 1, as the policy's first wait says |
| 21.1 s | Try 1 connected and the handshake passed: its open spanned the unit's time off and its boot. Then `FINISHED`, `CONNECTED` |
| 21.1 s | Status: not streaming, not logging. `plan_stream_resume(streaming before, no log before, ...)` gave `START_STREAMING` |
| 21.2 s | The stream started |
| 31.2 s | 1,261 samples in 10 s at 128 Hz, 99 % of nominal |

- **An earlier run that didn't count:** the same loss, and the same first try 1.1 s after it. That
  try failed after 20 s while the unit was still off, and the policy then said `ATTEMPT_FAILED`, next
  try in 2,000 ms. The script itself then stopped, on a misspelt action name. Fixed, the run above
  followed.
- **What the unit showed:** after the unit came back on, its LED flashed fast for a few seconds until
  the reconnect. That matches the Shimmer3R's "clock not set" warning: cyan at 5 Hz (log-and-stream-common
  `docs/SHIMMER3_LED_FEEDBACK.md` §3.1). The battery had been cut, and the reconnect's handshake set the
  clock.

## Not run here, and why

| What | Why |
|---|---|
| TypeScript's `ReconnectingSession` on a unit | Its links are Web Bluetooth and Web Serial, so it needs a browser and a person to pick the device. The policy and the resume plan it uses were run above through the Python binding, over the same C ABI |
| The other bindings | Every binding wraps the same C ABI calls, and their trace replays passed at each ABI. Only Python ran on units |
| RealTime with a missed counter wrap on a unit | It would need a gap in the stream of more than 512 s. The trace covers it |
| The dock configuration write through a base | Not run. The single dock and the base speak the same dock protocol on the Shimmer UART |
