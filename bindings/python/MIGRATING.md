# Moving from pyshimmer to shimmer-host-core

[pyshimmer](https://github.com/seemoo-lab/pyshimmer) is a third-party Python package for Shimmer3
sensors, under the GPLv3. shimmer-host-core is Shimmer's own: one device library for every language,
covering the Shimmer3 and the Shimmer3R over Bluetooth Classic, Bluetooth LE and USB. This guide maps
pyshimmer 1.0's calls to shimmer-host-core's, area by area, with an example for each.

## Install

```
pip install "shimmer-host-core[serial]"
```

- **`serial`** adds pyserial, for Bluetooth Classic and USB, as pyshimmer uses.
- **`ble`** adds bleak, for Bluetooth LE: `Session.ble(address)`. pyshimmer has no Bluetooth LE.
- **`pandas`** adds pandas, for SD files and streams as DataFrames.

The two packages import under different names (`pyshimmer` and `shimmer_host_core`), so they can be
installed side by side while you move.

## What works differently

- **Connecting does the setup.** `Session.serial(port)` opens the port and runs the handshake. It
  reads the sensor's identity, configuration and calibration, and returns once the sensor is ready.
  There is no `Serial` to make first, and no `initialize()`.
- **The sensor's clock is set when you connect,** and again before each logging start, to the
  computer's time. pyshimmer leaves the clock alone. To do the same, pass `auto_clock=False`: the
  clock then changes only when you call `set_real_time_clock`.
- **Channels have names,** the ones Consensys uses (`Timestamp`, `Accel_LN_X`, `Gyro_X` and on),
  rather than an `EChannelType`. A sample carries each channel twice, calibrated and raw.
  `s.channels` lists each channel's name, format and units.
- **Values come calibrated** with the sensor's own calibration, as in Consensys, beside the raw
  values. pyshimmer's stream gives raw values, and its SD reader converts some channels.
- **Timestamps are in milliseconds.** `Timestamp` calibrated is in milliseconds, and raw in the
  sensor's clock ticks, 32,768 a second. pyshimmer's SD reader gives seconds.
- **A refused or failed step raises `SessionError`,** where pyshimmer raises `CommandRefused`. A
  configuration write or a logging start also returns a result, whose `complete` says whether the
  sensor took all of it.
- **Files logged with SD sync are not read.** pyshimmer's SD reader lines them up on the
  master's clock. shimmer-host-core refuses them with `SdDataFileError`: Consensys PRO imports them.

## Stream over Bluetooth Classic

| pyshimmer 1.0 | shimmer-host-core |
|---|---|
| `Serial(port, DEFAULT_BAUDRATE)`, `ShimmerBluetooth(serial)`, `initialize()` | `Session.serial(port)` |
| `shutdown()` | `s.close()`, or leave the `with` block |
| `get_inquiry()`, `get_data_types()` | `s.sampling_rate` and `s.channels` |
| `add_stream_callback(handler)` | `Session.serial(port, on_sample=handler)`. The handler gets each sample's values, in the order of `s.channels` |
| `start_streaming()`, `stop_streaming()` | The same names; or `s.stream(seconds)`, which streams for that long and returns the samples |
| `packet[EChannelType.…]` | `values[s.channel_index("Accel_LN_X")]`, calibrated. Pass `Format.RAW` as its second argument for the raw value |
| `add_status_callback(handler)` | `Session.serial(port, on_event=handler)`, for its events of type `EventType.STATUS` (`DeviceStatus.of(event)`). `s.status` holds the latest |
| `send_ping()` | Nothing to do: the session keeps a quiet link awake on its own |

```python
from shimmer_host_core.logandstream import Session

with Session.serial("COM7") as s:           # macOS: /dev/cu.<name>; Linux: the /dev/rfcommN you bound
    print(s.identity)                       # the sensor, its firmware and its sampling rate
    x = s.channel_index("Accel_LN_X")       # calibrated; s.channels[x].units says in what
    for values in s.stream(2):              # two seconds of samples
        print(values[x])
```

The same with a handler, as pyshimmer's stream callback works. The handler runs on the session's
own thread, so keep it short:

```python
import time

from shimmer_host_core.logandstream import Session

received = []

with Session.serial("COM7", on_sample=received.append) as s:
    s.start_streaming()
    time.sleep(2)
    s.stop_streaming()
    x = s.channel_index("Accel_LN_X")

print(len(received), "samples; the last:", received[-1][x])
```

## Configure the sensor

| pyshimmer 1.0 | shimmer-host-core |
|---|---|
| `get_sampling_rate()` | `s.sampling_rate` |
| `set_sampling_rate(rate)` | `s.set_sampling_rate(rate)`, or `c.set_sampling_rate(rate)` in a configuration edit |
| `set_sensors(sensors)` | `c.set_sensor_enabled(key, on)` for each sensor, in a configuration edit. `c.sensors` lists the keys: `accel_ln`, `gyro`, `gsr` and on |
| `get_device_name()`, `set_device_name(name)` | `c.get_text("device_name")`, `c.set_text("device_name", name)` |
| `get_experiment_id()`, `set_experiment_id(name)` | `c.get_text("trial_name")`, `c.set_text("trial_name", name)` |
| `get_config_time()`, `set_config_time(time)` | `c.get("configuration_time")`, `c.set("configuration_time", time)` |
| `get_exg_register(chip)`, `set_exg_register(…)` | `c.exg_modes` and `c.set_exg_mode(index)`, in a configuration edit; or `s.write_exg_registers(registers)` for the registers' own bytes |
| `get_all_calibration()` | `s.calibrations`, as the session applies them; or `s.read_calibration_dump()` for the sensor's own bytes |

A configuration edit is written in one go. Open it, change what you need, then write its bytes:

```python
from shimmer_host_core.logandstream import Session

with Session.serial("COM7") as s:
    with s.edit_configuration() as c:
        c.set_sampling_rate(51.2)
        for key in c.sensors:               # these three on, every other sensor off
            c.set_sensor_enabled(key, key in ("accel_ln", "gyro", "gsr"))
        c.set_text("device_name", "Lab_01")
        c.set_text("trial_name", "Trial_A")
        result = s.write_configuration(c.bytes)
    print(result.complete, result.sampling_rate, result.message)
```

An edit follows the rules Consensys follows:
- **Sensors:** turning one on may turn off another it conflicts with. `set_sensor_enabled` returns a
  note for each such change, and raises `ValueError` for a sensor the sensor's board doesn't have.
- **The sampling rate** is corrected to one the sensor's clock can divide to.
- **What's left to check:** `c.problems` lists anything the configuration, as it stands, breaks, and
  `c.settings` lists every setting's key, label and options.

## The clock, the battery, the status and the firmware

| pyshimmer 1.0 | shimmer-host-core |
|---|---|
| `get_rtc()`, `set_rtc(seconds)` | `s.read_real_time_clock()`, `s.set_real_time_clock(ms)`: milliseconds since the Unix epoch. With no argument, `set_real_time_clock` sets the computer's time now |
| `get_battery_state(in_percent)` | `s.read_battery()`: its `volts`, `percent` and `charger_status` together |
| `get_status()` | `s.read_status()`: its `docked`, `sensing`, `sd_logging`, `streaming`, `sd_present` and the rest, by name |
| `get_firmware_version()` | `s.device_identity`: its `firmware_identifier`, `firmware_major`, `firmware_minor` and `firmware_internal`. `s.identity` sums it up as text |

```python
from datetime import datetime, timezone

from shimmer_host_core.logandstream import Session

with Session.serial("COM7") as s:
    battery = s.read_battery()
    print(f"{battery.volts:.2f} V, {battery.percent:.0f} %")
    print(s.read_status())
    print(datetime.fromtimestamp(s.read_real_time_clock() / 1000, timezone.utc))
    s.set_real_time_clock()                 # to the computer's time now
    print(s.device_identity)
```

## Log to the SD card

| pyshimmer 1.0 | shimmer-host-core |
|---|---|
| `start_logging()`, `stop_logging()` | The same names. Each returns a `LoggingResult`, and `s.read_status().sd_logging` says whether the sensor is logging |

```python
from shimmer_host_core.logandstream import Session

with Session.serial("COM7") as s:
    s.start_logging()
    print("logging:", s.read_status().sd_logging)
```

## The dock, over USB

| pyshimmer 1.0 | shimmer-host-core |
|---|---|
| `Serial(port, DEFAULT_BAUDRATE)`, `ShimmerDock(serial)` | `DockSession.usb(port)`. It sets the serial lines the dock needs, reads the sensor's MAC address, identity and configuration, and returns ready |
| `get_mac_address()` | `dock.mac_address`, as text: `"E747AA7D2F31"` |
| `get_rtc()`, `set_rtc(seconds)` | `dock.read_real_time_clock()`, `dock.set_real_time_clock(ms)`: milliseconds since the Unix epoch |
| `get_config_rtc()` | `dock.read_clock_set_time()` |
| `get_firmware_type()` | `dock.device_identity` |
| `get_infomem(address, length)` | `dock.read_configuration()`, the whole configuration; or `dock.edit_configuration()`, to read its settings by name |
| `get_exg_register(chip)` | `exg_modes` and `exg_mode` in `dock.edit_configuration()` |

```python
from shimmer_host_core.logandstream import DockSession

with DockSession.usb("COM12") as dock:      # the dock's serial port, or a Shimmer3R's USB-C port
    print(dock.mac_address, dock.device_identity)
    print(dock.read_real_time_clock())       # milliseconds since the Unix epoch
    with dock.edit_configuration() as c:
        print(c.get_text("device_name"), c.sampling_rate)
```

## SD files

| pyshimmer 1.0 | shimmer-host-core |
|---|---|
| `ShimmerReader(file)`, `load_file_data()` | `sd_file_dataframe(path)`, the whole file as a pandas DataFrame; or `SdDataFile`, which reads a file in chunks, without pandas |
| `reader.channels` | `df.columns`: `Timestamp_CAL`, `Timestamp_RAW`, `Accel_LN_X_CAL` and on |
| `reader.sample_rate` | `df.attrs["sampling_rate"]` |
| `reader[EChannelType.TIMESTAMP]` | `df["Timestamp_CAL"]`, in milliseconds |
| `reader[channel]` | `df["<name>_CAL"]` or `df["<name>_RAW"]`. `df.attrs["units"]` gives each column's units |
| A logging session's files, one at a time | `sd_session_dataframe(folder)`: the session's files (`000`, `001` and on) as one recording |
| `ShimmerReader(file, sync=True)` on a file logged with SD sync | Refused with `SdDataFileError`. Consensys PRO imports these |
| `reader.exg_reg1`, `reader.exg_reg2` | Not yet |

```python
from shimmer_host_core.logandstream.dataframe import sd_file_dataframe, sd_session_dataframe

df = sd_file_dataframe("000")
print(df.attrs["sampling_rate"], "Hz,", len(df), "samples")
print(df[["Timestamp_CAL", "Accel_LN_X_CAL"]].head())
seconds = df["Timestamp_CAL"] / 1000        # pyshimmer's timestamps were in seconds

session = sd_session_dataframe("Shimmer_2F31-000")   # every file of one logging session
print(session.attrs["files"])
```

A file one of these can't read raises `SdDataFileError`, saying why: a file logged with SD sync,
unsupported hardware or firmware, or a header cut short.

## The licence

shimmer-host-core is under the Shimmer Hardware Licence, in the package as `LICENSE`. It lets you
use, change and redistribute the package, under the conditions it sets out, but only for Shimmer
devices and the data they record. So it is not an open-source licence, as pyshimmer's GPLv3 is.

## Support

[Shimmer support](https://www.shimmersensing.com/support/).
