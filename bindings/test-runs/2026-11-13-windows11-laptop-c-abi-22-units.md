# C ABI 22 on Shimmer3Rs on LogAndStream v1.01.026: Python LogAndStream Capture's check over BLE and Bluetooth Classic, and the event markers live

- **When:** 2026-11-13
- **Commit:** `fb2d4f6`, the C ABI 22 branch
- **Where:** a Windows 11 laptop (Intel Core i7-12700H), Windows 11 Pro 10.0.26200
- **Toolchains:** Python 3.14.5 with bleak; the library 0.1.0 (ABI 22), release build
- **Units:**
  - s3r-2f31: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, CYW20820 app v01.04.16.16
  - s3r-86f8: Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.026, CYW20820 app v01.04.16.16
  - Both on USB (docked) throughout.

## The check (`python examples/capture --check <unit>`), which writes nothing to a unit

| Unit and link | Result |
|---|---|
| 2F31, BLE | every step ok but the SD card's |
| 86F8, BLE | every step ok but the SD card's |
| 2F31, Classic (COM32) | every step ok but the SD card's |
| 86F8, Classic (COM36) | every step ok but the SD card's |

In each of the four:
- **The probes:** at READY, the audio probe answered by the version without asking, and the event probe acknowledged. Both said yes.
- **The two status reads:**
  - event status: inputs 0x00, state 0x00, next seq 0, nothing dropped or lost;
  - audio status: mode 0, Off, no fault, zero counters.
- **The rest:**
  - a 10 s stream at 51.2 Hz with 0 samples missing, recorded and checked;
  - the configuration listed (31 settings, 13 sensors, no problems) and the calibrations read;
  - the data-rate test with 0 missing;
  - the Bluetooth module's version, the MAC, the clock, the clock drift;
  - a disconnect and a reconnect, the probes again yes.
- **The SD card failed** in each, refused by the library: "the card is unavailable: the device is docked or on USB". Both units were on USB. This is the bench, not this change.

## The event markers live (`markers_live.py`, Capture's own `DeviceSession`, a scratch script)

On 2F31 over BLE:
1. Connected; both probes yes.
2. Markers on, acknowledged.
3. The inputs' state record arrived at once: sequence 0, "Initial state", none lost.
4. Over 5 s nothing else arrived: the button was not pressed and no TTL input is wired.
5. The event status, read while on: streaming, next seq 1.
6. Markers off, acknowledged.

Nothing was written to the unit's configuration.

## Not run, and why

| What | Why |
|---|---|
| A unit on older firmware: did it still connect with the probe sent at READY? | the two Shimmer3s on the bench (BE69 on COM25, 3E36 on COM43) did not open: "the semaphore timeout period has expired", the unit off or out of range |
| A button press or a TTL edge recorded | needs Button Mode set to record presses (a configuration write) and a person at the unit, or a TTL source |
| The configuration write of byte 232's and 233's settings, and an audio recording | writes the unit's configuration; left out of a no-write run |
| The other bindings' apps on these units | this run is Python's Capture only |

## Findings

Nothing failed but the SD card, which the units being on USB explains.
