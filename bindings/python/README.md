# shimmer-host-core for Python

Shimmer's device protocols and the device models behind them, from the shimmer-host-core library: the
same implementation as every other language, loaded with `ctypes` through its C ABI
(`include/shimmer_host_core.h`). No dependencies; Python 3.9 on. The package is laid out by product
family ([below](#packages-by-product-family)); most of this page is the LogAndStream protocol's (every
LogAndStream release on a Shimmer3 or Shimmer3R).

```python
from shimmer_host_core import EventType, monotonic_ms
from shimmer_host_core.logandstream import LogAndStreamProtocol

with LogAndStreamProtocol() as p:
    out = p.connect()                    # once the link is open
    out = p.receive(notification)        # every chunk of bytes from the device, in order
    if p.next_deadline is not None and monotonic_ms() >= p.next_deadline:
        out = p.tick()
    for w in out.writes:                 # send each to the device, in order
        ...
    for e in out.events:                 # then deliver the events
        if e.type is EventType.SAMPLE:
            ax = e.values[p.channel_index("Accel_LN_X")]
```

Every call takes the time on two clocks, `monotonic_ms` (timeouts) and `wall_ms` (the device's
clock, the samples' PC timestamps), and both default to now. A protocol serves one link and is not
thread-safe; in asyncio, call it from the event loop.

**Coming from pyshimmer?** [MIGRATING.md](MIGRATING.md) maps pyshimmer 1.0's calls to this package's,
for customers. Its examples run against the recorded sensor in `tests/test_migrating.py`, so a
change to a call it names fails there until the guide follows.

## Packages by product family

| Product | Package |
|---|---|
| Shimmer3 and Shimmer3R (every LogAndStream release), and their single docks | `shimmer_host_core.logandstream` |
| Consensys Base6 and Base15 docks | `shimmer_host_core.smartdock` |
| Verisense | `shimmer_host_core.verisense` |
| NeuroLynQ (its Span) | `shimmer_host_core.neurolynq` |
| A Shimmer3R's Bluetooth module (IF820) update | `shimmer_host_core.if820` |

`shimmer_host_core` itself holds what more than one family uses, and imports no family: the state,
events and output every protocol gives (`State`, `Event`, `EventType`, `Output`, `Battery`), the
clocks (`monotonic_ms`, `wall_ms`), `library_version`, the reconnector (`Reconnector`,
`ReconnectPolicy`, `ReconnectAction`, `ReconnectActionKind`, `ReconnectOutcome`, `AbandonReason`),
the clock-drift monitor (`ClockDriftMonitor`, `ClockDriftEvent`, `ClockDriftEventKind`,
`ClockDriftReading`),
the recorded sensor (`RecordedSensor`, `TraceSensor`, `HeldReplies`, `RecordedUpdateChannel`), the
factory test report (`FactoryTestReport`, `TestResult`, `FailedTest`, `FactoryTestOutcome`,
`FactoryTestVerdict`), `FileRecords`, `Setting` and `SettingOption`, and Bluetooth LE (`BleLink`,
`GattProfile`, `matches_name`, `shown_name`). Each family's package exports its own names, and no
name is exported twice:

- `logandstream`: `LogAndStreamProtocol`, `Session` and its results, `Configuration` and the button
  mode's helpers, `DockProtocol`, `SdDataFile`, `SdSession`, the protocol's event values and
  calibrations, `plan_stream_resume` and `StreamResumeAction`, and the Shimmer3/3R BLE serial
  services (`GATT_PROFILES`, `SHIMMER3R_GATT`, `SHIMMER3_GATT`) with `is_shimmer` and
  `SHIMMER_NAME_PREFIXES`.
- `smartdock`: `SmartDockProtocol`, `SmartDockRequest`, `SmartDockOutcome`, `SmartDockResult`,
  `SmartDockVersion`, `ActiveSlot`, `SlotAccess`. These were `BaseRequest`, `BaseOutcome`,
  `BaseResult` and `BaseVersion`; the events BASE_RESULT and BASE_RESTARTED are now
  SMARTDOCK_RESULT and SMARTDOCK_RESTARTED, and `base_version` is `smartdock_version`.
- `verisense`: every `Verisense*` name, and the module `utilities` (`verisense_utilities` before).
- `neurolynq`: `SpanProtocol`, `SpanTest`, `SpanVersion`, the Span's requests, outcomes, settings and
  node events, and the `SPAN_*` constants.
- `if820`: `If820Update`, `ModuleUpdateResult`, `UpdateStep`, `update_available`.

```python
from shimmer_host_core import EventType, Reconnector, State
from shimmer_host_core.logandstream import LogAndStreamProtocol, Session
from shimmer_host_core.verisense import VerisenseSession
```

Every name used to be imported from `shimmer_host_core` itself. A family's name now comes only from
its family's package: there is no alias under the old name. Three changes go with the move, so that
common names no family's type:

- `BleLink` is given the serial services to look for (`BleLink(address, profiles=GATT_PROFILES)`;
  `Session.ble` gives it a Shimmer3's and a Shimmer3R's).
- `SpanProtocol.span_version` is a `SpanVersion`, the Span's own, not the smart dock's
  `SmartDockVersion` (the same five fields).
- An `Event` has no field of a family's type. A family's values on it are read through the family's
  type, whose `of(event)` gives None for any other event:

| Was | Now |
|---|---|
| `e.data_rate` | `logandstream.DataRate.of(e)` |
| `e.status` | `logandstream.DeviceStatus.of(e)` |
| `e.factory_test` | `logandstream.FactoryTestResult.of(e)` |
| `e.sd` | `logandstream.SdResult.of(e)` |
| `e.names` | `logandstream.NamesResult.of(e)` |
| `e.dock` | `logandstream.DockResult.of(e)` |
| `e.event_stream` | `logandstream.EventStreamResult.of(e)` |
| `e.event_record` | `logandstream.EventRecord.of(e)` |
| `e.event_channel_status` | `logandstream.EventChannelStatus.of(e)` |
| `e.audio_support` | `logandstream.AudioSupport.of(e)` |
| `e.audio_status` | `logandstream.AudioStatus.of(e)` |
| `e.active_slot` | `smartdock.ActiveSlot.of(e)` (None also for no slot routed) |
| `e.base` | `smartdock.SmartDockResult.of(e)` |
| `e.span_settings` | `neurolynq.SpanSettings.of(e)` |
| `e.frame` | `neurolynq.RadioFrame.of(e)` |
| `e.node_data` | `neurolynq.NodeData.of(e)` |
| `e.node_status` | `neurolynq.NodeStatus.of(e)` |
| `e.span` | `neurolynq.SpanResult.of(e)` |

The fields that hold plain values stay on `Event`: `state`, `message`, `values`, `packet`,
`battery`, `real_time_clock_ms`, `sd_offset`, `memory_offset`, `occupancy` and `spectrum`.

## The API

A device's configuration is edited with `Configuration`, as the Java driver changes it, then
written:

```python
with p.edit_configuration() as c:              # once READY; or Configuration(data, hardware_version, ...)
    c.set("gsr_range", 1)                      # c.settings: each key, label, options, read-only reason
    notes = c.set_sensor_enabled("gsr", True)  # what else the rules changed: the expansion power
    out = p.write_configuration(c.bytes)       # then INITIALISED and one CONFIGURATION_RESULT
```

A change it refuses (no such setting or sensor, a read-only setting, a value it does not take)
raises `ValueError` with the core's reason, and changes nothing. The protocol also writes the ExG
chips' registers (`write_exg_registers`) and one sensor's calibration at one range
(`write_calibration`), each reported as a configuration write is, and reads the device's clock
(`read_real_time_clock`: a REAL_TIME_CLOCK event, `real_time_clock_ms`) or sets it to the wall
clock (`set_real_time_clock`). It starts and stops logging to the device's SD card (`start_logging`,
`stop_logging`), each ending with one LOGGING_RESULT; the device logs on its own, the state stays
READY, and its STATUS says whether it logs. It runs the firmware's factory self-test
(`start_factory_test(suite)`: 0 everything, 1 the LEDs, 2 the chips, 3 the LED states), which ends
with one FACTORY_TEST_RESULT (`FactoryTestResult.of(e)`: complete, the outcome, the verdict, the firmware's
failure mask and the report the device printed); the everything and chips suites write a test file to
the device's SD card, and delete it.
It also reads the Bluetooth module's version
(`read_bluetooth_module_version`), flips the red LED (`toggle_led`, also while streaming; the STATUS
says whether it is on) and has the device rewrite the configuration file on its SD card
(`update_sd_log_config`), each ending with one COMMAND_RESULT; `mac_address` is the device's
Bluetooth MAC, from its configuration; and `calibrations` its calibrations, each sensor and range
with the calibration in force and the defaults.

A Shimmer3R's SD card (LogAndStream v1.01.011 or later) is read over Bluetooth: `sd_free_space`,
`sd_list_directory` (16 entries at a time; the session's `sd_list_all` asks until none follow, and
raises an `SdListingError` for a listing that is not complete, which keeps its `SdResult`, the
firmware's FatFs status and how many entries it had listed),
`sd_file_info`, `sd_delete` (inside `data/`, or `events/` and `audio/` where the firmware writes
them) and `sd_download` from an offset (TRANSFERRING, each verified run of bytes an SD_DATA event,
its `sd_offset` and `packet`, then the SD_RESULT; `sd_abort` stops it), each ending with one
SD_RESULT (`SdResult.of(e)`: complete, the status, the figures, the entries and the message). The
session's calls return that result, and its `sd_download` hands each run of bytes to `on_data`. A
device without the transfer, or a path the firmware cannot take, is refused before anything is sent,
the result saying why. `sd_backup_path` is where a file goes for Consensys to import it.

The files the same firmware logs to its SD card are read by `SdDataFile`, as Consensys imports them,
in chunks so that a long file need not be held in memory:

```python
from shimmer_host_core import EventType
from shimmer_host_core.logandstream import SdDataFile, SdDataFileError

with SdDataFile() as f, open("000", "rb") as file:
    while chunk := file.read(1 << 16):
        for e in f.receive(chunk):       # INITIALISED, then a SAMPLE per record
            if e.type is EventType.SAMPLE:
                t = e.values[f.channel_index("Timestamp")]
    f.finish()                           # DISCARDED, if the file ends inside a record
```

A file it does not read raises `SdDataFileError`: unsupported hardware or firmware, a header cut
short, or a file logged with SD sync, which is not supported (Consensys PRO imports those).

**As a pandas DataFrame** (`pip install shimmer-host-core[pandas]`): `sd_file_dataframe(path)` reads
one data file whole, `sd_session_dataframe(folder)` every data file of a session as one recording,
and `Session.stream_dataframe(seconds)` a stream. `samples_dataframe(samples, channels)` makes one of
any samples, `Session.stream`'s or SAMPLE events' values. A row per sample, a column per channel in
the library's order, each named as Shimmer Capture's recordings name them: the channel's name with
`_CAL` or `_RAW` (`Accel_LN_X_CAL`, `Timestamp_RAW`). `attrs` holds the `units` of each column, the
`sampling_rate`, the `device` and, for SD, the `dropped_records`. Every value is the library's,
unchanged, a float64: nothing is resampled or filled in. A session's refused file raises
`SdDataFileError`, naming it, unless `skip_refused=True`, which warns and lists it in
`attrs["refused"]`.

```python
from shimmer_host_core.logandstream import sd_session_dataframe

df = sd_session_dataframe("2026-12-16_10.00.00")   # the session's folder
df.plot(x="Timestamp_CAL", y="Accel_LN_X_CAL")
```

**SD sessions, the factory test report, and streaming and logging together** (C ABI 19). `SdSession`
reads a logging session's files (`000`, `001`, ...: a new one every hour of sampling) one after
another as one recording: `SdSession.choose_files(os.listdir(folder))` puts the names in the order to
read them, or raises ValueError saying why; then `start_file(name)`, `receive(...)` and `finish()`
give the events as `SdDataFile` does, INITIALISED once. A file whose header is not the first's is
refused with an ERROR event naming it, not raised, and the session goes on.
`FactoryTestReport.parse(result.report)` reads a factory test's report test by test: its `fields`
(the board, the MCU, the model, the mask as printed and as meant, ...), its `tests` (each a
`TestResult` with its number, test, verdict, detail and fields) and the tests that `failed`.
`LogAndStreamProtocol.start_streaming_and_logging` and `stop_streaming_and_logging` start and stop
both at once, as the Java driver's startDataLogAndStreaming and stopStreamingAndLogging do; and
`start_factory_test` reads the device's status first, so that a device that is sensing is not sent a
test it would refuse. `Session` does not wrap the two new calls yet, and Shimmer Capture still
shows the factory test's report as the device printed it.

A Verisense speaks its own protocol over BLE. `VerisenseMessages` builds each request it takes
(`request`, and `write_time`, `write_operational_config` and the others that take something), joins
the messages it sends from its notifications (`receive`, and `reset` as each request is written), and
reads every payload the same way, as named fields (`parse_payload`: a `VerisensePayload`, its
`fields` and `entries` dicts of numbers and text). `VerisenseOperationalConfig` edits its
operational configuration, on the board and firmware the production configuration gives:

```python
from shimmer_host_core.verisense import VerisenseMessages, VerisenseOperationalConfig, VerisensePayloadKind

with VerisenseMessages() as m:
    p = m.parse_payload(VerisensePayloadKind.PRODUCTION_CONFIG, production_payload)
    board = [int(p.fields[k]) for k in ("hardware_major", "hardware_minor")]
    firmware = [int(p.fields[k]) for k in ("firmware_major", "firmware_minor", "firmware_internal")]
    with VerisenseOperationalConfig(operational_payload, *board, *firmware) as c:
        notes = c.set_sensor_enabled("accel1", True)   # what else that changed: its rate
        write = m.write_operational_config(c.bytes)    # the request, to write as one write
```

A request the firmware would refuse, a payload it never sends and a change the configuration refuses
raise `ValueError` with the core's reason. Which reply answers which request is the host's for now.

On a Pulse+ from revision 9 (C ABI 29), `ppg_needs_algorithm_hub` says whether the PPG needs the
algorithm hub (`algo_hub`) on, and `algorithm_hub_issues()` lists what in the configuration leaves
the hub sending nothing, or the PPG empty or saturated, as `(key, message)` pairs for the user.

Its data comes as `VerisenseDataBlock`s of samples, each value calibrated with its sensor's default
calibration: a block's `fields` (its sensor, its last sample's time, whether it follows on from the
one before), its `channels` (names and units), and its samples in bulk, `times` and each channel's
`calibrated` and `raw` values as an `array('d')`. `VerisenseDataStream(config)` decodes each
STREAMING message's payload in turn, with the operational configuration's sensors; a payload it
cannot decode raises `ValueError` with why. `VerisenseDataFile.read(bytes)` reads a file the device
logged into its `payloads` (each with its `fields` and `blocks`) and its `problems`, and
`VerisenseDataFile.recover_rtc(files)` reads one device's files together, giving the payloads stored
before its clock was set their real-world time:

```python
from shimmer_host_core.verisense import VerisenseDataFile, VerisenseDataStream

with VerisenseDataStream(c) as s:
    block = s.decode(stream_payload)               # a STREAMING message's payload
    x = block.values("Accel1_X")                   # one value per sample, at block.times

f = VerisenseDataFile.read(Path("data.bin").read_bytes())
problems = [p["kind"] for p in f.problems]         # CUT_SHORT, CRC, ...
```

**A Verisense's session, firmware update, calibration and factory test report** (C ABI 20).
`VerisenseSession` drives a Verisense on one link as `DockProtocol` drives a port: `connect()`, every
notification to `receive()`, `tick()` at `next_deadline`, each `VerisenseWrite` made (with response
where `with_response` says so). Its bootstrap reads both configurations (a READY event, with the
production configuration's fields and the operational bytes, None where erased); from READY it starts
and stops the stream (STREAM events), writes an operational configuration (the comms interlock and
the Bluetooth-off guard applied, a RESULT saying what they changed) and transfers the logged data
(`sync`: a SYNC_DATA per data response that passes its CRC, then a SYNC_RESULT).
`VerisenseConnectRetry` says whether to try a connection again. `VerisenseDfu.secure(init, image,
transport="serial" or "ble")` sends an application-only package to the bootloader, and
`VerisenseDfu.buttonless()` asks the application to reboot into it, each returning
`VerisenseDfuStep`s as `If820Update` does; `VerisenseDfuAttempts` says whether to make another
attempt. `VerisenseRequest.WRITE_DFU_MODE` is the way in, and `VerisenseMessages.usb_dfu_refused`
reads its NACK over USB (bootloader v2: update over BLE). `VerisenseCalibration.parse(blob)` (or
`seed`) reads the device's calibration blob, which `VerisenseDataStream.set_calibration` and
`VerisenseDataFile.read(data, calibration)` then calibrate the inertial sensors' samples with.
`FactoryTestReport.parse_verisense(text)` reads a Verisense's factory test report into the same shape
as a Shimmer's.

**The last small commands, and a Shimmer3 before LogAndStream v0.5.4** (C ABI 21). From READY:
`set_crc_mode(0, 1 or 2)` sets the link's checksum mode (a COMMAND_RESULT; a mode the firmware does
not take refused unsent), and `crc_mode` and `crc_failures` say what is in force and how many frames
failed it; `update_calibration_dump()` has the device apply its calibration dump again and reads the
configuration back (a CONFIGURATION_RESULT); `read_configuration_memory(offset, length)` and
`read_expansion_board_memory(offset, length)` read by address (a COMMAND_RESULT, then
`memory_read`, a `MemoryRead` of its command, offset and data), and
`write_expansion_board_memory(offset, data)` and `write_configuration_memory(offset, data)` write.
`DockProtocol` adds `read_clock_set_time()` (then `clock_set_time`), `write_expansion_board_id(offset,
data)` and `enter_bootloader(seconds)`. A Shimmer3 before LogAndStream v0.5.4, which has no
configuration memory, is configured by its settings' own commands: `edit_older_configuration()`
gives its settings to edit, and `configure(c.bytes)` writes each one that changed;
`set_sampling_rate`, `write_configuration` and `write_exg_registers` write through it there too.

**The event channel, audio recording, and the files written beside a data file** (C ABI 22). From
READY (the event channel's probe and opt-in while streaming too): `probe_event_channel()` asks whether the firmware has the event channel (an
EVENT_STREAM_RESULT, `EventStreamResult.of(e)`: `complete`, `enabled`, `message`), and `event_channel` then
answers True or False, None until the device has been asked; `set_event_stream(True or False)` opts
the link in to its records or out, each record then an EVENT_RECORD in any state (`EventRecord.of(e)`:
`kind`, `flags`, `seq`, `ticks`, `channel`, `state`, `dropped`, and `describe`, what it says); and
`read_event_channel_status()` gives an EVENT_CHANNEL_STATUS (`EventChannelStatus.of(e)`: the inputs
enabled, its five flags, the inputs' state, the next sequence number, and the edges dropped and
records lost). `probe_audio()` asks whether the firmware records audio (an AUDIO_SUPPORT,
`AudioSupport.of(e).supported`: True, False, or None for a probe that could not finish), `audio` then
answers, and `read_audio_status()` gives an AUDIO_STATUS (`AudioStatus.of(e)`: the mode, the state, the
fault, the seconds recorded and the recorder's counts). Each status is sent only once its probe
has said yes; otherwise a DISCARDED says why. A STATUS's `DeviceStatus` has `audio_recording` and
`audio_fault` (None where the device does not send them).

```python
out = p.probe_audio()                          # ends with an AUDIO_SUPPORT
out = p.probe_event_channel()                  # ends with an EVENT_STREAM_RESULT
with p.edit_configuration() as c:              # taken afresh after both: they decide its settings
    c.set("ttl_input", 1)                      # byte 232: button_mode, log_triggers, ttl_input
    c.set("audio_mode", 1)                     # byte 233: audio_mode, sound_level
    if audio_mode_records_speech(c.get("audio_mode")):
        ...                                    # raw audio records speech: ask first
    c.button_log_mode_behaviour                # what byte 232 does, as the firmware reads it
    changed = c.apply_firmware_rules(p)        # the firmware's own checks, before the write
    out = p.write_configuration(c.bytes)
```

A configuration offers byte 232's and byte 233's settings only where the device had said it has
them when it was taken; bytes read some other way offer them after
`Configuration.set_event_channel(True)` and `set_audio(True)`. What the device does with them (C ABI 45):
`board_support` says whether its board records presses and has the TTL input (a Shimmer3R's
SR48-6-0 has neither, and its firmware drops both from byte 232); `button_log_mode_behaviour` says
what byte 232 does as the firmware reads it with Start Logging On Button Press and the board, None
without the event channel; `sound_level_supported_by_readback(written, read_back)` says from byte
233 as written and as read back whether the firmware has the sound-level channel, None where the
write asked nothing. `default_text(key)` is what an empty `device_name` or `trial_name` becomes,
for the field's placeholder, and `blank` says the bytes were never written (the first six 0xFF).
Calibrations apart from a device (C ABI 46), in `shimmer_host_core.logandstream`:
`parse_calibration_dump` and `calibration_dump_bytes` read and build a calibration dump,
`parse_calibration_record` and `calibration_record` an inertial sensor's 21-byte record, and
`calibration_defaults(imu, sensor_id)` and `default_calibration(imu, sensor_id, range)` give each
sensor's defaults by `Imu`.
C ABI 47: `Configuration.set_exg_registers(chip, registers)` replaces one ExG chip's ten register
bytes in the edit, which keeps the unit's calibrations and the button mode it was read in, where a
`Configuration` made again from the bytes loses them; `shimmer_host_core.if820.crc32(data)` is the
CRC a module image is checked against; `if820_unsupported_reason` gives why a module may not be
updated as an `if820.Unsupported`; and `names_platform`, on the protocol and the dock, gives the
`NamePlatform` that wrote the name record read.
C ABI 48: `bluetooth_module_label(text)`, on the protocol and the dock, names the Bluetooth module
as every app shows it (`IF820 v1.4.18.18 test_249`); `if820_module_build(banner)` reads the
Infineon test build the module runs; `shimmer_host_core.if820.update_offered(banner, version, build,
replaces)` and `update_installed(banner, version, build)` say whether an image is an update for the
module and when the module runs it; and `if820_unsupported_for(test_build)` and
`if820_unsupported_reason_for(test_build)` refuse a test build's image to a Shimmer3R before
LogAndStream v1.01.027 (`BUILD_NOT_REPORTED`).
C ABI 49, a docked unit's calibrations given by the host: a unit read through a dock or its USB
port gives its configuration and no calibrations, which are on its card, in
`/Calibration/calib_<last four hex digits of the MAC>`, a calibration dump. Its
`Configuration.apply_calibration_dump(data)` takes that file (or a GET_CALIB_DUMP reply) and
returns how many records it took, 0 for bytes that are not this device's dump, which change
nothing. The blocks for the ranges in use take the file's records where the two differ, as
Consensys's configuration does, and nothing else changes; a range change then writes the unit's
own calibration for the new range.
`set_calibration_for_range(sensor_id, range, offset, sensitivity, alignment, calib_time_ms)` holds
a calibration typed for any range (the alignment 9 values by rows, or 3 rows), dated by this
host's clock, which a file given after it leaves as typed; `calibration_dump()` is the dump to
write back to that file after a docked configuration write, or None until a dump was given.
`FileRecords.parse_event_file(data)`,
`parse_audio_wav_header(data, file_length)` and `parse_audio_fingerprint_file(data)` read the
files the firmware writes beside a data file into a `header` and `records`, each a dict of numbers
and text by key, or raise `ValueError` saying why a file does not read. `sd_companion_kinds()` lists
the kinds (`events`; `audio`, with `.WAV` and `.AFP`), and `sd_companion_path(data_path, kind,
extension)` and `sd_data_path_for_companion(path)` give the paths either way. `SdDataFile` and
`SdSession` have `button_log_mode` and `audio_mode`, the SD header's bytes 225 and 226 (None before
the header, and `audio_mode` for a Shimmer3). `Session` has the five calls, each returning its
result (a status that is not sent raises `SessionError`), `event_channel`, `audio` and
`apply_firmware_rules(c)`. Shimmer Capture's Events and audio tab and its editor's Write use
them (below).

**The factory test's text, the clock, and reading again** (C ABI 27):
`LogAndStreamProtocol.set_real_time_clock_at(at_ms)` sets the device's clock to a time in
milliseconds since the Unix epoch, as `set_real_time_clock` sets it to now; `set_auto_clock(False)`
keeps the library from setting the clock on its own, at the handshake and before a logging start,
and `auto_clock` says which it does. `inquire()` asks for the channels again and
`read_calibration_dump()` reads the calibration dump again, each ending with one COMMAND_RESULT
(0x01, 0x9A). A factory test's report also comes as FACTORY_TEST_REPORT_TEXT events, the next part
in `message`. `Session` has them: `Session(link, auto_clock=False)`,
`set_real_time_clock(at_ms=None)`, `inquire()` and `read_calibration_dump()` (each returning the
bytes read, or raising `SessionError` with the result's message), and `factory_test(suite,
on_text=None)`.

**The handshake's checksum mode** (C ABI 28): `LogAndStreamProtocol.set_handshake_crc_mode(mode)`
chooses the checksum mode the handshake turns on, 0 none, 1 (the default) or 2 bytes, for a host
that wants its own mode without a second `set_crc_mode` once READY; anything else raises
`ValueError`. `handshake_crc_mode` gives it, and `Session(link, handshake_crc_mode=2)` sets it.

**What to tell a person about the calibrations** (C ABI 30): `LogAndStreamProtocol.calibration_warnings`
is a list of `CalibrationWarning`s, each a stable `key` and the `message` to show, found afresh from
what the handshake read (empty before it). Today there is one, `stale_ln_accel_default`: a Shimmer3
whose own low-noise accel calibration is the pre-2025 default record (offset 2253, sensitivity 92,
the Kionix alignment), which reads about 17 % high, as the Java driver warns of it. The record stays
in force, so decoded values are unchanged; show the warning once a connection, and let the user
recalibrate. `Session.calibration_warnings` gives the same, and `SdDataFile.calibration_warnings`
checks a file's header the same way (empty until the header is read).

**The clock with a configuration write over the dock** (C ABI 31): `DockProtocol.write_configuration`
sets the device's clock to the wall clock first (WRITE RTC_CFG_TIME, stamped when sent), as Consensys
writes a docked device's configuration (BasicDock.CallableWriteConfig), even when no chunk differs.
If the device does not acknowledge the clock, no chunk is sent and the configuration is read back.
The result's count then follows "the clock set to the wall clock, then " or "the clock not set, so ".
`set_clock_with_configuration(False)` leaves the clock alone and `clock_with_configuration` says
which it does; it is on by default, sends nothing, and a write takes it as it is when called.
Shimmer Capture's write over USB leaves it on.

**Each sample's time on the device's clock** (C ABI 32), as log-and-stream-common's
`docs/SHIMMER3_TIMEKEEPING.md` §7.1 places a stream on an absolute timeline:
`LogAndStreamProtocol.set_sensor_clock_time(True)` gives a Bluetooth stream the `RealTime` channel
(calibrated, milliseconds since the Unix epoch), last of the channels, and `sensor_clock_time` says
whether it does. It is off by default, sends nothing, and takes effect when the channels are next
listed, so set it before `connect`. The last clock read before the stream (`read_real_time_clock`)
anchors it: exact on a Shimmer3R, whose packet timestamp is the low 24 bits of the clock; estimated
on a Shimmer3, whose clock is the counter plus an offset the firmware never sends over Bluetooth,
taken from the read's midpoint against the packet with the least delay in the stream's first 500 ms
(its first samples held until then), with half its round trip the uncertainty; and with no read since the
clock was set, or a status saying it was never set, the first packet's arrival on the host's clock,
as System_Timestamp_Plot. Samples are spaced by the device's counter in every case, and a gap longer
than half the counter's period has its hidden wraps added back from the host's clock (`Timestamp` is
left as the Java driver computes it). `timeline` says how the stream was placed: a `Timeline` of its
`source` (a `TimelineSource`: `HOST`, `ESTIMATED` or `EXACT`), `first_sample_ms`, `uncertainty_ms`
(0 exact, NaN on the host's clock), `recovered_wraps`, `wrap_margin_ms` (exact only, else NaN) and,
from C ABI 37, `skew_ms` (the device's clock minus the host's at the clock read, NaN on the host's
clock), or None before the stream's first sample and when the channel is off. `Session(link,
sensor_clock_time=True)` sets it, and `Session.sensor_clock_time` and `Session.timeline` give the same.

**Reconnecting after a lost link** (C ABI 33). A device out of range or switched off ends the link;
the host reconnects by the platform's id for the same device (BLE) or by reopening the same serial
port (Classic), each try a new link and a new `LogAndStreamProtocol`. `Reconnector(monotonic_ms,
policy=None)`, made when the link is lost, says when: it is driven like a protocol, `tick()` when
`next_deadline` is due (None when nothing is), and `attempt_succeeded(attempt)` or
`attempt_failed(attempt)` for each try it started; `cancel()` stops it. Each call returns a list of
`ReconnectAction`s to act on in order, each of a `ReconnectActionKind`: `START_ATTEMPT` (open try
`attempt`); `ABANDON_ATTEMPT` (it overran, or was cancelled, as `reason`, an `AbandonReason`, says:
release it, then report it failed once it has unwound); `ATTEMPT_FAILED` (`timed_out`, and
`next_delay_ms` to the next try, None when giving up); `CLOSE_LATE_LINK` (an abandoned try connected
anyway: close that link); and `FINISHED`, its `outcome` a `ReconnectOutcome`: `CONNECTED`,
`CANCELLED` or `GAVE_UP`. With no policy it is the library's default, which `ReconnectPolicy()` also
is: tries at 1 s, then 2, 4, 8 and every 15 s, each allowed 30 s, a 5 s settle after an abandoned try,
until cancelled. A `ReconnectPolicy` sets each of those, and `max_attempts` and `max_duration_ms`
(None for no limit). Times default to now; a reconnector is a context manager, like the protocol.
Once back, `shimmer_host_core.logandstream.plan_stream_resume(streaming_before, sd_logging_before,
streaming_after=None, sd_logging_after=None)` gives a `StreamResumeAction`: `NONE`, `START_STREAMING` or
`START_STREAMING_AND_LOGGING`. The "after" values are the status read once reconnected
(`DeviceStatus.streaming` and `.sd_logging`), None where unknown. The firmware stops the stream on a
lost link and leaves an SD log running, so a stream comes back as a stream, and as stream and log only
when the status says the log ended too; with no status it never starts a second log. `Session` does
not reconnect by itself yet.

```python
with Reconnector() as r:                             # when the link is lost
    while r.next_deadline is not None:
        time.sleep(max(0, r.next_deadline - monotonic_ms()) / 1000)
        actions = r.tick()
        while actions:
            a = actions.pop(0)
            if a.kind is ReconnectActionKind.START_ATTEMPT:
                ok = open_link_and_handshake()       # the host's: a new link, a new protocol
                actions += r.attempt_succeeded(a.attempt) if ok else r.attempt_failed(a.attempt)
            elif a.kind is ReconnectActionKind.FINISHED and a.outcome is ReconnectOutcome.CONNECTED:
                status = read_status()               # the host's, on the new link
                send = plan_stream_resume(was_streaming, was_logging, status.streaming, status.sd_logging)
```

**The clock drift** (C ABI 50): how fast a device's clock runs against this host's, measured over
one link. `ClockDriftMonitor()` is given each reading of the device's clock with `add(host_s,
device_s, round_trip_ms, monotonic_ms)`: this host's wall clock at the middle of the read's round
trip and the device's clock, both in seconds since the Unix epoch, the round trip in ms, and this
host's monotonic clock in ms. `ppm` is the fit, positive for a device that runs fast and None until
two readings at different times; `elapsed_minutes` is the time the series spans. `add` returns a
`ClockDriftEvent`, whose `kind` is a `ClockDriftEventKind` and whose `step_s` is the step's size:

- `READING`: one more reading.
- `HOST_STEP`: this host's wall clock was set, seen as it and the monotonic clock disagreeing by
  more than 0.5 s. The series starts again from this reading, and `host_steps` counts it.
- `DEVICE_STEP`: the offset moved by more than 1 s, so the device's clock stepped. `device_steps`
  counts it, and the reading stays in the series.

`ClockDriftMonitor(device_step_s, host_step_s)` takes other thresholds, both or neither. Call
`rebaseline()` when the device's clock is written: the readings go and the counts stay. `reset()`
drops both. `readings` is the series, each a `ClockDriftReading` with its `offset_s`.
`csv_rows(metadata=None)` gives it as CSV rows without line endings: a `# name: value` row for each
item of `metadata`, the names, then a row per reading. A monitor is a context manager, like the
protocol.

```python
with ClockDriftMonitor() as drift:
    while measuring:
        sent = time.time()
        device_s = read_device_clock()               # the host's: the REAL_TIME_CLOCK event's value
        back = time.time()
        event = drift.add((sent + back) / 2, device_s, (back - sent) * 1000, time.monotonic() * 1000)
        if drift.ppm is not None:
            print(f"{drift.ppm:+.1f} ppm over {drift.elapsed_minutes:.0f} min")
    rows = drift.csv_rows({"device": name, "ppm_fit": drift.ppm})
```

*Added in C ABI 50 (DEV-1833). Tests: `tests/test_clock_drift.py`. Not run on a device: it needs
none.*

**The bytes the protocol last read** (C ABI 26), for a host with its own device model:
`LogAndStreamProtocol.calibration_dump` is the device's calibration dump as the handshake, or the
read-back after a configuration or dump write, read it (its two length bytes, then as many bytes as
they say), and `write_calibration_dump(data)` writes one in that form (chunks of 128 from address 0,
then read back, ending as `write_calibration` ends). `calibration_dump` is None on a Shimmer3 before
LogAndStream v0.6.7, before the handshake reads it, from a write's start until its read-back has
read it again, and when its length reads 0xFFFF (erased). `inquiry_response` is the last inquiry
reply's payload after its opcode, and `inquiry_channel_ids` its channel IDs in packet order (empty
for none). `status_bytes` is the last status's bytes as received, and `status_pushed` whether the
firmware pushed it unasked (True) or it answered a GET_STATUS the core sent (False), told by when it
came. Each is None until read. `Session` has no call of its own for them yet.

**The SR number** (C ABI 24): the board's identity, programmed as Consensys's factory build does.
`LogAndStreamProtocol.write_expansion_board(board_id, revision, special_revision)` writes the whole
16-byte page over Bluetooth and reads it back (one COMMAND_RESULT, command 0x64, complete only if
the board reads back as written); `DockProtocol.write_expansion_board` does it over the dock (the
WRITE_EXPANSION_BOARD_ID request's result, MALFORMED_REPLY where the page reads back otherwise). An
ID of 0 or 255 is refused unsent, and a value that is not a byte raises ValueError.
`sr_boards(hardware_version)` lists the boards to offer (`SrBoard`: `id`, `name` and `label`,
"ECG/EMG/Resp (SR47)"): a Shimmer3R's five, or the Shimmer3's sensor boards.

**A Verisense session's operations, the button mode in two parts, and a host's Verisense
utilities** (C ABI 23). From READY a `VerisenseSession` runs one operation at a time, each ending
with an OPERATION_RESULT (`operation`, a `VerisenseOperation`, and for a debug command its
`debug_command`; `complete`, `message`), the state left as it was: `read_calibration()` (a
CALIBRATION first: the blob as `payload`, its `blocks`, None where it does not read as one, to read
with `VerisenseCalibration.parse`); `write_calibration(blob)` (in chunks of 128 bytes, refused
unsent before firmware v2.00.006 and for a blob that is not a version 2 one of at most 1280 bytes);
`max86xxx_led_test(True or False)` (a PPG_LED_TEST_FAILED first where it did not pass: a
`VerisensePpgLedTestFailure`, which the board decides, and `has_max86xxx`; PPG_COMMS is a PPG
that did not answer, not dead LEDs); `debug_command(VerisenseDebugCommand.LED_TEST, arg0, arg1)`
(a DEBUG_REPLY first for the two the device answers, and for the payload CRC check a
PAYLOAD_CRC_ERRORS of `bank_indexes`, at most `VerisenseSession.PAYLOAD_CRC_CHECK_MOST`); and
`run_factory_test_report(hardware_major, hardware_minor, hardware_internal, suite, quiet_ms)` (the
text as FACTORY_TEST_REPORT_TEXT events as it comes, then a FACTORY_TEST_REPORT with its
`FactoryTestOutcome` and the whole `text`, given up after `quiet_ms` of quiet,
`VerisenseSession.REPORT_QUIET_MS` by default). A number out of its range raises `ValueError`.

```python
out = s.debug_command(VerisenseDebugCommand.CHECK_PAYLOAD_CRC_ERRORS)
# ... the reply received: a DEBUG_REPLY, a PAYLOAD_CRC_ERRORS (e.bank_indexes), the OPERATION_RESULT
out = s.run_factory_test_report(68, 9, 258, 0)   # the board's own hardware version, every test
# ... FACTORY_TEST_REPORT: FactoryTestReport.parse_verisense(e.text)
```

Configuration byte 232's button mode holds two settings a host can show apart:
`split_button_mode(value)` gives its `ButtonModeParts` (`records_presses`, and `logging`, a
`ButtonLogging`: AS_BEFORE, NONE, SINGLE_PRESS, DOUBLE_PRESS), read as the firmware reads the byte;
`join_button_mode(records_presses, logging)` gives the `ButtonMode` to set, None where the firmware
has none for the two together (`can_record_presses_with(logging)`); `with_press_recording(value,
user_button_enable)` turns recording on in a value; and `button_logging_options()` lists the
choices with their labels. A value that is not a byte raises `ValueError`.

The module `shimmer_host_core.verisense.utilities` does what a host does around a Verisense as every
host does it:
`parse_advertised_name(name)` (a `VerisenseAdvertisedName` of `prefix`, `passkey_id` and
`unique_id`, None where it is not one), `build_advertised_name`, `mac_id_from_name`,
`pairing_pin(unique_id)`, `default_passkey_for_id`, `device_file_tag`, the file names
`upload_binary_file_name`, `calibration_file_name` and `parsed_csv_file_name` (by a time in ms since
1970, written as UTC), `sensor_folder_segments` and the folders under a sensor's (`BINARY_FILES`,
`CALIBRATION_PARAMETERS`, `SENSOR_CALIBRATION`), `apply_duplicate_suffix` and
`next_available_duplicate_file_name(name, existing)`, `charger_status_text` and
`firmware_version_text`. Where the library refuses, they raise `ValueError` with its reason.

The transport is the host's. Over BLE, the package has one: `BleLink`, through bleak (`pip install
shimmer-host-core[ble]`; Windows, macOS, Linux). And `Session` runs the whole host on a link, for
code that is not asyncio, such as a test station's script:

```python
from shimmer_host_core.logandstream import Session

with Session.ble("E8:CB:ED:5A:2F:31") as s:   # the address (macOS: a CoreBluetooth UUID); returns READY
    print(s.identity)                         # the device, firmware, sampling rate and packet size
    with s.edit_configuration() as c:
        c.set_sensor_enabled("gsr", True)
        result = s.write_configuration(c.bytes)   # complete, sampling_rate, message
    samples = s.stream(5)                     # 5 s of samples, one value per channel (s.channels)
    s.start_logging()                         # then s.read_status().sd_logging says whether it logs
    report = s.factory_test(2).report         # the chips; the device prints a report, READY after
```

Each step returns once done (a `ConfigurationResult`, `LoggingResult`, `CommandResult`,
`DataRateResult`, `FactoryTestResult`, `Battery`, `DeviceStatus`, the device's clock, the
Bluetooth module's version, or an event channel or audio call's result), or raises `SessionError`:
the link dropped, the protocol
failed, or the step took too long. `on_sample` and `on_event` hear every sample and event as it
comes, on the session's own thread. A `Session` runs any link with `BleLink`'s coroutines (`open`,
`write`, `close`). `Session.serial("COM7")` runs it over Bluetooth Classic, on the serial port the
operating system made for the paired device (`/dev/cu.<name>` on macOS, the `/dev/rfcommN` that
rfcomm binds on Linux), through `SerialLink`.

**The serial links** (`shimmer_host_core.serial`, `pip install shimmer-host-core[serial]` for
pyserial): `SerialLink(port)` is a paired device's Bluetooth Classic port, where opening the port is
what connects; it keeps a READY link awake (`keep_alive`), as a Classic link needs. `UsbSerialLink(port)`
is a USB serial port that speaks the dock protocol, opened as `bindings/HOST.md`'s USB link says
(115200 8N1, no flow control, RTS asserted, DTR as Consensys sets it from the port's USB vendor:
`dock_data_terminal_ready`, or `data_terminal_ready=` to say). Each reads its port on a thread of its
own and writes on another, in order. A port name may be a pyserial URL: the tests run both over
`loop://`. Shimmer Capture's links (`examples/capture/links.py`) are these, and the HIL's too.

`BleLink` finds the device's serial service among the services it offers, not from its name, by the
`profiles` it is given: `GATT_PROFILES` (in `shimmer_host_core.logandstream`, which `Session.ble`
gives it) are the Shimmer3R's IF820 CYSPP (whose RX flow characteristic it subscribes to as well, as
the module expects) and the Shimmer3's RN4678 transparent UART. Each write goes in pieces no longer than one
write without response carries (the ATT payload of the link's MTU). While Windows still holds a link
for a process that ended, it withholds the service; `open` tries again for up to 45 s. On Windows 11
it asks for a short connection interval, as Shimmer Capture does (below).

**The Bluetooth module's update** (a Shimmer3R's IF820, on LogAndStream v1.01.022 or later):
`Session.update_module(image)` runs the library's update (`If820Update`) over `BleLink`'s update
channel (`module_update()`, Infineon's OTA service beside the serial one, `bindings/HOST.md`), and
returns its `ModuleUpdateResult`, complete or not; `cancel_module_update()` stops it before VERIFY.
While it runs every other call raises. Once it has dropped the link, or the module has taken the
image (it restarts), the session has ended: open a new one. `update_available(banner, latest)` says
whether an image is an update for the module `read_bluetooth_module_version` reported. Not run on a
device yet.

**The dock protocol** (C ABI 17): `DockProtocol` is what a Shimmer3R speaks over its USB-C port,
and a docked Shimmer3 over its dock's UART, driven as `LogAndStreamProtocol` is over a serial port the
host opens (`bindings/HOST.md`, the USB link: 115200 8N1, no flow control). Each request ends with a
DOCK_RESULT event (`DockResult.of(e)`: a `DockRequest` and a `DockOutcome`); the battery,
the clock and the factory test's result are the protocol's own events. `edit_configuration()` edits
what it read, and `read_names(record)` and `build_names(names)` read and build the name record in
the expansion board's memory. Shimmer Capture connects over USB (`DockDeviceSession` in
`examples/capture/device.py`, `UsbSerialLink` in `links.py`), and greys out what the dock cannot do.
The capture example has no names view yet, over Bluetooth or USB.

`DockSession` runs the dock protocol on a port for code that is not asyncio, as `Session` runs
LogAndStream: `DockSession.usb("COM5")` opens the port (`UsbSerialLink`) and returns once the device
is identified and its configuration read. Each call returns once done: `read_battery()`,
`read_real_time_clock()`, `set_real_time_clock()`, `read_clock_set_time()`,
`read_bluetooth_module_version()`, `read_configuration()`, `write_configuration(data, set_clock=)`
(the clock set first by default, as Consensys does; `clock_with_configuration` for every write),
`read_expansion_board_memory`, `write_expansion_board_memory`, `read_names`, `write_names`,
`restore_stock_names`, `write_expansion_board` (factory work) and `factory_test(suite)`. A read that
does not complete raises `SessionError` with its result's message, and the session goes on; a write
returns its result. `tests/test_dock_session.py` runs it against the dock traces; it has not run on
a device yet.

**A multi-slot dock** (C ABI 18): `SmartDockProtocol` drives a Base6's or a Base15's command port,
as `DockProtocol` drives a Shimmer's: `connect()` (its `smartdock_version` and `slot_count`),
`read_occupancy()`, `read_active_slot()`, `select_slot(slot, SlotAccess.WITHOUT_SD_CARD or
WITH_SD_CARD)` and `disconnect_all_slots()`. Each request ends with a SMARTDOCK_RESULT event
(`SmartDockResult.of(e)`: a `SmartDockRequest` and a `SmartDockOutcome`); OCCUPANCY
(`Event.occupancy`), ACTIVE_SLOT (`ActiveSlot.of(e)`) and SMARTDOCK_RESTARTED are its own. Once a
select ends complete, after the slot has settled, the Shimmer's UART, the base's other port, is that
slot's: connect a new `DockProtocol` on it, and end it with `link_lost` before the next slot change
(`bindings/HOST.md`). LogAndStream Capture has no base view yet: it is to come.

**The docked device's calibrations** (C ABI 36): `DockProtocol.calibrations`, `calibration_warnings` and `config_rewritten_ranges`, as `LogAndStreamProtocol` gives a connection's: the configuration's calibration blocks (for the ranges in use) over each sensor's defaults, since the dock reads no calibration dump; what to tell a person about them; and the bytes the firmware rewrites. Empty before the configuration is read.

**The device's clock against the host's** (C ABI 37): `Timeline.skew_ms`, the device's clock minus the host's at the clock read that anchored the stream (the value read against the host's clock at the read's midpoint; NaN on the host's clock).

**Calls in the wrong state, and the keep-alive** (C ABI 38): a call made in a state that does not take it is refused unsent, a DISCARDED event saying why, and the session goes on (it failed the protocol before; an argument a call does not take still does); on `Session` it raises `SessionError` with that reason at once. `set_keep_alive(False)` turns off the status read that keeps a quiet READY link awake, and `keep_alive` says which it does. `Session(link, keep_alive=None)` takes the link's own `keep_alive` if not given (True for a link without one), and `BleLink`'s is False, since BLE does not slow when left quiet. None is read while the device logs to its SD card.

**Running settings** (C ABI 35): `write_running_settings(rate_hz=None, sensors=None, gsr_range=None, internal_exp_power=None)` (also on `Session`, until its `ConfigurationResult`) sets what the unit runs by setting commands, not a configuration write: the sampling rate, the enabled sensors (the three bytes of the configuration's enabled-sensors bitmap), the GSR range (0 to 7) and the internal expansion power (0 or 1); `None` leaves one as it is. READY only; one `CONFIGURATION_RESULT`. The firmware copies each value into its configuration image, as a configuration write does; the held configuration is not changed (read it afresh). A unit that logs to its SD card refuses them.


**The bytes the firmware rewrites** (C ABI 34): `config_rewritten_ranges` (`RewrittenRange(start, length, mask)`); the session has the same.

**What a host shows beside a configuration** (C ABI 34): on a `Configuration`, `sensor_unavailable(key)`, `exg_modes`, `exg_mode`, `set_exg_mode(index)` (-1 for off), `rate_rows` (`RateRow(sensor, hz, covers)`) and `setting_gate(key)`.

**The configuration read again** (C ABI 34): `read_configuration()` re-reads it from the unit and replaces the held copy, ending with one `COMMAND_RESULT` (0x8E, saying how many bytes differ from what was held). Nothing is written. The calibration dump is read again by `read_calibration_dump()` (C ABI 27).

**The recorded sensor** (C ABI 25): `RecordedSensor` is the library's recorded sensor
(`bindings/HOST.md`), a Shimmer3 or Shimmer3R, a dock, a base or a Verisense that answers from the
conformance traces whose text it is given, for trying a host with no hardware. It is one device, which
lasts across the links a host opens to it (`link()`, a `TraceSensor`, with `open`, `write` and
`close` as `BleLink` has them): its memory reads back as written, its clock runs from when it was
set, its red LED is in its status, and each link starts with no checksum. `TraceSensor(traces)` is a
sensor and its one link. Its test hooks: `hold_replies(match)` (its `held` and `release()`),
`fail_next(match, reply)`, `push(data)` and `drop(reason)`, callable from any thread. A link's
`module_update()` is an update channel answering as a healthy IF820, which `set_update_options`
makes stall, write slowly, restart late or refuse VERIFY, and after which the module reports what
`set_version_after_update` says. The package keeps time and moves bytes; what it answers is the
library's.

`examples/stream_ble.py` is a whole host by hand, over `BleLink`:

```
pip install bleak
python examples/stream_ble.py Shimmer3R-2F31 10              # stream for 10 s
python examples/stream_ble.py Shimmer3R-2F31 5 --rate-test   # the firmware's throughput test
```

**Shimmer Capture** (`examples/capture`) is this binding's app, the one every
binding ships and that does what `bindings/CAPTURE.md` says: several Shimmer3 and Shimmer3R devices
at once, each over BLE (bleak) or Bluetooth Classic (the serial port the operating system makes for a
paired device: a COM port on Windows, `/dev/cu.<name>` on macOS, `/dev/rfcomm<n>` on Linux once
bound), and the library's recorded sensor (the package's `TraceSensor`), which answers from the
conformance traces, for trying it with no hardware. The protocol is the same on all of them; only the transport differs. Not here yet, of what
`bindings/CAPTURE.md` asks: the Bluetooth module's update, which the binding's `Session` runs.
`examples/capture/cards.py` has the words for the module's label and its log line, with no window:
the Device tab and the log show them. The app has no names view, so it does not show which
platform wrote a name record.

```
pip install -e .[capture]
python examples/capture
python examples/capture --check recorded Shimmer3R-86F8 Shimmer3-3E36   # the spec's check, no window
```

For testing a link, each device's row shows its configured and received rate, samples missing by
gaps in the device's own timestamps, reception beside the protocol's own PRR, the arrival delay
(which grows when a link falls behind), time since the last sample, the battery, link losses and
errors, and the firmware's data-rate test; the Reception tab charts reception, received rate and
delay each second. The selected devices can read the battery and the status, record to CSV, write
the sampling rate and run the data-rate test for 5, 10 or 30 s. The Signals tab plots the chosen
device in panels by channel name, over 5, 10 or 30 s, calibrated or raw. "Stream for" stops
streaming after a set time, "Record each stream to CSV" records every start, the log can be
filtered to warnings or errors, and "Copy summary" puts every device's figures and this machine's
details on the clipboard.

The **Device** tab acts on the chosen device and shows what it last reported:

- **its clock,** read, or set from this computer's and read back, shown in this computer's local
  time with its difference from this computer's clock and the round trip;
- **the clock drift:** the clock read every 1, 10, 30 or 60 s while the device is ready, the
  differences fitted by least squares (ppm, and seconds a day), a new fit when this computer's own
  clock steps, saved as CSV;
- **the red LED** toggled, then the status read, whose flag says whether it is on; **the Bluetooth
  module,** once read, by the library's label for its version (`bluetooth_module_label`: `IF820
  v1.4.18.18`, or `not reported`), with the module's own text after it in the log; **the MAC
  address**;
- **SD logging** started (the device's clock set first, unless it logs already) and stopped, then
  the status read for its SD logging flag; **the SD configuration file** updated;
- **the factory self-test,** any of its four suites. It holds the device until its report ends:
  every other command waits, and the app says so. Then the result, and the report with PASS, FAIL
  and WARNING picked out, to copy or save.

The **Events and audio** tab is the event markers and audio view (`examples/capture/events.py`). The
app asks each device once, as it connects over Bluetooth, whether its firmware records audio
(`probe_audio`) and has the event markers (`probe_event_channel`), and takes its configuration after
the two, since they decide which settings it has; the tab and the Device tab say what each answered:
yes, no, or not asked yet. Where the firmware has them, from READY:

- **Event markers on, off** (`set_event_stream`); they are off after connecting. The result is shown
  in the library's words.
- **Each record** is listed as it arrives, the newest first, at most the last 200: its sequence
  number, its time on the device's clock (its ticks at 32768 a second, as seconds), and what it is.
  A gap in the sequence numbers (16 bits: after 65535 comes 0) is records the link lost, and their
  count is shown. **Clear** empties the list and the count.
- **On the plot,** while the device streams, each button or TTL edge and each loss of edges is drawn
  on every panel as a dashed vertical line, coloured for its input (the button, the TTL input, or
  none), with the library's words for it; the inputs' state and heartbeats are only listed. A record
  is placed by its distance from the latest sample: the low 24 bits of its ticks less that sample's
  raw `Timestamp`, as a signed 24-bit difference at 32768 ticks a second, added to that sample's
  place on the time axis. One that comes before the stream's first sample, or while the device does
  not stream, is not drawn. At most the last 500 are kept; a label closer than 40 pixels to the one
  before it is left out; **Clear plot** empties them with the samples.
- **Save as CSV** (while the list holds a record) writes every record since the list was last
  cleared, the oldest first, to `events_<live or file>_<yyyy-mm-ddThh-mm-ss-mmmZ>.csv` where the
  recordings go: `source,seq,type,event,channel,button,ttl,flags,ticks,unix_ms,time_utc,dropped`,
  the time `(ticks + offset) / 32.768` ms since the Unix epoch with three decimals (the offset an
  event file's `rtc_offset_ticks`, 0 live) and in UTC; RFC 4180 cells, CRLF line ends.
- **Open a file...** reads an event file (no extension), a WAV (`.WAV`) or a fingerprint file
  (`.AFP`), by its extension in any case, through `FileRecords`, and shows its name, then each field
  of its header as `key: value`, and for a fingerprint file the count of its CHUNK and LANDMARK
  records. An event file's records replace the list, which then says which file it shows, until a
  live record clears it. A file the library does not read shows its refusal, and the list stays as it
  was.
- **Read event status** and **Read audio status,** each shown in the library's words, each offered
  where its probe said yes.

Its settings (Button Mode, What Else Starts Logging, Record TTL Input, Audio Recording, Sound Level)
are in the Configure tab, listed by the library like every other, where the device has them. The
Device tab also shows the status's two audio flags, Recording audio and Audio fault, where the
firmware records audio. None of it over USB: the dock protocol has no event markers and no audio
recording.

The **Configure** tab edits the chosen device's configuration through the library's
`Configuration`: every sensor and setting it lists, what a change also changed or why it was
refused, the problems, and the bytes the edit changes; then Write or Revert. Write makes the
firmware's own checks on the edit first (`apply_firmware_rules`), and shows how many bytes they
changed; where the edit's Audio Recording would keep raw audio, which records speech, and the
device's own does not already, it asks first and writes nothing on a no; then the ExG registers if
they changed, then the configuration. It is taken afresh after every configuration write.
**Read from device** reads the configuration again from the device (`read_configuration`, over
Bluetooth and over USB), in place of the copy the app holds and of the edit, and says which bytes
differ from that copy ("2 bytes differ from what this app held (at 232, 233)", the first eight
offsets and a count of the rest), in the editor and in the log; where the edit has changes not yet
written it asks first, and reads nothing on a no. Nothing is written. Revert takes the edit again
from the copy the app holds, without asking the device.

**The configuration image.** **Save .bin** saves the configuration as the editor has it, edits
included, to the working folder as `<platform>_<MAC>_config_<yyyymmdd_hhmmss>.bin`, named as a
recording is. **Load .bin** puts a file's bytes in place of the edit, read as this device's
configuration: a file of another length than the device's configuration is refused, saying so,
and the edit stays as it was. A loaded image reaches the device only by Write, which asks first
("Write the configuration image loaded from ... to the device?") and writes nothing on a no; the
firmware's own checks are made on it like on any edit. After every configuration write (not the
sampling rate's or a calibration's) the configuration read back is compared with the bytes
written, apart from those the firmware rewrites, which the library lists
(`config_rewritten_ranges`: the MAC address and the configuration-file flag's bit), and the
verdict is shown in the editor, on the device's line and in the log: "Verified: ...", or how many
bytes read back differently and the first one's offset, as a warning, since the device may have
corrected them. The recorded sensor on USB answers a write's read-back from its recording, not from
what was written, so there the verdict always names bytes; the dock protocol's own result counts
the same ones. There is no hex view of the image yet.
**Calibration file…**, shown for a docked device (USB) only, gives the edit the unit's calibration
file from its card, a drive on the computer while the unit is docked
(`Calibration/calib_<the MAC's last four hex digits>`), so a range change writes the unit's own
calibration for the new range, not the range's default (`apply_calibration_dump`, C ABI 49). A
block for a range in use that the file changes shows as an edit, written by Write. The
log says `Calibration file <name>: <n> records taken`, or that it is not this device's calibration
dump and nothing was taken; a file not named for this unit is taken all the same, with a warning
first. The app keeps the file for the device and gives it again to each edit taken afresh (Revert,
Read from device, a write's read-back, an image loaded). Nothing is written to the card: the app
types no calibration while docked, so the card's file already holds the dump.
Beside them it shows what the library holds back: each sensor the board does not carry, greyed,
with `sensor_unavailable`'s reason (the boards that carry it named); the event channel's, audio's
and the TCXO's settings, where `setting_gate` says why they are held; and each enabled sensor's own
rate against the sampling rate (`rate_rows`).

On a board with ExG (`exg_modes` not empty) the ExG sensors are the **ExG card** (`bindings/CAPTURE.md`,
"The ExG card"): Off and each of the board's modes as one choice (`set_exg_mode`), custom only
while the chips hold it; what the chips hold; the gain and resolution; and,
under **Advanced**, the rest of the library's ExG settings and the two chips' register banks
(configuration bytes 10-19 and 20-29) as editable hex. A bank edited is set in the edit itself
(`set_exg_registers`); anything but 10 bytes of hex is refused, saying so, and changes nothing. The settings list leaves the ExG settings to the card. The card was
tested on the recorded sensor read as an ECG/EMG/Resp (SR47) board, never on a real ExG board.

The **Calibration** tab shows the chosen device's calibrations as the library reads them
(`calibrations`): a sensor, under the spec's names, at a range, the range the configuration has in
use marked so and chosen first; the offset, sensitivity and alignment in force, and whether they are
the device's own (where they were read, and when calibrated where the dump dates it) or the
defaults. They can be edited, then Write (`write_calibration`, its result shown), Put the defaults
in, or Revert. They are read afresh after every configuration or calibration write; write a
calibration after a configuration, as the device rebuilds its calibrations from one written. Where the
library warns of a calibration (`calibration_warnings`: a Shimmer3's low-noise accelerometer still on
the pre-2025 default), it is said in the log once a connection, and on the low-noise accelerometer's
calibration here; the values are shown and used as stored.

The **SD card** tab reads the chosen Shimmer3R's card over Bluetooth, without docking it
(`examples/capture/sdcard.py`, over the library's SD calls; LogAndStream v1.01.011 or later, and not
while the device streams, logs, or is docked or on USB):

- **Read the card:** its free space, then its root. A folder opens by its name, listed 16 entries at
  a time until no more follow, and is kept; each part of the path shown opens its folder.
- **Each entry** has a tick box, its size, and when it was last written, in this computer's local
  time. One that cannot be opened by its name (the card cut it at 64 characters, or no file on a
  host can have it) cannot be opened or ticked.
- **Download selected** takes the files under the entries ticked, folders walked, into `SD card/` in
  the working folder. With **Consensys backup layout** (on unless unticked) each goes under
  `<yyyy-MM-dd_HH.mm.ss>/<MAC>/`, which Consensys' "Import Data From Backup Directory" takes; without
  it, to its path on the card. It shows the file, which of how many, the bytes, the rate and the
  time left.
- **Abort** stops it. **Resume** carries on into the same folder under the same stamp, with the same
  device (by its MAC), also after a reconnection: a file whole in the folder already is not read
  again, one part held continues from its size.
- **The files written beside a data file** (`events/`, `audio/`) go with their session, where the
  device said it has the event markers (the event file) or records audio (the WAV and the
  fingerprint file). Before any file is downloaded, each session's folder under each of those roots
  is listed (`sd_companion_path`); one the card answers as not found (FatFs status 4 or 5) means
  that session has none of that kind. Without the Consensys layout, each data file is followed by
  its event file, its WAV and its fingerprint file, each to its path on the card. With it, they stay
  on the card, as Consensys would read them as data, and the tab says how many it left.
- **Verified:** each file downloaded whole, its size the size the card listed, and read by
  `SdDataFile` with no error and at least one record; a file written beside one, by its kind's
  parser instead. Each says whether it was, and why not.
- **Delete verified from the card,** after a confirmation: the verified files, in the order they
  came, then the folders they leave empty, deepest first, inside `data/` and, where the device has
  them, `events/` and `audio/`; at one depth, a session's folder under `data/` before its
  companions'.
- On a device without SD transfer (a Shimmer3, or a Shimmer3R before v1.01.011) the library refuses,
  sending nothing, and the tab says why.

It writes these files in the working folder:

- **A recording,** as `bindings/CAPTURE.md` "Files" has it (shimmer-capture-web's CSV), the same as
  the other apps': `<platform>_<MAC>_<yyyymmdd_hhmmss>.csv`, a row of names (`HostTime_ms`,
  `TIMESTAMP`, then each channel as `<channel>_CAL` or `<channel>_RAW`), a row of units (`ms`,
  `ticks`, then the library's), a row per sample; RFC 4180 cells, CRLF line ends. It is written as it
  records, flushed once a second, and closed when it is stopped, the stream stops or the link drops.
- **A factory test's report,** as the device printed it: `shimmer-factory-test-<device>-<time>.txt`,
  the time it ended, in UTC.
- **A clock drift:** `shimmer-clock-drift-<device>-<time>.csv`, the time it started, in UTC: a row
  `host_ms,device_ms,round_trip_ms,offset_ms,fit`, then a row per reading.
- **The SD card's files,** each as the card holds it, under `SD card/`: for instance
  `SD card/2026-11-03_15.20.15/e747aa7d2f31/data/DefaultTrial_1790927000/Shimmer_2F31-000/000`, or
  `SD card/data/DefaultTrial_1790927000/Shimmer_2F31-000/000` without the Consensys layout, beside
  `SD card/events/...` and `SD card/audio/...`.
- **The event markers' list,** as CSV: `events_<live or file>_<time>.csv`, the time it was saved,
  in UTC.

`--check` runs the spec's check on each device named, opening no window:

1. connect, read the battery and the status;
2. stream and record, check the recording (its name, its rows of names and units, every row's cells,
   CRLF), stop;
3. run the event markers and audio view as the recorded sensor holds it, before any other
   configuration write: what the two probes said; Button Mode set to record every press, Record TTL
   Input on and Audio Recording the fingerprint, the firmware's checks made (they change nothing)
   and the edit written; the markers on, and the inputs' state, a press and a release listed, none
   lost; both statuses read; the markers off;
4. write the sampling rate;
5. list the configuration, turn a sensor on, change the gyro's range, and write it, the firmware's
   checks first;
6. read the calibrations, and write the gyro's at its range in use, its offset changed;
7. start logging, stop it, update the SD configuration file;
8. read the SD card, go down to `data/DefaultTrial_1790927000/Shimmer_2F31-000`, download both its
   files under `<stamp>/e747aa7d2f31/` in `SD card/` (each as the card holds it, and verified; and a
   file cut short, and one not logged, refused by the verification; the session's 2 event files left
   on the card, and it has no audio), then delete them and their folders, in that order; then, with
   Consensys backup layout off, go down to `data/Trial_00/Shimmer_2F31-000` and download both its
   files, each followed by its event file, WAV and fingerprint file (eight, each at its path on the
   card and verified: 17 records in each event file, 100 and 150 samples in the WAVs, 2 CHUNK and 3
   LANDMARK records in each fingerprint file), then delete the eight, the session's folders under
   `data/`, `events/` and `audio/`, and the trial's under `data/`;
9. run the data-rate test;
10. run the factory test's chips suite and save its report;
11. read the Bluetooth module's version, shown by its label, and the MAC address;
12. read the clock, set it, toggle the red LED twice;
13. measure the clock drift over 3 readings and save it;
14. disconnect, connect again.

On a real unit it leaves out what changes the unit: the sampling-rate write, the configuration's
write (it only lists the configuration), the calibration's write (it only reads them), SD logging
and the configuration file, the event markers and audio view past its probes' answers and its two
status reads (each only where its probe said yes), the SD card past its free space and root (on a device without SD
transfer, the library's refusal passes), the factory test (which writes a file to its SD card),
setting the clock, and the red LED. It exits 1 if anything failed. A BLE device is named by the
start of either of its names, its advertised one or its device name (`bindings/HOST.md`; a
Shimmer3 advertises `S3BLE-XXXX`, its device name `Shimmer3-XXXX`).

The recorded sensor is the library's (`RecordedSensor`, C ABI 25, `bindings/HOST.md`; the app only
keeps time and moves bytes). It answers all of it from the traces `bindings/CAPTURE.md` lists, read
from `conformance/traces`, `events_and_audio_view` first, which makes it a Shimmer3R on LogAndStream
v1.01.026. It answers what was recorded, and keeps what a device keeps:

- a configuration or a calibration written reads back as written, so the event markers and audio
  view's settings, once written, are in every configuration read back;
- both probes answer yes; with the markers on it sends the inputs' state, then a press and a
  release, at the pace recorded;
- its clock runs from when the handshake set it, so its drift is nought;
- its red LED turns on and off with the toggle, in its status, and the link's checksum is what the
  app asked for;
- the inquiry and the stream stay as recorded: a sampling-rate write reads back in the
  configuration but the rate stays 51.2 Hz, and a sensor turned on adds no channel;
- its status never says it logs, since the recorded unit is docked;
- its SD card answers from `sd_card_browsed`: what each app does with it, down to a session of two
  real logged files, downloaded, then deleted with their folders; and, right after it in the list,
  from `sd_card_companions`: that session's companion folders, and a second session whose data
  files each have an event file, a WAV and a fingerprint file beside them. Its root lists no
  `events/` or `audio/`, as `sd_card_browsed` recorded it.

**It reconnects automatically** (`bindings/CAPTURE.md`, "Reconnecting automatically";
`examples/capture/autoreconnect.py`). When a BLE or Classic link drops without Disconnect, and
"Reconnect automatically if the link drops" is ticked (it is by default, and the app remembers it,
in its `QSettings`), the app connects to the same device again by itself: each try is the connect
the Connect button runs, on the BLE address or the serial port the session had, and the library's
`Reconnector` says when (1 s after the drop, then 2, 4, 8 and every 15 s, each allowed 30 s). A
banner above the table has a line for each device being reconnected ("The link dropped.
Reconnecting over BLE (try 2)…", then the wait after a failed try) and a Cancel for all of them;
the device's row reads RECONNECTING, and with it selected Disconnect reads Cancel, for the whole
reconnect. Connect on that device only says it is being reconnected; the other devices go on as
they were, and can be connected, since this app has several at once. A try that overruns is
released (its connect, if still pending, cancelled, its session ended and its link closed), and a
link a released or cancelled try makes after that is closed. The session that comes back takes
the lost one's row, plot and link-loss count, the status is read, and `plan_stream_resume` says
what to send: a stream that was running is started again (with the SD log only if the status says
it ended with the link), and a CSV recording, saved whole when the link dropped, goes on in a new
file in the same folder. It gives up only with a policy that has limits, which the app's has not.
Not reconnected: a USB link, a session ended by Disconnect or by a protocol failure, and a link
lost before the handshake finished. The recorded sensor reconnects too, as one device across its
links, so the tests and the self-test drop its link and have its next tries refused. No reconnect
has run against a device: a real drop (out of range, power off) over BLE and over Classic, and a
BLE try that overruns, are untested.

On Windows 11 it asks for a short BLE connection interval (Windows' throughput-optimized
parameters, 7.5-15 ms), as the Java driver's native BLE library does for the Shimmer3; untick
"Short BLE interval" to compare. On the interval Windows chose itself, a Shimmer3R's samples at
51.2 Hz arrived up to 270 ms late; with the request, at most 31 ms.

It has run against devices on Windows, and on macOS: there, `--check` passed every step it then had
on a Shimmer3R (86F8, LogAndStream v1.01.025: 499 samples in 10 s, none missing; data-rate test
28.3 KiB/s) and a Shimmer3 (3E36, v1.01.009: 2534 samples, none missing; 6.5 KiB/s). The Device,
Configure, Calibration and SD card tabs, and the recording's format, have run against the recorded
sensor only so far; the event markers on the plot, their CSV, the files opened from disk and the SD
card's companion files, against the recorded sensor and the conformance traces' files only.

CI starts it on Windows, macOS and Linux with no device, off-screen (`python examples/capture
--self-test`): the window must draw, the spec's check must pass against the library's recorded
sensor, and the window's own controls are pressed in turn on the recorded sensor: connect, battery, status, start,
the plot, record (and the recording checked), stop, the event markers and audio view (what the
probes said, its three settings set and written, raw audio asked about and not written on a no, the
markers on, the three records listed and saved as CSV, both statuses, the markers off, Clear, an
event file opened and its 17 records listed, Clear), the sampling rate, the configuration (a sensor
on, the gyro's range, Write), the calibration (the gyro's at its range in use, an offset changed,
Write, the defaults put in, Revert), start and stop logging, the SD configuration file, the SD card
(read, down to the recorded session, both files ticked and downloaded, each shown verified, the 2
event files said to be left on the card, then deleted with their folders, the confirmation
accepted; the layout unticked, the second session's files downloaded with their companions and
deleted, the layout ticked again), the data-rate test, the factory test (said to hold the device, every other command waiting, then the
report saved), the Bluetooth module by its label and the MAC, the clock read and set, the red LED twice, the
clock drift (3 readings, saved), the automatic reconnect (the link dropped while it streams and the
next try refused: the banner, Disconnect reading Cancel, the second try's session streaming again
in the same row), Read from device on that session, Save .bin, Load .bin (a file of another length
refused, then the saved image loaded) and Revert, disconnect, remove. The check runs again under pytest
(`tests/test_capture.py`), with no window, beside what it leaves to the SD card's other traces: a
download aborted, one resumed after a reconnection (a whole file not read again, one part held
continued from its size), and a Shimmer3's refusal. On macOS, allow the terminal under Privacy & Security >
Bluetooth; on Linux, bind a paired device's port first (`sudo rfcomm bind 0
<address>`), as a user in the `dialout` group.

## The LSL stream (C ABI 51)

`describe_stream(protocol)`, from `shimmer_host_core.logandstream`, is the Lab Streaming Layer stream a connected device becomes: its
calibrated channels but the timing and host-side ones, named `Shimmer_XXXX` from its MAC, typed
`Sensor_Data` and with the MAC as `source_id`, as Consensys names its streams. A device whose MAC is
unknown has no stream until you pass `name=`: `describe_stream` raises `ValueError` without one. Each channel has its
label, unit and type, and `acquisition` holds `desc/acquisition`'s fields. With a `Session`, use
`session.describe_stream()`: it describes on the session's loop, where the protocol lives, because the
protocol is not thread-safe and the loop is still handling the link. `StreamClock` maps each
sample's device time to the host's (the lower envelope of the arrival delays, with the device's drift
fitted), and `LslOutlet` publishes the stream where the library was built with liblsl (the
`lsl-outlet` cargo feature; `LslOutlet.available()` says). A published sample is stamped on liblsl's
clock, `local_clock()`.

```python
with describe_stream(protocol) as description, StreamClock() as clock, LslOutlet(description) as outlet:
    ...  # on each sample, with its device time (seconds) and the host's time of arrival
    stamp = clock.stamp(device_s, arrival_s)
    outlet.push(values, local_clock() - (arrival_s - stamp))
```

`StreamClock.clock_offset_ms`
takes that many milliseconds off every stamp, 0 by default, to remove a link's constant delay that the
clock cannot see. It moves stamps earlier only (a stamp is still never after its sample arrived), a
reset keeps it. The stamps already include it, so the stream's header does not carry
`desc/synchronization/offset_mean`.
`examples/sync_speaker_test.py calibrate` measures it for a unit against a speaker, and
`examples/lsl_stream.py ... --clock-offset-ms` applies it. ValueError unless it is from 0 to 10000.

The rules are the core's, so a Java or C# outlet publishes the same stream. The clock's trace,
`lsl_stream_clock`, is replayed by `tests/test_lsl.py` from `conformance/library-traces/`.

## Develop and test

The package loads the library by its full path, never by name, so that the system's search (the
working folder, PATH) cannot supply another file of that name. It looks in
`SHIMMER_HOST_CORE_LIBRARY` (the file or its directory), then inside the package (`lib/`, where a
wheel carries it), then, only when the package runs from this checkout's `bindings/python/src` (not
once installed), in the checkout's `target/release`.

```
cargo build --release                  # at the repository root
cd bindings/python
python -m pip install pytest
python -m pytest                       # every conformance trace, the API, BleLink and Session
```

`Session`'s tests run it over `tests/trace_link.py`, the package's recorded sensor given its traces
by name; `tests/test_recorded_sensor.py` holds this binding's side of the recorded sensor (its hooks,
the state it keeps across links, its module update channel), and `BleLink`'s tests run it against a
stand-in for bleak's client. None needs a device.

**A wheel** carries one platform's library, so it is tagged for that platform
(`py3-none-<platform>`) and serves every Python 3 from 3.9. `build_wheel.py` builds one and checks
it:

```
python build_wheel.py                                    # this machine's, from target/release
python build_wheel.py --target x86_64-unknown-linux-gnu  # builds the library first, then the wheel
```

- **Without `--target`** it takes the library in `target/release` (or `--library`) and this
  machine's tag, as CI's wheel does. PyPI refuses that tag on Linux (`linux_*`).
- **With `--target`** it builds the library for that Rust target, and gives the wheel the tag PyPI
  takes:
  - Windows: `win_amd64` or `win_arm64`.
  - macOS, on a Mac: `macosx_11_0_arm64` or `macosx_10_12_x86_64`, the library built for that
    macOS.
  - Linux, from any OS: `manylinux_2_17_x86_64` or `manylinux_2_17_aarch64`, the library built
    against glibc 2.17 with cargo-zigbuild.
- **The checks:** the tag; one library, the right one; the licence; and `twine check --strict`,
  which also checks that PyPI can show the package's page. A Linux library must need no glibc newer
  than its tag's.

The script needs twine. A Linux target also needs ziglang and cargo-zigbuild
(`pip install twine ziglang cargo-zigbuild`), and the target's standard library
(`rustup target add <target>`). It gives `setup.py` the tag in `SHIMMER_WHEEL_PLATFORM`.

The package's page on PyPI is `PYPI.md`. Its licence is `LICENSE`, a copy of the repository's,
which `tests/test_package.py` keeps the same. CI builds a wheel on each OS and loads it from a clean
environment (`python -m shimmer_host_core` prints which library it loaded).

A release builds its wheels the same way, with `build_wheel.py --target`, in
`.github/workflows/release-python.yml`. Publishing the release uploads them to PyPI: see
`docs/RELEASING.md`, "Python on PyPI".

**The streaming keep-alive** (C ABI 39): `set_stream_keep_alive(True)` has the library write to the device every 2 s while streaming (DUMMY_COMMAND where the firmware takes it unanswered, otherwise a status read), and `stream_keep_alive` says whether it does; off by default. A host turns it on for an Android Bluetooth Classic link, which Android puts into sniff mode once the phone has written nothing for 5 s; a PC does not sniff a streaming link, and BLE has no sniff mode.

**A Shimmer3R's first command on a Mac** (C ABI 40): `set_first_stream_quiet(True)` has the first command after a Shimmer3R's handshake, whichever it is, wait until the host has written nothing to the device for 2.5 s, and `first_stream_quiet` says whether it does; off by default. macOS reads a connected device's name by itself shortly after the app's writes stop, and a Shimmer3R that is busy then (streaming hard, sending an SD file, just after a logging start) often never answers it, after which no write leaves the Mac (DEV-1622). A command made 2.5 s or more after the handshake is not held, nor any command after a link's first, nor a Shimmer3. `BleLink.first_stream_quiet` is True on macOS, and `Session` takes it from its link unless given `first_stream_quiet`.

**The NeuroLynQ Span** (C ABI 41): `SpanProtocol()` is the USB dongle that polls NeuroLynQ's nodes
over an 802.15.4 radio, on its own serial port (230400 baud, RTS on, DTR off; `bindings/HOST.md`),
driven as `DockProtocol` is. `connect()` identifies the Span and reads its radio settings
(`span_version`, a `SpanVersion`; `settings`: a SPAN_SETTINGS event, `SpanSettings.of(e)`); `read_settings()`,
`write_settings(SpanSettings(channel, group, address, window_ticks))` and `spectrum_scan()` (a
SPECTRUM event, `spectrum` in dBm from 2400 MHz, None where unmeasured) go to the Span itself.
`request_data`, `request_status`, `start_recording`, `stop_recording`, `stop_all`, `test_command`
(`SpanTest`), `sync` and `send` go to one node by its address or to every node (`SPAN_BROADCAST`); a
node's answer is a NODE_DATA (`NodeData.of(e)`) or NODE_STATUS (`NodeStatus.of(e)`) event, any other frame a
RADIO_FRAME, each with its `RadioFrame.of(e)` (addresses, AM id, RSSI, the times and the payload). A command to
every node ends once the nodes' slots are over: `set_sweep(window_ticks, highest_address)` says how
long. Every call but `connect()` ends with one SPAN_RESULT (`SpanResult.of(e)`: a `SpanRequest` and a
`SpanOutcome`); one before READY, or with an argument not taken, ends NOT_SENT and sends nothing.
The Span traces are in `conformance/traces/neurolynq/`, which `tests/test_traces.py` replays;
`tests/test_span.py` checks the typed events by name.
