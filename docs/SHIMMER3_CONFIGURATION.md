# Shimmer3 and Shimmer3R: configuration

A Shimmer3 or Shimmer3R keeps its settings in its configuration memory (InfoMem, 384 bytes as a host
sees them), its calibrations in a calibration dump, and its board identity and advertised names in
its expansion board's EEPROM. This page covers reading and writing all three. `Configuration` edits
the bytes as the Java driver does. The protocol then writes only the 128-byte chunks that changed,
and reads them back.

The layouts are the firmware's: log-and-stream-common's
[configuration memory](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md), [calibration](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CALIBRATION.md)
and [EEPROM memory map](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_EEPROM_MEMORY_MAP.md). The code is `src/logandstream/configure.rs`,
`src/logandstream/settings.rs`, `src/logandstream/sensor_rules.rs`, `src/logandstream/exg.rs`, `src/logandstream/names.rs` and
`src/logandstream/expansion_board.rs`. A Shimmer3 before LogAndStream v0.5.4 has no configuration memory. It is
configured one setting per command instead (`src/logandstream/setting_commands.rs`):
[Older Shimmer3 releases](FIRMWARE_SUPPORT.md#older-shimmer3-releases).

## Writing the sampling rate

`set_sampling_rate` sets the sampling rate as the Java driver's
`writeShimmerAndSensorsSamplingRate` does (`src/logandstream/configure.rs`). The rate is corrected to one the
device's clock divides to, and every sensor's own rate is re-derived so that each enabled sensor
keeps up. The driver regenerates the whole configuration when it writes. The library instead edits
the change into the bytes the device holds, so that nothing else moves.

Only the changed 128-byte chunks are written (SET_INFOMEM), with the driver's pauses after each.
Then, as in the handshake, the configuration and the calibration dump are read back and the device
asked for its channels again. The state is CONFIGURING meanwhile. The write ends with an INITIALISED
(the channels may have changed) and one CONFIGURATION_RESULT. A device logging to its SD card
refuses the write.

*Added for DEV-1256. Checked against the bytes the driver writes for 14 configurations at 36 rates,
on the fields the change owns (`tests/data/java_config_sampling_rate.txt`, made by
`tools/java-reference`). Run live on Windows: a Shimmer3R over BLE set to 51.2 Hz and 512 Hz, and a
Shimmer3 over Classic likewise, each streamed at the new rate as its own timestamps measure it, then
set back.*

## Configuration bytes from the host

`write_configuration` writes the bytes a host built, as the Java driver's `writeConfigBytes` does.
A host with its own device model can then configure through the library: Consensys's Java
`ShimmerObject`, for one, keeping its configuration screens. The host starts from what the library
read:

- **`configuration`**: the 384 bytes the device holds;
- **`device`**: its hardware version, firmware and expansion board, which the Java's
  `configBytesParse` needs.

The bytes go through the same write as the sampling rate: the changed chunks, the read-back,
INITIALISED and one CONFIGURATION_RESULT, refused while logging. The library does not check what the
host changed. The device corrects what it must, and the result counts the bytes it stored other than written.
Bytes of another length fail the protocol, as any argument a call does not take does.

*Added in C ABI 6. Checked against the Java driver: for each of the 36 rates, the bytes its
`configBytesGenerate` writes, written as they are, leave the recorded Shimmer3R holding exactly
those bytes, at the rate the driver's divider gives.*

## Editing a configuration

A `Configuration` (`src/logandstream/configure.rs`; a `ShimmerLogAndStreamConfiguration` handle in the C ABI) is a device's
configuration bytes under edit: a connected device's, or bytes read some other way with the device's
versions and board. It changes them as the Java driver does. The host then writes them with
`write_configuration`.

### Settings by name

`src/logandstream/settings.rs` and `src/logandstream/exg.rs` give these by name, each with the Java driver's label and options
for the device:

- every sensor's range, rate and mode;
- the pressure resolution, GSR range and expansion power;
- the Bluetooth, SD logging and trial settings, and the device and trial names;
- the ExG chips' gains, rate, reference, lead-off and respiration settings.

A range change writes the device's own calibration for the new range into its block, as the driver
does, and for a Shimmer3's mag as it does not (below): the firmware copies the blocks into its
calibration dump. SD sync's settings are not offered.

Two settings depart from the driver, which sets both, because the firmware clears both on every
configuration it takes (`ShimConfig_checkAndCorrectConfig`):

- **The TCXO** is not offered, as no firmware build supports one. `apply_tcxo_rule` clears it
  before a write.
- **Single Touch Start** is read and not set, as deprecated: no release is built with it.

Four more depart from the driver where it is wrong against the firmware (DEV-1798):

- **The Shimmer3R's LIS2DW12 in a low-power mode** takes the slowest rate that keeps up with the
  sampling rate, up to 200 Hz, the most those modes give: the firmware's own ladder
  (`ShimConfig_lis2dw12OdrForFreq`). The driver sets code 1, which is 1.6 Hz in those modes, at any
  sampling rate. Firmware from LogAndStream v1.01.014 raises that rate itself; earlier firmware
  streams each reading many times over. This holds when the mode is set, and when the sampling
  rate is set in it.
- **A Shimmer3's LSM303AH** takes a rate code of the other power mode, and that mode with it. The
  firmware runs codes 1-7 as high-resolution rates and 11-15 as low-power rates, whatever the
  low-power bit holds (`LSM303AHTR_accelInit`). The driver's correction, the current mode's
  fastest, is a rate nobody asked for. Codes 8-10 are in both modes and keep the mode: out of
  low-power mode they are 1600, 3200 and 6400 Hz. A host still sets the mode before the rate:
  setting the mode re-derives the rate from the sampling rate, as the driver does for every part,
  so a rate set first does not stay. The older LSM303DLHC and the Shimmer3R's LIS2DW12 keep the driver's corrections,
  as each part runs them.
- **Leaving "As before" for another button mode** keeps what undock did. In "As before", undock
  starts logging when Start Logging On Button Press is off. Out of it, only the log triggers start
  it, and the firmware has cleared them. So, unless the host has set them, the triggers become
  "Host command or undock" where undock started logging, and "Host command only" where it did not.
  The driver leaves them at "Host command only", so undock stops starting logging. Only the change
  that leaves "As before" carries this, and only on a device read in it: one set to "As before"
  and back keeps its triggers, and a later change of mode leaves them. Triggers the byte holds in
  "As before" are kept too: a device in it reads with them cleared, so they are a device's from
  another mode or a host's, in bytes a configuration was made from again. Back in "As before", the
  triggers this carried are cleared, as the firmware clears them.
- **A Shimmer3's LSM303DLHC mag range change** writes the device's calibration for the new range
  into the mag's block, as the other range changes do. That is its calibration dump's record; else,
  at the range the bytes were read with, the block they hold; else the range's default. Turning the
  mag off sets range 1, and its block with it. The driver leaves the block as it was:
  `SensorLSM303DLHC.setLSM303MagRange` updates the wide-range accel's calibration in use, not the
  mag's. The firmware stores the block under the range written with it
  (`ShimCalib_configBytesWriteToCalibDump`), so the old range's calibration would replace the new
  range's in the dump. Decoding keeps the driver's range-1 calibration whatever the range
  ([SHIMMER3_DEVICE_MODEL.md](SHIMMER3_DEVICE_MODEL.md#java-driver-quirks-kept)).

`config_setting_gate` holds `log_triggers` while the button mode is "As before", as the firmware
does not read them then, and `config_setting_count` does not count them, so a host shows them held with
why. It holds them without refusing them: `config_get` and `config_set` take them by name, so a
host may set the triggers before the mode.

### Sensors on and off

`src/logandstream/sensor_rules.rs` turns sensors on and off with the driver's rules (`setSensorEnabledState`). A
change turns off the sensors it conflicts with, and sets each sensor's defaults (an ExG sensor's
registers, the ECG, EMG, test-signal, respiration and other presets), the expansion power and the
derived channels that need the sensor. It notes what else changed, and the problems the bytes as
they stand have: conflicts, a sensor the board lacks, an IMU slower than the sampling rate.

On a Shimmer3R the LSM6DSV runs the low-noise accel and the gyro at one rate, and here the library
departs from the driver (DEV-1798):

- **The gyro turned off while the low-noise accel stays on** leaves the rate the sampling rate
  needs. The driver puts the part in its low-power mode, 1.875 Hz, which firmware before
  LogAndStream v1.01.014 streams as is.
- **The low-noise accel turned on while the gyro is off** takes that rate. The driver leaves the
  rate as it stands, power-down included.
- **The low-noise accel turned off while the gyro is off** powers the part down, as the gyro
  turned off last does. The driver leaves the rate as it stands.

Setting the sampling rate keeps the low-power rate only while the gyro is on.

### An ExG register bank set by hand

`config_set_exg_registers` replaces one ExG chip's ten register bytes (chip 0's are configuration
bytes 10-19, chip 1's 20-29) in the configuration under edit, as a host does for a bank its user
types as hex. Only those bytes change. The ExG mode, the sensors and the ExG settings then read
what the bank holds. It is refused, changing nothing, for another chip or for anything but ten
bytes.

A host could instead make a new configuration from the edit's bytes with the bank in. That
configuration knows only what its bytes say, so it has lost what the edit held of the device it was
read from:

- **The calibrations for the ranges not in use.** The configuration bytes hold one calibration
  block per sensor, for the range in use. The others came from the device's calibration dump. A
  range change after the bank was replaced then writes the default calibration for the new range,
  not the unit's own.
- **The button mode the device was read in.** Bytes that hold "As before" are taken for a device
  read in it. The next change out of it then carries the undock start into the log triggers. The
  edit would have kept the triggers it held.

*Added in C ABI 47, in every binding (`set_exg_registers`), and used by each Capture app's ExG card.
Tests: `tests/logandstream/exg_registers.rs` sets a bank on the recorded Shimmer3, then changes the
wide-range accelerometer's range to each of its three other ranges. In place, the calibration
written is the unit's own each time. Made again from the bytes, it is the default each time.*

### Written by their own commands

- **The ExG chips' registers:** `write_exg_registers` (SET_EXG_REGS).
- **One sensor's calibration at one range:** `write_calibration` writes the device's whole
  calibration dump with it set (SET_CALIB_DUMP). The dump is read back with the configuration,
  which the firmware updates from it.
- **The device's clock** is read (`read_real_time_clock`, a REAL_TIME_CLOCK event) and set.

### The calibration dump applied again

`update_calibration_dump` sends UPD_CALIB_DUMP, which the Java driver names and never sends. The
firmware copies its dump's calibrations into its configuration and SD header, and rewrites its
calibration file (`Comms/shimmer_bt_uart.c`). A dump written with SET_CALIB_DUMP is applied
already: this is for one that reached the device otherwise.

It is read back as a write is, and its CONFIGURATION_RESULT says how many configuration bytes
changed. The device refuses it (NACK) while logging. It is refused unsent on a Shimmer3 before
LogAndStream v0.6.7, which has no dump.

*Added in C ABI 21, in every binding. Tests: `tests/logandstream/session_calibration_writes.rs` and
`tests/logandstream/older_firmware_handshake.rs`.*

### The configuration read again

`read_configuration` re-reads the whole configuration memory in chunks, as the handshake does
(GET_INFOMEM, then the inquiry), and replaces the held configuration. Nothing is written. It runs
from READY only, as a write does: while streaming it is refused unsent.

It ends with one COMMAND_RESULT, for 0x8E (GET_INFOMEM), saying how many bytes differ from what was
held, then an INITIALISED and READY. On a Shimmer3 before LogAndStream v0.5.4 it is refused unsent, with its COMMAND_RESULT.
`read_calibration_dump` (C ABI 27) reads the calibration dump again.

*Added in C ABI 34, in every binding. Tests: `tests/logandstream/session_calibration_writes.rs`;
trace `configuration_read_again`.*

### Settings on the running device

`write_running_settings` sets these by the commands the Java driver sends to a running device, not
by writing the configuration memory:

- the sampling rate (SET_SAMPLING_RATE);
- the enabled sensors, the configuration's three sensor bytes (SET_SENSORS);
- the GSR range (SET_GSR_RANGE);
- the internal expansion power (SET_INTERNAL_EXP_POWER_ENABLE).

Each goes only if it differs from what the device runs: the stored configuration, then what these
calls last set. Then the channels are asked for again: one CONFIGURATION_RESULT.

The firmware copies each value into its configuration image, as a SET_INFOMEM write does. So a later
read of the configuration returns them, and so do Consensys and SD logging. Whether the unit keeps
them across a power cycle is not established. The configuration the library holds is not changed:
`read_configuration` takes it afresh.

From READY only; a device that logs refuses them. A derived sensor (a PPG's derived channel) has no
command.

*Added in C ABI 35, in every binding. Tests: `tests/logandstream/config_write.rs`; traces
`running_settings_written` and `running_settings_refused`.*

### The docked device's calibrations

The dock handle gives what a connection gives of the same model:

- **its calibrations** (`dock_calibration_*`);
- **what to tell a person about them** (`dock_calibration_warning_count`, `_key` and the message);
- **the bytes the firmware rewrites** (`dock_config_rewritten_range_*`).

These are wrapped as `DockProtocol`'s `calibrations`, `calibrationWarnings` and
`configRewrittenRanges`, in each binding's naming. The dock reads no calibration dump, so its
calibrations are the configuration's blocks for the ranges in use, over each sensor's defaults (the
card's file has the rest: below). A dock never inquires, so they wait on the configuration, not on the channels: none before
`dock_connect` has read it.

*Added in C ABI 36, in every binding. Tests: `tests/logandstream/dock.rs`; traces
`dock_calibrations_shimmer3r` and `dock_calibration_warning_stale_ln_accel_default`.*

### The unit's calibrations, given by the host

A unit read through a dock or its USB port gives its configuration and no calibration dump: the
dock protocol's calibration read is compiled out (`EN_CALIB_DUMP_RSP` in `shimmer_dock_usart.c`).
Its calibrations are in a file it keeps on its SD card, which is a calibration dump byte for byte:
`/Calibration/calib_<XXXX>`, `XXXX` being the last four hex digits of its MAC (`calib_2F31`;
`Calibration/shimmer_calibration.c`). The host reads the file once the card is a drive, and gives it
to the configuration.

What the firmware does, on a Shimmer3 and a Shimmer3R alike:

- **A configuration written through a dock is stored as it is.** The calibration dump is not
  touched (`shimmer_dock_usart.c`, UART_PROP_INFOMEM). Over Bluetooth, SET_INFOMEM also files the
  calibration blocks in the dump.
- **At undock, while not sensing, the card's file wins.** The file is read into the dump, replacing
  it whole. Each sensor's calibration for its range in use is then written from the dump into the
  configuration and the SD header (`LogAndStream_syncConfigAndCalibOnSd`). With no file, the file is
  written from the dump. A sensor and range the file does not hold read as zeros
  (`ShimCalib_singleSensorRead`).
- **A calibration written over Bluetooth while docked is held in RAM.** SET_CALIB_DUMP then sets the
  RAM calibration flag instead of writing the file (`ShimBt_updateCalibDumpFile`). At undock the RAM
  dump is written over the file, and the configuration is not rebuilt from the file
  (`LogAndStream_syncConfigAndCalibOnSd`). A file the host wrote meanwhile is lost. The dock
  protocol does not report the flag, so the library cannot tell a host this has happened.

So, docked, the card's file is the unit's calibration: a calibration block written through a dock
lasts until undock, unless the file holds it too. Consensys reads the file at dock
(`AbstractDock.parseCalibDumpFile`) as `FILE_DUMP`, which outranks the configuration's `INFOMEM`
blocks, so the configuration it writes carries the file's records; it writes the file after the
configuration (`writeCalibFile`). The library does the same.

A `Configuration` has three calls for this (C ABI `config_apply_calibration_dump`,
`config_set_calibration_for_range` and `config_calibration_dump`):

- **`apply_calibration_dump(bytes)`** takes the file's bytes, or a GET_CALIB_DUMP reply. Each record
  for a sensor and range the device has replaces what the configuration held, except one for a range
  a calibration was typed for. A blank or short record is passed over, and one for a sensor or range
  the device does not have is not taken but kept for the dump (below). The block for a range in use
  takes the file's record where the two differ, such as a block an earlier docked range change set
  to the range's default; no other byte changes. It gives how many records it took: 0 means the
  bytes were not this kind of device's dump, and nothing changes. A range change then writes the
  unit's own calibration for the new range, where without the file it writes the range's default.
- **`set_calibration_for_range(sensor, range, offset, sensitivity, alignment, calib_time_ms)`**
  holds a calibration a person typed, for any range the device has, dated with the host's clock
  (milliseconds since 1970). For the range in use the sensor's block takes it. For another range no
  byte changes, and a later change to that range writes it. A file given after it does not replace
  it. It is refused for a sensor or range the device has no calibration for, a value that is not a
  number and a time before 1970.
- **`calibration_dump()`** gives the dump to write to the card after a docked configuration write:
  the file's records, with the calibrations typed since in place of theirs, and a default for a
  range the file lacks. It is none until a file was taken, because without the file the unit's other
  ranges would be written back as defaults. The blocks hold what the dump holds for their ranges, so
  it needs no blocks folded in. Only a typed calibration needs the write: the file already holds the
  record a range change wrote, and without the write the unit sets a typed block back from the file
  at undock.

The library touches no file system: the host reads and writes the file.

**The dump keeps the records the configuration has no calibration for.** A record the card's file
holds for any other sensor or range goes back into the dump as the file held it, its time and bytes
unchanged, so writing the dump takes nothing off the card. The dump written over Bluetooth
(`CalibrationDump`) keeps the device's own the same way. Neither can be edited through the
library. The dump the Java driver generates leaves them out
(`ShimmerDevice.calibByteDumpGenerate`), and Consensys writes that dump at a docked write. The
firmware takes a dump or a file whole, so a record left out is gone from the unit. These are the
records, and what the unit does without them:

- **A Shimmer3's LSM303 mag ranges** (sensor 32). A unit with the LSM303AH has a calibration for
  range 0 alone, and its file holds higher ranges too. The firmware puts a missing range back as its
  default and writes the file again (`ShimCalib_repairLsm303MagDefaults`).
- **A Shimmer3's alternative accelerometer and mag** (sensors 33 and 34, the MPU9x50's or
  ICM-20948's own). The firmware files them in the dump since DEV-996, once their blocks hold
  anything but 0xFF. Without their records GET_ALT_ACCEL_CALIBRATION and GET_ALT_MAG_CALIBRATION
  answer 21 zeros. Their blocks in the configuration bytes stay: the Shimmer3's undock sync does not
  rebuild those two.
- **A Shimmer3R's high-g accelerometer and second mag** (sensors 40 and 41), where the library
  takes the board not to carry the part, which with a blank board ID is both. By the firmware's
  code the undock sync sets both blocks from the dump, so without a record its block becomes zeros
  (`ShimCalib_calibDumpToConfigBytesAndSdHeaderAll`). That is not confirmed on a unit: a docked run
  on a Shimmer3R without the second mag, before the library kept these records, lost that sensor's
  records from the file and read back with every other byte unchanged.

**A Shimmer3's LSM303DLHC mag** has its block filed under the mag range set: the firmware files
and reads it under `configBytes->magRange` (`ShimCalib_configBytesToCalibDump`). The Java driver
files it under range 1 whatever the range. The configuration follows the firmware: a calibration
for range 1 is a range not in use unless the mag range is 1, and a mag range change writes the new
range's calibration into the block. Decoding a stream still takes range 1's calibration for this
mag, as the Java driver does.

The Java driver leaves the Shimmer3R out of both steps (`ShimmerVerObject.isSupportedCalibDump`).
The Shimmer3R firmware runs the same undock sync, so the library follows the firmware.

*Added in C ABI 49 (DEV-1801), in every binding (`apply_calibration_dump`,
`set_calibration_for_range` and `calibration_dump`, in each binding's naming). Tests:
`tests/logandstream/calibration_from_host.rs`, `tests/logandstream/calibration_writes.rs` and
`tests/ffi/abi.rs`; trace `dock_range_change_with_the_cards_calibration_file`. Checked against
log-and-stream-common's `main`. Run on a docked Shimmer3R and Shimmer3, each undocked and read back
([run](../bindings/test-runs/2026-12-22-windows11-laptop-docked-calibrations-on-units.md)).*

### Calibrations apart from a device

A host that shows, edits and saves calibrations with no device connected, from a file or to one,
has the same rules without a protocol handle (`calibration_codec_*` and four free calls):

- **A calibration dump read and built.** `calibration_codec_parse_dump` reads one as the Java
  driver's calibByteDumpParse does: any bytes are read, an all-zero dump holds no records, and a
  record cut short ends them. Each record keeps its sensor ID, range, 8-byte time (32768 Hz ticks,
  LSB first; all zero for the firmware's defaults) and calibration bytes as they stand.
  `calibration_codec_start_dump` and `calibration_codec_add_record` build one from a device's
  version and records in order, and `calibration_codec_dump` gives its bytes, as
  `write_calibration_dump` takes them. The device's own dump is read and written by the same code.
- **A 21-byte record read and written.** `calibration_codec_parse_record` reads an inertial
  sensor's record into `write_calibration`'s 15 values, and `calibration_codec_record` writes one,
  as the Java driver's parseCalParamByteArray and generateCalParamByteArray do: big-endian, offsets
  truncated toward zero, sensitivities and the alignment (in hundredths) rounded half up. A gyro's
  sensitivities are kept in hundredths: `calibration_sensitivity_scale` gives 100 for it, 1 for the
  others.
- **Each sensor's defaults** by IMU (`SHIMMER_LOGANDSTREAM_IMU_*`: a Shimmer3, a Shimmer3 with the
  newer IMU, a Shimmer3R), sensor ID and range: `default_calibration_ranges` says which ranges have
  them, `default_calibration_range` which range's apply (the sensor's default range where the range
  asked has none: a Shimmer3's LSM303DLHC mag has no range 0), `calibration_codec_default` gives
  them, and `calibration_unit` names the calibrated units. They are the defaults a connected
  device's calibrations start from.

*Added in C ABI 46, in every binding. Tests: `tests/logandstream/calibration_codecs.rs` and
`tests/ffi/abi.rs`.*

### How it is checked

Checked against the Java driver to the last bit, every byte of the 384 (`tools/java-reference`,
`tests/data/README.md`):

- 2,827 setting changes, 860 sensors turned on and off and 1,070 sensor states, on 32
  configurations;
- every ExG setting at every value, and each ExG sensor's preset at 16 sampling rates (2,171
  cases);
- 132 calibrations and the dump the driver generates around them, on 9 devices.

*`Configuration` added in C ABI 7. Run on a unit on 2026-11-13: Shimmer3R-2F31 (LogAndStream v1.01.026) had its
Button Mode set through Python Shimmer Capture's configuration write, then its original
configuration written back and read back the same
(`bindings/test-runs/2026-11-13-windows11-laptop-c-abi-22-units.md`).*

## The bytes the firmware rewrites, and what a host shows beside a configuration

- **`config_rewritten_range_*`** list the configuration bytes the firmware rewrites on a write: the
  MAC, and the configuration-file flag's bit. A read-back comparison ignores exactly those.
- **`config_sensor_unavailable`** says why a sensor cannot be turned on: the board does not carry
  it. The boards that do are named.
- **`config_exg_mode*` and `config_set_exg_mode`** are the ExG modes as a picker's choices.
- **`config_set_exg_registers`** replaces one ExG chip's ten register bytes in the edit
  ([above](#an-exg-register-bank-set-by-hand)).
- **`config_rate_row*`** give each enabled sensor's rate against the sampling rate.
- **`config_setting_gate`** says why the event-channel, audio and TCXO settings are held.
- **`read_configuration`** reads the whole configuration again from the unit, and holds it in place
  of the handshake's copy ([above](#the-configuration-read-again)).
- **`config_default_text`** is what a text setting becomes when it is set empty, for the field's
  placeholder: `device_name` "Shimmer_" and the last four hex digits of the MAC address the bytes
  hold, `trial_name` "DefaultTrial", as the Java driver names them (`Configuration::default_text`).
- **`config_blank`** says the bytes were never written: the first six are 0xFF, as an erased
  configuration memory reads (`Configuration::blank`).
- **`config_board_support`** and **`config_button_log_mode_behaviour`** say what the device does with
  byte 232 ([SHIMMER3_EVENTS_AND_AUDIO.md](SHIMMER3_EVENTS_AND_AUDIO.md#the-event-channel-in-the-c-abi)).

*In the C ABI from 34, in every binding (`bindings/HOST.md`); the default names, blank bytes and
byte 232's behaviour from 45.*

## The bytes the protocol last read

These are for a host with its own device model, which reads the bytes itself.

### The calibration dump

`calibration_dump` is the device's calibration dump as the handshake read it, or the read-back after
a configuration, ExG, calibration or dump write. It is the two length bytes, then as many as they
say, as the device sent them: the bytes the Java driver's calibByteDumpParse reads. It is none:

- on a Shimmer3 before LogAndStream v0.6.7, which has no dump;
- before the handshake reads it;
- from a write's start until its read-back has read it again;
- when its first page gives a length that is not read, as an erased calibration memory's 0xFFFF
  is. The dump is then left unapplied, as by the Java driver.

`write_calibration_dump` writes a dump in that form, as the Java driver's writeCalibrationDump does
and as `write_calibration` does with the dump it builds. It writes chunks of 128 from address 0
(SET_CALIB_DUMP), reads the configuration and the dump back, and ends with INITIALISED, one
CONFIGURATION_RESULT (counting the bytes the device holds other than written) and READY.

A dump the firmware would not take whole is refused unsent, with a CONFIGURATION_RESULT that is not
complete: one outside 10 to 1024 bytes, or whose first two bytes say another number follow them than
do. The firmware:

- NACKs a start declaring more than its 1024-byte calibration memory, or less than the 8-byte
  version header;
- applies a dump part-way when it declares fewer bytes than are sent;
- never applies one that declares more.

### The inquiry reply

`inquiry_response` is the last inquiry reply's payload after its opcode, without the checksum: the
divider, the configuration bytes, the channel count, the buffer size and the channel IDs.
`inquiry_channel_ids` is its channel IDs alone, in packet order.

### The status

`status_bytes` is the last status's bytes as received. `status_pushed` says whether the firmware
pushed it unasked, or it answered a GET_STATUS the library sent. The firmware frames the two alike,
so the library tells them apart by when they come:

- a status that arrives while a GET_STATUS is awaited is taken as its reply;
- one that arrives when none is awaited is taken as pushed.

So a push that crosses a read, or a reply that comes after the library gave up waiting for it, is
taken for the other.

Both are the latest status received as of the last call that gave the library input, not the STATUS
event being handled. A read's reply and a push in one notification are two STATUS events, and while
the first is handled both already give the second's.

*Added in C ABI 26, in every binding. Tests: `tests/logandstream/session_calibration_writes.rs` and
`tests/logandstream/inquiry_and_status_bytes.rs` hold each to the bytes the recorded units and the
scripted devices sent; traces `calibration_dump_written`, `calibration_dump_erased` and
`inquiry_and_status_bytes`. Not yet run on a device.*

## Memory by address

These calls read and write the two memories by address, from READY:

- **`read_configuration_memory`** reads a range of the configuration memory (GET_INFOMEM), at the
  firmware's addresses: from 0x1800 on a Shimmer3 before LogAndStream v0.5.16.
- **`read_expansion_board_memory`** reads a range of the expansion board's EEPROM
  (GET_DAUGHTER_CARD_MEM). Host offsets 0-2031 are the EEPROM's bytes from 16.
- **`write_expansion_board_memory`** writes the EEPROM in chunks of 128 (SET_DAUGHTER_CARD_MEM),
  each acknowledged before the next. A chunk refused (NACK, while logging or a failed write) ends
  it. The names read before a write over the name record are forgotten.
- **`write_configuration_memory`** puts bytes into the configuration at an offset, and writes it as
  `write_configuration` does: the changed chunks, then the read-back.

The reads go in chunks of 128, as the Java driver's `readMem` cuts them. Each ends with a
COMMAND_RESULT, the bytes are then `memory_read`, and the model is left as it is. A range outside
the memory fails the protocol unsent, since the firmware answers a read out of bounds with a bare
ACK alone.

The expansion board's commands, which the Java driver does not name, are sent to every Shimmer3R
and to a Shimmer3 from LogAndStream v1.00.003, log-and-stream-common's first release. They are
refused unsent on earlier ones, which are not confirmed to have them.

*Added in C ABI 21 (DEV-1134), in every binding. Tests: `tests/logandstream/memory_by_address.rs`
holds each command to its bytes. Not yet run on a device.*

## The device's names

A Shimmer3 or Shimmer3R takes the names it advertises over Bluetooth Classic and BLE, and presents
over USB, from the brand record in its expansion board's EEPROM, as log-and-stream-common's
`docs/SHIMMER3_EEPROM_MEMORY_MAP.md` §5 specifies and the firmware keeps (`EEPROM/shimmer_eeprom.h`).
The record is 80 bytes with a CRC, at absolute
byte 1952. That is host offset 1936, because the memory commands skip the 16-byte identity page. It
holds four fields: the Classic name, the BLE name, the USB product and the USB manufacturer. The
firmware seeds the record with its defaults when it is blank or invalid, and takes its names at its
next Bluetooth start. The Java driver has none of it. The code is `src/logandstream/names.rs`.

From READY:

- **`read_names`** reads the record (GET_DAUGHTER_CARD_MEM, 0x69).
- **`write_names`** writes it (SET_DAUGHTER_CARD_MEM, 0x67), then reads it back and compares. The
  firmware NACKs the write while sensing.
- **`restore_stock_names`** writes the hardware's stock names.

Each ends with one NAMES_RESULT, and the record is then `names`. `set_reboot_on_disconnect`
(SET_FEATURE, FEATURE_REBOOT_ON_DISCONNECT) has the device reboot when the link drops, so that it takes new names at its next
Bluetooth start; it ends with a COMMAND_RESULT. The reboot is armed rather than done, since the
firmware cannot reboot while the link is up. It is one-shot, and skipped if the device is sensing
when the link drops.

Apart from the device, `name_limit`, `name_problem`, `name_preview` and `stock_name` hold a name to
what the hardware carries, and show the name it makes. A Shimmer3 cuts its BLE prefix to 8
characters, and so does the library where the hardware is not known. With ABCD the last four hex
digits of the MAC (`XXXX` if it is not known), the names a prefix makes are:

- **On a Shimmer3R:** `<Classic>-ABCD-BT` and `<BLE>-ABCD-BLE`.
- **On a Shimmer3:** `<Classic>-ABCD` and `<BLE>-ABCD`.
- **Over USB:** `<product> ABCD`.

The library does not derive the BLE and USB names from the Classic one: the record holds each of
them.

`names_platform` gives the platform that wrote the record last read: unknown, a Shimmer3, a
Shimmer3R or the Shimmer4 SDK, from bits 1-2 of the record's flags byte (`EEPROM_BRAND_PLATFORM`).
The firmware that writes the names records it and never enforces it, and it is read whether the
record is valid or not, so a host can tell a record a Shimmer3 wrote from one a Shimmer3R wrote. A
dock gives the same for the record it read (`dock_names_platform`). *Added in C ABI 47.*

Only a Shimmer3R on LogAndStream v1.01.009 or later, or a Shimmer3 on v1.01.004 or later, has the
record (DEV-949). The library refuses the calls unsent on others.

*Added in C ABI 15 (DEV-1134). Tests: `tests/logandstream/names.rs` drives it against an EEPROM
scripted after the firmware, with its replies cut as BLE and RFCOMM cut them; 19 traces carry it to
every binding. Not yet run on a device.*

## The SR number

The SR number is the board's identity: the expansion board's identity page, EEPROM bytes 0-15. The
firmware keys its hardware on the page's ID, revision and special revision. The library programs it
as Consensys's factory build does ("Program Exp. Board ID"). The code is `src/logandstream/expansion_board.rs`.

- **`expansion_board::id_page`** builds the whole page, `[id, revision, special revision, 0xFF ×
  13]`, as the Java driver's `ExpansionBoardDetails.generateExpBrdIdArray` does. It refuses an ID of
  0 or 255 (the "no board" patterns) or a value outside a byte. An SR number the table does not name
  is taken.
- **`boards_for`** gives the boards a host offers, named as Consensys lists them ("ECG/EMG/Resp
  (SR47)"): the five fourth-generation boards for a Shimmer3R, the Shimmer3's sensor boards
  otherwise, never a dock or the Span.

From READY, `write_expansion_board` writes the page over Bluetooth (SET_DAUGHTER_CARD_ID,
`[0x64][16][0][page]`, which the Java driver does not name) and reads it back (GET_DAUGHTER_CARD_ID)
into the model. It ends with one COMMAND_RESULT, complete only if the board read back is the one
written: the firmware acknowledges a write outside the page without making it.

- **A NACK** (while logging) ends it unread.
- **Firmware before LogAndStream v0.3.0**, which cannot read the board back, is refused unsent.
- **The dock's `write_expansion_board`** writes the same page with `write_expansion_board_id`.

The device keeps what it decided from the old board at boot until it restarts.

The C ABI has `write_expansion_board` and `dock_write_expansion_board`, and, needing no handle,
`sr_board_count`, `sr_board_id`, `sr_board_name` and `sr_board_label` for the boards. The page
builder stays the library's own, since both writes build the page themselves.

*Added in C ABI 24 (DEV-1493), in every binding. Tests: `tests/logandstream/expansion_board.rs` and
`tests/logandstream/dock.rs` hold each to its bytes; four traces carry it to every binding
(`expansion_board_written`, `expansion_board_not_read_back`, `expansion_board_no_board_refused` and
`dock_expansion_board_written`). Run on Shimmer3R-5A9A (v1.01.027) on 2026-11-23:
`write_expansion_board` over BLE and over its dock, each read back and kept across a power cycle
(`bindings/test-runs/2026-11-23-windows11-laptop-sr-number-bench.md`).*
