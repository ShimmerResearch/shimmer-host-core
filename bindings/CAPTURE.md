# Shimmer Capture, the same in every binding

Every binding ships an app on its own library, Shimmer Capture, and every one of them does the same
things, shows the same figures under the same names and writes the same files. Then a result from
one compares with a result from another: a stream that loses samples in one app and not in another
is the link or the platform, not the app. This is what they all do. Where an app does not do
something yet, its README says so.

| Binding | The app | Where it runs |
|---|---|---|
| TypeScript | `typescript/examples/capture` (Shimmer Capture, Rust) | Chrome and Edge: Web Bluetooth, Web Serial |
| Python | `python/examples/capture` (LogAndStream Capture) | Windows, macOS, Linux: bleak, the OS's serial ports |
| Android | `android/capture` (LogAndStream Capture) | Android 7.0 on |
| Swift | `swift/examples/Capture` (Shimmer Capture) | macOS 13 and iOS 16 on: CoreBluetooth; on macOS the serial ports too |

The protocol, the decoding and the calibration are the library's in every app. An app moves bytes
between a link and the library, and shows what the library reports. It has no Shimmer code of its
own.

## Devices and links

- **Several devices at once,** each on its own link with its own protocol. The figures are a row per
  device; the commands act on the device chosen, and Start, Stop and Disconnect also on all.
- **Each device once.** Connect on a device already connected, or connecting, only chooses its row
  and logs that it is: a second link to it would put two protocols on one device, each taking the
  other's replies for its own (BLE stacks allow it). A device whose session ended is connected again
  in its row's place.
- **BLE:** a scan lists the Shimmers in range by their advertised names (`Shimmer3-XXXX`,
  `Shimmer3R-XXXX-BLE`). The link finds the device's serial service among those it offers, the
  Shimmer3R's IF820 CYSPP or the Shimmer3's RN4678 transparent UART, as every binding's BLE link
  does.
- **Bluetooth Classic,** where the platform has it: the serial port the operating system makes for
  a paired device (a COM port on Windows, `/dev/cu.<name>` on macOS, `/dev/rfcomm<n>` on Linux; a
  Web Serial port in Chrome). iOS has none.
- **The recorded sensor:** a device that answers from the conformance traces, for trying the app
  with nothing on the desk. Its answers are those of `shimmer3r_session`, then
  `status_read_on_demand_while_ready`, `config_sampling_rate_written` and `data_rate_test`, the
  first that recorded a write answering it: a real Shimmer3R's side of a session (GSR+,
  LogAndStream v1.01.016, 51.2 Hz), with about 12 s of stream after a start. It answers what was
  recorded and nothing more, so a sampling-rate write completes but reads back 51.2 Hz.
- **Link options, where the platform has them,** shown as the platform names them: a short
  connection interval (Windows), the connection priority and the PHY (Android). Each app shows what
  it can read of its link: always the transport and the MTU, and the connection interval and PHY
  where the platform gives them.

## What each device shows

| Figure | What it is |
|---|---|
| Device | The advertised or paired name |
| Link | `BLE, MTU <n>` (with the interval and PHY where known), `Classic, <port>`, or `Recorded` |
| State | The library's state: DISCONNECTED, CONNECTING, READY, STARTING, STREAMING, STOPPING, FAILED, TESTING, CONFIGURING |
| Rate Hz | The sampling rate the device is configured for |
| Rx /s | Samples received in the last second |
| Samples | Samples received since the stream started |
| Missing | Samples missing, by gaps in the device's own timestamps: a step of more than one sampling period between consecutive `Timestamp` (calibrated, ms) values counts the samples that should have filled it, `round(step / period) - 1` |
| Reception | `received / (received + missing)`, in percent |
| PRR | `Packet_Reception_Rate_Trial` as the library reports it |
| Delay ms | Now and worst: each sample's arrival (`System_Timestamp`) minus its device time (`Timestamp`), less the least such difference so far. It grows when the link falls behind |
| Last sample | How long ago the last sample arrived; marked stalled after 1 s while streaming |
| Battery | `Batt_Percentage`, or the last BATTERY event's percent; `-` where neither is known |
| Link lost | Times the link was lost |
| Errors | ERROR events, with the last one's text |
| Data rate | The last data-rate test: KiB/s, packets missing and bytes dropped |
| Hardware / firmware | The INITIALISED summary, e.g. `Shimmer3R GSR+ (SR48-8-1), LogAndStream v1.01.025, 51.2 Hz, packet size 23` |

The chosen device also shows its battery (volts, percent, the charger's state) and its status (each
of the nine flags), from the last BATTERY and STATUS events.

## Commands

| Command | What it does | When |
|---|---|---|
| Connect | Opens the link and runs the handshake; a device already connected is only chosen | A device found |
| Read battery, Read status | `read_battery`, `read_status` | READY or STREAMING |
| Start, Stop | `start_streaming`, `stop_streaming` | READY; STREAMING |
| Record to CSV | Starts and stops a recording of the stream (below) | While streaming |
| Sampling rate | `set_sampling_rate` with 51.2, 102.4, 128, 204.8, 256, 512 or 1024 Hz; the result's rate and message shown | READY |
| Data-rate test | `start_data_rate_test` for 5, 10 or 30 s; progress as it runs; the result's KiB/s, packets missing, bytes dropped and message, and the steady rate counted from 1 s in | READY |
| Disconnect | Stops a stream, then `link_lost` and closes the link | Connected |
| Remove ended | Drops the rows of devices no longer connected | Any |

## The plot

The stream's channels, in panels by the start of their names (the library's names are the Java
driver's):

| Panel | Channels |
|---|---|
| Low-noise accel | `Accel_LN_*` |
| Wide-range accel | `Accel_WR_*` |
| Gyro | `Gyro_*` |
| Mag | `Mag_*` |
| Battery | `Battery` |
| Pressure | `Pressure_*` |
| Temperature | `Temperature_*`, `Skin_Temperature` |
| ADC | `Int_Exp_A<n>`, `Ext_Exp_A<n>` |
| ExG | `ExG1_CH*`, `ExG2_CH*`, `Test_CHIP*_CH*`, `ECG_*`, `EMG_*`, but not `*_Status<n>` |
| GSR | `GSR_*` |
| PPG | `PPG_A<n>`, `PPG<n>_A<n>` |
| Other | The rest, but the timestamps and the reception figures |

A window of 5, 10 or 30 s; calibrated or raw values; Clear. With several devices streaming, the plot
shows the chosen device.

A **Reception** chart shows, a point a second for each device, the samples received in that second,
and the reception and the worst delay over it, for up to ten minutes.

## Files

**A recording** is a CSV file per device and recording, named
`shimmer-<device>-<yyyy-mm-ddThh-mm-ss>.csv` (the device's name with anything but letters, digits,
`-` and `_` made `_`; the time the recording started, in UTC). Every channel the library decodes,
calibrated and raw, in its order: a row of names, a row of formats (`CAL` or `RAW`), a row of units,
then a row per sample. A value is written as JavaScript writes a number: the shortest text that reads
back to the same double, a whole number with no decimal point (`1420786`, `9.62`), NaN as `NaN`,
infinities as `Infinity` and `-Infinity`. It is saved when the recording stops, when the stream
stops, and when the link drops.

**The event log** lists what each device reported (errors, discards, battery, status, results) and
what the app did, with the time and the device's name. It can be filtered to errors, or warnings
and errors, and saved. **Copy summary** puts the devices' figures, the platform and the library's
version on the clipboard, for a bug report.

## Checked with no hardware

Each app has a check that drives every command against the recorded sensor and fails on any error:
connect and handshake, read battery and status, start, record and check the CSV's rows, stop, write
the sampling rate, run the data-rate test, disconnect, connect again. CI runs it.

## Later

What the library does that no app does yet: the configuration editor (`Configuration`: sensors,
ranges, ExG, names), SD logging start and stop, reading and setting the device's clock, and
importing the SD card's files (`SdDataFile`).
