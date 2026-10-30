# Test data: recordings and the Java driver's output

The Java driver in [Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API)
is the reference. Everything here was recorded from real devices or produced by that driver, and
the tests require this core to reproduce the driver's results exactly, to the last bit.

| File | What it is | Produced by |
|---|---|---|
| `shimmer3r_2f31_handshake_stream10s.bytes.log` | Every BLE write and notification of a session with a Shimmer3R (LogAndStream v1.01.016): handshake, then 10 s of streaming at 51.2 Hz | Recorded from Shimmer3R-2F31 |
| `shimmer3_3e36_handshake_stream10s.bytes.log` | The same for a Shimmer3 (RN4678, LogAndStream v1.01.003), whose stream has gaps | Recorded from Shimmer3-3E36 |
| `java_shimmer3r_session.csv`, `java_shimmer3_session.csv` | Every channel, raw and calibrated, of every sample the Java driver's decoder produces when each recording is replayed | `API_00030_PythonReferenceTest` (there `java_reference.csv` and `java_reference_shimmer3.csv`) |
| `sd/shimmer3_gsr_ppg.bin` | An SD data file (`000`) from a Shimmer3 with a GSR+ board (SR48-4-2), LogAndStream v1.01.004, 51.2 Hz: wide-range accel, GSR and PPG; 88 s | Logged by the device Consensys names `Shimmer_3E36` |
| `sd/shimmer3r_bmp390_gsr.bin` | The same from a Shimmer3R with a GSR+ board (SR48-8-1), LogAndStream v1.01.014: LIS2DW12 accel, GSR, PPG and BMP390 pressure; 57 s | Logged by `Shimmer_86F8` |
| `sd/shimmer3r_exg_24bit.bin` | The same from a Shimmer3R with an ExG board (SR47-8-1), LogAndStream v1.01.015: LIS2DW12 accel and 24-bit ExG; 50 s | Logged by `Shimmer_9A3F` |
| `sd/*.consensys.csv` | For the three files above: each as Consensys imports and exports it, the calibrated channels, tab-separated, every value at full double precision | Consensys, from Shimmer's own `ShimmerSDLog` |
| `sd/shimmer3r_imu_gsr_bmp390_13min.bin` | An SD data file (`000`) from a Shimmer3R with a GSR+ board (SR48-8-1), LogAndStream v1.01.018, 51.2 Hz, 761 s: low-noise accel at ±16 g, wide-range accel at ±8 g, gyro at range 5, mag, BMP390, PPG and auto-range GSR. One timestamp wrap (record 17467), no samples missing, the gyro's on-the-fly calibration on | Logged by `Shimmer_2F31` on 2026-10-08 |
| `sd/shimmer3r_imu_gsr_bmp390_13min.consensys.csv` | What ConsensysPRO v2.2.11 stored when it imported that file, raw and calibrated: a sample of 1,702 of its 38,954 rows (the first 300, every 32nd, 50 either side of the wrap, the last 100), every value exact | `tools/consensys_db_reference.py`, from the Consensys database |
| `sd/shimmer3r_imu_gsr_bmp390_13min.consensys.fnv` | An FNV-1a 64 hash of every 64 rows of the same, so that the tests check every value of every row | The same |
| `sd/shimmer3_imu_gsr_bmp280_15min.bin` | An SD data file (`000`) from a Shimmer3 with a GSR+ board (SR48-4-2), LogAndStream v1.01.005, 102.4 Hz, 917 s, its clock never set (no real-time channel): low-noise accel, wide-range accel at ±16 g, gyro at ±2000 dps, mag, battery, BMP280, PPG and auto-range GSR, the gyro's on-the-fly calibration on. One timestamp wrap (record 47971), and four gaps where the firmware dropped samples (6, 12, 12 and 8 before records 1, 13991, 63134 and 83475) | Logged by `Shimmer_3E36` on 2026-10-08 |
| `sd/shimmer3_imu_gsr_bmp280_15min.consensys.csv`, `.consensys.fnv` | As for the Shimmer3R recording: 2,068 of its 93,994 rows (every 62nd, and the rows around the wrap and the gaps), and every 64 rows' hash | `tools/consensys_db_reference.py`, from the Consensys database |
| `java_shimmer3r_calibration_dump.txt` | A crafted Shimmer3R calibration dump (real offsets, uneven sensitivities, off-diagonal alignment, a duplicate, an all-0xFF and an unknown record) and the decoder's output for synthetic packets | `API_00030_PythonReferenceTest` (there `java_calibration_reference.txt`) |
| `java_shimmer3_*.txt` | Four Shimmer3 cases the recordings never exercise: each sensor generation at its defaults and with a calibration dump, with temperature and pressure in the packet | `API_00031_Shimmer3DecodeReferenceTest` |
| `config_write_devices.txt` | The configurations the configuration-write references start from: each recording's own configuration bytes (InfoMem), and variants of it: every inertial sensor and pressure enabled, none enabled, the Shimmer3's on an older-sensor board (SR31-4-0) and an ExG board (SR47-4-0), the Shimmer3R's on a board with the high-g accel and second mag (SR48-8-0) | `tools/config_bytes_from_recording.py`, from the recordings |
| `java_config_sampling_rate.txt` | For each of those and 36 sampling rates (1-4000 Hz), the rate the Java driver sets and the configuration bytes (0-133) it writes (DEV-1256) | `tools/java-reference/ConfigWriteReference.java`, against Shimmer-Java-Android-API `master` at `667c93c8` |
| `config_settings_devices.txt` | The configurations the settings and sensor references start from besides `config_write_devices.txt`: those on other expansion boards (SR48 GSR+, SR47 ExG, SR49 bridge amplifier, SR38 Proto3 Deluxe, SR36 Proto3 Mini, a Shimmer3R's SR48-8-2 with a BMP581), with sensors turned on first, each normalised by the driver before the change | Edited from the recordings' configurations |
| `java_config_settings.txt` | Every named setting at every value its options hold, and the SD logging, trial and Bluetooth settings at their options or a spread of values, with every byte the Java driver writes otherwise; and each setting's options on each configuration | `tools/java-reference/ConfigSettingsReference.java`, against `ee43fbd9` |
| `java_config_sensors.txt` | Each sensor the board has turned on and off (`setSensorEnabledState`), with every byte the Java driver writes otherwise | The same |
| `config_sensor_states_devices.txt`, `java_config_sensor_states.txt` | Configurations as a host might hold them, some breaking the rules (PPG on both inputs, GSR with the power off or on an ExG board, both bridge-amplifier probes, the power on with nothing needing it), and what the Java driver makes of each as it stands: each sensor on or off, whether the board has it, the sensors it conflicts with, the expansion power it would write | The same (`states`) |
| `config_write_exg_devices.txt` | The ExG configurations the ExG reference starts from besides `config_write_devices.txt`'s ExG board: the Shimmer3R's on an SR47-8-1, the Shimmer3's on an SR47-3-0 (chip clocks not joined) and an SR37-2-0 (no respiration), and each with an ExG sensor on in 16 or 24 bit, registers no setting reaches, and respiration at 64 kHz | `tools/java-reference/ExgConfigReference.java` (`devices`), against `ee43fbd9` |
| `java_config_exg.txt` | For each of those: every ExG setting's options and value, every setting at every value, and each ExG sensor turned on at 16 sampling rates and turned off, with the bytes (0-29) the Java driver writes | `tools/java-reference/ExgConfigReference.java` (`reference`), against `ee43fbd9` |
| `calib_write_devices.txt` | The configurations the calibration reference starts from besides `config_write_devices.txt`: recorded configurations with other ranges in use, so that each calibration block holds another range's calibration | Edited from the recordings' configurations |
| `java_sd_logging.txt` | SD logging started and stopped on each recording's hardware and firmware: what `startSDLogging` and `stopSDLogging` queue, and the device's logging state as the driver takes it after each ACK (`processAckFromSetCommand`), after no reply (`checkForAckOrRespTask`) and after a status (`parseStatusByte`); and whether the handshake's status sets the clock (`processInstreamResponse`); 54 cases | `tools/java-reference/SdLoggingReference.java`, against `ee43fbd9` |
| `java_sensor_decode.txt` | The channels decoded last (DEV-1339): a Shimmer3R's high-g accel and second mag at each of its ranges (configuration blocks, a calibration dump, the inquiry's range, defaults, a board without them), the BMP581 (by the SR number and named in-band), a Shimmer3's BMP180 at each oversampling (datasheet coefficients, its defaults, a reply its board refuses) and the bridge amplifier on both platforms, streamed (20 cases); and SD data files with each pressure sensor ID a header can hold (18 cases). Every column buildMsg adds and every value of 570 packets: real-looking readings, full scale, negative, zero, then pseudo-random | `tools/java-reference/SensorDecodeReference.java`, against `ee43fbd9`: streamed, the model built as connecting builds it and each packet through `buildMsg`; SD, the model configured from the header as Consensys's `ShimmerSDLog.processSDLogHeader` does (that class is not the driver's, so the exporter repeats its steps) and each record through `buildMsg` |
| `java_calibration_writes.txt` | For each device, a crafted calibration dump in; the dump and the configuration's calibration blocks (34-174) the Java driver generates from it; the same after each sensor and range's calibration is set (132) or its offset alone (67); and the real-time clock's conversions (milliseconds to ticks, and an RWC reply's ticks to milliseconds) | `tools/java-reference/CalibWriteReference.java`, against `ee43fbd9` |
| `java_verisense_messages.txt` | The Verisense BLE messages and payloads (DEV-1381): the header's commands and properties; messages built to send, and the bytes each of 21 request calls writes; the CRC-16/CCITT (52 inputs) and a data response's CRC check (31); its payload index; notifications joined into messages by the driver's own listener (28 scenarios, 130 notifications: split, short, past their length, two seconds apart, an unknown header); the clock written (82 times); and every field the driver takes from 449 status, 48 production configuration (and 5 generated), 27 time, 11 pending-event, 26 record-buffer, 39 RWC schedule, 11 event-log, 14 lookup-table and 6 CRC-error payloads, or the exception it throws: the driver's own test's, other hosts' tests', each firmware's length, and pseudo-random. Where the driver throws, misreads or jams, or has no such behaviour, the library follows the Verisense firmware instead, or where the firmware leaves the choice to the host makes its own (each stated in its doc comment), and the tests assert that departure beside the Java value kept here | `tools/java-reference/VerisenseMessageReference.java`, against `ee43fbd9`: `VerisenseMessage`, `CRC16CCITT` and the payload classes called directly, the requests through `VerisenseProtocolByteCommunication` on a fake link that answers them, and notifications through its listener with the time between them simulated |
| `verisense_event_log_message.txt`, `verisense_memory_lookup_table_message.txt` | A recorded event-log read (8000 bytes) and flash lookup table read (50692 bytes), each the whole message, header and length included, as hex | The Java driver's test resources `EventLogPayload_01.txt` and `MemoryLookupTablePayload_01.txt` (`API_00003_VerisenseProtocolByteCommunicationTest`) |
| `verisense_operational_config_devices.txt` | The Verisense operational configurations the settings reference starts from (DEV-1381): the payload of the Java test's `OpConfigPayload_01.txt`, the driver's defaults (`DEFAULT_OP_CONFIG_BYTES_FW_1_02_70`), and crafted ones with fields past their options, codes the driver corrects or fails on, every enable bit, and an 86-byte second-generation configuration; and the boards and firmware that read them (the IMU, GSR+, PPG, dev board and Pulse+ at their revisions, firmware v1.02.070 to v2.00.004), with the sensors each turns on first | Crafted from the driver's defaults and the Java test's resource |
| `java_verisense_settings.txt` | For each of those: the sensors in the driver's map and whether it keeps each on; every setting and sensor as `configBytesParse` reads the configuration as it stands and as the driver regenerates it; and from the regenerated bytes, every setting at each value its options hold or a spread of values (4,045), and each sensor turned on and off (356), with the bytes the driver writes and the value it reads back; and each firmware's configuration size and each option enum's labels | `tools/java-reference/VerisenseSettingsReference.java`, against `ee43fbd9` |

The configuration-write references come from the driver itself: `ConfigWriteReference` builds a
`ShimmerPC`'s model as connecting would (versions, expansion board, `configBytesParse`), makes the
change through the driver's own API, and prints `configBytesGenerate(true)`, the bytes
`writeConfigBytes` sends. To regenerate them, build `ShimmerDriverPC` (`./gradlew jar`), compile
and run that class on its runtime classpath, and keep the `REF` lines. The driver regenerates the
whole image when it writes, where this core edits a change into the bytes the device holds, so
`tests/config_write.rs` checks each change on the fields it owns.

The `java_*` files above them were taken from branch `DEV-1134_shimmer3r_protocol_state_machine` at commit
`a109401b`. The Java tests that wrote them replayed each recording through the Java state machine
written for DEV-1134 on a simulated clock, which made even the PC-timestamp channels repeatable,
and decoded every packet with the driver's own `buildMsg`. They were removed with that state
machine, and are still at that commit. New references, for channels these files do not cover,
need an exporter that replays a recording through the driver (`ShimmerBluetooth`) itself.

The recordings are text: one line per write (TX) or notification (RX), with its time.

The SD recordings and their exports were made by Shimmer and first committed to Shimmer's
pyshimmer branch `DEV-1035_shimmer3r-sd-reader` (commits `59dff2d` and `1fdf592`, 2026-09-18),
where the exports were gzipped. They are Shimmer's own files; nothing else from pyshimmer is
used here.

The exports predate DEV-1070 (2026-09-26), which changed how the driver decodes a GSR code below
the amplifier's 0.5 V reference: an open circuit, now decoded as range 3 at its limit on every
range, where ranges 0-2 used to give a negative resistance floored to 8 kOhm (125 uS). Six samples
are affected, four in `shimmer3_gsr_ppg` and two in `shimmer3r_bmp390_gsr`; the tests
check those against the rule as it is now, and every other value against the exports.

The three exports also predate DEV-1095 (2026-09-29). The header's initial timestamp is when the
file was created, not when its first record was sampled, and the driver now places each file on
its first record's own counter time; the exports pinned the first record to the header time. Their
real-time clock is therefore the first record's lead earlier (-297, 1,733 and 1,679 ticks), which
the tests allow for exactly.

The two long recordings are checked against the database Consensys imports a file into
(`Shimmer_Workspace/Database/<trial>/<trial>.db`) rather than an export: it holds the raw values as
well as the calibrated ones, every one as the Java decoder produced it. The whole table is 21 MB as
text, so `tools/consensys_db_reference.py` writes a sample of its rows and a hash of every block of
rows; it takes the rows of one import, by its backup folder, since each import appends to the
database.
