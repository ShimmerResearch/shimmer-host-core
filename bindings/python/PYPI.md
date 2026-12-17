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
pip install "shimmer-host-core[ble,serial]"
```

- **Python:** 3.9 or later.
- **Platforms:** Windows (x64), macOS (Apple silicon and Intel), and Linux (x86_64 and aarch64,
  glibc 2.17 or later).
- **Dependencies:** none for the package itself. Each extra adds what one part needs:
  - `ble`: [bleak](https://pypi.org/project/bleak/), for Bluetooth LE;
  - `serial`: [pyserial](https://pypi.org/project/pyserial/), for Bluetooth Classic and USB;
  - `pandas`: [pandas](https://pypi.org/project/pandas/), to read data into DataFrames.

## Stream from a sensor

`Session` connects to a sensor, runs the handshake, and returns once the sensor is ready. Each call
returns once its step is done, or raises `SessionError`.

```python
from shimmer_host_core.logandstream import Session

with Session.ble("E8:CB:ED:5A:2F:31") as s:   # or Session.serial("COM7"), over Bluetooth Classic
    print(s.identity)                         # the sensor, its firmware and sampling rate
    x = s.channel_index("Accel_LN_X")
    for values in s.stream(5):                # five seconds of samples
        print(values[x])
```

On macOS, `Session.ble` takes the sensor's CoreBluetooth UUID. `Session.serial` takes the serial
port the operating system made for the paired sensor: `COM7` on Windows, `/dev/cu.Shimmer3R-86F8`
on macOS, `/dev/rfcomm0` on Linux. A `Session` also runs on any other link that has the same three
coroutines (`open`, `write` and `close`).

A session also writes the sensor's configuration, sets its clock, starts and stops logging, reads
its battery and status, and runs its factory self-test. With the `pandas` extra,
`s.stream_dataframe(5)` returns the samples as a DataFrame, a column per channel.

## A sensor on USB, or in its dock

`DockSession` talks to a Shimmer3R through its USB-C port, or to a Shimmer3 in its dock, with the
`serial` extra. It reads and sets the sensor's clock, reads its battery, and reads and writes its
configuration.

```python
from shimmer_host_core.logandstream import DockSession

with DockSession.usb("COM5") as dock:         # returns once the sensor is ready
    print(dock.mac_address, dock.device_identity)
    dock.set_real_time_clock()                # to this computer's clock
```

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

With the `pandas` extra, `sd_file_dataframe("000")` reads one file into a DataFrame, and
`sd_session_dataframe(folder)` a session's files.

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
