# shimmer-host-core

Currently shimmer-host-core, its bindings and its example apps (Shimmer Capture in each binding) are
released as a **Pre-Alpha release**: support for them is at Shimmer's discretion, under section 4,
*API Support Policy*, of Shimmer's
[Support Policy](https://www.shimmersensing.com/wp-content/uploads/2026/09/Shimmer-Support-Policy-0926.pdf)
(September 2026). The C ABI still gains calls with each release, so expect changes. Each binding is
released on its own, once its hardware test has passed at the release commit: `docs/RELEASING.md`.

One implementation of the Shimmer LogAndStream protocol and the device model behind it, for every
platform and language, instead of a hand port per API. It covers every LogAndStream release on
Shimmer3 (from v0.1.0) and Shimmer3R, and Verisense, whose BLE protocol is its own (`src/verisense/`,
DEV-1381): its messages, configuration, data and files, its session and its firmware update, with
what is still to come under Status. The core has no I/O, no threads, no clock and no dependencies, so the same
code builds for Windows, macOS, Linux, Android, iOS and WebAssembly. Each platform supplies only its
transport (its BLE or serial stack) and its clocks; each language binds one C interface.

The Java driver in [Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API)
is the reference: the core's tests require its results to the last bit (DEV-1134).

## Design

- **I/O-free state machine.** The host calls `connect`, `receive` (with every chunk of bytes),
  `tick` (when `next_deadline` is due), `start`/`stop_streaming` and `start_data_rate_test`; each
  call returns the bytes to write and the events to deliver. Nothing blocks or calls back into the
  host.
- **One protocol, as the firmware has it.** Streaming and the data-rate test are modes of the one
  LogAndStream session, as they are in the firmware's command handler (`log-and-stream-common`,
  `Comms/shimmer_bt_uart.c`): the opcodes are listed together in `protocol.rs`, and only the way
  each mode's bytes are cut into packets lives apart, in `framing.rs`.
- **Two clocks.** Every call takes a monotonic time, which the timeouts use, and the wall-clock
  time, which sets the device's clock and stamps each sample, so that a change to the PC's clock
  cannot fire or stall a timeout.
- **Samples are numbers.** When the handshake completes, the core declares the channels (the Java
  driver's names, units and order, each calibrated and then raw). Each sample is then one double
  per channel, the same in every language.
- **One C ABI** (`include/shimmer_host_core.h`) for every language. Writes and events are drained by
  polling, so there are no callbacks and no shared structs; panics never cross it; lengths are
  `uint32_t` everywhere; the ABI has a version.
- **Conformance traces** (`conformance/`): recorded runs of the core, every call and everything it
  produced. Every binding replays the same traces, on every OS, and must reproduce them exactly.

## Layout

| Path | What it is |
|---|---|
| `src/protocol.rs` | The state machine: handshake, commands, timeouts, a device left streaming, link loss, the data-rate test, the factory test |
| `src/factory_test.rs` | The firmware's factory self-test: its suites, its report cut from the link, and the report's verdict and failure mask |
| `src/factory_test_report.rs` | The Shimmer3's and Shimmer3R's factory test report read test by test (C ABI 19) |
| `src/dock.rs` | The dock protocol, a second protocol object beside the Bluetooth one: a Shimmer3R over its USB-C port, or a Shimmer3 in its dock; identity, configuration, battery, clock, expansion board memory, the Bluetooth module's version and the factory test (C ABI 17) |
| `src/smart_dock.rs` | A multi-slot dock's own protocol (Base6, Base15), a third protocol object, on the base's command port: its version and slots, and a slot routed to the Shimmer's UART with or without its SD card, for a `DockProtocol` there (C ABI 18) |
| `src/neurolynq/` | NeuroLynQ: `radio.rs`, the Span's radio commands, settings, spectrum and the nodes' replies, as bytes; `span.rs`, the Span (the 802.15.4 USB dongle that polls the nodes), a protocol object of its own on its port (C ABI 40); `node.rs`, a node (ShimmerGQ, or a Verisense running NeuroLynQ's node firmware) over its own link (C ABI 41) |
| `src/model.rs`, `src/calibration.rs`, `src/sensors.rs` | The device: identity and firmware rules, configuration, packet layout, calibration, decoding |
| `src/sd_data_file.rs` | The files the firmware logs to its SD card, read as Consensys imports them |
| `src/sd_session.rs` | A logging session's files, `000`, `001`, ..., read as one recording (C ABI 19) |
| `src/event_channel.rs` | The Shimmer3's and Shimmer3R's event channel: configuration byte 232's rules, the button's and the TTL input's records, the event file and the Bluetooth frame (DEV-971; C ABI 22) |
| `src/audio.rs` | A Shimmer3R's audio recording: configuration byte 233's rule, the recorder's status, and the WAV and fingerprint files it writes under `audio/` (DEV-99; C ABI 22); and the sound-level channel 0x38 that byte 233's bit 4 turns on (DEV-1413) |
| `src/reconnect.rs` | Reconnecting after a lost link: when to try and when to give up, the tries as a state machine on the host's clock, and what to send once back (DEV-1484; in the C ABI from 33) |
| `src/framing.rs`, `src/crc.rs` | The streams: data packets and the data-rate test's packets, checksums, resynchronising after corruption |
| `src/verisense/` | Verisense: its BLE messages and their checksum, the payloads a host reads (status, production configuration, time, pending events, the debug reads) and each as named fields, the operational configuration as named settings, the sensors' data blocks decoded into samples, the binary files it logs read into them and calibrated with its calibration blob, its factory test report read line by line, its session on one link, and its firmware update, application-only packages only (C ABI 11, 12 and 20) |
| `src/ffi.rs`, `include/shimmer_host_core.h` | The C ABI |
| `tests/` | Against the Java driver's output (`tests/data/`), and writing the traces |
| `conformance/` | The traces and the Verisense vectors, their format, and the WebAssembly interpreter |
| `bindings/java/` | The Java binding (JNA), Java 8 bytecode, with the native libraries in its jar; Java Shimmer Capture, a Swing app over it (`examples/capture/`) |
| `bindings/python/` | The Python binding (ctypes), Python 3.9 on, a wheel per platform; a BLE link over bleak (`BleLink`) and a synchronous host (`Session`); a bleak example, and Shimmer Capture (BLE and Bluetooth Classic) |
| `bindings/typescript/` | The TypeScript binding, over the core built as WebAssembly, for browsers and Node; a host over Web Bluetooth (`ShimmerSession`), and Shimmer Capture on it alone (`examples/capture/`); on React Native, over the core as a native module (`react-native/`) |
| `bindings/android/` | The Java binding as an Android library (AAR), Android 7.0 on, with the library for each ABI; Shimmer Capture, an example app (`capture/`) |
| `bindings/csharp/` | The C# binding (P/Invoke), .NET Standard 2.0 and .NET 8: the protocol, the dock protocol, configuration editing, SD data files and the Bluetooth module's update; a host with async/await (`ShimmerSession`) over a link (`SerialLink` for Bluetooth Classic, `RecordedSensor`); a BLE link on Windows (`ShimmerResearch.HostCore.Ble`, over WinRT); Shimmer Capture on Avalonia (`examples/Capture`); for Verisense, the session, its firmware update, its calibration and its utilities, not yet its messages, configuration, data or files classes |
| `bindings/swift/` | The Swift binding, a Swift package over the core built as an XCFramework (`build-xcframework.sh`: iOS, the iOS Simulator, macOS), iOS 13 and macOS 11 on; a BLE link over CoreBluetooth (`ShimmerHostCoreBLE`); Shimmer Capture for macOS and iOS (`examples/Capture`) |
| `bindings/dart/` | The Dart binding, for Dart and Flutter, over the core through `dart:ffi`; a build hook builds the core with cargo for each app's platform. The link and session (`ShimmerSession`, `TraceSensor`); a BLE link for Flutter (`ble/`, over universal_ble); Shimmer Capture in Flutter (`capture/`) |
| `bindings/CAPTURE.md` | Shimmer Capture, the app every binding ships: what it does, the figures it shows and the files it writes, the same in each |
| `bindings/HOST.md` | The link and the session every binding offers: the contract a transport and a host meet in each, and where each binding stands against it |
| `tools/ble-device-test/` | The core over BLE on Windows, with the Java driver's transport (development tool) |
| `hil/` | Hardware-in-the-loop tests: the Python binding on real Shimmer3 and Shimmer3R units over BLE and Bluetooth Classic, with a report per run (DEV-1259; see `hil/README.md`) |

## Status

Decoded: the timestamp, low-noise and wide-range accel, gyro (with its on-the-fly offset
recalibration), mag, battery, the ADCs (named for the PPG, resistance amplifier or skin temperature
probe on them), ExG (named for the chips' mode, with ECG LL-LA), GSR (range, skin resistance, skin
conductance), the bridge amplifier, pressure and temperature (BMP180 with its oversampling, BMP280,
BMP390, BMP581), and the channels the Java adds to every packet (battery %, reception rate, system
timestamps), for the Shimmer3R (LSM6DSV, LIS2DW12, LIS2MDL, and the ADXL371 high-g accel and
LIS3MDL second mag) and both Shimmer3 sensor generations (KXTC9-2050, MPU9250, LSM303AHTR;
KXRB5-2042, MPU9150, LSM303DLHC; and the alternative accel and mag, the MPU9x50's or ICM-20948's
own, raw only as the Java gives them). A Shimmer3R's sound level (0x38, DEV-1413), which the
firmware has and the Java does not, is decoded too (below). A channel ID the Java does not know is
only sized, so the packet layout stays right. As the Java does, a Shimmer3R decodes the high-g
accel and second mag even on a board that does not carry them, at their default calibrations. The
channels decoded last (DEV-1339, and the Shimmer3's alternative accel and mag, DEV-1451) are
checked against the Java driver's buildMsg, streamed and from SD data files, every value to the
last bit: 42 cases, 630 packets, every range of the second mag and every BMP180 oversampling
(`tests/data/java_sensor_decode.txt`, made by `tools/java-reference`).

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

**SD logging** (DEV-1339, C ABI 8): `start_logging` and `stop_logging`, from READY or while
streaming, tell the device to log to its SD card, or to stop, as the Java driver's `startSDLogging`
and `stopSDLogging` do. From READY: the device's clock set first (SET_RWC) unless it is known to be
logging already, then START_LOGGING_ONLY; or STOP_LOGGING_ONLY. The device then logs on its own, the
link stays READY, and each call ends with one LOGGING_RESULT. While streaming, the firmware adds a
log to the running stream, or takes it away, and sends the command's ACK between two packets: the
command is sent at once (START_LOGGING_ONLY alone, the clock not set under a running stream), its
ACK is taken from among the packets on every link and in every checksum mode, the state stays
STREAMING and no packet is lost. A NACK there ends a start not complete, as does an ACK that has not
come after 2 s, the stream carrying on. Not while a stream is starting or stopping. Released
firmware refuses neither command, and acknowledges a start it cannot carry out (no SD card, a bad
file, docked or on USB) all the same, so the device's STATUS says whether it logs. Firmware with
SET_FEATURE's FEATURE_LOG_START_NACK (log-and-stream-common DEV-1701) NACKs such a start instead,
and starts nothing, for a link that asked. The handshake asks, with SET_FEATURE 4, 1 straight after
SET_CRC, on firmware with SET_FEATURE (a Shimmer3 from LogAndStream v1.00.017, a Shimmer3R from
v1.00.052; DEV-1701; `set_log_start_nack(false)`, Rust only, leaves it
out). A NACK of the opt-in is firmware without the feature, and the handshake goes on either way:
a COMMAND_RESULT says which, and `log_start_nack` whether the link is in. Opted in, a refused start
ends not complete, and START_SDBT's STARTING goes back to READY (`tests/log_start_nack.rs`). A command left
unanswered ends not complete and keeps the link, as the driver's ACK timer does. While the device
logs, it refuses configuration, ExG and calibration writes, and each result says so. A device found
logging when the host connects keeps its clock: the handshake reads the status (GET_STATUS) and sets
the clock only if the device is not logging, as the Java driver does (`processInstreamResponse`); if
the status does not come, the clock is left as it is. Checked against the Java driver on both
recorded units: what each call sends, the logging state the driver takes after each ACK, after
silence and after a status, and whether the handshake's status sets the clock (54 cases,
`tests/data/java_sd_logging.txt`). Run on Shimmer3R-2F31 (v1.01.026) on 2026-11-13: logging started
and stopped while streaming, 5 of 5, each acknowledged
(`bindings/test-runs/2026-11-13-windows11-laptop-event-audio-gaps-2f31.md`). The driver's setting of the clock when a
later status says it is not set (a device that stopped logging, say) is left out.

Streaming and logging together (C ABI 19, and every binding):
`start_streaming_and_logging`, from READY, sends START_SDBT, as the Java driver's
`startDataLogAndStreaming` does, and goes as `start_streaming` goes (STARTING, its ACK, then
STREAMING); its ACK is taken for logging too, as the driver takes it. The firmware starts each of
the two it can, so the device's STATUS says whether it logs. `stop_streaming_and_logging` sends
STOP_SDBT, as `stopStreamingAndLogging` does, which the firmware takes as "stop whichever runs":
while streaming it goes as `stop_streaming` goes, whether the device logs or not; from READY it
stops logging alone and ends with one LOGGING_RESULT, as `stop_logging` does. The firmware pushes
no status after either. Every LogAndStream release has both, as the driver sends them on any.
Checked against the recorded Shimmer3R's stream and a v0.1.0 Shimmer3 scripted after the firmware;
not yet run on a device.

**The factory test** (DEV-1396, C ABI 9): `start_factory_test(suite)`, from READY, runs the
firmware's factory self-test (SET_FACTORY_TEST): 0 everything, 1 the LEDs, 2 the chips, 3 the LEDs
walked through the device's operating states. The everything and chips suites test the SD card by
creating, writing, reading and deleting a file on it. The Java driver has no factory test over
Bluetooth, so the firmware is the reference (log-and-stream-common `Comms/shimmer_bt_uart.c` and
`Test/shimmer_test.c`, and each platform's `hal_FactoryTest.c`). The device acknowledges the
command, then runs the suite with its main loop blocked and prints its report on the link as plain
text, not as packets; the core collects it from its TEST START line to the end of its TEST END line,
however the bytes arrive, and takes what follows that line as replies. The state is FACTORY_TESTING
meanwhile, and the test ends with one FACTORY_TEST_RESULT: complete; refused (a NACK, while the
device is sensing); unanswered (no ACK within 2 s); incomplete (not finished within its suite's
time, or quiet for 10 s once started: what is left of a report given up is swallowed until it ends
or the link is quiet, so that none of it is taken for replies); or the link lost. It carries the
suite, the verdict of the report's Overall Result line (the LED suites print none), the failure
mask that line prints, raw, and the report. Only that envelope is read; the tests' own lines are
left as printed. A suite the firmware would acknowledge and then print nothing for (above 3, and
the LED states on a Shimmer3R before LogAndStream v1.00.031) fails the protocol.
From C ABI 19, `start_factory_test` reads the device's status first (GET_STATUS): if it says the
device is sensing, the command is not sent, a DISCARDED event says why and the test ends refused;
if the read goes unanswered, the command is sent all the same, and a device that is sensing refuses
it with its NACK. Checked with reports built from what the firmware prints, after both recorded
units' handshakes; not yet run on a device. `factory_test_report` (C ABI 19, and every binding,
as `FactoryTestReport`: the report's fields, then a record of fields per test, and the
failed tests) reads the report line by line: which board printed it (a Shimmer3R numbers its tests, S3R_TEST_00nn; a Shimmer3 numbers
none); each test's number, which test it is (known by its words, a Shimmer3R line without words by
its number), its verdict (pass, fail, warning, not applicable, a line that reports without judging,
or none where the report was cut mid-line; a test printed over several lines, as the ExG chips and
the LED walk are, is one result with the worst of their verdicts), its values (each rail's reading
and limits, the temperatures, the LSE crystal's error, limit and caps, the charger's status, a
chip's failure, the model's name and SR revision, a GSR+ board's included) and its text; the MCU's
lines (a Shimmer3's stack high-water among them), the I/O status, the SD card's maker, size and date
(and, from firmware that prints them, the card model its table matched and every field of the CID),
the Bluetooth module's version as each module answers (a Shimmer3R's CYW20820, a Shimmer3's RN4678,
RN42 or RN41) and a Shimmer3's Bluetooth fault counts; and the mask, as printed and as the firmware
meant it, each bit of the latter named through the numbers the report printed, or by print order
where it printed none. A Shimmer3R whose SD card fails its read and write adds 0x40 to the mask
before setting the SD test's bit (from LogAndStream v1.00.019), which sets a bit no test failed or
carries through the bits above it; the meant mask takes it out. Lines the firmware ran together are
split, the degree sign is read however the host decoded it, and nothing is refused: a line no rule
reads is kept as it came. Checked with reports built from the firmware's
source, and malformed ones. The dock runs the same test (below).

**The Bluetooth module, the red LED, the SD configuration file and the MAC** (DEV-1397, C ABI 10):
three commands that each end with one COMMAND_RESULT (complete, and the command's opcode; and a
text), and one property. `read_bluetooth_module_version`, from READY, reads GET_BT_VERSION_STR: the
text is the module's own (an RN4678's banner on a Shimmer3, the IF820's version on a Shimmer3R),
whole, as the Java driver's `parseBtModuleVerBytes` keeps it, however the reply is split. The
firmware also answers it while streaming, but not in-stream, so the core sends it from READY only.
`toggle_led` flips the firmware's red-LED override (TOGGLE_LED), from READY or while streaming, when
its ACK is taken from among the packets; there is no command to set it, but the STATUS carries it
(red LED on), so a host reads the status and toggles if it differs. `update_sd_log_config` has the
device rewrite the configuration file on its SD card (UPD_SDLOG_CFG), which it does if its
configuration has changed since the file was written, it has an SD card in and it is not docked;
it refuses it while logging. Unanswered from READY, each fails the protocol, as the Java driver
drops the connection; a toggle unanswered while streaming is given up after 2 s. `mac_address` is
the device's Bluetooth MAC from configuration bytes 224-229, as the Java driver's
`getMacIdFromInfoMem` gives it (`E747AA7D2F31`), or none for a unit not provisioned (all 0xFF),
where the driver gives `FFFFFFFFFFFF`. Checked against the Java driver: the text it keeps from 22
replies on four firmware (the recorded units', each module it knows, bytes that are not UTF-8),
what it sends, the red LED as it reads it from the status, the link kept or dropped when no reply
comes, and the MAC of 70 configurations on both platforms (`tests/data/java_bt_version_mac_led.txt`).

**The checksum mode** (DEV-1134; C ABI 21, in every binding): `set_crc_mode`, from
READY, sends SET_CRC with 0 (off), 1 or 2, as the Java driver's `writeBtCommsCrcMode`, and ends
with a COMMAND_RESULT; the device answers already in the new mode, so the core frames for it from
the command on, and `crc_mode` gives it (the handshake leaves it at 1 byte where the firmware
keeps it, or in the mode the host chose before it, C ABI 28, below). A mode the firmware does not take is refused unsent, with the reason, as the driver
refuses it: any before version code 8 (a Shimmer3 before LogAndStream v0.13.7), on before a
Shimmer3R's v1.00.011 (it drops checksums when sensing stops), 2 bytes on a Shimmer3R from v1.00.024
to v1.00.049 (its pushed status overruns its buffer with them), and any mode above 2. Not while
streaming. `crc_failures` counts the frames from the device that failed their checksum on the link:
packets and in-stream replies while streaming, each dropped, and replies to commands, reported but
not enforced, as the driver does not check them; each damaged frame once. The Java driver keeps no
such count. `tests/crc_mode.rs` holds what is sent, the framing after it, each release's modes and
the count. Not yet run on a device.

**The device's calibrations** (DEV-1134, C ABI 13): `calibration_count` lists every inertial
calibration the device has, one per sensor and range, by the calibration dump's sensor ID then
range, as the handshake read them (the dump, and the configuration's blocks for the ranges in use)
over each sensor's defaults; and for each, its sensor ID and range as `write_calibration` takes
them, its sensor as the configuration names it (`gyro`), its range as the configuration's range
setting labels it (`+/- 250dps`), and `calibration_values`: the calibration in force (each part the
device's where it gave it, else the default) and the defaults, whether all of the device's own is
in force, where it was read and when it was calibrated. They are the model's own, which decodes
to the Java driver's output to the bit; `tests/calibration_read.rs` holds them to it, and the
`calibrations_read` trace to every binding.
Not yet run on a device.

**Each streamed sample's time on the device's clock** (DEV-1643, C ABI 32): with
`set_sensor_clock_time` on (off by default, set before `connect`), a stream gets the `RealTime`
channel, ms since 1970 on the device's clock, as log-and-stream-common's
docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream. The last clock read before the stream
(`read_real_time_clock`) anchors it: exact on a Shimmer3R, whose packet timestamp is the low 24
bits of that clock; estimated on a Shimmer3, from the read's midpoint against the packet with the
least delay in the stream's first 500 ms of arrivals (its first samples held until then), half
the read's round trip the uncertainty; and, with no read or a clock never set, the first packet's
arrival on the host's clock. A packet arrives with the read that carried its last byte, with the
link's checksums off too, where the next frame's first byte is what confirms it (DEV-1646).
A gap longer than half the counter's period has its hidden wraps added back from the host's clock,
and `timeline_values` says how the stream was placed. From C ABI 37 (DEV-1688) it also gives the
device's clock minus the host's, from the clock read: the value read against the host's clock at
the read's midpoint, give or take half its round trip, NaN on the host's clock. `Timestamp` is
unchanged, as the Java driver computes it. `tests/timeline.rs` and four traces hold it. The estimated placement has run on
Shimmer3s over BLE on 2026-12-01, each stream within its stated uncertainty
(`bindings/test-runs/2026-12-01-windows11-laptop-estimate-by-least-delay.md`).

**What to tell a person about them** (DEV-1527, C ABI 30): `calibration_warning_count`, with each
warning's key and message, for a connection and for an SD data file's header. Today there is one,
`stale_ln_accel_default`: a Shimmer3 whose own low-noise accel calibration is the pre-2025 default
record (offset 2253, sensitivity 92, the Kionix alignment), which LogAndStream wrote before DEV-4
(February 2025) and which reads about 17 % high on every Shimmer3. The rule is the Java driver's
(SensorKionixAccel): values alone decide it, only a record read from the device counts, and the
record stays in force, so decoded values are unchanged and a host only warns. The recorded Shimmer3
(3E36) holds it in its calibration dump, and its SD recording in its header; both are warned of
(`tests/calibration_warnings.rs`, three traces). Its configuration's low-noise accel block holds the
same record, so over the dock (C ABI 36, `dock_calibration_warning_*`) it is warned of too
(`tests/dock.rs`, one trace). An SD session does not carry the calls yet.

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

**What C ABI 27 adds**, in every binding, for a host that drives the device itself:

- **The factory test's report as it comes.** A FACTORY_TEST_REPORT_TEXT event for each read that
  adds to the report: the TEST START line whole, once it has ended, then the text as it arrives,
  without the bytes that are not text. Joined in order, the parts are the FACTORY_TEST_RESULT's
  report, which follows them, unchanged. None comes for what is swallowed of a report given up. A
  host that stops waiting for a test needs no call: the core keeps the link FACTORY_TESTING until
  the report ends, goes quiet for 10 s after TEST START, or runs out its suite's time and the rest
  is swallowed, as for one given up, and READY then.
- **The clock set to a given time.** `set_real_time_clock_at(at_ms)`, from READY: SET_RWC with that
  time in the device's ticks, as the Java driver's `writeRealWorldClock(long)` converts it over the
  dock (its Bluetooth `writeRealTimeClock` writes the PC's time, as `set_real_time_clock` does). It
  goes as `set_real_time_clock` goes: no event, and unanswered the protocol fails. The firmware takes
  any time. From LogAndStream_Shimmer3R v1.01.028, a set that comes while it is sensing is applied
  when sensing stops, as if made when it came (log-and-stream-common `ShimRtc_setRwc`); earlier
  firmware applies it at once, stepping the timestamps of a stream or log that is running.
- **The clock the core sets on its own, made optional.** `set_auto_clock(false)` stops the two
  clock sets the core makes as the Java driver does: the handshake's, and the one before a logging
  start from READY. The clock is then set only when the host asks. It sends nothing, can change at
  any time, and is on by default.
- **The inquiry and the calibration dump read again.** `inquire`, from READY, sends INQUIRY alone,
  as a configuration write's read-back ends, and takes the reply in as the handshake does:
  CONFIGURING, then READY, INITIALISED and one COMMAND_RESULT (0x01). `read_calibration_dump`, from
  READY, reads GET_CALIB_DUMP's pages alone, as the Java driver's `readCalibrationDump` does, and
  takes the dump in: CONFIGURING, then READY and one COMMAND_RESULT (0x9A), complete when a whole
  dump is held (not one whose length reads 0xFFFF, as an erased calibration memory's does). Both
  hold CONFIGURING so that nothing shares the link with them: the dump's buffer is the one a
  configuration write reads back into. A Shimmer3 before LogAndStream v0.6.7, without the dump, is
  not sent it.

`tests/session_calibration_writes.rs`, `tests/factory_test.rs` and `tests/sd_logging.rs` hold each
to a device scripted after the firmware, and six traces carry them (`clock_set_to_a_given_time`,
`inquiry_asked_again`, `calibration_dump_read_again`, `calibration_dump_read_again_erased`,
`auto_clock_off` and `factory_test_report_text`); the `factory_test_*` traces gained the report's
parts and nothing else. Not yet run on a device.

**What C ABI 28 adds**, in every binding: **the checksum mode the handshake turns on, chosen by the
host.** `set_handshake_crc_mode` takes 1 byte (the default, as the Java driver's
initializeShimmer3or3R), 2, or 0 for none, for which the handshake sends SET_CRC 0, as the driver's
disableBtCommsCrc. A host that wants its own mode then gets it from the handshake, where before it
sent SET_CRC a second time (`set_crc_mode`) once READY, and a host that wants none no longer finds
the link at 1 byte. Off is sent, not assumed: the firmware turns its mode off only at boot and on a
disconnect it sees, so a device reached again over a link whose drop it never saw (Web Bluetooth's
`disconnect()`, iOS) keeps the last link's mode until told (log-and-stream-common
`docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §3.3, §8.1); it answers with a bare ACK, its mode
switched first. With none, nothing from the device is checked: a damaged data packet is decoded as a
good sample, a 0xFF met while finding the next frame can be taken for an ACK (an SD download's too),
and a STOP's ACK cannot be told from the stream. The firmware still decides: SET_CRC 0 goes only
where it has the command (version code 8), 1 or 2 only where it keeps checksums (not a Shimmer3R
before v1.00.011), and 1 byte where it refuses 2 (a Shimmer3R from v1.00.024 to v1.00.049), as it
always has; `crc_mode` gives the mode in force. Set it before `connect`: a handle serves one link,
and the setting is read when the firmware version arrives in the handshake. It sends nothing; a
mode above 2 is SHIMMER_ERROR_ARGUMENT and the setting kept. `handshake_crc_mode` gives it.
`tests/crc_mode.rs` holds the recorded Shimmer3R handshake replayed in each mode, the replies from
SET_CRC framed for it, with a status read and a stream after it, and the releases that keep their
own mode or have no SET_CRC; `tests/crc_mode_stale_device.rs` a device still in a previous link's
mode, brought into step by each handshake; two traces carry it (`handshake_crc_two_bytes`,
`handshake_crc_off`). Not yet run on a device.

**The SD card over Bluetooth** (DEV-1134, C ABI 14; `src/sd_transfer.rs`): a Shimmer3R's card
listed, read and deleted without docking it, as log-and-stream-common's
`docs/SHIMMER3R_SD_FILE_TRANSFER.md` specifies and the firmware implements (the Java driver has
none). From READY, each ending with one SD_RESULT: `sd_free_space`, `sd_list_directory`
(16 entries at a time, read with `sd_entry_*`), `sd_file_info`, `sd_delete` (inside `data/`,
`events/` on firmware with the event channel, and `audio/` on firmware that records audio),
and `sd_download` from an offset: TRANSFERRING, the file in windows of 128 KiB, each frame's own
CRC-16 and sequence checked, each verified run of bytes an SD_DATA, a bad block, a gap or a window
quiet for 6 s asked for again from the last byte held (three times in a row at most), late frames
of an earlier window passed over by their session; `sd_abort` stops it, once the window's status
frame and the abort's own ACK have both come, in either order (or 2 s). A download keeps the link
until every ACK owed to it has come, so that none is taken for the next command's reply. The first
read waits for a command in flight, as any command does. Only a Shimmer3R on LogAndStream v1.01.011 or later: the
library refuses the calls unsent on v1.01.009 and v1.01.010, which corrupt every block, on earlier
releases, and on a Shimmer3. `sd_backup_path` gives the Consensys backup layout,
`<import stamp>/<MAC>/<the card's path>`. A card path that would leave the folder a host chose
(`..`, an empty name, a `\` or a `:` in one, and the like: `sd_transfer::local_path_problem`) has
no backup path, and a download or a delete of it is not sent; a listing keeps an entry with a name
no host file can have, so that it pages as the card does, but flags it as one that cannot be
opened by its name, as it does a name the card cut at 64 characters. A FAT card holds no such
name: only a device that is not what it says sends one. `tests/sd_transfer.rs`
drives it against a card scripted after the firmware's builders (`000`/`001` real logged files in
one session), and holds the codec to known answers (the firmware's CRC vectors, the read command, a
listing, its dates, the layout); 26 traces carry it to every binding.
A download and its abort have run on Shimmer3R-10E0, over BLE and Bluetooth Classic, and on
Shimmer3R-2F31, both on v1.01.029, on 2026-11-29 and 30
(`bindings/test-runs/2026-11-29-windows11-laptop-hil-sd-abort-10e0.md`,
`bindings/test-runs/2026-11-30-windows11-laptop-hil-sd-abort-2f31.md`); the listing, the file details
and deleting not yet.

**The event channel** (DEV-971; `src/event_channel.rs`; C ABI 22, in every binding):
the user button's and the TTL input's edges, each with its own RTC time, which LogAndStream firmware
with the event channel writes to an event file beside each SD data file and sends to a Bluetooth host
that opts in; and configuration byte 232, which sets what the button does, what else may start SD
logging and whether the TTL input is recorded. From log-and-stream-common's documents and source, as
the Java driver has none of it: `docs/SHIMMER3_EVENT_CHANNEL.md`,
`docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §7.15 and `docs/SHIMMER3_CONFIGURATION_INFOMEM.md` §8.3.

- **Byte 232**: the firmware's rules (`Configuration/shimmer_button_log_mode.c`) for all 256 values,
  0xFF, which older firmware leaves, reading as "as before"; the settings `button_mode`,
  `log_triggers` and `ttl_input` on a `Configuration` whose firmware has the byte
  (`Configuration::event_channel`), which leaves the byte as stored, 0xFF included, until one of
  them is set; and `apply_button_log_mode_rules`, the firmware's own checks on
  the byte before a write (the byte corrected, single touch cleared, Start Logging On Button Press
  held at the mode's nearest equivalent, and on SR48-6-0 no press recording or TTL input), so that
  what is written is what the device holds. The button mode can also be shown as the two settings
  it holds, whether presses are recorded and what a press does to logging (as before, nothing, a
  single press or a double press): `split_button_mode` and `join_button_mode`, with
  `can_record_presses_with` for the pairs the firmware has a mode for (recording goes with no
  press or a double press only). `with_press_recording` turns recording on in a byte, moving a
  single press to a double press and "as before" to what Start Logging On Button Press made of
  it, as `without_press_recording` takes it out. Through C ABI 23, in every binding: the first
  four, and `BUTTON_LOGGING_OPTIONS` as choices a host can list (`button_mode_records_presses`,
  `button_mode_logging`, `join_button_mode`, `can_record_presses_with`, `with_press_recording`,
  `button_logging_option_*`); `without_press_recording` stays in the library, since splitting a
  byte and joining it with recording off gives the same byte.
- **The records**: an event file (`EventFile`, the 64-byte `SEVT` header and 16-byte records, its
  own lengths honoured), the frame (`[0x8A][0xBB][length][record][CRC-16]`, no ACK, its own CRC
  whatever the link's mode), the status, and an SD header's byte 225 (`sd_button_log_mode`).
- **Over Bluetooth**, from READY: LogAndStream_Shimmer3R v1.01.026 is the first Shimmer3R release
  with the event channel and no Shimmer3 release has it yet, and the builds before a release
  report the version of the release before them, so `probe_event_channel` asks the device (an
  opt-out, which changes nothing, ACKed by firmware with it and NACKed by firmware without), and
  `event_channel` holds the answer. `set_event_stream` opts the link in or out, and
  `read_event_channel_status` reads the status; each ends with its own event. Neither SET_FEATURE
  call goes to firmware older than SET_FEATURE itself (LogAndStream v1.00.017 on a Shimmer3,
  v1.00.052 on a Shimmer3R), which would run its bytes as commands and ACK them. Once the link opts
  in, each record comes as an `Event::EventRecord`, its frame taken once its CRC checks out, whether
  idle, in front of or behind a reply, cut across notifications, between data packets, or among an
  SD download's frames; not during the data-rate test or the factory test, so a host opts out
  first. A link that has not opted in is read exactly as before. The probe and the opt-in go while
  streaming too: SET_FEATURE is sent at once, its ACK (or the NACK of firmware without the event
  channel) is taken from between two packets in every checksum mode, every packet of the running
  stream is kept, and frames are looked for from the moment it is sent, the inputs' state the
  firmware sends straight after the ACK included. Unanswered after 2 s it ends not complete and
  the stream carries on.
- **Companion files**: the event file is the first file written beside a data file, at its path under
  a root of its own (`events/` for `data/`). `sd_transfer::COMPANION_KINDS` lists the kinds, and
  `companion_path` and `data_path_for_companion` pair them by path, so a further kind is one more
  entry, as it is in the firmware's tables.

- **Through the C ABI** (22): `probe_event_channel`, `set_event_stream` and
  `read_event_channel_status`, with the query `event_channel` (1, 0, or -1 until the device has been
  asked), and three events, each with values and a text: EVENT_STREAM_RESULT (complete, enabled),
  EVENT_RECORD (the record's type, flags, sequence number, ticks, channel, state and dropped count;
  what it says) and EVENT_CHANNEL_STATUS (its ten figures; its summary). A connected device's
  configuration handle has byte 232's settings exactly where the device has said it has the event
  channel, and `config_set_event_channel` says so for bytes read some other way.
  `config_apply_firmware_rules` makes the firmware's checks on a configuration for the connected
  device (`Configuration::apply_firmware_rules`: the TCXO rule always, byte 232's where the device
  has the event channel, byte 233's where it records audio) and returns how many bytes it changed.
  An event file is read with `event_file_parse` into records of named fields (`file_records_*`):
  its header, then each record with what it says. `sd_companion_*` and
  `sd_data_path_for_companion` list the kinds of companion file and pair their paths, and
  `sd_data_file_button_log_mode` and `sd_session_button_log_mode` give an SD header's byte 225.

`tests/event_channel.rs` (69 tests) holds byte 232 to the firmware's rules for every value, decodes the
documents' worked event file and frame byte for byte, CRC included, and drives the protocol against
a device scripted after the recorded Shimmer3R. Its protocol runs are 14 conformance traces
(`event_channel_*`), with a fifteenth, `events_and_audio_view`, that holds what the Capture apps do
in their event markers and audio view for their recorded sensor to answer (the handshake on
v1.01.026, both probes, bytes 232 and 233 edited and written, the opt-in and three records, both
statuses, the opt-out), and its event files a file records trace (`file_records_event_files`), which
`tests/abi.rs`, the WebAssembly interpreter and every binding replay through the C ABI. The button
mode in two parts is a button mode trace of its own (`button_mode_parts`, C ABI 23). Nothing has
been run against a device.

**Audio recording** (DEV-99; `src/audio.rs`; C ABI 22, in every binding): a Shimmer3R
whose firmware records from its microphone while it logs to SD, into a WAV of the raw 16 kHz audio
and a file of its fingerprint beside each data file; and configuration byte 233, which says which it
keeps. From log-and-stream-common's documents and source, as the Java driver has none of it:
`docs/SHIMMER3R_AUDIO.md`, `docs/SHIMMER3_CONFIGURATION_INFOMEM.md` §8.5 and
`docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §5.3.

- **Byte 233**: the firmware's rule (`Configuration/shimmer_audio_mode.c`) for all 256 values: 0
  off, 1 the fingerprint, 2 the fingerprint and raw audio, 3 raw audio, and bit 7 set (0xFF, which
  older firmware leaves), a reserved gain preset or a mode not built reading as off; the setting
  `audio_mode` on a Shimmer3R `Configuration` whose firmware has the byte (`Configuration::audio`);
  and `apply_audio_mode_rules`, the firmware's check before a write. **Modes 2 and 3 record
  speech**: `audio::mode_records_speech` says which, and a host asks the user before setting them.
- **Status**: status byte 1's bits 1 and 2, audio recording and audio fault
  (`DeviceStatus::audio_recording`, `audio_fault`; the STATUS event's tenth and eleventh values
  from C ABI 22, -1 where the firmware sends one status byte), beside USB
  in bit 0; and GET_AUDIO_STATUS (`0xBC` → `0xBD` and 32 bytes, `AudioStatus`).
- **Over Bluetooth**, from READY: LogAndStream_Shimmer3R v1.01.026 is the first release that
  records audio, and the builds before it that do report the release they were cut from, v1.01.025.
  So `probe_audio` sends nothing to firmware its version rules out (`audio::may_record_audio`) or
  rules in (v1.01.026 or later, `audio::records_audio`), and on v1.01.025 sends GET_AUDIO_STATUS:
  a reply within a second says yes, silence no, and does not fail the protocol. 0xBC was never a command before DEV-99 and takes
  no arguments, so firmware without audio drops it, with nothing after it to run as a command.
  `audio` holds the answer, and `read_audio_status` reads the status once it is yes.
- **The files**: `AudioWavHeader` (the `shim` chunk: the data file's initial timestamp to pair on,
  the first and last sample clocks, whether the file closed, the session's fault and counters, and
  the sample count of a file cut short from its length), `sample_ticks` to place a sample on the
  Shimmer clock between the two, and `AudioFingerprintFile` (the `SAFP` header, then each chunk and
  its landmark records, audfprint's hash with each, a last chunk cut short flagged). `audio` is the
  second of `sd_transfer::COMPANION_KINDS`, with `.WAV` and `.AFP`, and an SD header's byte 226 is
  `sd_audio_mode`.

- **Through the C ABI** (22): `probe_audio` and `read_audio_status`, with the query `audio` (1, 0,
  or -1 until the device has been asked), and two events, each with values and a text:
  AUDIO_SUPPORT (1 yes, 0 no, -1 not finished) and AUDIO_STATUS (the status's twelve fields in
  their order; its summary). The STATUS event's values grew from nine to eleven, audio recording
  and audio fault last, which changed the status lines of 158 existing traces and nothing else in
  them. A connected device's configuration handle has byte 233's settings (`audio_mode`,
  `sound_level`) exactly where the device has said it records audio, and `config_set_audio` says so
  for bytes read some other way; `audio_mode_records_speech` tells a host which values to ask the
  user about, and `config_apply_firmware_rules` corrects the byte before a write. A WAV's header
  is read with `audio_wav_header_parse` (from its first 512 bytes and the file's length, so a host
  need not pass a large file in) and a fingerprint file with `audio_fingerprint_file_parse`, each
  into records of named fields (`file_records_*`): a fingerprint file's header, then each chunk
  and each landmark in the file's order, a landmark with its hash and its time. `sd_companion_*`
  gives the `audio/` paths, and `sd_data_file_audio_mode` and `sd_session_audio_mode` an SD
  header's byte 226.

`tests/audio.rs` (37 tests) holds byte 233 to the firmware's rule for every value, reads files packed
as the firmware packs them with its host test's values, and drives the probe and the status against a
device scripted after the recorded Shimmer3R, one that answers and one that does not. Its protocol
runs are 9 conformance traces (`audio_*`, a tenth from `tests/sound_level.rs`) and its files two
file records traces (`file_records_audio_wav_headers`, `file_records_audio_fingerprint_files`),
which `tests/abi.rs`, the WebAssembly interpreter and every binding replay through the C ABI.
Nothing has been run against a device.

**The sound level** (DEV-1413; `src/audio.rs` and the device model): a Shimmer3R channel, ID 0x38,
the A-weighted level, LAeq over the most recent completed 128 ms block of microphone audio, as a
signed 16-bit little-endian count of 0.01 dB(A) SPL. Unlike the audio files it is in the data,
streamed and logged, so every binding gets it as a column with no change to the C ABI. From the
firmware's specification, as the Java driver has none of it.

- **The column**: `Sound_Level`, calibrated in dB(A) (`audio::sound_level_db_a`) and raw, after
  GSR's columns. It is **nominal**: the firmware adds the fitted microphone's datasheet sensitivity,
  and no unit has been checked against a calibrated sound level meter. `0x8000` says there is no
  level (capture settling, for about its first 256 ms, stopped or failed) and calibrates to NaN,
  never -327.68 dB; the column stays, so every sample keeps its width.
- **Timing**: a value describes the block that ended 0-128 ms before its packet's timestamp, and the
  firmware's main loop can add up to about 0.2 s more while an SD card is slow. Not corrected.
- **Layout**: two bytes on a Shimmer3R, none on a Shimmer3, which has no microphone and never lists
  it. The firmware puts it just before GSR, the ADCs and the battery, so the battery stays last; the
  inquiry's channel list, or a Shimmer3R SD header's, places it like any channel.
- **Byte 233's bit 4** turns it on, whatever the mode in bits 0-1, which still governs only what goes
  to the SD card. `audio::correct` keeps bit 4 and clears bits 5-6; bit 7 or a reserved gain preset
  still makes the whole byte 0. `sound_level` reads it and `with_sound_level` sets it, and the
  setting `sound_level` sits beside `audio_mode`. Firmware without the channel clears the bit when
  it corrects the byte, so a host writes it and reads the configuration back
  (`sound_level_supported_by_readback`); only on firmware that has byte 233, as older firmware
  stores the byte as written. `mode_records_speech` reads a whole byte by its bits 0-1.

`tests/sound_level.rs` (6 tests) decodes it from an inquiry's channel list and from an SD data file,
no level included, and `tests/audio.rs` holds bit 4 to the rule. It also replays 200 packets a
Shimmer3R streamed on the channel's firmware build (`tests/data/shimmer3r_sound_level_stream.bin`)
against the levels the firmware's own test rig decoded from them, a run that is the conformance
trace `audio_sound_level_stream`. LogAndStream_Shimmer3R v1.01.026 is the first release with the
channel. Its setting, `sound_level`, reaches a host with byte 233's other setting (C ABI 22, above).

**The dock protocol** (DEV-1134, `src/dock.rs`; C ABI 17): what a Shimmer3R speaks over
its USB-C port and a docked Shimmer3 over its dock's UART, a different protocol from the Bluetooth
one, as log-and-stream-common's `docs/SHIMMER3_DOCK_PROTOCOL.md` specifies it and the Java driver's
`com.shimmerresearch.comms.wiredProtocol`, which Consensys uses, speaks it: frames of `$`, a
command, a length, a component and a property, a payload and a CRC-16; one request at a time,
answered with a reply or an ACK, or refused with BAD_CMD, BAD_ARG or BAD_CRC. `DockProtocol` is a
second protocol object beside `LogAndStreamProtocol`, built the same way (`connect`, `receive`,
`tick`, a `Time`; writes and events out). `connect` identifies the device as the Java dock does (the
MAC, sent twice if need be, the versions, the expansion board, then the configuration bytes) into
the same device model, so `Configuration::of` edits the configuration as it edits a Bluetooth
device's. Then each of these ends with one result (complete; refused, with the device's error;
unanswered after 500 ms; its reply damaged or malformed; or unfinished): `read_battery`,
`read_real_time_clock`, `set_real_time_clock`, `read_configuration`, `write_configuration` (the
clock set to the wall clock first, as Consensys's BasicDock.CallableWriteConfig sets it, and no
chunk sent if it fails, from C ABI 31, with `set_clock_with_configuration` to turn that off; then
the changed chunks, then read back), `read_expansion_board_memory` and `write_expansion_board_memory`
(in chunks of 128; the name record is there), and `read_bluetooth_module_version`; and
`start_factory_test`, whose report is read as over Bluetooth. Calls wait their turn, and a factory
test holds them until its report ends. `tests/dock.rs` holds every frame to the bytes the Java
driver writes and every reply to how it reads it, against a device scripted after the firmware's
handlers (`Comms/shimmer_dock_usart.c`) with the recorded units' identity and configuration. Where
they differ, the library follows the firmware: an empty Bluetooth module version is an empty text
(the driver throws), a memory reply of another length than asked is refused (the driver takes it),
and each factory test suite has its own time (the driver gives every suite 60 s). Through the C ABI
(17) it is a handle of its own (`shimmer_host_core_dock_*`), fed and drained as a protocol is:
its events are the protocol's kinds where they are the same thing (the battery, the clock, the
factory test's result), and two of its own, the expansion board memory a read gave and each
request's DOCK_RESULT, by `DockRequest`'s and `DockOutcome`'s fixed codes. The configuration it read
is edited with the configuration handle (`config_new_from_dock`), and the names are read and written
through the memory calls and the library's name record (`dock_read_names`, `dock_build_names`). Every
binding wraps it as `DockProtocol`, beside its `LogAndStreamProtocol`; 24 dock traces carry it to
every binding. `bindings/HOST.md` gives the USB link it runs over (115200 8N1, no flow control, as
Consensys opens a dock's port), and the TypeScript, Python and Java Capture apps connect over USB, greying
out what the dock cannot do. Through C ABI 21, in every binding (`SHIMMER_DOCK_REQUEST_READ_CLOCK_SET_TIME` to
`_ENTER_BOOTLOADER`, 8 to 10): reading when
the clock was last set (`read_clock_set_time`, READ RTC_CFG_TIME, then `clock_set_time`), writing
the expansion board's identity page (`write_expansion_board_id`, WRITE CARD_ID, up to 16 bytes, then
read back and the board taken into the model; a read-back that is not the bytes written ends it
MALFORMED_REPLY, its text saying what was written and what read back), and rebooting a Shimmer3R into its bootloader in a
number of seconds, or cancelling it (`enter_bootloader`, WRITE ENTER_BOOTLOADER; only a Shimmer3R
from LogAndStream v1.00.027 has it, and on others it is not sent and ends BAD_CMD, which they would
answer), each as the Java driver's `readRealWorldClockConfigTime`, `writeDaughterCardId` and
`writeJumpToBootloaderMode` frame them (`tests/dock.rs`). From C ABI 36 it gives the docked
device's calibrations, their warnings and the bytes its firmware rewrites, as a connection does
(`dock_calibration_*`, `dock_config_rewritten_range_*`), from the configuration it read.
Not yet run on a device.

**Multi-slot docks** (DEV-1134, `src/smart_dock.rs`; C ABI 18): the
Base6 and the Base15, as Consensys drives them (`SmartDockUart`, `SmartDockUartListener`,
`SmartDock`). `SmartDockProtocol` is a third protocol object, built as the dock's is, on the base's
own command port: ASCII commands ending `$` (`SDV$`, `SDQ$`, `SDP$`, `SDP,NN$`, `SDC,NN$`, `SDD$`),
each answered by one line, or `E`. It reads the base's version and which slots hold a Shimmer, and
routes one slot to the Shimmer's UART, with or without its SD card; a select ends once the slot has
settled (1.5 s, or 6 s with the SD card). The Shimmer's UART is a port of its own, so the Shimmer in
the slot is spoken to by a new `DockProtocol` there, and `dock.rs` is unchanged
(`docs/SD_NAMES_AND_DOCK.md`, "Multi-slot docks"). `tests/smart_dock.rs` holds every command to the
Java code's bytes and reads every answer as its listener does, and runs a scripted Base6 with
Shimmers in its slots, each slot's Shimmer read and written over its UART once routed. Through the
C ABI (18) it is a handle of its own (`shimmer_host_core_smart_dock_*`), fed and drained as the
dock's is: its events are the protocol's kinds where they are the same thing, and four of its own
(the slots that hold a Shimmer, the slot routed, the base's restart, and each request's
BASE_RESULT, by `BaseRequest`'s and `BaseOutcome`'s fixed codes); `smart_dock_base` and
`smart_dock_slot_count` give its version and slots. Every binding wraps it as `SmartDockProtocol`,
beside its `DockProtocol`; 22 smart dock traces carry it to every binding, one of them
both ports (a slot selected, then its Shimmer connected over the dock protocol). `bindings/HOST.md`
gives the base's link (two of its four ports, and how a host tells them apart), and the TypeScript
Capture app has a base view: Connect base, the slots, a slot selected with or without its SD card
and its Shimmer then a docked device, and every slot released. The library has run on a Base6 and a Base15 through `hil/base_hil.py`
(2026-11-24 and 25: `bindings/test-runs/2026-11-25-windows11-laptop-hil-base6-15-tries.md`,
`bindings/test-runs/2026-11-25-windows11-laptop-hil-base15-15-tries.md`); the TypeScript app's base view
not yet.

**The NeuroLynQ Span** (DEV-1726, `src/neurolynq/`; C ABI 40): the USB dongle through which a
NeuroLynQ host polls its nodes (ShimmerGQ, and the Verisense NeuroLynQ node) over an 802.15.4 radio,
as the NeuroLynQ application's Java Span driver (`Span`, `SpanComms`, `AmCommandDetails`) speaks to
it, and as the firmware answers it: the Span's (the MSP430 SR9 and its nRF52840 port) and the
ShimmerGQ node's. The host speaks the dock protocol's `$` frames to the Span at 230400 baud (component RADIO_802154, 0x09:
its settings, a spectrum scan, a raw radio command, the radio frames it receives, its power-on
notice), and the Span carries each radio command to the nodes unanswered on its port; the nodes'
answers come back as radio frames. `radio.rs` builds the radio commands (GET_DATA, GET_STATUS,
STARTSTOP, TEST_COMMAND, SYNC and any payload) and reads the settings, the spectrum and the nodes'
readings and statuses; `span.rs` is `SpanProtocol`, built as the dock's is: it identifies the Span
and reads its settings, writes them and reads them back, scans the band, and sends each command to
one node or to every node. A request to the Span is asked again up to three times, 2000 ms apart, as
the Java driver does; a command to one node ends with its answer or 2000 ms on and is not sent again;
a command to every node ends once the nodes' reply slots are over (a window per node, 131 ticks of
32768 Hz by default, which the host sets to what its nodes hold). Through the C ABI (40) it is a
handle of its own (`shimmer_host_core_span_*`), with seven events of its own (its settings, the
spectrum, a node's reading, a node's status, any other radio frame, its restart, and each request's
SPAN_RESULT). `tests/neurolynq_span.rs` holds it to bytes captured from a Span and its nodes, and
writes eight Span traces into `conformance/staged-traces/`, which the C ABI's replay, the WebAssembly
interpreter and the TypeScript (`SpanProtocol`, `LogAndStream.span()`), Java and Android, Python and
C# bindings (`SpanProtocol`) replay; the Swift and Dart bindings do not carry the Span yet. The
TypeScript binding's `SpanSession` has been run on Spans through the library
([run](bindings/test-runs/2026-12-10-windows11-laptop-span-session.md)).

**A NeuroLynQ node over its own link** (DEV-1726, `src/neurolynq/node.rs`; C ABI 41): a ShimmerGQ in
its dock, or a Verisense running NeuroLynQ's node firmware over USB, each spoken to with the dock
protocol's `$` frames as the firmware answers them (`shimmerGQ-firmware`, and `verisense-firmware`
`docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md`). `NodeProtocol` identifies the node (its version, MAC,
identity page and stored radio settings), and reads its battery and clock, sets its clock, reads and
writes InfoMem in requests of up to 128 bytes, reads its stored and live radio settings, writes them
and reads them back, holds or releases its LED, and sends a Verisense node to its bootloader. Each
request waits 500 ms and is not sent again. Where a ShimmerGQ differs (a radio settings write stored
but not applied until it next starts, live settings of zero before its radio first starts, a LED
write answered `CA B0`, no bootloader entry), the result says so. Through the C ABI it is a handle of
its own (`shimmer_host_core_node_*`), with three events of its own (InfoMem's bytes, the radio
settings, and each request's NODE_RESULT) beside the battery, clock and power-on events it shares
with the protocol. `tests/neurolynq_node.rs` holds it to bytes captured from a docked ShimmerGQ and
writes ten traces into `conformance/staged-traces/node/`, which the C ABI's replay, the WebAssembly
interpreter and the TypeScript binding (`NodeProtocol`, `LogAndStream.node()`, `NodeSession`)
replay; the Java, Python, C#, Android, Swift and Dart bindings do not carry the node yet. Run on a
docked ShimmerGQ through the TypeScript binding
([run](bindings/test-runs/2026-12-10-windows11-laptop-node-session.md)); not yet on a Verisense
node. Not here yet: the node's storage, read over its link.

**The Bluetooth module's update** (DEV-1134, C ABI 16; `src/if820_update.rs`): a Shimmer3R's IF820
updated over BLE through Infineon's OTA firmware upgrade service, which the Java driver does not
have. `If820Update` runs it with no I/O, as `SdDownload` runs a download:
- PREPARE_DOWNLOAD, DOWNLOAD with the size, the image in chunks (each written with response), then
  VERIFY with its CRC-32.
- A first write refused is tried smaller on the same link. One unanswered for 4 s is a stalled link:
  it is dropped and reconnected (five tries) to go on at the next size (512, 63, 20).
- Each answer is bounded (10 s, VERIFY 30 s). A refusal ends the update with the module's status,
  and a timeout drops the link.
- A cancel before VERIFY sends ABORT and the module keeps its firmware. After VERIFY the update runs
  to its end.

`unsupported` allows a Shimmer3R on LogAndStream v1.01.022 or later. `module_version` and
`update_available` read the IF820's banner and offer an image only to an older one.
`tests/if820_update.rs` drives it against a module scripted after the service; 17 traces carry it to
every binding. Through the C ABI it is a handle of its own (`shimmer_host_core_if820_update_*`),
fed what a link's update channel reports and drained of its steps, with `if820_unsupported`,
`if820_module_version` and `if820_update_available`. The BLE links of TypeScript (Web Bluetooth),
Swift (CoreBluetooth) and Python (bleak) reach the service, and their sessions run the update
(`bindings/HOST.md`); the TypeScript and Swift Capture apps have an update view. Not yet run on a
device.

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

**SD data files** (`SdDataFile`): the files the firmware logs to its SD card, read as Consensys
imports them (the Java `ShimmerSDLog`), from the same firmware: the header configures the device,
then each record decodes to the same channels as a streamed packet, with the SD clocks (real time
from the RTC offset) in place of the Bluetooth-only channels, and the gyro's on-the-fly offset
calibration runs as it does when streaming. Each file starts at its first record's own counter time
(DEV-1095). The host passes the bytes in, in any chunks. A file logged with SD sync (nodes
synchronised while logging) is refused: SD sync is not supported, and Consensys imports those files.
Through the C ABI (version 3) and in every binding: `SdDataFile` in Java and Python, where a file it
does not read is thrown as `SdDataFileException` (Java) or raised as `SdDataFileError` (Python).
Files from every Shimmer3 LogAndStream release are read: before v0.5.4 with 2-byte timestamps, whose
first record keeps the header's time, and before v0.6.13 with no board in the header. The 30 GSR
sessions the Java Advance API logged on LogAndStream v0.11.0 read as Consensys exported them, every
record to the last bit.

A session's files (`000`, `001`, ...) are read as one recording by `SdSession` (`sd_session`; C ABI
19, and every binding, an ERROR there an event rather than thrown, since the session goes
on), as Consensys imports a session (the Java `UtilDock` and
`ParserLoggedDataToDatabase`): `session_files` chooses them from the names in the session's
directory, in the order of their numbers, leaving out a name with a dot and refusing any other name
that is not a number, a number given twice, or no data file at all; each file is then read by an
`SdDataFile` of its own, with INITIALISED once. A file whose header is not the first's (the MAC
address, the sampling rate, the enabled sensors, the trial ID, and so the channels) is refused with
an ERROR that names it and says why, and the session goes on; a file holding only its header adds
nothing, and a session with no sample in any file ends with an ERROR. Each file keeps its own
header's clocks, which run on across the files, and the gyro's on-the-fly calibration starts afresh
in each, as the Java's CSV export has it; the records counted and dropped are the session's
(`tests/sd_session.rs`).

Checked against the Java driver, every value to the last bit:

- the 15 Java protocol tests, ported;
- two recorded sessions (a Shimmer3R, and a Shimmer3 whose stream has gaps) replayed through the
  whole state machine: the channel list is the Java export's, column for column, and every value
  of every sample equals the Java decoder's (493 and 414 samples); also split one byte at a time,
  or corrupted;
- calibration the recordings never exercise: a crafted Shimmer3R calibration dump, and four
  Shimmer3 cases (each sensor generation at its defaults and with a dump, the newer one's BMP280
  at its default coefficients);
- two long SD recordings, every channel raw and calibrated against the database ConsensysPRO
  v2.2.11 imported each into: a Shimmer3R (13 minutes, every inertial sensor at a range other than
  its default, GSR, PPG, BMP390; 38,954 records) and a Shimmer3 (15 minutes at 102.4 Hz, its clock
  never set, inertial sensors, battery, GSR, PPG, BMP280; 93,994 records, with four gaps where the
  firmware dropped samples). Both cross a timestamp wrap, with the gyro's on-the-fly calibration on;
- three short SD data files (a Shimmer3 GSR+, a Shimmer3R GSR+ with BMP390, a Shimmer3R ExG in
  test signal mode): all 9,983 records, every channel of their Consensys exports. The exports
  predate DEV-1070 and DEV-1095, so six GSR samples and the real-time clock are checked against
  those rules as they are now.

The wide-range accel, ADC, ExG, GSR and BMP390 decoders have so far been checked only through SD
data files, and the BMP280 through them and the Shimmer3 cases above; a streamed recording with
those sensors would check the Bluetooth configuration path (InfoMem, the inquiry, the coefficients
reply) as well.

Three things the Java does are kept so that the values match: Math.pow's single rounding in the
battery fit; the LSM303DLHC quirk (the driver decodes that mag with its range-1 calibration
whatever range is configured, because `SensorLSM303DLHC.setLSM303MagRange` updates the wide-range
accel's calibration in use instead); and a Shimmer3 SD header's BMP180 coefficients never written
(all 0xFF) read as coefficients, as `ShimmerSDLog` passes them on with two zero bytes after them, so
that the check for a blank block does not see one.

**The data-rate test** (SET_DATA_RATE_TEST, the firmware's throughput test): from READY, the
device sends counter packets as fast as the link carries them for a given time, and the core
reports the rate (KiB/s), the packets missing by their counters, and
the bytes not in a whole packet, then hands the link back READY. Its rules, above all finding the
stop's ACK in a stream that the stop cuts mid-packet, were worked out on the bench; the cases
that decide them are traces.

**The battery**: as the Java driver does, the core reads it with GET_VBATT in the handshake and
every minute after (the driver's TIMER_READ_BATT_STATUS_PERIOD), and Batt_Percentage reports it,
converted as `ShimmerBattStatusDetails` converts it: checked against the Java on 20 ADC values, to
the last bit. A Shimmer3R's packets often carry no battery voltage, so until now it reported none.
The reply is always in-stream, `[ACK][0x8A][0x94][adc u16][charger status]`, so while streaming it
is taken from among the data packets. So is a status frame (below), which the firmware also pushes
unasked when its state changes (docked, the button, a low-battery stop); other in-stream replies
are dropped as noise.

**The battery and the status, for the host** (DEV-1268, C ABI 5): every battery reply is a BATTERY
event (volts, percent, the charger's status byte), and every status a STATUS event (docked, sensing,
RTC set, SD logging, streaming, SD card present, SD error, red LED, and on a Shimmer3R from v1.00.024
USB), parsed as the Java driver's `ShimmerBattStatusDetails` and `parseStatusByte` parse them,
however the reply came: to the core's own reads, to the host's, late, or pushed unasked, streaming or
not. The host can read either now, as the Java driver's `readBattery` and `readStatusLogAndStream`:
`read_battery` and `read_status` send at once while READY with the link free or while streaming
(the reply then comes among the packets), and otherwise once the device is READY or streaming again.
A read that goes unanswered while streaming is given up after 2 s with a DISCARDED.

**Keeping the link awake**: while READY, once the link has carried nothing for 5 s, the core sends
GET_STATUS, as the Java driver reads the status every 5 s while not streaming (its
TIMER_READ_STATUS_PERIOD). A Bluetooth Classic link left quiet for 10-20 s answers its next
command only after about 1.8 s, a Shimmer3 and a Shimmer3R alike (Windows), against the 2 s every
command waits: on a Shimmer3 the battery read after a quiet minute came at 2.0 s and was given up,
and START_STREAMING after 40 s took 1.6-1.9 s. With the reads, it took 40-52 ms. BLE does not
slow, so a host turns the reads off for a BLE link (`set_keep_alive`, C ABI 38); each binding's
BLE link does so for it. Whichever it is, none is sent while the device logs to its SD card, whose
own work the read would only interrupt, and `read_status` reads whenever the host asks. The reply, `[ACK][0x8A][0x71][status]` (one status byte on a Shimmer3, two on a Shimmer3R
from LogAndStream v1.00.024), is reported as a STATUS event (above). An in-stream frame that the
command awaiting its reply did not ask for, such as a late reply to a status or battery read already
given up, or a status the firmware pushed, is taken whole and reported: its 0xFF is never taken for
that command's ACK, as the firmware documents. While
streaming, the framer knows a status frame's length too, so one pushed, or a late reply, is
framed between packets rather than dropped byte by byte, where a Shimmer3R's second status byte,
usually 0x00, could pass for a packet's header. A status pushed without its ACK prefix,
`[0x8A][0x71][status]` with the checksum over those bytes, is read the same way, while READY,
before a command's ACK and between packets: the firmware sends it where a host before this one
turned the prefix off (SET_INSTREAM_RESPONSE_ACK_PREFIX_STATE, which the core never sends) and never
saw that link drop (log-and-stream-common `docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §5.4). Its
checksum must check out or, with checksums off, the bytes after it must start a frame, as after a
packet; before, such a push was dropped as noise, and with checksums off cost the packet before it
too, or came through as part of a sample.

**Keeping a stream awake on Android** (C ABI 39, off by default): Android's Bluetooth stack puts a
Classic link into sniff mode once the phone has written nothing to it for 5 s, and data arriving
from the device does not count, so a stream sniffs every 5.4-5.9 s. A device whose radio accepts
sniff (the RN4678) then holds its data for up to about 0.9 s each time and drops samples: a
Shimmer3 RN4678 streaming at 256 Hz to an Android phone lost 4-5 % in gaps 5.9 s apart, against
none over BLE or to a PC. The RN42 refuses sniff. With `set_stream_keep_alive` on, the core writes
to the device every 2 s while streaming: DUMMY_COMMAND (0xB5) where the firmware takes it
unanswered (Shimmer3 LogAndStream v1.00.013 and later, Shimmer3R v1.00.046 and later;
log-and-stream-common d4d5428), otherwise GET_STATUS, whose reply is a STATUS event, on firmware that
answers it, skipped while another reply is awaited. Earlier firmware ACKs DUMMY_COMMAND, and an ACK
while streaming would be taken for the answer to a command in flight. A host turns it on for an
Android Classic link (the Java binding's `Transport.streamKeepAlive()`); a PC's Bluetooth stack
does not sniff a streaming link (Windows, by its HCI log), and BLE has no sniff mode.

Bindings, each replaying every trace identically, and the nine Verisense vector files (below).
At C ABI 41 there are 394 traces (263 of the protocol, 12 of SD data files, 3 of SD sessions, 14 of
the Bluetooth module's update, 5 of reconnects, 31 of the dock, 22 of the multi-slot docks, 14 of factory test
reports, 19 of Verisense sessions, 7 of Verisense firmware updates, 3 of file records and 1 of the
button mode), which the C ABI's own replay (`tests/abi.rs`), the WebAssembly interpreter and each
binding below replay, each at C ABI 41. Five more, of the Verisense session's queries, are in
`conformance/library-traces/`: the library has those calls and the C ABI does not yet, so no binding
replays them. Eight more, of the NeuroLynQ Span (C ABI 40), are in `conformance/staged-traces/`: the
C ABI carries their calls and not every binding does yet, so the C ABI's replay, the WebAssembly
interpreter and the TypeScript, Java (and Android), Python and C# bindings replay them, and the
Swift and Dart bindings do not yet. Ten more, of a NeuroLynQ node over its own link (C ABI 41), are
in `conformance/staged-traces/node/`, which the C ABI's replay, the WebAssembly interpreter and the
TypeScript binding replay.

**CI has been off since 2026-11-03:** `.github/workflows/ci.yml` is disabled by hand. The table
says where CI ran each binding while it was on. Since then every run is local and recorded in
`bindings/test-runs/`, and `bindings/TESTED.md` holds each binding's latest, platform by platform.

| Binding | Where CI ran it, while on |
|---|---|
| C ABI, called as a C host would (`tests/abi.rs`) | Windows, macOS, Linux |
| Java (JNA), also loaded from its jar alone | Windows, macOS, Linux |
| Python (ctypes), also installed from its wheel alone; 3.13, and 3.9 | Windows, macOS, Linux |
| WebAssembly, in Node (`conformance/run_traces.mjs`) | Linux |
| TypeScript, over the WebAssembly, in Node (`bindings/typescript`) | Linux |
| Android: the Java binding in the AAR, on an emulator (`bindings/android`) | Linux (Android 14, x86_64) |
| Swift, over the XCFramework (`bindings/swift`) | macOS |
| C# (P/Invoke), on .NET 8 (`bindings/csharp`): the traces and the `utilities` vectors, not yet the other Verisense vectors | Windows, macOS, Linux |
| Dart, over the shared library its build hook builds (`bindings/dart`) | Windows, macOS, Linux |

The Swift binding is also compiled for iOS, and its tests for the iOS Simulator, linked against the
core's static libraries; they ran on the iOS Simulator at C ABI 21 (2026-11-11, 44 passed, `bindings/TESTED.md`) and not
since, and not yet on a device. Locally, the AAR's protocol traces (the 28 there were before the
battery reads) also replay identically on an Android 16 (x86_64) emulator on Windows; the SD traces
have run there only in CI. The React Native package's native core replays every trace and Verisense
vector file identically on an Android 16 (arm64) emulator on macOS, locally, and is not in CI yet
(`bindings/typescript/react-native/README.md`).

Live on Windows, streaming 10 s at 51.2 Hz with none missing by device timestamp, both devices,
through the Rust host (`tools/ble-device-test`, over the Java driver's `shimmerble` transport) and the Python
binding (`bindings/python/examples/stream_ble.py`, over bleak): Shimmer3R-2F31 (about 517 samples,
handshake 750 ms) and Shimmer3-3E36 (about 520, 900 ms). At rest the Shimmer3R reads 9.64-9.67
m/s^2 and the Shimmer3 11.25-11.28: both units hold only nominal calibration, and the Java driver
reads the same.

The data-rate test, live on Windows over `shimmerble`, 5 s each, none missing:
Shimmer3R-2F31 88.4 KiB/s (MTU 517); Shimmer3-3E36 3.06 KiB/s (MTU 160), where about 1.2 KB was
still arriving 350 ms after the stop. Run it with `cargo run --release -- <name> 5 --rate-test` in
`tools/ble-device-test`. Through the Python binding over bleak
(`examples/stream_ble.py <name> 5 --rate-test`): 85.3 and 5.30 KiB/s. The Shimmer3's difference is
the subscription: bleak takes its data characteristic's notifications, while btleplug on Windows
takes its indications, each acknowledged before the next can be sent.

Live on macOS through the Swift binding over CoreBluetooth (`hil/swift-ble`), with the HIL's
checks: Shimmer3R-86F8 (IF820 CYSPP, MTU 515, LogAndStream v1.01.025, 51.2 Hz) and Shimmer3-3E36
(RN4678, MTU 160, v1.01.009, 256 Hz) each passed `stream.rest`, `link.start_on_connected`,
`stream.in_stream` and `link.reconnect_loop`, none missing but 2 Shimmer3 samples where its in-stream
replies came (DEV-1297). The Shimmer3's data-rate test passed at 4.8-6.7 KiB/s, stopping 276 ms after
the stop. The Shimmer3R's did not stop when it was the first thing run on a new connection, 13 runs
in 13 (DEV-1392): CoreBluetooth sent SET_DATA_RATE_TEST 0 on time, the host was never more than 3 ms
behind, and the CYSPP RX flow characteristic never changed, but the unit went on sending at about
20-30 KiB/s for the 12 s it was listened to after the stop, until the link closed. Through the
Python binding over bleak on the same Mac, the same (3 of those 13, the unit charging): not the
Swift link, and not the battery. Run after a 10 s stream and its stop on the same connection (the
Capture app's check), it stopped normally, 3 runs in 3, at the same 16-20 KiB/s: so not the link's
throughput either, but something a stream's start and stop resets.

Over Bluetooth Classic (the serial port Windows makes for a paired device), with nothing changed: a
Shimmer3R (ECG/EMG/Resp, LogAndStream v1.01.021) streamed 10 s with none missing, and ran the
data-rate test at 55.6 KiB/s, against 15.6 KiB/s over BLE on the same unit. Shimmer Capture
(`bindings/python/examples/capture`) streams several devices at once over either: a Shimmer3R over
BLE and another over Classic, 15 s at 51.2 Hz each, none missing, each CSV row for row as received.

A Shimmer3 over Classic too (Shimmer3-3E36: GSR+, LogAndStream v1.01.005, an RN4678 module, so BLE
as well): 10 s at 256 Hz with none missing, and the data-rate test at 33.8 KiB/s, against 5.3 KiB/s
over BLE through bleak. Right after it was paired, it answered nothing over Classic for a few
minutes, and BLE was unreliable meanwhile; from then on both worked every time. In LogAndStream
Capture beside a Shimmer3R over BLE, both at 256 Hz for 15 s, the Shimmer3R lost no samples (each
within 45 ms) while the Shimmer3 lost 2, 12 and 86 in three runs (97.7-99.9% reception, up to
458 ms late), and with both running the data-rate test at once, Classic carried 11.9-13.3 KiB/s
and BLE 59.3-59.7 KiB/s: on this PC's shared radio, Classic gets the smaller share.

There, once in two runs, the Shimmer3R's first command over BLE (GET_SHIMMER_VERSION) went
unanswered for its 2 s, and the connection failed. The handshake now sends that command once more
before it fails, as the Java driver also asks again (with the older GET_SHIMMER_VERSION) rather
than give up. It does so whenever the reply has not come, even after an ACK, which may be a late
one to the optional SET_CRC_OFF before it. If the first sending's reply was only late, the device
answers both: the first reply is taken, and the second, arriving where the next command's is
awaited, is dropped (the traces `the_first_command_*`, `a_late_reply_to_the_first_command_*` and
`a_late_ack_to_checksums_off_*`).

**A firmware that will not serve the pressure sensor's coefficients** (DEV-1614): the handshake
goes on without them. LogAndStream_Shimmer3R v1.01.006 refuses GET_PRESSURE_CALIBRATION_COEFFICIENTS
(a NACK) on a board with a BMP581. The handshake does not ask it there when the SR-number rule
finds one, as the Java driver does not, but a board the rule does not know is asked. A NACK to it
is taken as the answer straight away, and no answer at all ends after the usual 2 s, the BMP180's
and BMP280's commands on a Shimmer3 before version code 9 included. Either way a DISCARDED event
says that pressure and temperature stream raw only, and their calibrated values are NaN for a
BMP180, BMP280 or BMP390, rather than compensated with a BMP180's or BMP280's defaults or an
earlier link's coefficients (`DeviceModel::pressure_coefficients_unserved`). A BMP581 compensates
on-chip and is calibrated all the same. The Java driver drops the link instead, as it does for any
command not answered while connecting (`NUMBER_OF_TX_RETRIES_LIMIT` 0). Checked on scripted
devices and the recorded Shimmer3R's handshake (`tests/pressure_coefficients_unserved.rs`, the
traces `pressure_raw_only_*`); not yet run on a unit that refuses it.

**The bytes the firmware rewrites, and what a host shows beside a configuration** (the C ABI from 34;
`bindings/HOST.md`): `config_rewritten_range_*` list the configuration bytes the firmware rewrites on
a write (the MAC, the configuration-file flag's bit), so a read-back comparison ignores exactly those.
`config_sensor_unavailable` says why a sensor cannot be turned on (the board does not carry it, with
the boards that do named); `config_exg_mode*` and `config_set_exg_mode` are the ExG modes as a
picker's choices; `config_rate_row*` give each enabled sensor's rate against the sampling rate; and
`config_setting_gate` says why the event-channel, audio and TCXO settings are held. `read_configuration`
reads the whole configuration again from the unit and holds it in place of the handshake's copy.
Every binding has them.

**Reconnecting after a lost link** (DEV-1484; `src/reconnect.rs`; in the C ABI from 33, and an
optional reconnect in the TypeScript session). A device out of range or switched off ends the link; a host reconnects by the
platform's id for the same device (BLE) or by reopening the same serial port (Classic), with no
picker. The core gives the policy around it:
- **The schedule:** the first try 1 s after the loss, then 2, 4, 8 and at most 15 s between tries,
  until cancelled or an optional limit on tries or time runs out.
- **`Reconnector`:** the tries as a state machine on the host's monotonic clock. Each try has 30 s,
  because a BLE connect on Windows can stay pending forever. One that overruns is abandoned and the
  host told to release it. One that connects after being abandoned is to be closed.
- **`plan_stream_resume`:** what to send once back. The firmware stops the stream on a lost link
  and leaves an SD log running (log-and-stream-common `Comms/shimmer_bt_uart.c`,
  `Sensing/shimmer_sensing.c`). So a stream with a log comes back as a plain stream while the log
  runs, and as stream and log only when the status says the log ended too. With no status, it never
  starts a second log.

`tests/reconnect.rs` holds the cases, and its reconnect traces hold every binding to them (C ABI 33:
`reconnector_*` and `plan_stream_resume`, wrapped in every binding). TypeScript's session has an
optional reconnect over it (`ReconnectingSession`). Still to come, on DEV-1484: an optional
reconnect in the other bindings' sessions, and the setting in each Capture app.

### Verisense

Read and written in Rust, and through the C ABI (11) in every binding (DEV-1381): the BLE messages
(built, and joined from notifications, resynchronising past bytes that cannot start one), the CRC,
the status, the production configuration, the time, pending events, the RWC schedule, the record
buffers, the event log, the flash lookup table, the payloads' CRC-error banks and the BLE link's
parameters; and the operational configuration as named settings, for each board (SR61, SR62, SR63,
SR64 and SR68, the second generation included) and firmware version, with the firmware's rule that
Bluetooth and USB are never both off and its guard that firmware before v2.01.003 keeps Bluetooth
on.

Through the C ABI, a messages handle per link builds each request, with the refusals the firmware
would make (a time before 1970, a configuration of a length it does not take, the BLE link's reads
before v1.04.023); joins notifications into messages, with what it skipped, until a reset; and reads
every payload the same way, as records of named fields, numbers and text (`verisense::fields`),
rather than with a type of its own per payload in each binding. An operational configuration handle
edits the configuration as `ShimmerConfiguration` edits a LogAndStream one, padded to the 92-byte
layout. Each binding wraps them in its own idiom: `VerisenseMessages`, `VerisensePayload` and
`VerisenseOperationalConfig` in Java (and Android), Python, TypeScript and Swift. The Verisense
vectors (`conformance/verisense/`) hold every call's inputs, from the Java driver's reference data
and the Verisense tests, and what the core gives for each; the C ABI, the WebAssembly module and
every binding replay them and must give the same, as the traces do for LogAndStream.

The Java driver's `com.shimmerresearch.verisense` is the reference wherever it is right, and the
tests check it against the driver's output. Where it is wrong or has no such behaviour, the
reference is the Verisense firmware: the driver cannot read a status from firmware v1.02.102 on,
writes the GSR range into the ADC oversampling's bits, reads the recording times from three bytes
of four, and has no second-generation configuration. There the tests assert the firmware's result
beside the driver's. Where the firmware leaves a choice to the host (an out-of-range value, a
setting's label, what turning a sensor on writes besides its bit), the library makes one choice
for every host, and each item's doc says which.

**The algorithm hub** (C ABI 29). On a Pulse+ from revision 9 the PPG front end is behind
the MAX32674C algorithm hub, and the firmware released so far measures the PPG only while the hub's
algorithm runs (found on an SR68-10 with v2.01.005). Turning `algo_hub` on gives it the WHRM
operating mode, report mode Basic and the AFE's automatic exposure control where each is off, and
turns all three off with it. Report mode 0, which a configuration holds until it is set and with
which the hub sends nothing, is an option, "Off (no samples)". `ppg_needs_algorithm_hub` says
whether a board and firmware need the hub for the PPG, and `algorithm_hub_issues` what in a
configuration leaves the hub sending nothing or the PPG empty or saturated, for a host to show;
nothing is changed. A configuration says the PPG needs the hub only where its board offers
`algo_hub` (firmware from v1.04.023). Once a release carries the firmware's fix, `HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE`
names it and both follow the firmware's version. The hub's own data block (sensor ID 8) is not
decoded, as the Java driver does not decode it either; when it is, its heart rate and SpO2 are in
tenths of a bpm and of a percent, as the firmware writes them.

**The LSM6DSV's operating modes** (DEV-1638). On a second-generation board, byte 18's bits 7-6
select the accel's operating mode (`lsm6dsv_accel_op_mode`: high-performance, or low-power mode 1, 2
or 3, which average 2, 4 or 8 samples) and byte 20's bit 2 the gyro's (`lsm6dsv_gyro_op_mode`:
high-performance or low-power); 0, high-performance, is what every configuration held before the
fields. Each rate option says which modes have it (LSM6DSV datasheet DS13476, Tables 51 and 54):
the accel's 1.875 Hz is low-power only, its 7.5 Hz and everything above 240 Hz high-performance
only, and the gyro has no 1.875 Hz, so its code 1, which the datasheet reserves, is no option and is
refused. Firmware with the modes keeps the mode and runs a rate it lacks at another
(`lsm6dsv_accel_rate_for_mode`, `lsm6dsv_gyro_rate_for_mode`, after the firmware's
`lsm6dsv_op_mode.h`): the accel's 1.875 Hz in high-performance mode at 7.5 Hz, its 7.5 Hz in a
low-power mode at 15 Hz, the gyro's code 1 at 7.5 Hz, and anything above 240 Hz in a low-power mode
at 240 Hz. Firmware without them ignores both modes, runs both high-performance and hands the chip
each rate code as it is, code 1 among them, which is then undefined. `OperationalConfig::lsm6dsv_run`
gives the modes and rates the firmware runs, which `DataConfig::of` decodes a stream with, and
`lsm6dsv_issues` what in a configuration runs otherwise than it says, for each of the accel and gyro
that is on, for a host to show; nothing is changed. No release carries the modes yet, so
`LSM6DSV_OP_MODES_MIN_FIRMWARE` is None and every firmware is taken as without them; once a release
does, it names it. A payload header holds the modes in the same bits, beside the rates that ran, and
the file reader gives them with the LSM6DSV's other settings (`data_block::Lsm6dsv`), each field read
from its own bits. The C ABI reads and writes the two settings by key, as any other; `lsm6dsv_run`,
`lsm6dsv_issues` and the decoded modes are in Rust only.

**The firmware's own PPG** (`ppg_fw_control`). From firmware v2.02.000 a Pulse+ from revision 9
can run its PPG without the hub's algorithm: GEN_CFG_3's bit 7 (`PPG_FW_CONTROL`), a setting there
and only there, has the firmware set the MAX86176 up itself, regulate its LEDs and turn the visible
ones off while the sensor is off skin, the hub only a bridge. It applies with one of green, IR and
red on and `algo_hub` off (with `algo_hub` on the algorithm runs and the bit is ignored); earlier
firmware ignores it (verisense-firmware's operational configuration doc, §3.4, and its sensor hub
doc, §4.4). `OperationalConfig::ppg_fw_control_active` says whether a configuration has it on,
and `data_block::ppg_fw_control_active` the same of the bytes alone. Then no algorithm runs, so
there is no algorithm block; the PPG block is the counted layout as ever, up to 24 samples above
25 Hz; its rate is the first generation's rule, PPG_SR's rate (bits 4-2 of byte 60, 50 to 3200 Hz)
over SMP_AVE's samples (bits 7-5 of byte 59: 1, 2, 4, 8, 16, then 32 for codes 5-7), with one
ceiling. The firmware runs the MAX86176 on its own 32.000 kHz frame clock, and a frame of its setup
takes 133 of those clocks, so where the divider, 32000 × SMP_AVE ÷ PPG_SR, is 133 or less it steps
PPG_SR down a code at a time, SMP_AVE kept, until it fits: 200 Hz at most, and 1.5625 Hz at least
(`data_block::fw_ppg_sample_rate_code` and `fw_ppg_rate_hz`; the sensor hub doc, §4.4). A
stream's blocks, which carry no header, are timed at the rate the configuration predicts, the step
taken; a logged payload's at its header's bytes 21 and 22 divided, as byte 21 holds the PPG_SR the
firmware ran (the storage format doc, §4.4). So 25 Hz is PPG_SR 50 Hz with SMP_AVE 2, 50 Hz with
SMP_AVE 1 is 50 Hz, 400 Hz with SMP_AVE 1 runs at 200 Hz, and 1000 Hz with SMP_AVE 4 runs at 800 / 4,
200 Hz. Outside the mode nothing changes. The PPG needs no
`algo_hub`, so `algorithm_hub_issues` finds no `ppg_without_algorithm_hub`; and bytes 61-64, 66
and 71 (`ppg_led_default_current`, the two `ppg_led_max_current_` settings,
`ppg_agc_target_percent`, `ppg_led_pilot_current` and `ppg_proximity_detection_mode`) set the LEDs
with the meaning they have on the MAX86916: the start or fixed current, the AGC's ceilings, its
target, IR's current off skin, and in byte 71's bits 1-0 a fixed current (0), the AGC with green
and red dark while off skin (1), or the AGC with the MAX86176's own proximity mode, which gives no
frames off skin (2 or 3). A logged payload's header records it
in its byte 29, a copy of GEN_CFG_3, read from v2.02.000 only, as earlier firmware copies a bit 7
set without acting on it: on a Pulse+ from revision 9 from v2.02.000 the payload's fields have
`ppg_fw_control`, 1 where the firmware ran the PPG, and then the LED drive its header's bytes 23-27
hold, `ppg_led_green_ma`, `ppg_led_ir_ma` and `ppg_led_red_ma` (each LED's code × 0.125 mA ×
(range + 1), 0 to 127.5 mA), as it was when the payload was packaged. Like the first generation's
LED bytes, the drive changing as the AGC steps starts no new run. The C ABI is unchanged: the
setting is a setting by its name and the fields are a payload's fields, as any other.

**The data blocks** (`verisense::data_block`): each sensor's data block decoded into samples,
timed back from the block's end and calibrated with the sensor's default calibration, as the Java
driver decodes them: the LIS2DW12, the LSM6DS3, the LSM6DSV's tagged FIFO with its mag, the
battery, the GSR (both front ends, with their open-circuit limits) and the charging voltage, the
MAX86916 and the second-generation Pulse+'s PPG through its algorithm hub, the ambient light and
the skin temperature. The hub's PPG block (sensor ID 4 on an SR68-9 or SR68-10) has two layouts, by
the firmware that wrote it: from v2.02.000 a sample count, then that many samples of the green, IR
and red channels the configuration has on (GEN_CFG_1, or a payload header's byte 17; blue ignored),
3, 6 or 9 bytes each, each value signed (24 bits, its sign in bit 23: -524288 to full scale's
524287); before it, three channels with no count, each value unsigned as the firmware wrote it. It
runs at 25 Hz, or from v2.02.000 at 200 Hz where PPG_SR is 2 or above (`hub_ppg_counted`; the
firmware's storage format doc, §4.4), or where the firmware runs it itself at PPG_SR over SMP_AVE
(the firmware's own PPG, above). The counted, signed layout and the 200 Hz rate are keyed to
firmware v2.02.000, the release that is to carry them: a build that writes them but reports an
older version is read with the older layout. Before v2.02.000 only green is what it is named: the
"IR" is green on photodiode 3 and the "red" IR on photodiode 2, the MAX86176's FIFO tag in its top
bits, and red was not recorded. The values are kept as they were, and the library warns
of it: a file's reader as a problem, HUB_PPG_COLUMNS, once a run, through the C ABI like any other;
a stream's host by `hub_ppg_columns_warning` on the configuration, in Rust only, as the C ABI has
no warning for a stream. A streamed payload (`decode_stream_payload`) is one block, its end time the
ticks with the minutes counted from the stream's first block; a logged payload's blocks, whose end
times its header and footer give, go to `decode_data_block` one by one. What a block holds follows
from `DataConfig`, which `DataConfig::of` takes from the operational configuration and the
production configuration's board and firmware. Each sensor's gap window (the sampling-rate limits
that judge whether a block follows on from the one before) comes with it, and each decoded block
says whether it follows on. Checked against the Java driver, every value and time to the last bit:
228 payloads on 118 configurations, every range and rate code of each sensor, each board and front
end, edge values, and payloads it refuses (`tests/data/java_verisense_data.txt`). Where the driver
departs from the firmware, the tests assert the firmware's result beside the driver's: it reads the
GSR's range from the wrong bits and the battery's word as 12 bits (losing the USB and charger bits),
takes the GSR+'s battery divider as 1.988 for the firmware's 2.0, has no charging voltage, reads a
second-generation PPG block as a MAX86916's and at its rate, ignores the PPG's averaging in its
rate, has no high-performance 12.5 Hz for the LIS2DW12 or 3.33 and 6.66 kHz for the LSM6DS3, pairs
the LSM6DSV's gyro with its accel whatever their rates and spreads its mag from the block's start,
cannot set up the second generation's sensors from the operational configuration, and counts a full
FIFO's samples whatever the block holds.

**The files it logs** (`verisense::data_file`): the binary file a Verisense logs and a host syncs
(a `.zip` of them is the host's to unpack), read as ASM_PC's file parser reads it
(`AsmBinaryFileParse`): each payload's header, its configuration (into a `DataConfig`), its blocks
and its footer, each block's end back-filled from the footer's minutes and the real-world clock's
offset, and each block decoded in order with one `DataState` for the file, on the real-world clock.
Payload designs from v8 (firmware v1.02.073) are read; each header holds its board and firmware,
so a file needs nothing from outside. Beside the samples, it gives what the parser decides about
them: where it starts afresh (a configuration change, a reset, midday or midnight between
payloads), where a sensor's samples stop following on (a lost block, midday or midnight inside a
payload, where the parser splits a block), its warnings of the ambient light's rate field, and what
it cannot read (a file cut short, an erased bank, a payload whose CRC fails, a payload from before
design v8). `recover_rtc` gives the payloads of a boot stored before its clock was set the offset
of its next payload with it set, as ASM_PC's RTC recovery does. Checked against ASM_PC's own parser,
every value and time to the last bit, on 48 synthetic files built from the firmware's storage
format, each sensor and board, several payloads a file, every payload design from v8, each restart,
gaps, midday and midnight inside and between blocks, damaged files, and the clock never set or set
near 1970 (`tests/data/java_verisense_files.txt`). Where the parser departs from the firmware, the tests
assert the firmware's result beside the parser's: it takes the LSM6DSV from firmware v2.00.004
whatever the board (and so throws on a first-generation board on that firmware), takes the
second-generation PPG block, counted or not, for the MAX86916's 17 samples, ignores the charging
voltage's header bit, keeps 12 bits of the footer's battery before the second generation, refuses a
file whose "primary" sensor's rate is off or that records the slow sensors alone, and stops at a
block it has no length or decoder for, where the payload's own length delimits it. The reader also
warns, where the parser does not, of a Pulse+'s hub PPG before firmware v2.02.000 (above). A hub
PPG block from before firmware v2.02.000 holds no count, so it is walked as the 32 samples the hub's staging
holds at most: that firmware wrote whatever one drain of the hub read, and a shorter block cannot be
walked by its length.

**The data through the C ABI (12) and every binding**: a stream handle, made from an operational
configuration handle (a copy, with its board and firmware), decodes each STREAMING message's
payload in turn, carrying the minutes the ticks have wrapped, the battery's charge and each sensor's
last block from one to the next; a refused payload leaves no block and says why. A files handle
reads each file alone, or one device's files together with RTC recovery. Each block decoded is a
block handle: its fields, read as any record of named fields is, and its samples as columns
(`verisense::fields`): the channels once, then every time and every channel's calibrated and raw
values, each in bulk, a buffer at a time, so that a day's file of hundreds of thousands of samples
is not a call per value. A value is NaN where a sample does not hold its channel: an LSM6DSV block
holds its accel's, gyro's and mag's samples one after another, each timed on its own. The few things
beside the samples (each payload's header, footer and times, the restarts, runs and splits, and the
problems, the light-rate warnings among them) are records of named fields too, their kinds text.
Each binding wraps them in its own idiom: `VerisenseDataStream`, `VerisenseDataBlock` and
`VerisenseDataFile` in Java (and Android), Python, TypeScript and Swift, each channel's values the
language's own array. Two more vector files hold every binding to the core's decoding
(`data_blocks`, `data_files`): each sensor, front end and board, each refusal, a stream's state
carried across its payloads, each restart, run start, split and problem, and RTC recovery.

**The factory test report** (`verisense::factory_test_report`; C ABI 20, in every binding,
read into the Shimmer report's `FactoryTestReport`, the same records of named fields and
failed tests, by its own parse): the text a
Verisense prints for its hardware test report (test mode 0xFE) read line by line, the firmware the
reference (`Test/hal_factoryTest.c` and `.h`, `Test/shimmer_test.c`, and
docs/VERISENSE_FACTORY_TEST_REPORT.md). Each test gives its number, which of the firmware's 22
tests it is, its verdict (pass, fail, warning, not applicable, a line that reports without judging,
or none where the report was cut mid-line), its values (each reading and its limits, the LF
crystal's error and drift, the light sensor's lux, colour temperature and flicker, a chip's failure
reason and temperature, the flash's geometry and the NAND health test's counters, the bootloader)
and its text; an LED test is one result, its walk then its verdict. Beside them: the MCU's IDs, last
reset and boot count; the production configuration the Shimmer model test prints, never its
passkey; and the Overall Result line's verdict and `testResult` mask (read as the Shimmer's report
reads it), each failed bit named. A test is known by its words, so that reports from firmware
before v2.00.012, which numbered the tests from the USB test on one lower, read the same; the mask
is read through the numbers the report printed. Lines the firmware's 128-byte line buffer ran
together are split, the degree sign is read however the host decoded it, and nothing is refused:
a line the reader does not know is kept as it came. `max86xxx_present` gives, from the board,
whether a NACK to the MAX86xxx LED test is the PPG's fault or a board without one, as the firmware
decides it. Checked against reports the firmware printed (the docs' SR68-9-0 and SR61-5-0 reports
and a capture), reports built from its source, and malformed ones.

**The session** (DEV-1381; `verisense::session`; C ABI 20, in every binding, as
`VerisenseSession` and `VerisenseConnectRetry`): a Verisense
on one link, as `LogAndStreamProtocol` is a Shimmer3: calls in with the time, writes and events out.
- **The bootstrap:** the production configuration read, then the operational one. An operational
  configuration that is not valid is taken for an erased one only when the production configuration
  is erased too (a unit never provisioned). `ConnectRetry` retries a connection after a timeout, a
  lost link or an unexpected reply, twice, and never once the host has disconnected mid-attempt.
- **Streaming:** the start waits for its ACK. The stop is written with response and is READY at
  once, its ACK not waited for, since at a high rate it is lost or buried in the stream's tail.
- **The operational configuration's write:** the firmware's comms interlock and the Bluetooth-off
  guard (DEV-1096) applied to the bytes written, with the version the device reported. The version
  is read first when none is known and the write would turn Bluetooth off, and kept on if it cannot
  be read. `operational_config` has the interlock and the guard as functions of the bytes too.
- **The logged data's transfer** (`sync`):
  - each data response's CRC checked, and the response handed over whole and acknowledged, or
    refused;
  - a repeat after a lost ACK acknowledged but not handed over twice;
  - nothing for 5 s asks again;
  - five refusals in a row end it.
- **The factory test report run** (`run_factory_test_report`, with `verisense::factory_test_run`;
  C ABI 23, in every binding): from READY, test mode 0xFE written with the board's
  hardware version and the suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED states), the
  firmware the reference (`asm_payload_parse.c`'s CMD_AR_TEST_MODE, `Test/shimmer_test.c`,
  `Test/hal_factoryTest.c`, and VERISENSE_COMMUNICATION_PROTOCOL.md 7.9).
  - The device ACKs it, waited for 3 s, then prints the report as plain text with no framing:
    every byte after the ACK is the report's, however the link cuts it, the ACK's own bytes
    included, until the end of its `TEST END` line. What follows that line is messages again.
  - The text is given as it comes, then whole with how the run ended, then one result, in
    `Output::operations`; the state stays READY, and nothing else runs beside it. Each byte is a
    character (the firmware prints its degree sign as 0xB0 alone), without the control bytes
    that are not TAB, CR or LF. `factory_test_report` reads it.
  - It is given up when the link has been quiet for the quiet period (120 s unless the host gives
    another, at least 1 s), counted from the last bytes received and never from the start: a
    long report that keeps printing is not cut off. The device is then told to stop (test mode
    0x00, TEST_EXIT, which the firmware acts on as it is received and does not answer), what it
    still sends (over USB, its closing lines) is swallowed until its `TEST END` line or 3 s of
    quiet, and only then is the result given, incomplete, with the report as far as it came.
  - A NACK ends it refused, nothing to stop: the firmware runs no test while a sensor is recording
    or streaming. A start never ACKed is stopped all the same, the ACK perhaps what was lost.
    A link lost ends it with what came, and no stop: the firmware ends the report itself.
  - The hardware version given is the device's own, as its production configuration reports it:
    the firmware takes it from the write, for the report and after it. A suite the firmware has
    none of is not sent.

  `tests/verisense_factory_test_run.rs` drives it against the firmware's replies and reports cut
  at every byte, and writes three session traces (`verisense_session_factory_test_report*`) every
  binding replays. Through the C ABI, `verisense_session_run_factory_test_report` and three events,
  the text as it comes, the report whole with its outcome, and the result. Not yet run on a device.
- **The queries** (`query`, a `Query`; the library only, not yet in the C ABI): a request the
  device answers at once, from READY, its reply waited for 3 s, the firmware the reference
  (asm_payload_parse.c, VERISENSE_COMMUNICATION_PROTOCOL.md 7.2, 7.3 and 7.10).
  - STATUS, the battery as measured once a connection, and STATUS2, measured afresh;
  - the clock read, and set (ACKed; a time before 1970 not sent);
  - the BLE link's parameters read, and its optimisation asked for (answered with the link as it
    still is and what was asked), from firmware v1.04.023, not sent before it or with no firmware
    known.

  A NACK of the query's property refuses it. Its end is one `QueryResult` in `Output::queries`,
  apart from the operations, so the C ABI's matches are unchanged: complete when the reply reads as
  what was asked (`payloads`' `StatusPayload`, `TimePayload` or `BleLinkParameters`), with the
  reply's payload. `tests/verisense_session_queries.rs` drives them against the firmware's replies
  and writes five traces into `conformance/library-traces/`, which no binding replays until the C
  ABI carries the calls. One of them, `verisense_session_host_view`, is what a host does on
  connecting, for the recorded sensor to answer.

`tests/verisense_session.rs` drives it against a Verisense scripted after the firmware's handlers,
and writes the session traces every binding replays. Run on a Verisense IMU (hardware 61.5, firmware
2.1.1) through the TypeScript binding over Web Bluetooth on 2026-11-24: connected, streamed 10 s,
stopped and read its calibration
(`bindings/test-runs/2026-11-24-windows11-laptop-hil-verisense-typescript.md`); not yet through the
other bindings.

**The session's operations** (C ABI 23, in every binding): three
operations a host asks for from READY, each ending with one result in `Output::operations`, the
state left as it was.
- **The calibration blob over the link** (`read_calibration`, `write_calibration`; the read from
  firmware v2.00.004, the write from v2.00.006; docs/VERISENSE_CALIBRATION.md §7 the reference). The
  read is READ of CMD_AR_CFG_CALIB (`1D 00 00`), answered by one response holding the whole blob,
  joined from however many notifications carry it and waited for 8 s; it gives the blob's bytes and
  the `CalibrationBlob` they read as. The write sends the blob in chunks of 128 bytes, each WRITE of
  CMD_AR_CFG_CALIB with the chunk's offset (u16, LSB first) before it, the next only once the device
  has ACKed the one before, each waited for 3 s. A NACK or a chunk unanswered ends it, the result
  saying the device holds a part-written blob until it is written again or restarts. Refused unsent:
  a write unless the device reports v2.00.006 or later, the first firmware that supports it
  (firmware not known is refused too); a blob that
  does not read as one; one in a format other than version 2, which the firmware ACKs but drops for
  its defaults at its next start; and one over the firmware's 1280 bytes.
- **The MAX86xxx PPG LED test** (`max86xxx_led_test`): debug mode 0x0E with 1 to light the PPG's
  LEDs or 0 to turn them off, passed on its ACK. The firmware NACKs it alike when the MAX86xxx does
  not answer, on a board without one, and when it does not know the test, so the board decides
  what a NACK is (`ppg_led_test`, with the firmware's rule for a MAX86xxx): `ppg-comms` (a PPG bus
  fault; the LEDs are not known to be dead) on a board with one, `not-supported` on one without,
  `unknown` (inconclusive) on a board not known; `no-response` after 3 s; `unknown` for the link
  lost.
- **The debug commands** (`debug_command`, a `DebugCommand`; each also a request builder in
  `message`), FW_DEBUG writes of a mode and its arguments, waited for 3 s:
  - ACKed: a status LED lit by index (0x0D; 0xFF all off), the power profiler (0x11; run once the
    link closes), the system reset (0x13; ACKed at once, the reset made when the link next closes),
    the ICs' power-consumption test with its loops and stage interval (0x14), and every BLE bond
    deleted (0x15; refused while a DFU request is pending).
  - Answered: the payload CRC check (0x0F), whose reply gives the bank indexes that fail, at most
    4 (the firmware's limit, so a full list may leave some out); and the test lookup table
    (0x0C), which erases the logged data, and is run only by firmware built with the table.
  - Refused by the firmware, the requests there for completeness: the flash lookup table's erase
    (0x02) and the flash erases 0x04 to 0x06. `write_erase_logged_data` is the erase it runs.
  - A NACK says why the firmware refuses each. The data transfer loop (0x0B) is a request builder
    only, with no measurement.

Through the C ABI: `verisense_session_read_calibration`, `_write_calibration`,
`_max86xxx_led_test` and `_debug_command` (the command by the firmware's debug mode,
`SHIMMER_VERISENSE_DEBUG_*`), their events in the session's queue after its own (the blob read, the
LED test's failure, a debug command's reply, the failing banks, and one result per operation).
`tests/verisense_session_operations.rs` drives them against a Verisense scripted after the
firmware's handlers, and writes their traces (`verisense_session_calibration_*`,
`verisense_session_ppg_led_test*`, `verisense_session_debug_commands`,
`verisense_session_operations_link_lost`), which every binding replays. The calibration read has run
on a unit (the Verisense IMU above, 2026-11-24); the PPG LED test, the debug commands and a
calibration write not yet.

**The firmware update** (`verisense::dfu`; C ABI 20, in every binding, as `VerisenseDfu`,
its secure attempt and its buttonless entry, and `VerisenseDfuAttempts`): Nordic's Secure DFU as the
Verisense bootloader answers it, over USB (bootloader v3) and over BLE (v2 and v3). The library
sends application-only packages and nothing else. An init packet whose type is not APPLICATION, or
that carries a SoftDevice or a bootloader, is refused before anything is sent: fielded units pin
their bootloader at 0xF8000, and one linked for the other track's address is copied there all the
same, bricking the unit (verisense-firmware, `docs/VERISENSE_DFU_AND_PROGRAMMING.md`). The combined
package, for migrating units still on S140 6.0.0, stays with the tools made for it. Each attempt asks
the bootloader what it holds first:
- the init packet is sent only if the bootloader does not hold it already;
- the image resumes at the object the bootloader had reached;
- each object's CRC is checked before the object is executed, and the object is sent again if it
  fails.

A lost link, a stall or a write that fails twice ends the attempt, worth another; the bootloader's
refusal ends it, named. Also there:
- `message::write_dfu_mode()`, and what its NACK over USB means;
- the buttonless entry into the bootloader over BLE;
- the bootloaders' names and USB port;
- the attempts a host makes.

The tests run every transfer against a bootloader played in Rust (`tests/verisense_dfu.rs`), and
write the DFU traces every binding replays. The DFU-mode request is `WRITE_DFU_MODE` among the
requests, and `verisense_usb_dfu_refused` reads its NACK over USB. Not yet run on a device.

**The calibration blob** (`verisense::calibration`; C ABI 20, in every binding, as
`VerisenseCalibration`, which the stream and the files' reader take; C# has the blob but no stream
or files yet): the per-device
calibration a Verisense holds from firmware v2.00.004 and gives a host over CMD_AR_CFG_CALIB, read
and written byte for byte, the firmware the reference (docs/VERISENSE_CALIBRATION.md,
`asm_calibration.c` and `.h`); the Java driver has no such blob. Its header gives the format's
version, the board and the firmware; each block is a calibration sensor at one range (the LSM6DSV's
accel and gyro, the LIS2DW12, the LSM6DS3's accel and gyro, the LIS2MDL), with its quality, when it
was calibrated (0 for a seeded default) and, for an inertial sensor, its bias, sensitivity and
alignment in float32. Beside it: its CRC-16/CCITT, which each payload the device logs carries as its
calibration's version; the blob the firmware seeds for each generation, byte for byte; which
calibration sensors a board has; and whether a firmware has the blob. `DataState::set_calibration`
has the data blocks decoded with a device's blob: each inertial sensor's samples with its block for
the range it is at, as `alignment · K⁻¹ · (raw − bias)`, and with its default where the blob has no
such block; `data_file::read_data_file_calibrated` reads a file so. Without a blob, decoding is as
before, so the vectors are unchanged. Checked against
the doc's layout, its seed (each value, and the whole by its CRC), its math, and decoding with the
seed against the defaults.

**A host's utilities** (`verisense::identity` and `verisense::file_names`, with
`payloads::charger_status_text` and `FirmwareVersion`'s text; C ABI 23, in every binding, as
`VerisenseUtilities`): the pairing PIN from a device's ID, as the firmware derives its clinical trials passkey (each
of three digits modulo 10, so A to F give 0 to 5), and `ProductionConfig::clinical_trial_passkey`
for a 12-digit ID; the fixed passkey of passkey ID `01`; the advertised name
`<prefix>-<passkey ID>-<ID>` split into its parts, the prefix keeping its dashes, and built back
from them; the MAC ID at the end of a name, and the four-digit tag a host puts in a device's file
names. The names of what a host writes: a synced binary file (`yyMMdd_HHmmss_00000.bin`, by its
first payload's index), a calibration blob (`yyMMdd_HHmmss_XXXX.calib`, by its CRC), a parsed CSV
file (`yyMMdd_HHmmss_<source>_00000.csv`), the trial, participant and sensor folders and the
`BinaryFiles`, `CalibrationParameters` and `SensorCalibration` folders under a sensor's, and a
duplicate's ` (n)` suffix. The charger's status as text for its chip, and a firmware version as
`major.minor.internal`. `tests/verisense_utilities.rs` holds them, and its cases are the
`utilities` vectors every binding replays. Through the C ABI each that gives text keeps it on a
messages handle, with the library's refusal in `verisense_refusal`.

Not yet: through the session, the other reads (status, time, pending events), and a host's own
stop of a report under way; the debug commands' request builders, the PPG LED test's and the
calibration blob's requests, and the operational configuration's interlock and guard as functions
of the bytes, through the C ABI (the session sends them); the algorithm hub's
blocks, the MAX86150, payload designs before v8, a file's header configuration as settings, and a
logged file decoded with the calibration its payloads' tag names.

## Build and test

The toolchain is pinned in `rust-toolchain.toml`; rustup installs it on first use. On Windows,
build from a Visual Studio developer environment if linking fails with LNK1104; without Visual
Studio's C++ tools, the GNU host builds it too (`cargo +<that channel>-x86_64-pc-windows-gnu`, with a
MinGW-w64 gcc on PATH). The Java and Android builds run on Gradle 9.9, which needs JDK 17 or later
to run; the Java binding still compiles to Java 8 bytecode.

```
cargo test --release                         # the core, the traces, the C ABI
cargo build --release                        # the shared library, in target/release

cd bindings/java && ./gradlew test checkJar  # the Java binding, against that library
./gradlew captureTest                        # Java Shimmer Capture's tests; ./gradlew runCapture starts it

cd bindings/csharp && dotnet test -c Release  # the C# binding and its Capture app, against that library
cd bindings/python && python -m pytest       # the Python binding and its Capture app, against that library

rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
node conformance/run_traces.mjs
cd bindings/typescript && npm ci && npm test   # the TypeScript binding, against that module
cd bindings/typescript/react-native && npm run build:core android && npm test   # see its README

cd bindings/android && ./gradlew assembleRelease   # the AAR; see bindings/android/README.md
./gradlew connectedDebugAndroidTest                 # the traces, on an emulator or device

bindings/swift/build-xcframework.sh          # the core for iOS, the Simulator and macOS (Xcode)
cd bindings/swift && swift test               # the Swift binding, against that XCFramework
```

When the core's behaviour changes on purpose, regenerate the traces with
`SHIMMER_UPDATE_TRACES=1 cargo test --release` and review the difference.

### Where a binding finds the library

The Java, C# and Python bindings load the shared library by its full path, never by name: a
library loaded by name is looked for by the system, in the working folder and along PATH, where
another file of that name could be put. Each looks, in order:

| Binding | Where it looks |
|---|---|
| Java | `SHIMMER_HOST_CORE_LIBRARY` (the file, or its folder); each folder in `jna.library.path`; the copy in its jar, in JNA's folder for the platform (e.g. `win32-x86-64/`), unpacked by JNA; and, only when its classes are a checkout's build output (an IDE), that checkout's `target/release`. On Android, the AAR's own copy, which Android's linker finds in the app's library folder |
| C# | `SHIMMER_HOST_CORE_LIBRARY`; the application's native folders (beside it, and a package's `runtimes/<rid>/native/`); and, in a checkout, `target/release` (`bindings/csharp/README.md`) |
| Python | `SHIMMER_HOST_CORE_LIBRARY`; the package's `lib/`; and, only when it runs from a checkout's `bindings/python/src`, that checkout's `target/release` (`bindings/python/README.md`) |

The Swift package links the core statically; Dart's build hook bundles the library it built by its
path; TypeScript and React Native are given the WebAssembly module, or carry the core in the app.

## Next

1. The USB connection in the Swift app (serial ports on macOS) and the Android app (a USB serial
   driver), as the TypeScript, Python and Java apps have it (`bindings/CAPTURE.md`).
2. Android over a real device: the AAR behind ShimmerAndroidAPI's Bluetooth transport, beside its
   ShimmerBluetooth driver, as the desktop capture example does.
3. More of each binding on the same ABI: React Native, through the TypeScript binding, whose native
   core, BLE link and Shimmer Capture are in (`bindings/typescript/react-native`), with S2 on a phone
   to come (`bindings/typescript/REACT_NATIVE.md`); for Swift, the BLE link on an iPhone; every
   binding's link and session to `bindings/HOST.md`; and publishing the packages (the jar, the
   wheels, the AAR, the npm package, the XCFramework, the NuGet package).
4. Verisense (DEV-1381): a BLE link for a Verisense in each binding, as `bindings/HOST.md` has one
   for LogAndStream, driving `VerisenseSession` and `VerisenseDfu`; a file decoded with the blob
   its payloads' CRC names; and C#'s Verisense messages, configuration, data and files classes,
   and its replay of the vectors besides `utilities`.
5. Swift: compiled and run on a Mac to C ABI 21 (2026-11-11, `bindings/TESTED.md`). C ABI 22 to 39
   are written on Windows, and still to be compiled and run.
6. Dart: done to C ABI 21 (2026-11-11), with `lib/src/native.dart` regenerated by
   `tool/ffigen.dart` and every trace and Verisense vector file replayed; C ABI 22 to 39 written
   on Windows, `native.dart` by hand as `tool/ffigen.dart` would write it. At C ABI 35 its tests
   ran on Windows (`bindings/TESTED.md`); C ABI 36's to 39's have not run, and none yet on a Mac.
   Still to come: a USB link and a dock session for Dart.
7. The Capture apps: a session's files read as one, and the factory test's report shown test by
   test, through `SdSession` and `FactoryTestReport`.
8. The event channel (DEV-971): in the library, the C ABI (22, and the button mode in two parts in
   23), its traces, every binding and the Capture apps, and run on a Shimmer3R on LogAndStream
   v1.01.026 (2026-11-13: markers live, button presses recorded). Still to come: the TTL input's
   records on a unit.
9. Audio recording (DEV-99): in the library, the C ABI (22), its traces, every binding and the
   Capture apps; on Shimmer3Rs on v1.01.026 its probe answered and its status was read
   (2026-11-13). Still to come: a recording on a unit.
10. Reconnecting (DEV-1484): an optional reconnect in the Java, Python, C#, Swift and Dart sessions,
    as TypeScript's `ReconnectingSession` has it, and the setting in each Capture app.

## Licence

The 3-clause BSD licence (`BSD-3-Clause`), as the Shimmer Android API has it: see `LICENSE`. Every
package here declares it (Cargo, npm, PyPI, NuGet, CocoaPods). The dependencies a binding ships
with keep their own licences.
