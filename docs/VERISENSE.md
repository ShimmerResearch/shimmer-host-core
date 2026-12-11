# Verisense

A Verisense does not speak LogAndStream. It has its own protocol of request and response messages
over BLE, a 92-byte operational configuration, data in payloads of sensor blocks, and a Nordic
Secure DFU bootloader. The library implements all of it in `src/verisense/`, for the SR61, SR62,
SR63, SR64 and SR68 boards, and every binding carries it through the C ABI. Whether a binding has
a Verisense link yet, and when its Verisense support is released, is in
[bindings/HOST.md](../bindings/HOST.md#a-verisense-c-abi-20) and [RELEASING.md](RELEASING.md).

The firmware's documents are in verisense-firmware's `docs/` (a private repository):
[communication protocol](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_COMMUNICATION_PROTOCOL.md),
[operational configuration](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_OPERATIONAL_CONFIGURATION.md),
[production configuration](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_PRODUCTION_CONFIGURATION.md),
[sensor data storage format](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_SENSOR_DATA_STORAGE_FORMAT.md),
[calibration](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_CALIBRATION.md),
[sensor hub algorithms](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_SENSOR_HUB_ALGORITHMS.md),
[factory test report](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_FACTORY_TEST_REPORT.md) and
[DFU and programming](https://github.com/ShimmerResearch/verisense-firmware/blob/main/docs/VERISENSE_DFU_AND_PROGRAMMING.md).

## Messages, payloads and the configuration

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

## The reference

The Java driver's `com.shimmerresearch.verisense` is the reference wherever it is right, and the
tests check it against the driver's output. Where it is wrong or has no such behaviour, the
reference is the Verisense firmware: the driver cannot read a status from firmware v1.02.102 on,
writes the GSR range into the ADC oversampling's bits, reads the recording times from three bytes
of four, and has no second-generation configuration. There the tests assert the firmware's result
beside the driver's. Where the firmware leaves a choice to the host (an out-of-range value, a
setting's label, what turning a sensor on writes besides its bit), the library makes one choice
for every host, and each item's doc says which.

## The algorithm hub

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

## The LSM6DSV's operating modes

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

## The firmware's own PPG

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

## The data blocks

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

## The files it logs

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

## The data through the C ABI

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

## The factory test report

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

## The session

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

## The session's operations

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

## The firmware update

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

## The calibration blob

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

## A host's utilities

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

## Not yet

Not yet: through the session, the other reads (status, time, pending events), and a host's own
stop of a report under way; the debug commands' request builders, the PPG LED test's and the
calibration blob's requests, and the operational configuration's interlock and guard as functions
of the bytes, through the C ABI (the session sends them); the algorithm hub's
blocks, the MAX86150, payload designs before v8, a file's header configuration as settings, and a
logged file decoded with the calibration its payloads' tag names.
