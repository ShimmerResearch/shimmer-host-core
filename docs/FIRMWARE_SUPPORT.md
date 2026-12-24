# Firmware support

Which firmware the library takes, and what each release changes for a host. The library asks a
device only for what its firmware has. It refuses a call the firmware would not answer, or would
get wrong, before sending anything, and the result says why. A configuration offers only the
settings its firmware has. The rules live in the device model, where `model::Feature` holds a
Shimmer3's releases, and beside each feature. The pages linked here give each rule in full.

The firmware's own record of its releases is log-and-stream-common's
[release and versioning](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_RELEASE_AND_VERSIONING.md) and verisense-firmware's
[release and versioning](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_RELEASE_AND_VERSIONING.md).

## What is taken

| Firmware | Taken |
|---|---|
| LogAndStream on a Shimmer3 | Every release from v0.1.0 over Bluetooth ([below](#older-shimmer3-releases)), and from v1.01.003 over the dock |
| LogAndStream on a Shimmer3R | Every release |
| BtStream, SDLog | Refused, and not planned. They are separate firmwares, and the library is for LogAndStream |
| An SD file logged with SD sync | Refused ([SD data files](SHIMMER3_SD_CARD.md#sd-data-files)) |
| NeuroLynQ | Every Span and node firmware, told apart by hardware and firmware identifier ([below](#neurolynq)) |
| Verisense | Payload designs from v8 (firmware v1.02.073) are read, and the operational configuration is taken for each board and firmware ([Verisense](VERISENSE.md)) |

Some features are found by asking the device rather than by its version, because a build can carry
a feature before the release that names it. The event channel and audio each have a probe
([events and audio](SHIMMER3_EVENTS_AND_AUDIO.md)). The opt-in to a NACK (the firmware's refusal
of a command) for a refused log start works the same way: firmware without that feature NACKs the
opt-in ([logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card)).

## Shimmer3

Each row is the first LogAndStream release on a Shimmer3 with the features named. The version codes
are the Java driver's.

| Release | What a host gets | Where |
|---|---|---|
| v0.1.0 | Streaming, and streaming and logging together (START_SDBT, STOP_SDBT). Version code 3 | [Older releases](#older-shimmer3-releases), [streaming and logging](SHIMMER3_BLUETOOTH_SESSION.md#streaming-and-logging-together) |
| v0.3.0 | The expansion board read (version code 5), so the SR number can be written and read back | [The SR number](SHIMMER3_CONFIGURATION.md#the-sr-number) |
| v0.5.2 | The status read | [Older releases](#older-shimmer3-releases) |
| v0.5.4 | The configuration memory, the 3-byte timestamp, the SD logging commands and the clock read (version code 6), and with them `read_configuration` | [Configuration](SHIMMER3_CONFIGURATION.md) |
| v0.5.9 | The battery read | [The battery](SHIMMER3_BLUETOOTH_SESSION.md#the-battery) |
| v0.5.12 | The RTC error LEDs setting | |
| v0.5.16 | The configuration memory at flat addresses from 0. Earlier releases put it at 0x1800 | [Memory by address](SHIMMER3_CONFIGURATION.md#memory-by-address) |
| v0.6.7 | The calibration dump, and so `update_calibration_dump` and `calibration_dump` | [Editing a configuration](SHIMMER3_CONFIGURATION.md#editing-a-configuration) |
| v0.6.13 | The expansion board in an SD file's header | [SD data files](SHIMMER3_SD_CARD.md#sd-data-files) |
| v0.7.1 | Eight derived-sensor bytes. Earlier releases have three | |
| v0.7.12 | The SD error LEDs setting | |
| v0.9.6 | The low-power autostop setting | |
| v0.13.7 | Checksums (SET_CRC) and the Bluetooth module's version (version code 8) | [The checksum mode](SHIMMER3_BLUETOOTH_SESSION.md#the-checksum-mode) |
| v0.16.4 | The data-rate test | [The data-rate test](SHIMMER3_BLUETOOTH_SESSION.md#the-data-rate-test) |
| v0.16.6 | The command for the pressure sensor's coefficients (version code 9) | [Pressure coefficients](SHIMMER3_DEVICE_MODEL.md#pressure-coefficients-the-firmware-will-not-serve) |
| v1.00.003 | The factory test, and the expansion board's memory by address. This is log-and-stream-common's first release | [The factory test](SHIMMER3_BLUETOOTH_SESSION.md#the-factory-test) |
| v1.00.005 | The factory test's LED states suite | |
| v1.00.013 | DUMMY_COMMAND, which the stream keep-alive writes | [Keeping a stream awake on Android](SHIMMER3_BLUETOOTH_SESSION.md#keeping-a-stream-awake-on-android) |
| v1.00.017 | SET_FEATURE | [Logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card) |
| v1.01.003 | The dock protocol, which takes no earlier release | [The dock protocol](SHIMMER3_DOCKS.md#the-dock-protocol) |
| v1.01.004 | The names record, and rebooting on a disconnect to take new names | [The device's names](SHIMMER3_CONFIGURATION.md#the-devices-names) |
| v1.01.010 | The event channel | [The event channel](SHIMMER3_EVENTS_AND_AUDIO.md#the-event-channel) |

## Shimmer3R

| Release | What changes for a host | Where |
|---|---|---|
| v1.00.011 | Checksums can be turned on. Earlier releases drop them when sensing stops | [The checksum mode](SHIMMER3_BLUETOOTH_SESSION.md#the-checksum-mode) |
| v1.00.019 | A failed SD card test adds 0x40 to the factory test's mask. The library takes it out | [The factory test](SHIMMER3_BLUETOOTH_SESSION.md#the-factory-test) |
| v1.00.024 | A second status byte, which says whether USB is plugged in. From this release to v1.00.049, 2-byte checksums are refused | [The checksum mode](SHIMMER3_BLUETOOTH_SESSION.md#the-checksum-mode) |
| v1.00.027 | The dock's bootloader entry | [The dock protocol](SHIMMER3_DOCKS.md#the-dock-protocol) |
| v1.00.031 | The factory test's LED states suite | [The factory test](SHIMMER3_BLUETOOTH_SESSION.md#the-factory-test) |
| v1.00.046 | DUMMY_COMMAND, which the stream keep-alive writes | [Keeping a stream awake on Android](SHIMMER3_BLUETOOTH_SESSION.md#keeping-a-stream-awake-on-android) |
| v1.00.052 | SET_FEATURE | [Logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card) |
| v1.01.006 | On a board with a BMP581, the firmware refuses the pressure sensor's coefficients. The handshake goes on without them | [Pressure coefficients](SHIMMER3_DEVICE_MODEL.md#pressure-coefficients-the-firmware-will-not-serve) |
| v1.01.009 | The names record. SD transfer is refused on v1.01.009 and v1.01.010, which corrupt every block | [The device's names](SHIMMER3_CONFIGURATION.md#the-devices-names) |
| v1.01.011 | The SD card over Bluetooth | [The SD card over Bluetooth](SHIMMER3_SD_CARD.md#the-sd-card-over-bluetooth) |
| v1.01.022 | The Bluetooth module's update | [The module's update](SHIMMER3_BLUETOOTH_SESSION.md#the-bluetooth-modules-update-shimmer3r) |
| v1.01.025 | Builds cut from it may record audio, so the library asks the device | [Audio recording](SHIMMER3_EVENTS_AND_AUDIO.md#audio-recording) |
| v1.01.026 | The event channel, audio recording and the sound level | [Events and audio](SHIMMER3_EVENTS_AND_AUDIO.md) |
| v1.01.028 | A clock set while sensing is applied when sensing stops | [Setting the clock](SHIMMER3_BLUETOOTH_SESSION.md#the-devices-clock) |

## Verisense

| Firmware | What changes for a host | Where |
|---|---|---|
| v1.02.073 | Payload design v8, the earliest the library reads | [The files it logs](VERISENSE.md#the-files-it-logs) |
| v1.02.102 | A status the Java driver cannot read. The library reads it | [The reference](VERISENSE.md#the-reference) |
| v1.04.023 | Reading the BLE link's parameters and asking for its optimisation. A configuration offers `algo_hub` | [The session](VERISENSE.md#the-session), [the algorithm hub](VERISENSE.md#the-algorithm-hub) |
| v2.00.004 | Reading the calibration blob | [The calibration blob](VERISENSE.md#the-calibration-blob) |
| v2.00.006 | Writing the calibration blob | [The session's operations](VERISENSE.md#the-sessions-operations) |
| v2.00.012 | The factory test's numbering. Reports from earlier firmware read the same | [The factory test report](VERISENSE.md#the-factory-test-report) |
| v2.01.003 | On earlier firmware, the configuration's guard keeps Bluetooth on | [Messages, payloads and the configuration](VERISENSE.md#messages-payloads-and-the-configuration) |
| v2.02.000 | The firmware's own PPG, and the PPG block's sample count. The hub's PPG without `algo_hub`. The LSM6DSV's operating modes | [The firmware's own PPG](VERISENSE.md#the-firmwares-own-ppg), [the data blocks](VERISENSE.md#the-data-blocks), [the algorithm hub](VERISENSE.md#the-algorithm-hub), [the LSM6DSV's operating modes](VERISENSE.md#the-lsm6dsvs-operating-modes) |
| v2.02.001 | Sending the algorithm hub its firmware over USB. Over BLE any firmware takes it | [For production and service](VERISENSE.md#for-production-and-service) |

## NeuroLynQ

No NeuroLynQ rule depends on a firmware's version. The library tells the devices apart by the
hardware and firmware identifier in their version reply. A Span is hardware 7 with firmware
identifier 11. A node is firmware identifier 9, with a ShimmerGQ's hardware (56, 57) or a
Verisense's (61 to 68). What a ShimmerGQ and a Verisense node do differently, the library takes
from the hardware ([a node over its own link](NEUROLYNQ.md#a-node-over-its-own-link)).

It has run on the SR9 Span's v2.1.0 and the nRF52840 Span's v3.0.0, a ShimmerGQ's v1.1.1, and
ASM_NeuroLynQ v2.01.001 on a Verisense node.

## Older Shimmer3 releases

The library takes every LogAndStream release on a Shimmer3 over Bluetooth, not only v1.01.003 and
later. Over the dock, the oldest release it takes is v1.01.003.

### What each release is asked for

One ladder in the device model, `model::Feature`, holds the Java driver's version codes and each feature
with the release it came with. It comes from the driver's gates (ShimmerVerObject,
ShimmerBluetooth, ConfigByteLayoutShimmer3) and, where the driver is silent, from the firmware's
tags. The [Shimmer3 table](#shimmer3) gives each release's features.

A release is asked only for what it answers, in the driver's order. What a release lacks is refused
unsent, with a result that says why, and the configuration offers only the settings it has. The
oldest releases also differ in what the library reads:

- **Before v0.3.0 (version code 5):** no expansion board is read, and the sensors are the earlier
  IMU's.
- **Before v0.5.4 (version code 6):** there is no configuration memory. The calibration, the
  BMP180's (or BMP280's) coefficients and both ExG chips' registers are read by their own commands.
  The packet timestamp is 2 bytes, unwrapped on a 2^16 modulo.
- **Before v0.5.16:** the configuration is at 0x1800.
- **Before v0.7.1:** there are three derived-sensor bytes.

### Configuring a release before v0.5.4

Without the configuration memory, the library configures a release as the Java driver does
(ShimmerBluetooth.configureFromClone): one setting per command (`setting_commands`).

1. **The handshake** keeps what the inquiry and the ExG reads gave, in the configuration's layout
   (`DeviceModel::older_config`).
2. **`Configuration::of_older`** edits it. It offers only the settings that have a command: no
   names, no trial or Bluetooth settings, and no derived channels.
3. **`LogAndStreamProtocol::configure`** writes it. Each setting that changed goes out once, by its
   own command, in the driver's order: SET_SAMPLING_RATE, SET_ACCEL_SENSITIVITY, SET_GSR_RANGE,
   SET_MPU9150_GYRO_RANGE, SET_MAG_GAIN, SET_BMP180_PRES_RESOLUTION, the wide-range accel's
   SET_LSM303DLHC_ACCEL_HRMODE and SET_LSM303DLHC_ACCEL_LPMODE, SET_ACCEL_SAMPLING_RATE,
   SET_MPU9150_SAMPLING_RATE, SET_MAG_SAMPLING_RATE, SET_EXG_REGS for each chip,
   SET_INTERNAL_EXP_POWER_ENABLE, and SET_SENSORS last.
4. **Each command is acknowledged**, and its setting is taken into the model as the driver takes it.
   An INQUIRY then reads the settings and the channels back.

A NACK ends the commands there. Bytes that no command carries are refused unsent.

On v0.5.4 and later, `configure` is `write_configuration`. On an older release, three calls write
through `configure`:

- `set_sampling_rate` sets the rate in its settings.
- `write_configuration` takes the bytes as its settings.
- `write_exg_registers` puts the registers in them.

The trace `older_shimmer3_v0_5_3_commands_refused` records the rate and the registers written this
way, and whole configuration bytes that change what no command carries refused unsent.

*Added in C ABI 21, in every binding: `shimmer_host_core_logandstream_configure`, and
`config_new_from_older_device` for the settings to edit. Tests:
`tests/logandstream/older_firmware_*.rs`, against a device scripted after the firmware. Not yet run
on such a device.*
