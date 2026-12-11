# Firmware support

Which firmware the library takes, and what each release changes for a host. The library asks a
device only for what its firmware has. It refuses a call the firmware would not answer, or would
get wrong, before sending anything, and the result says why. A configuration offers only the
settings its firmware has. The rules live in the device model (`model::Feature` holds a Shimmer3's
releases) and beside each feature, and the pages linked here give each one in full.

The firmware's own record of its releases is log-and-stream-common's
[release and versioning](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_RELEASE_AND_VERSIONING.md) and verisense-firmware's
[release and versioning](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_RELEASE_AND_VERSIONING.md).

## What is taken

| Firmware | Taken |
|---|---|
| LogAndStream on a Shimmer3 | Every release from v0.1.0 over Bluetooth ([below](#older-shimmer3-releases)), and from v1.01.003 over the dock |
| LogAndStream on a Shimmer3R | Every release |
| BtStream, SDLog | Refused, and not planned: the library is for LogAndStream |
| An SD file logged with SD sync | Refused ([SD data files](SHIMMER3_SD_CARD.md#sd-data-files)) |
| Verisense | Payload designs from v8 (firmware v1.02.073) are read; the operational configuration for each board and firmware ([Verisense](VERISENSE.md)) |

Some behaviour is found by asking the device rather than by its version, because a build can carry
a feature before the release that names it: the event channel and audio each have a probe
([events and audio](SHIMMER3_EVENTS_AND_AUDIO.md)). The opt-in to a refused log start's NACK is
NACKed by firmware without it
([logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card)).

## Shimmer3

Each row is the first LogAndStream release on a Shimmer3 with what it names. The version codes are
the Java driver's.

| Release | What a host gets | Where |
|---|---|---|
| v0.1.0 | Streaming, and streaming and logging together (START_SDBT, STOP_SDBT); version code 3 | [Older releases](#older-shimmer3-releases), [streaming and logging](SHIMMER3_BLUETOOTH_SESSION.md#streaming-and-logging-together) |
| v0.3.0 | The expansion board read (version code 5), and so the SR number written and read back | [The SR number](SHIMMER3_CONFIGURATION.md#the-sr-number) |
| v0.5.2 | The status read | [Older releases](#older-shimmer3-releases) |
| v0.5.4 | The configuration memory, the 3-byte timestamp, the SD logging commands and the clock read (version code 6); `read_configuration` | [Configuration](SHIMMER3_CONFIGURATION.md) |
| v0.5.9 | The battery read | [The battery](SHIMMER3_BLUETOOTH_SESSION.md#the-battery) |
| v0.5.12 | The RTC error LEDs setting | |
| v0.5.16 | The configuration memory at flat addresses, from 0 (at 0x1800 before) | [Memory by address](SHIMMER3_CONFIGURATION.md#memory-by-address) |
| v0.6.7 | The calibration dump, and so `update_calibration_dump` and `calibration_dump` | [Editing a configuration](SHIMMER3_CONFIGURATION.md#editing-a-configuration) |
| v0.6.13 | The expansion board in an SD file's header | [SD data files](SHIMMER3_SD_CARD.md#sd-data-files) |
| v0.7.1 | Eight derived-sensor bytes (three before) | |
| v0.7.12 | The SD error LEDs setting | |
| v0.9.6 | The low-power autostop setting | |
| v0.13.7 | Checksums (SET_CRC) and the Bluetooth module's version (version code 8) | [The checksum mode](SHIMMER3_BLUETOOTH_SESSION.md#the-checksum-mode) |
| v0.16.4 | The data-rate test | [The data-rate test](SHIMMER3_BLUETOOTH_SESSION.md#the-data-rate-test) |
| v0.16.6 | The pressure sensor's coefficients command (version code 9) | [Pressure coefficients](SHIMMER3_DEVICE_MODEL.md#a-firmware-that-will-not-serve-the-pressure-sensors-coefficients) |
| v1.00.003 | The factory test, and the expansion board's memory by address (log-and-stream-common's first release) | [The factory test](SHIMMER3_BLUETOOTH_SESSION.md#the-factory-test) |
| v1.00.005 | The factory test's LED states suite | |
| v1.00.013 | DUMMY_COMMAND, which the stream keep-alive writes | [Keeping a stream awake on Android](SHIMMER3_BLUETOOTH_SESSION.md#keeping-a-stream-awake-on-android) |
| v1.00.017 | SET_FEATURE | [Logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card) |
| v1.01.003 | The dock protocol's floor | [The dock protocol](SHIMMER3_DOCKS.md#the-dock-protocol) |
| v1.01.004 | The names record, and rebooting on a disconnect to take new names | [The device's names](SHIMMER3_CONFIGURATION.md#the-devices-names) |

No Shimmer3 release has the event channel yet.

## Shimmer3R

| Release | What changes for a host | Where |
|---|---|---|
| v1.00.011 | Checksums can be turned on. Earlier releases drop them when sensing stops | [The checksum mode](SHIMMER3_BLUETOOTH_SESSION.md#the-checksum-mode) |
| v1.00.019 | A failed SD card test adds 0x40 to the factory test's mask; the library takes it out | [The factory test](SHIMMER3_BLUETOOTH_SESSION.md#the-factory-test) |
| v1.00.024 | A second status byte, carrying USB. 2-byte checksums are refused from here to v1.00.049 | [The checksum mode](SHIMMER3_BLUETOOTH_SESSION.md#the-checksum-mode) |
| v1.00.027 | The dock's bootloader entry | [The dock protocol](SHIMMER3_DOCKS.md#the-dock-protocol) |
| v1.00.031 | The factory test's LED states suite | [The factory test](SHIMMER3_BLUETOOTH_SESSION.md#the-factory-test) |
| v1.00.046 | DUMMY_COMMAND, which the stream keep-alive writes | [Keeping a stream awake on Android](SHIMMER3_BLUETOOTH_SESSION.md#keeping-a-stream-awake-on-android) |
| v1.00.052 | SET_FEATURE | [Logging to the SD card](SHIMMER3_BLUETOOTH_SESSION.md#logging-to-the-sd-card) |
| v1.01.006 | Refuses the pressure sensor's coefficients on a board with a BMP581; the handshake goes on without them | [Pressure coefficients](SHIMMER3_DEVICE_MODEL.md#a-firmware-that-will-not-serve-the-pressure-sensors-coefficients) |
| v1.01.009 | The names record. SD transfer is refused on v1.01.009 and v1.01.010, which corrupt every block | [The device's names](SHIMMER3_CONFIGURATION.md#the-devices-names) |
| v1.01.011 | The SD card over Bluetooth | [The SD card over Bluetooth](SHIMMER3_SD_CARD.md#the-sd-card-over-bluetooth) |
| v1.01.022 | The Bluetooth module's update | [The module's update](SHIMMER3_BLUETOOTH_SESSION.md#the-bluetooth-modules-update-shimmer3r) |
| v1.01.025 | Builds cut from it may record audio, so the library asks the device | [Audio recording](SHIMMER3_EVENTS_AND_AUDIO.md#audio-recording) |
| v1.01.026 | The event channel, audio recording and the sound level | [Events and audio](SHIMMER3_EVENTS_AND_AUDIO.md) |
| v1.01.028 | A clock set while sensing is applied when sensing stops | [What C ABI 27 adds](SHIMMER3_BLUETOOTH_SESSION.md#what-c-abi-27-adds) |

## Verisense

| Firmware | What changes for a host | Where |
|---|---|---|
| v1.02.073 | Payload design v8, the earliest the library reads | [The files it logs](VERISENSE.md#the-files-it-logs) |
| v1.02.102 | A status the Java driver cannot read; the library reads it | [The reference](VERISENSE.md#the-reference) |
| v1.04.023 | The BLE link's parameters read and its optimisation asked for; `algo_hub` offered | [The session](VERISENSE.md#the-session), [the algorithm hub](VERISENSE.md#the-algorithm-hub) |
| v2.00.004 | The calibration blob, read | [The calibration blob](VERISENSE.md#the-calibration-blob) |
| v2.00.006 | The calibration blob, written | [The session's operations](VERISENSE.md#the-sessions-operations) |
| v2.00.012 | The factory test's numbering (earlier reports read the same) | [The factory test report](VERISENSE.md#the-factory-test-report) |
| v2.01.003 | Before it, the configuration's guard keeps Bluetooth on | [Messages, payloads and the configuration](VERISENSE.md#messages-payloads-and-the-configuration) |
| v2.02.000 | The firmware's own PPG, and the PPG block's sample count | [The firmware's own PPG](VERISENSE.md#the-firmwares-own-ppg), [the data blocks](VERISENSE.md#the-data-blocks) |

## Older Shimmer3 releases

**Older Shimmer3 releases**: every LogAndStream release on a Shimmer3 is taken, not only v1.01.003
and later. One ladder in the model (`model::Feature`) holds the Java driver's version codes and each
feature with the release it came with, from the driver's gates (ShimmerVerObject, ShimmerBluetooth,
ConfigByteLayoutShimmer3) and, where it is silent, the firmware's tags. A release is asked only for
what it answers, in the driver's order: no expansion board before v0.3.0 (version code 5, the earlier
IMU then); before v0.5.4 (code 6) no configuration memory, so the calibration, the BMP180's (or
BMP280's) coefficients and both ExG chips' registers are read by their own commands, and the packet
timestamp is 2 bytes, unwrapped on a 2^16 modulo; the configuration at 0x1800 before v0.5.16; three
derived-sensor bytes before v0.7.1; the status from v0.5.2, the battery from v0.5.9, the calibration
dump from v0.6.7, checksums and the module's version from v0.13.7 (code 8), the pressure command
from v0.16.6 (code 9), the data-rate test from v0.16.4 and the factory test from v1.00.003. What a
release lacks is refused unsent, its result saying why, and the configuration offers only the
settings it has.

A release before v0.5.4 is configured as the Java driver configures it without the configuration
memory (ShimmerBluetooth.configureFromClone), one setting per command (`setting_commands`). The
handshake keeps what the inquiry and the ExG reads gave in the configuration's layout
(`DeviceModel::older_config`), `Configuration::of_older` edits it, offering only the settings that
have a command (no names, trial or Bluetooth settings, no derived channels), and
`LogAndStreamProtocol::configure` writes it. Each setting that changed goes out by its own command,
once and in the driver's order: SET_SAMPLING_RATE, SET_ACCEL_SENSITIVITY, SET_GSR_RANGE,
SET_MPU9150_GYRO_RANGE, SET_MAG_GAIN, SET_BMP180_PRES_RESOLUTION, the wide-range accel's
SET_LSM303DLHC_ACCEL_HRMODE and _LPMODE, SET_ACCEL_SAMPLING_RATE, SET_MPU9150_SAMPLING_RATE,
SET_MAG_SAMPLING_RATE, SET_EXG_REGS for each chip, SET_INTERNAL_EXP_POWER_ENABLE and SET_SENSORS
last. Each is acknowledged and taken into the model as the driver takes it, then an INQUIRY reads
the settings and the channels back. A refusal (NACK) ends the commands there, and bytes no command
carries are refused unsent. On v0.5.4 and later `configure` is `write_configuration`.
`set_sampling_rate`, `write_configuration` and `write_exg_registers` write through it on such a
release: the rate set in its settings, the bytes taken as its settings, the registers put in them
(`older_shimmer3_v0_5_3_commands_refused` records the rate and the registers written so, and whole
configuration bytes that change what no command carries refused unsent). Through C ABI 21, in every binding:
`shimmer_host_core_configure`, and `config_new_from_older_device` for the settings to edit.

Checked against a device scripted after the firmware (`tests/older_firmware_*.rs`); not yet run on
such a device. BtStream and SDLog, separate firmwares, are refused, and are not planned: this library
is for LogAndStream. The dock keeps v1.01.003 as its floor.
