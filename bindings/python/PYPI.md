# shimmer-host-core

Connect to Shimmer3 and Shimmer3R sensors from Python. Configure a sensor, stream its data, start
and stop logging to its SD card, and read the files it logs there.

The package runs on shimmer-host-core, Shimmer's device library. The library is written once, in
Rust, and Shimmer's package for each language binds the same library, so each behaves the same.

> **Pre-Alpha.** This is a Pre-Alpha release, and later releases may change its interface. Support
> is at Shimmer's discretion, under section 4, *API Support Policy*, of Shimmer's
> [Support Policy](https://www.shimmersensing.com/wp-content/uploads/2026/09/Shimmer-Support-Policy-0926.pdf).

## Install

```
pip install "shimmer-host-core[ble]"
```

- **Python:** 3.9 or later.
- **Platforms:** Windows (x64), macOS (Apple silicon and Intel), and Linux (x86_64 and aarch64,
  glibc 2.17 or later).
- **Dependencies:** none for the package itself. The `ble` extra adds
  [bleak](https://pypi.org/project/bleak/), for Bluetooth LE.

## Stream from a sensor

`Session` connects to a sensor, runs the handshake, and returns once the sensor is ready. Each call
returns once its step is done, or raises `SessionError`.

```python
from shimmer_host_core.logandstream import Session

with Session.ble("E8:CB:ED:5A:2F:31") as s:   # on macOS, the sensor's CoreBluetooth UUID
    print(s.identity)                         # the sensor, its firmware and sampling rate
    x = s.channel_index("Accel_LN_X")
    for values in s.stream(5):                # five seconds of samples
        print(values[x])
```

A session also writes the sensor's configuration, sets its clock, starts and stops logging, reads
its battery and status, and runs its factory self-test.

Bluetooth LE is built in. A `Session` runs on any link that has the same three coroutines (`open`,
`write` and `close`), so a host can supply a serial port for Bluetooth Classic or USB.

## Read a sensor's SD files

`SdDataFile` reads a file the sensor logged to its SD card, in chunks, so a long file need not be
held in memory. `SdSession` reads a logging session's files (`000`, `001` and on) as one recording.

```python
from shimmer_host_core import EventType
from shimmer_host_core.logandstream import SdDataFile

with SdDataFile() as f, open("000", "rb") as file:
    while chunk := file.read(1 << 16):
        for e in f.receive(chunk):            # a SAMPLE event per record
            if e.type is EventType.SAMPLE:
                print(e.values[f.channel_index("Timestamp")])
    f.finish()
```

A file logged with SD sync is refused with `SdDataFileError`. Consensys PRO imports those.

## Devices

- **Shimmer3:** every LogAndStream firmware release from v0.1.0, over BLE (on an RN4678 Bluetooth
  module), Bluetooth Classic and its dock.
- **Shimmer3R:** every LogAndStream firmware release, over BLE, Bluetooth Classic and USB-C.
- **Consensys Base6 and Base15 docks:** a slot routed to its sensor.

The package also holds support for Verisense and NeuroLynQ. That support is not released yet: it
has had no hardware test, and it may change.

## Licence

The Shimmer Hardware Licence, in the package as `LICENSE`. It lets you use, change and redistribute
the package, under the conditions it sets out, but only for Shimmer devices and the data they
record. So it is not an open-source licence.

## Support

[Shimmer support](https://www.shimmersensing.com/support/).
