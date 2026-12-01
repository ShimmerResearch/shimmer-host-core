# A Shimmer3's estimated RealTime on the four Base6 Shimmer3s, over Bluetooth Classic

- **When:** 2026-12-01
- **Commit:** `59f2dfa`, this branch's head (C ABI 33), the library built from it
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:**
  - Rust 1.99.0, the `rust-toolchain.toml` channel, with the GNU host (`x86_64-pc-windows-gnu`)
  - Python 3.10.11, with pyserial 3.5
- **Units:** the four Shimmer3s in the bench's Base6, one for each Bluetooth module and firmware a
  Shimmer3 shipped with, each on its Bluetooth Classic SPP COM port:

  | Unit | Device | LogAndStream | Radio | Rate |
  |---|---|---|---|---|
  | B8B6 | Shimmer3 | v1.01.014 | RN42 Ver 4.77 | 51.2 Hz |
  | D1E8 | Shimmer3 GSR+ (SR48-3-0) | v1.01.013 | RN42 Ver 6.15 | 128 Hz |
  | 67A0 | Shimmer3 IMU (SR31-9-1) | v1.01.013 | RN4678 V1.00.5 | 51.2 Hz |
  | A615 | Shimmer3 Bridge Amplifier+ (SR49-3-1) | v1.01.013 | RN4678 V1.23 | 51.2 Hz |

## Why

The bench check of the least-delay estimate
(`2026-12-01-windows11-laptop-estimate-by-least-delay.md`) ran over BLE on the two RN4678 units.
It left two things open:

- **The RN42 units:** they have no BLE, so no RN42 unit had run the estimate.
- **The arrival time:** it took each sample's `System_Timestamp` as its packet's arrival. That is
  the time the library stamped the sample with, which is when the host passed it the bytes that let
  it frame the packet. If framing waited on the next packet, both would be late by the same amount,
  and the check could not see it.

This run covers all four radios over Bluetooth Classic. It also times each packet where the serial
read returned, independently of the library.

## How

bench-tools `shimmer/hostcore-estimate-anchor.py` (ShimmerResearch/bench-tools#72). Each stream:

- **Opens** a Python `Session` on a pyserial link to the unit's SPP port. The handshake turns the
  1-byte link CRC on, the default.
- **Settings:** `sensor_clock_time=True`, and `auto_clock=False` so the library does not set the
  clock.
- **Streams:** `read_real_time_clock()`, then a 15 s stream on the unit's own configuration.
- **Arrival at the port:** the link's reader thread times each read as it returns, before the
  bytes go to the session. A packet's arrival is the read carrying its last byte.

Three streams per unit.

**Lateness against the device's clock** is measured as in the BLE run, from this script's own
timing of the clock read:

- **floor:** (before the read − the clock it returned) − the lowest (arrival − RealTime).
- **mid:** the floor plus half this script's round trip around the read.
- **The round trip:** the script times the read from its own thread, so its round trip includes the
  hop to the session's thread. Its floor is therefore the looser bound.

**Three placements** are compared, each as a constant offset from the device's own milliseconds:

- **old:** the first packet's `System_Timestamp`, the rule before the least-delay estimate;
- **new:** RealTime as the library gave it;
- **port:** the same rule fed the port-side arrivals in place of `System_Timestamp`.

## Clocks never set

B8B6 and D1E8 read about 19 minutes after 1970 (B8B6: 1,166,269 ms). Their clocks were never set
since their last reset; D1E8's was reset by a Base6 slot reset on 25 Nov.

- **With them as found** (`auto_clock=False`), the library placed all six streams on the host's
  clock (source `Host`, uncertainty NaN), as it should for a clock the status says was never set.
  The estimate was not exercised on them.
- **Set, then rerun:** with Mark's OK, they were run again with `auto_clock=True`. The library then
  set each clock to the PC's time at the handshake, as it does by default, and the streams below
  are those.

## Results, with the link CRC on

ms late against the device's clock, floor / mid:

| Unit | Stated (half RTT) | Old | New | Port |
|---|---|---|---|---|
| B8B6 | 14.0 | 8.8 / 22.6 | −8.4 / 5.4 | −9.1 / 4.7 |
| | 13.5 | 12.0 / 25.5 | −8.8 / 4.7 | −8.4 / 5.1 |
| | 21.0 | −3.4 / 17.7 | −17.0 / 4.2 | −16.8 / 4.3 |
| D1E8 | 9.5 | 18.1 / 28.1 | −6.7 / 3.3 | −6.1 / 3.9 |
| | 10.0 | 4.6 / 15.3 | −5.4 / 5.4 | −4.7 / 6.1 |
| | 9.0 | 4.9 / 14.9 | −5.7 / 4.4 | −5.1 / 5.0 |
| 67A0 | 9.5 | 33.0 / 42.6 | −7.3 / 2.2 | −7.1 / 2.5 |
| | 9.0 | 35.7 / 45.1 | −5.0 / 4.3 | −4.9 / 4.4 |
| | 9.0 | 36.0 / 45.5 | −7.1 / 2.4 | −6.7 / 2.9 |
| A615 | 12.0 | 7.9 / 20.6 | −10.2 / 2.5 | −9.9 / 2.8 |
| | 12.0 | 7.6 / 19.6 | −9.7 / 2.3 | −10.3 / 1.7 |
| | 13.0 | 7.3 / 20.3 | −11.2 / 1.9 | −11.1 / 2.0 |

- **Within the stated uncertainty:** the new placement in 12 of 12 streams, 1.9 to 5.4 ms late at
  the midpoint.
- **The old placement** was outside it in 11 of 12, 14.9 to 45.5 ms late at the midpoint. The
  twelfth, B8B6's third stream, had a 21 ms uncertainty.
- **The first packet** was 9.9 to 43.1 ms slower than the fastest of its half-second, and each
  stream moved that much earlier.
- **No framing lag with the CRC on:** each sample's `System_Timestamp` was within 1.7 ms of its
  packet's arrival at the port (median −0.4 ms, the two clocks' reading difference). The port-side
  placement was within 1 ms of the library's in every stream. So the BLE run's use of
  `System_Timestamp` as the arrival cost nothing: with the CRC on, a packet is framed on its own
  checksum and stamped by the read that carried it.
- **Spacing:** RealTime stepped exactly as the unit's own `Timestamp` did, across held and live
  samples, to 0.2 µs.

## With the link CRC off

One 15 s stream on 67A0 with `handshake_crc_mode=0`:

| Stated | Old | New | Port |
|---|---|---|---|
| 9.0 | 32.4 / 41.4 | 12.0 / 21.0 | −7.1 / 1.9 |

- **The result:** outside the stated uncertainty.
- **The cause:** with no checksum, the framer waits for the next packet's first byte before it
  frames one. A packet that ends a read is then stamped by the next read: `System_Timestamp` ran up
  to 74.8 ms after the port arrival (median 1.3 ms).
- **The fix:** placing the stream by each packet's own arrival puts it within the uncertainty, as
  the Port column shows.
- **Where it applies:** the CRC is off only on firmware before LogAndStream v0.13.7, which has the
  clock read but not SET_CRC, or for a host that sets `set_handshake_crc_mode(0)`. It is recorded on
  DEV-1134.
