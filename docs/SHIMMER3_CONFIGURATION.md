# Shimmer3 and Shimmer3R: configuration

A Shimmer3 or Shimmer3R keeps its settings in its configuration memory (InfoMem; 384 bytes as a
host sees them), its calibrations in a calibration dump, and its board identity and advertised
names in its expansion board's EEPROM. This page covers reading and writing all three.
`Configuration` edits the bytes as the Java driver does. The protocol then writes only the 128-byte
chunks that changed, and reads them back.

The layouts are the firmware's: log-and-stream-common's
[configuration memory](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md), [calibration](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CALIBRATION.md)
and [EEPROM memory map](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_EEPROM_MEMORY_MAP.md). The code is `src/configure.rs`,
`src/settings.rs`, `src/sensor_rules.rs`, `src/exg.rs`, `src/names.rs` and
`src/expansion_board.rs`. A Shimmer3 before LogAndStream v0.5.4 has no configuration memory, and is
configured one setting per command instead (`src/setting_commands.rs`):
[Older Shimmer3 releases](FIRMWARE_SUPPORT.md#older-shimmer3-releases).

## Writing the sampling rate

**Configuration writes** (DEV-1256). The sampling rate (`set_sampling_rate`) is set as the
Java driver's `writeShimmerAndSensorsSamplingRate` sets it, the rate corrected to one the device's
clock divides to and every sensor's own rate re-derived so that each enabled sensor keeps up
(`src/configure.rs`). Where the driver regenerates the whole configuration when it writes, the core
edits a change into the bytes the device holds, so that nothing else moves; checked against the
bytes the driver writes for 14 configurations at 36 rates, on the fields the change owns
(`tests/data/java_config_sampling_rate.txt`, made by `tools/java-reference`). Only the changed
128-byte chunks are written (SET_INFOMEM), with the driver's pauses after each; then the
configuration and the calibration dump are read back and the device asked for its channels again,
as the handshake does. The state is CONFIGURING meanwhile, and a write ends with an INITIALISED (the
channels may have changed) and one CONFIGURATION_RESULT. A device logging to its SD card refuses the
write. Live on Windows: a Shimmer3R over BLE set to 51.2 Hz and 512 Hz, and a Shimmer3 over Classic
likewise, each streamed at the new rate as its own timestamps measure it, then set back.

## Configuration bytes from the host

**Configuration bytes from the host** (C ABI 6): `write_configuration` writes the bytes a host
built, as the Java driver's `writeConfigBytes` does, so that a host with its own device model
(Consensys's Java `ShimmerObject`, keeping its configuration screens) can configure through the
core. The host starts from what the core read: `configuration`, the 384 bytes the device holds, and
`device`, its hardware version, firmware and expansion board, which the Java's `configBytesParse`
needs. The bytes go through the same write as the sampling rate: the changed chunks, the read back,
INITIALISED and one CONFIGURATION_RESULT, refused while logging. The core does not check what the
host changed; the device corrects what it must, and the result counts the bytes it stored otherwise.
Bytes of another length fail the protocol, as an argument a call does not take does. Checked against the
Java driver: for each of the 36 rates, the bytes its `configBytesGenerate` writes, written as they
are, leave the recorded Shimmer3R holding exactly those bytes, at the rate the driver's divider
gives.

## Editing a configuration

**Editing a configuration** (C ABI 7): a `Configuration` (`src/configure.rs`; a
`ShimmerConfiguration` handle in the C ABI) is a device's configuration bytes under edit, a
connected device's or bytes read some other way with the device's versions and board, changed as
the Java driver changes them; the host then writes them with `write_configuration`.

- **Settings by name** (`src/settings.rs`, `src/exg.rs`): every sensor's range, rate and mode, the
  pressure resolution, GSR range and expansion power, the Bluetooth, SD logging and trial settings
  and the device and trial names, and the ExG chips' gains, rate, reference, lead-off and
  respiration settings, each with the Java driver's label and options for the device. A range
  change writes the device's own calibration for the new range into its block, as the driver does:
  the firmware copies the blocks into its calibration dump. SD sync's settings are not offered.
  Two settings depart from the driver, which sets both, because the firmware clears both on every
  configuration it takes (`ShimConfig_checkAndCorrectConfig`): the TCXO is not offered, as no
  firmware build supports one (`apply_tcxo_rule` clears it before a write), and Single Touch Start
  is read and not set, as deprecated (no release is built with it).
- **Sensors on and off** (`src/sensor_rules.rs`) with the driver's rules
  (`setSensorEnabledState`): the sensors a change conflicts with turned off, each sensor's defaults
  (an ExG sensor's registers, the ECG, EMG, test-signal, respiration and other presets), the
  expansion power, and the derived channels that need the sensor; with notes on what else changed,
  and the problems the bytes as they stand have (conflicts, a sensor the board lacks, an IMU slower
  than the sampling rate).
- **Written by their own commands**: the ExG chips' registers (`write_exg_registers`, SET_EXG_REGS),
  and one sensor's calibration at one range (`write_calibration`), the device's whole calibration
  dump with it set (SET_CALIB_DUMP), read back with the configuration, which the firmware updates
  from it. The device's clock is read (`read_real_time_clock`, a REAL_TIME_CLOCK event) and set.
- **The calibration dump applied again** (C ABI 21, in every binding):
  `update_calibration_dump` sends UPD_CALIB_DUMP, which the Java driver names and never sends: the
  firmware copies its dump's calibrations into its configuration and SD header and rewrites its
  calibration file (`Comms/shimmer_bt_uart.c`). A dump written with SET_CALIB_DUMP is applied
  already; this is for one that reached the device otherwise. It is read back as a write is, and
  its CONFIGURATION_RESULT says how many configuration bytes changed; refused (NACK) while the
  device logs, and refused unsent on a Shimmer3 before LogAndStream v0.6.7, which has no dump.
  `tests/session_calibration_writes.rs` and `tests/older_firmware_handshake.rs` hold it.
- **The configuration read again** (C ABI 34, in every binding): `read_configuration` re-reads the
  whole configuration memory in chunks (the handshake's own read, GET_INFOMEM, then the inquiry) and
  replaces the held configuration. From READY only, as a write is: while streaming it is refused unsent.
  Nothing is written. It ends with one COMMAND_RESULT, 0x8E saying how many bytes differ from what was
  held; refused unsent, with its COMMAND_RESULT, on a Shimmer3 before LogAndStream v0.5.4. The
  calibration dump is read again by `read_calibration_dump` (C ABI 27).
  `tests/session_calibration_writes.rs` holds it; the trace is `configuration_read_again`.
- **Settings on the running device** (C ABI 35, in every binding): `write_running_settings` sets the
  sampling rate, the enabled sensors (the configuration's three sensor bytes), the GSR range and the
  internal expansion power by the setting commands the Java driver sends to a running device
  (SET_SAMPLING_RATE, SET_SENSORS, SET_GSR_RANGE, SET_INTERNAL_EXP_POWER_ENABLE), and not by writing
  the configuration memory. Each goes only if it differs from what the device runs (the stored
  configuration, then what these calls last set), then the channels are asked for again: one
  CONFIGURATION_RESULT. The firmware copies each value into its configuration image, as a
  SET_INFOMEM write does, so a later read of the configuration returns them and so do Consensys and
  SD logging; whether the unit keeps them across a power cycle is not established. The
  configuration the library holds is not changed (`read_configuration` takes it afresh). A device that logs refuses them. A derived sensor (a PPG's derived channel) has no
  command. From READY only. `tests/config_write.rs` holds it; the traces are
  `running_settings_written` and `running_settings_refused`.
- **The docked device's calibrations** (C ABI 36, in every binding): the dock handle gives what a
  connection gives of the same model: its calibrations (`dock_calibration_*`), what to tell a person
  about them (`dock_calibration_warning_count`, `_key` and the message) and the bytes the firmware
  rewrites (`dock_config_rewritten_range_*`), wrapped as `DockProtocol`'s `calibrations`,
  `calibrationWarnings` and `configRewrittenRanges` (in each binding's naming). The dock reads no
  calibration dump, so its calibrations are the configuration's blocks for the ranges in use over
  each sensor's defaults. A dock never inquires, so they wait on the configuration rather than on
  the channels: none before `dock_connect` has read it. `tests/dock.rs` holds it; the traces are
  `dock_calibrations_shimmer3r` and `dock_calibration_warning_stale_ln_accel_default`.

Checked against the Java driver to the last bit, every byte of the 384: 2,827 setting changes, 860
sensors turned on and off and 1,070 sensor states on 32 configurations; every ExG setting at every
value and each ExG sensor's preset at 16 sampling rates (2,171 cases); 132 calibrations and the dump
the driver generates around them, on 9 devices (`tools/java-reference`, `tests/data/README.md`).
Run on a unit on 2026-11-13: Shimmer3R-2F31 (LogAndStream v1.01.026) had its Button Mode set
through Python Shimmer Capture's configuration write, then its original configuration written
back and read back the same (`bindings/test-runs/2026-11-13-windows11-laptop-c-abi-22-units.md`).

## The bytes the firmware rewrites, and what a host shows beside a configuration

**The bytes the firmware rewrites, and what a host shows beside a configuration** (the C ABI from 34;
`bindings/HOST.md`): `config_rewritten_range_*` list the configuration bytes the firmware rewrites on
a write (the MAC, the configuration-file flag's bit), so a read-back comparison ignores exactly those.
`config_sensor_unavailable` says why a sensor cannot be turned on (the board does not carry it, with
the boards that do named); `config_exg_mode*` and `config_set_exg_mode` are the ExG modes as a
picker's choices; `config_rate_row*` give each enabled sensor's rate against the sampling rate; and
`config_setting_gate` says why the event-channel, audio and TCXO settings are held. `read_configuration`
reads the whole configuration again from the unit and holds it in place of the handshake's copy.
Every binding has them.

## The bytes the protocol last read

**The bytes the protocol last read** (C ABI 26), for a host with its own device model, which reads
them itself. `calibration_dump` is the device's calibration dump as the handshake, or the read-back
after a configuration, ExG, calibration or dump write, read it: its two length bytes, then as many
as they say, as the device sent them, the bytes the Java driver's calibByteDumpParse reads. It is
none on a Shimmer3 before LogAndStream v0.6.7, which has no dump, before the handshake reads it,
from a write's start until its read-back has read it again, and when its first page gives a length
that is not read, as an erased calibration memory's 0xFFFF is (the dump is then left unapplied, as
by the Java driver). `write_calibration_dump` writes a dump in that form, as the Java driver's
writeCalibrationDump and as `write_calibration` already did with the dump it built: chunks of 128
from address 0 (SET_CALIB_DUMP), the configuration and the dump read back, INITIALISED, one
CONFIGURATION_RESULT (counting the bytes the device holds other than written) and READY. A dump the
firmware would not take whole is refused unsent, with a CONFIGURATION_RESULT that is not complete:
one outside 10 to 1024 bytes, or whose first two bytes say another number follow them than do. The
firmware NACKs a start declaring more than its 1024-byte calibration memory or less than the
8-byte version header, applies a dump part-way when it declares fewer bytes than are sent, and
never applies one that declares more.
`inquiry_response` is the last inquiry reply's payload after its opcode, without the checksum (the
divider, the configuration bytes, the channel count, the buffer size and the channel IDs), and
`inquiry_channel_ids` its channel IDs alone, in packet order. `status_bytes` is the last status's
bytes as received, and `status_pushed` whether the firmware pushed it unasked or it answered a
GET_STATUS the core sent. The firmware frames the two alike, so the core tells them by when they
come: a status that arrives while a GET_STATUS is awaited is taken as its reply, and one that
arrives when none is as pushed, so a push that crosses a read, or a reply that comes after the core
gave up waiting for it, is taken for the other. Both are the latest status received as of the
last call that gave the core input, not the STATUS event being handled: a read's reply and a push in
one notification are two STATUS events, and while the first is handled both already give the
second's. `tests/session_calibration_writes.rs` and
`tests/inquiry_and_status_bytes.rs` hold each to the bytes the recorded units and the scripted
devices sent. In every binding, and three traces carry them (`calibration_dump_written`,
`calibration_dump_erased` and `inquiry_and_status_bytes`). Not yet run on a device.

## Memory by address

**Memory by address** (DEV-1134; C ABI 21, in every binding): from READY,
`read_configuration_memory` and `read_expansion_board_memory` read a range of the configuration
memory (GET_INFOMEM, at the firmware's addresses, from 0x1800 on a Shimmer3 before LogAndStream
v0.5.16) or of the expansion board's EEPROM (GET_DAUGHTER_CARD_MEM, host offsets 0-2031, the
EEPROM's bytes from 16) in chunks of 128, as the Java driver's `readMem` cuts them; each ends with
a COMMAND_RESULT and the bytes are `memory_read`, and the model is left as it is.
`write_expansion_board_memory` writes the EEPROM in chunks of 128 (SET_DAUGHTER_CARD_MEM), each
acknowledged before the next; a chunk refused (NACK, while logging or a failed write) ends it, and
the names read before a write over the name record are forgotten. `write_configuration_memory`
puts bytes into the configuration at an offset and writes it as `write_configuration` does (the
changed chunks, then read back). A range outside the memory fails the protocol unsent, since the
firmware answers a read out of bounds with a bare ACK alone. The expansion board's commands, which
the Java driver does not name, are sent to every Shimmer3R and to a Shimmer3 from LogAndStream
v1.00.003, log-and-stream-common's first release, and refused unsent on earlier ones, which are not
confirmed to have them. `tests/memory_by_address.rs` holds each command to its bytes. Not yet run on
a device.

## The device's names

**The device's names** (DEV-1134, C ABI 15; `src/names.rs`): the brand record in the expansion
board's EEPROM, 80 bytes at host offset 1936, from which a Shimmer3 or Shimmer3R takes the names it
advertises over Bluetooth Classic and BLE and presents over USB, as log-and-stream-common's
`docs/SHIMMER3_EEPROM_MEMORY_MAP.md` §5 specifies (the Java driver has none of it). From READY:
`read_names` (GET_DAUGHTER_CARD_MEM), `write_names` (SET_DAUGHTER_CARD_MEM, then read back and
compared), `restore_stock_names`, each ending with one NAMES_RESULT, the record then `names`; and
`set_reboot_on_disconnect` (SET_FEATURE), so that the device takes new names at its next Bluetooth
start, a COMMAND_RESULT. Apart from the device, `name_limit`, `name_problem`, `name_preview` and
`stock_name` hold a name to what the hardware carries and show the name it makes. Only a Shimmer3R
on LogAndStream v1.01.009 or later, or a Shimmer3 on v1.01.004 or later, has the record; the
library refuses the calls unsent on others. `tests/names.rs` drives it against an EEPROM scripted
after the firmware, with its replies cut as BLE and RFCOMM cut them; 19 traces carry it to every
binding. Not yet run on a device.

## The SR number

**The SR number** (DEV-1493, C ABI 24; `src/expansion_board.rs`): the board's identity,
the expansion board's identity page (EEPROM bytes 0-15), whose ID, revision and special revision
the firmware keys its hardware on, programmed as Consensys's factory build programs it ("Program
Exp. Board ID"). `expansion_board::id_page` builds the whole page, `[id, revision, special
revision, 0xFF × 13]`, as the Java driver's `ExpansionBoardDetails.generateExpBrdIdArray` does,
and refuses an ID of 0 or 255 (the "no board" patterns) or a value outside a byte; an SR number
the table does not name is taken. `boards_for` gives the boards a host offers, named as Consensys
lists them ("ECG/EMG/Resp (SR47)"): the five fourth-generation boards for a Shimmer3R, the
Shimmer3's sensor boards otherwise, never a dock or the Span. From READY, `write_expansion_board`
writes the page over Bluetooth (SET_DAUGHTER_CARD_ID, `[0x64][16][0][page]`, which the Java driver
does not name), reads it back (GET_DAUGHTER_CARD_ID) into the model, and ends with one
COMMAND_RESULT, complete only if the board read back is the one written: the firmware
acknowledges a write outside the page without making it. A NACK (while logging) ends it unread;
firmware before LogAndStream v0.3.0, which cannot read the board back, is refused unsent. The
dock's `write_expansion_board` writes the same page with `write_expansion_board_id`. The device
keeps what it decided from the old board at boot until it restarts. `tests/expansion_board.rs`
and `tests/dock.rs` hold each to its bytes. Through C ABI 24, in every binding:
`write_expansion_board` and `dock_write_expansion_board`, and `sr_board_count`, `sr_board_id`,
`sr_board_name` and `sr_board_label` for the boards, which need no handle. The page builder stays
the library's own, since both writes build the page themselves. Four traces carry it to every
binding (`expansion_board_written`, `expansion_board_not_read_back`,
`expansion_board_no_board_refused` and `dock_expansion_board_written`). Run on Shimmer3R-5A9A
(v1.01.027) on 2026-11-23: `write_expansion_board` over BLE and over its dock, each read back and kept
across a power cycle (`bindings/test-runs/2026-11-23-windows11-laptop-sr-number-bench.md`).
