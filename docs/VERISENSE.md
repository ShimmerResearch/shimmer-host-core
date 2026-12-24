# Verisense

A Verisense does not speak LogAndStream. It has its own protocol of request and response messages
over BLE, a 92-byte operational configuration, data in payloads of sensor blocks, and a Nordic
Secure DFU bootloader. The library implements all of it in `src/verisense/`, for the SR61, SR62,
SR63, SR64 and SR68 boards, and every binding carries it through the C ABI. TypeScript has a
Verisense's Bluetooth and USB links as well. What a link must do is in
[bindings/HOST.md](../bindings/HOST.md#a-verisense-c-abi-20), and when Verisense support is released
is in [RELEASING.md](RELEASING.md).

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

The library reads and writes these, in Rust and through the C ABI:

- **The BLE messages:** built, and joined from notifications, resynchronising past bytes that
  cannot start one.
- **The CRC and the payloads:** the status, the production configuration, the time, pending
  events, the RWC schedule, the record buffers, the event log, the flash lookup table, the
  payloads' CRC-error banks and the BLE link's parameters.
- **The operational configuration,** as named settings, for each board (SR61, SR62, SR63, SR64 and
  SR68, the second generation, SR61-5/6 and SR68-9/10, included) and firmware version. It keeps
  the firmware's comms interlock (Bluetooth and USB never both off) and its Bluetooth-off guard
  (firmware before v2.01.003 keeps Bluetooth on).

The C ABI has two handles:

- **A messages handle,** one per link. It builds each request, refusing what the firmware would: a
  time before 1970, a configuration of a length it does not take, the BLE link's reads before
  v1.04.023. It joins notifications into messages, with what it skipped, until a reset. It reads
  every payload the same way, as records of named fields, numbers and text (`verisense::fields`),
  so no binding needs a type of its own per payload.
- **An operational configuration handle.** It edits the configuration as `ShimmerLogAndStreamConfiguration`
  edits a LogAndStream one, padded to the 92-byte layout.

Each binding wraps them in its own idiom: `VerisenseMessages`, `VerisensePayload` and
`VerisenseOperationalConfig` in Java (and Android), Python, TypeScript and Swift.

*Added in C ABI 11 (DEV-1381), in every binding. Tests: the Verisense vectors
(`conformance/verisense/`) hold every call's inputs, from the Java driver's reference data and the
Verisense tests, and what the core gives for each. The C ABI, the WebAssembly module and every
binding replay them and must give the same, as the traces do for LogAndStream.*

## The reference

The Java driver's `com.shimmerresearch.verisense` is the reference wherever it is right, and the
tests check the library against the driver's output.

Where the driver is wrong or has no such behaviour, the Verisense firmware is the reference, and
the tests assert the firmware's result beside the driver's. The driver:

- cannot read a status from firmware v1.02.102 on;
- writes the GSR range into the ADC oversampling's bits;
- reads the recording times from three bytes of four;
- has no second-generation configuration.

Where the firmware leaves a choice to the host (an out-of-range value, a setting's label, what
turning a sensor on writes besides its bit), the library makes one choice for every host, and each
item's doc says which.

## The algorithm hub

On a Pulse+ from revision 9 (SR68-9 and later), the PPG front end is behind the MAX32674C
algorithm hub. Firmware before v2.02.000 measures the PPG only while the hub's algorithm runs
(found on an SR68-10 with v2.01.005). From v2.02.000 the firmware runs it for every PPG start.

- **Turning `algo_hub` on** gives it the WHRM operating mode, report mode Basic and the AFE's
  automatic exposure control, where each is off. Turning it off turns all three off with it.
- **Report mode 0** is an option, "Off (no samples)". A configuration holds it until it is set,
  and with it the hub sends nothing.
- **`ppg_needs_algorithm_hub`** says whether a board and firmware need the hub for the PPG. A
  configuration says so only where its board offers `algo_hub` (firmware from v1.04.023), and not
  from v2.02.000 (`HUB_PPG_WITHOUT_ALGORITHM_MIN_FIRMWARE`).
- **`algorithm_hub_issues`** says what in a configuration leaves the hub sending nothing, or the
  PPG empty or saturated, for a host to show. From v2.02.000 report mode 0 is no issue, nor the
  exposure control off while a PPG channel is on. Nothing is changed.

What the algorithm finds, the heart rate and the SpO2 among it, is in
[the hub's own data block](#the-algorithm-hubs-block).

*Added in C ABI 29.*

## The LSM6DSV's operating modes

On a second-generation board, the LSM6DSV's accel and gyro each have an operating mode. 0,
high-performance, is what every configuration held before the fields.

| Setting | Where | Modes |
|---|---|---|
| `lsm6dsv_accel_op_mode` | byte 18, bits 7-6 | high-performance, or low-power mode 1, 2 or 3, which average 2, 4 or 8 samples |
| `lsm6dsv_gyro_op_mode` | byte 20, bit 2 | high-performance or low-power |

Each rate option says which modes have it (LSM6DSV datasheet DS13476, Tables 51 and 54):

- the accel's 1.875 Hz is low-power only;
- the accel's 7.5 Hz, and everything above 240 Hz, are high-performance only;
- the gyro has no 1.875 Hz, so its code 1, which the datasheet reserves, is no option and is
  refused.

Firmware with the modes keeps the mode and runs a rate the mode lacks at another
(`lsm6dsv_accel_rate_for_mode`, `lsm6dsv_gyro_rate_for_mode`, after the firmware's
`lsm6dsv_op_mode.h`):

- the accel's 1.875 Hz in high-performance mode at 7.5 Hz;
- its 7.5 Hz in a low-power mode at 15 Hz;
- the gyro's code 1 at 7.5 Hz;
- anything above 240 Hz in a low-power mode at 240 Hz.

The modes are in firmware from v2.02.000 (`LSM6DSV_OP_MODES_MIN_FIRMWARE`). Earlier firmware ignores
both, runs both high-performance, and hands the chip each rate code as it is, code 1 among them,
which is then undefined.

- **`OperationalConfig::lsm6dsv_run`** gives the modes and rates the firmware runs, which
  `DataConfig::of` decodes a stream with.
- **`lsm6dsv_issues`** says what in a configuration runs otherwise than it says, for each of the
  accel and gyro that is on, for a host to show. Nothing is changed.
- **A payload header** holds the modes in the same bits, beside the rates that ran. The file reader
  gives them with the LSM6DSV's other settings (`data_block::Lsm6dsv`), each field read from its
  own bits.

The C ABI reads and writes the two settings by key, as any other. `lsm6dsv_run`, `lsm6dsv_issues`
and the decoded modes are in Rust only.

*Added under DEV-1638.*

## The firmware's own PPG

From firmware v2.02.000, a Pulse+ from revision 9 can run its PPG without the hub's algorithm.
The setting, `ppg_fw_control`, is GEN_CFG_3's bit 7 (`PPG_FW_CONTROL`), and exists on that board
and firmware only. It has the firmware set the MAX86176 up itself, regulate its LEDs, and turn the
visible ones off while the sensor is off skin, the hub only a bridge.

It applies with one of green, IR and red on and `algo_hub` off; with `algo_hub` on, the algorithm
runs and the bit is ignored. Earlier firmware ignores it (verisense-firmware's operational
configuration doc, §3.4, and its sensor hub doc, §4.4). `OperationalConfig::ppg_fw_control_active`
says whether a configuration has it on, and `data_block::ppg_fw_control_active` the same of the
bytes alone. Outside the mode nothing changes. In it:

- **No algorithm runs,** so there is no algorithm block.
- **The PPG block** is the counted layout as ever, up to 24 samples above 25 Hz.
- **The PPG needs no `algo_hub`,** so `algorithm_hub_issues` finds no `ppg_without_algorithm_hub`.

### Its rate

The rate is the first generation's rule, PPG_SR's rate (bits 4-2 of byte 60, 50 to 3200 Hz) over
SMP_AVE's samples (bits 7-5 of byte 59: 1, 2, 4, 8, 16, then 32 for codes 5-7), with one ceiling.
The firmware runs the MAX86176 on its own 32.000 kHz frame clock, and a frame of its setup takes
133 of those clocks. So where the divider, 32000 × SMP_AVE ÷ PPG_SR, is 133 or less, it steps
PPG_SR down a code at a time, keeping SMP_AVE, until it fits. The rate is then 200 Hz at most, and
1.5625 Hz at least (`data_block::fw_ppg_sample_rate_code` and `fw_ppg_rate_hz`; the sensor hub
doc, §4.4).

| PPG_SR | SMP_AVE | Runs at |
|---|---|---|
| 50 Hz | 2 | 25 Hz |
| 50 Hz | 1 | 50 Hz |
| 400 Hz | 1 | 200 Hz |
| 1000 Hz | 4 | 800 / 4, 200 Hz |

A stream's blocks carry no header, so they are timed at the rate the configuration predicts, the
step taken. A logged payload's are timed from its header: byte 21's PPG_SR over byte 22's SMP_AVE,
as byte 21 holds the PPG_SR the firmware ran (the storage format doc, §4.4).

### Its LEDs

These settings then set the LEDs with the meaning they have on the MAX86916:

| Byte | Setting | Meaning |
|---|---|---|
| 61 | `ppg_led_default_current` | the start or fixed current |
| 62, 63 | the two `ppg_led_max_current_` settings | the AGC's ceilings |
| 64 | `ppg_agc_target_percent` | the AGC's target |
| 66 | `ppg_led_pilot_current` | IR's current off skin |
| 71 | `ppg_proximity_detection_mode` | bits 1-0: a fixed current (0), the AGC with green and red dark while off skin (1), or the AGC with the MAX86176's own proximity mode, which gives no frames off skin (2 or 3) |

### In a logged payload

A logged payload's header records the mode in its byte 29, a copy of GEN_CFG_3, read from
v2.02.000 only, as earlier firmware copies a bit 7 set without acting on it. On a Pulse+ from
revision 9 from v2.02.000, the payload's fields have `ppg_fw_control`, 1 where the firmware ran the
PPG. Then they have the LED drive its header's bytes 23-27 hold, as it was when the payload was
packaged: `ppg_led_green_ma`, `ppg_led_ir_ma` and `ppg_led_red_ma`, each LED's code × 0.125 mA ×
(range + 1), 0 to 127.5 mA. Like the first generation's LED bytes, the drive changing as the AGC
steps starts no new run.

The C ABI has nothing of its own for this: the setting is a setting by its name, and the fields are
a payload's fields, as any other.

## The data blocks

`verisense::data_block` decodes each sensor's data block into samples as the Java driver decodes
them, timed back from the block's end and calibrated with the sensor's default calibration:

- the LIS2DW12 and the LSM6DS3;
- the LSM6DSV's tagged FIFO, with its mag;
- the battery, the GSR (both front ends, with their open-circuit limits) and the charging voltage;
- the MAX86916, and the second-generation Pulse+'s PPG through its algorithm hub;
- the algorithm hub's own results, the heart rate and the SpO2 among them;
- the ambient light and the skin temperature.

What a block holds follows from `DataConfig`, which `DataConfig::of` takes from the operational
configuration and the production configuration's board and firmware. Each sensor's gap window
comes with it: the sampling-rate limits that judge whether a block follows on from the one before.
Each decoded block says whether it follows on.

- **A streamed payload** (`decode_stream_payload`) is one block, its end time the ticks with the
  minutes counted from the stream's first block.
- **A logged payload's blocks,** whose end times its header and footer give, go to
  `decode_data_block` one by one.

### The hub's PPG block

The hub's PPG block (sensor ID 4 on an SR68-9 or SR68-10) has two layouts, by the firmware that
wrote it:

| Firmware | Layout | Each value |
|---|---|---|
| from v2.02.000 | a sample count, then that many samples of the green, IR and red channels the configuration has on (GEN_CFG_1, or a payload header's byte 17; blue ignored), 3, 6 or 9 bytes each, or twice that with both photodiodes (below) | signed: 24 bits, its sign in bit 23, -524288 to full scale's 524287 |
| before it | three channels, no count | unsigned, as the firmware wrote it |

**Both photodiodes.** The MAX86176 measures each LED on two photodiodes: green on PD1 and PD3, IR
and red on PD2 and PD1. A block holds each colour's first, the one the exposure control holds in
range. From firmware v2.02.000 on a Pulse+ from revision 9, the setting `ppg_both_pds` adds each
colour's second, which nothing regulates and which can read full scale. Each of green, IR and red
that is on is then followed by PPG_Green_PD3, PPG_IR_PD1 or PPG_Red_PD1, whoever runs the PPG and at
either rate (`ppg_both_pds_active`, `hub_ppg_channels`; `tests/verisense/algorithm_hub.rs`). The
setting is PPG_BOTH_PDS, GEN_CFG_3's bit 6, which a payload header's byte 29 copies. Earlier
firmware ignores the bit, which was PPG_VIA_HUB.

It runs at 25 Hz, or from v2.02.000 at 200 Hz where PPG_SR is 2 or above (`hub_ppg_counted`; the
firmware's storage format doc, §4.4), or where the firmware runs it itself at PPG_SR over SMP_AVE
([the firmware's own PPG](#the-firmwares-own-ppg)). The counted, signed layout and the 200 Hz rate
are keyed to firmware v2.02.000, the release that is to carry them: a build that writes them but
reports an older version is read with the older layout.

**Before v2.02.000 only green is what it is named.** The "IR" is green on photodiode 3, and the
"red" IR on photodiode 2, the MAX86176's FIFO tag in its top bits; red was not recorded. The values
are kept as they were, and the library warns of it:

- **in a file,** the reader gives a problem, HUB_PPG_COLUMNS, once a run, through the C ABI like
  any other;
- **in a stream,** the host asks `hub_ppg_columns_warning` on the configuration, in Rust only, as
  the C ABI has no warning for a stream.

### The algorithm hub's block

With `algo_hub` on, a Pulse+ from revision 9 sends what its algorithm finds in blocks of their own
(sensor ID 8), 25 samples a second (the firmware's storage format doc, §4.7). A block starts with
its sample count, and one whose bytes are not its count's is refused.

| Channel | Units | What it is |
|---|---|---|
| `HeartRate`, `SpO2` | BPM, % | the hub's readings, which it holds in tenths |
| `HeartRate_Confidence`, `SpO2_Confidence` | % | how sure the algorithm is of each, 0 to 100 |
| `Activity` | none | the algorithm's activity class, as the hub gives it |
| `SkinContact` | none | 0 not detected, 1 off the skin, 2 on an object, 3 on the skin |
| `AlgorithmAccel_X`, `_Y`, `_Z` | none | the acceleration the algorithm was given, unscaled |

- **A reading is one only where its confidence is above 0.** Off the skin, and until the algorithm
  settles, the hub sends 0 for both.
- **SpO2 needs an operating mode that measures it** (`algo_op_mode`). In mode 0, raw, the algorithm
  runs only to hold the PPG's exposure, and everything but the acceleration is 0.
- **The acceleration reads 0** with the hub's firmware v50.4.4.
- **The scale of the readings is the firmware's own reading of the hub,** and has not been checked
  against a reference monitor.

The Java driver has no decoder for the block.

*Tests: `tests/verisense/data_block_cases.rs`, and the `data_blocks` and `data_files` vectors every
binding replays.*

### Where the Java driver departs from the firmware

There the tests assert the firmware's result beside the driver's. The driver:

- reads the GSR's range from the wrong bits;
- reads the battery's word as 12 bits, losing the USB and charger bits;
- takes the GSR+'s battery divider as 1.988 for the firmware's 2.0;
- has no charging voltage;
- reads a second-generation PPG block as a MAX86916's and at its rate;
- ignores the PPG's averaging in its rate;
- has no high-performance 12.5 Hz for the LIS2DW12, or 3.33 and 6.66 kHz for the LSM6DS3;
- pairs the LSM6DSV's gyro with its accel whatever their rates, and spreads its mag from the
  block's start;
- cannot set up the second generation's sensors from the operational configuration;
- counts a full FIFO's samples whatever the block holds;
- does not decode the algorithm hub's block.

*Tests: checked against the Java driver, every value and time to the last bit: 228 payloads on 118
configurations, every range and rate code of each sensor, each board and front end, edge values,
and payloads it refuses (`tests/data/java_verisense_data.txt`).*

## The files it logs

`verisense::data_file` reads the binary file a Verisense logs and a host syncs (a `.zip` of them is
the host's to unpack), as ASM_PC's file parser reads it (`AsmBinaryFileParse`). It reads each
payload's header, its configuration (into a `DataConfig`), its blocks and its footer. Each block's
end is back-filled from the footer's minutes and the real-world clock's offset, and each block is
decoded in order with one `DataState` for the file, on the real-world clock.

Payload designs from v8 (firmware v1.02.073) are read. Each header holds its board and firmware, so
a file needs nothing from outside.

Beside the samples, it gives what the parser decides about them:

- **where it starts afresh:** a configuration change, a reset, midday or midnight between payloads;
- **where a sensor's samples stop following on:** a lost block, or midday or midnight inside a
  payload, where the parser splits a block;
- **its warnings** of the ambient light's rate field;
- **what it cannot read:** a file cut short, an erased bank, a payload whose CRC fails, a payload
  from before design v8.

The reader also warns, where the parser does not, of a Pulse+'s hub PPG before firmware v2.02.000
([above](#the-hubs-ppg-block)). A hub PPG block from before firmware v2.02.000 holds no count, so
it is walked as the 32 samples the hub's staging holds at most. That firmware wrote whatever one
drain of the hub read, and a shorter block cannot be walked by its length.

`recover_rtc` handles a boot's payloads stored before its clock was set: it gives them the offset
of the boot's next payload stored with it set, as ASM_PC's RTC recovery does.

Where the parser departs from the firmware, the tests assert the firmware's result beside the
parser's. The parser:

- takes the LSM6DSV from firmware v2.00.004 whatever the board, and so throws on a
  first-generation board on that firmware;
- takes the second-generation PPG block, counted or not, for the MAX86916's 17 samples;
- ignores the charging voltage's header bit;
- keeps 12 bits of the footer's battery before the second generation;
- refuses a file whose "primary" sensor's rate is off, or that records the slow sensors alone;
- stops at a block it has no length or decoder for, where the payload's own length delimits it.

*Tests: checked against ASM_PC's own parser, every value and time to the last bit
(`tests/data/java_verisense_files.txt`), on 48 synthetic files built from the firmware's storage
format. They cover each sensor and board, several payloads a file, every payload design from v8,
each restart, gaps, midday and midnight inside and between blocks, damaged files, and the clock
never set or set near 1970.*

## The data through the C ABI

Three handles carry the data:

- **A stream handle,** made from an operational configuration handle (a copy, with its board and
  firmware), decodes each STREAMING message's payload in turn. It carries the minutes the ticks
  have wrapped, the battery's charge and each sensor's last block from one to the next. A refused
  payload leaves no block and says why.
- **A files handle** reads each file alone, or one device's files together with RTC recovery.
- **A block handle** is each block decoded. Its fields are read as any record of named fields is,
  and its samples as columns (`verisense::fields`): the channels once, then every time and every
  channel's calibrated and raw values, each in bulk, a buffer at a time. So a day's file of
  hundreds of thousands of samples is not a call per value.

A value is NaN where a sample does not hold its channel: an LSM6DSV block holds its accel's,
gyro's and mag's samples one after another, each timed on its own. The few things beside the
samples (each payload's header, footer and times, the restarts, runs and splits, and the problems,
the light-rate warnings among them) are records of named fields too, their kinds text.

Each binding wraps them in its own idiom: `VerisenseDataStream`, `VerisenseDataBlock` and
`VerisenseDataFile` in Java (and Android), Python, TypeScript and Swift, each channel's values the
language's own array.

*Added in C ABI 12, in every binding. Tests: two more vector files (`data_blocks`, `data_files`)
hold every binding to the core's decoding: each sensor, front end and board, each refusal, a
stream's state carried across its payloads, each restart, run start, split and problem, and RTC
recovery.*

## The factory test report

`verisense::factory_test_report` reads the text a Verisense prints for its hardware test report
(test mode 0xFE), line by line, into the Shimmer report's `FactoryTestReport`: the same records of
named fields and failed tests, by its own parse. The firmware is the reference
(`Test/hal_factoryTest.c` and `.h`, `Test/shimmer_test.c`, and
docs/VERISENSE_FACTORY_TEST_REPORT.md).

Each test gives:

- **its number,** and which of the firmware's 22 tests it is;
- **its verdict:** pass, fail, warning, not applicable, a line that reports without judging, or
  none where the report was cut mid-line;
- **its values:** each reading and its limits, the LF crystal's error and drift, the light
  sensor's lux, colour temperature and flicker, a chip's failure reason and temperature, the
  flash's geometry and the NAND health test's counters, the bootloader;
- **its text.** An LED test is one result, its walk then its verdict.

Beside them come the MCU's IDs, last reset and boot count, and the production configuration the
Shimmer model test prints, never its passkey. It also gives the Overall Result line's verdict and
`testResult` mask (read as the Shimmer's report reads it), with each failed bit named.

- **A test is known by its words,** so reports from firmware before v2.00.012, which numbered the
  tests from the USB test on one lower, read the same. The mask is read through the numbers the
  report printed.
- **Lines the firmware's 128-byte line buffer ran together** are split, and the degree sign is read
  however the host decoded it.
- **Nothing is refused:** a line the reader does not know is kept as it came.

`max86xxx_present` gives, from the board, whether a NACK (a refusal) to the MAX86xxx LED test is
the PPG's fault or a board without one, as the firmware decides it.

*Added in C ABI 20, in every binding. Tests: reports the firmware printed (the docs' SR68-9-0 and
SR61-5-0 reports and a capture), reports built from its source, and malformed ones.*

## The session

`verisense::session` drives a Verisense on one link, as `LogAndStreamProtocol` drives a Shimmer3:
the host calls in with the time, and takes writes and events out.

- **The bootstrap** reads the production configuration, then the operational one. Either can be
  erased (its first byte 0xFF): the session is READY without it, and a host can write one. A device
  with no operational configuration runs, and records nothing. One that is neither valid (0x5A) nor
  erased fails the bootstrap, unless the production configuration is erased too. `ConnectRetry` retries a connection
  twice after a timeout, a lost link or an unexpected reply, and never once the host has
  disconnected mid-attempt.
- **Streaming:** the start waits up to 10 s for its ACK, which the firmware sends once the sensors
  are up. That took 0.4 s on an SR61-6, and 2.7 to 3.7 s on an SR68-10, whose algorithm hub is slow
  to start (DEV-1784). The stop is written with response and the session is
  READY at once, the stop's ACK not waited for, since at a high rate it is lost or buried in the
  stream's tail.
- **The operational configuration's write** applies the firmware's comms interlock and the
  Bluetooth-off guard (DEV-1096) to the bytes written, with the version the device reported. The
  version is read first when none is known and the write would turn Bluetooth off, and Bluetooth
  is kept on if it cannot be read. Its ACK is waited for up to 10 s too, since the firmware
  applies the new settings to the sensors before it sends it. `operational_config` has the interlock and the guard as
  functions of the bytes too.
- **The logged data's transfer** (`sync`) checks each data response's CRC, and hands the response
  over whole and acknowledges it, or refuses it. A repeat after a lost ACK is acknowledged but not
  handed over twice. Nothing for 5 s asks again, and five refusals in a row end it.

*Added in C ABI 20 (DEV-1381), in every binding, as `VerisenseSession` and
`VerisenseConnectRetry`. Tests: `tests/verisense/session.rs` drives it against a Verisense scripted
after the firmware's handlers, and writes the session traces every binding replays. Run on a
Verisense IMU (hardware 61.5, firmware 2.1.1) through the TypeScript binding over Web Bluetooth on
2026-11-24: connected, streamed 10 s, stopped and read its calibration
(`bindings/test-runs/2026-11-24-windows11-laptop-hil-verisense-typescript.md`); not yet through
the other bindings.*

### The factory test report run

`run_factory_test_report`, with `verisense::factory_test_run`, writes test mode 0xFE from READY,
with the board's hardware version and the suite (0 everything, 1 the LEDs, 2 the chips, 3 the LED
states). The firmware is the reference (`asm_payload_parse.c`'s CMD_AR_TEST_MODE,
`Test/shimmer_test.c`, `Test/hal_factoryTest.c`, and VERISENSE_COMMUNICATION_PROTOCOL.md 7.9). The
hardware version given is the device's own, as its production configuration reports it: the
firmware takes it from the write, for the report and after it. A suite the firmware has none of is
not sent.

- **The report:** the device ACKs it, waited for 3 s, then prints the report as plain text with no
  framing. Every byte after the ACK is the report's, however the link cuts it, the ACK's own bytes
  included, until the end of its `TEST END` line. What follows that line is messages again.
- **In `Output::operations`:** the text as it comes, then whole with how the run ended, then one
  result. The state stays READY, and nothing else runs beside it. Each byte is
  a character (the firmware prints its degree sign as 0xB0 alone), without the control bytes that
  are not TAB, CR or LF. `factory_test_report` reads it.
- **Given up** when the link has been quiet for the quiet period (120 s unless the host gives
  another, at least 1 s). The period counts from the last bytes received, never from the start, so
  a long report that keeps printing is not cut off. The device is then told to stop (test mode 0x00,
  TEST_EXIT, which the firmware acts on as it is received and does not answer). It ends the group
  of tests it is in first: on a unit whose flash is empty the flash's takes 35 s, the first 4 of
  them silent, and over BLE nothing more is printed at all. So a read of the clock is written with
  the stop: the device answers it from its main loop, once the suite is over. What comes before the
  reply (over USB, the rest of the group and the closing lines) is swallowed, and only then is the
  result given, incomplete, with the report as far as it came. With no reply, it is given 3 s after
  the `TEST END` line, or once the device has been silent for 60 s.
- **A NACK** ends it refused, nothing to stop: the firmware runs no test while a sensor is
  recording or streaming.
- **A start never ACKed** is stopped all the same, the ACK perhaps what was lost.
- **Stopped by the host** (`stop_factory_test_report`, C ABI 53) as if it had been given up. A stop
  with no report under way does nothing.
- **A link lost** ends it with what came, and no stop: the firmware ends the report itself.

Through the C ABI, `verisense_session_run_factory_test_report` gives three events: the text as it
comes, the report whole with its outcome, and the result.

*Added in C ABI 23, in every binding. Tests: `tests/verisense/factory_test_run.rs` drives it
against the firmware's replies and reports cut at every byte, and writes three session traces
(`verisense_session_factory_test_report*`) every binding replays. Stopped 3 s in on an SR61-6, over USB
with firmware v2.01.006 and over BLE with v2.02.000: the result came 35 s after the stop each time,
and the device answered the next request at once.*

### The queries

`query` sends a `Query`, a request the device answers at once, from READY, its reply waited for 3 s.
A host uses them to show a unit's battery and storage, to keep its clock right and to get a faster
BLE link. The firmware is the reference (asm_payload_parse.c, VERISENSE_COMMUNICATION_PROTOCOL.md
7.2, 7.3 and 7.10).

- **STATUS**, the battery as measured once a connection, and **STATUS2**, measured afresh.
- **The clock,** read, and set (ACKed; a time before 1970 not sent).
- **The BLE link's parameters** read, and its optimisation asked for (answered with the link as it
  still is and what was asked), from firmware v1.04.023; not sent before it or with no firmware
  known.
- **From C ABI 53, the pending events and the debug reads:**
  - the event log, which reading empties on the device;
  - the record buffers' state;
  - the clock, and the wake-ups scheduled on it;
  - the flash lookup table, up to 50 KB, waited for 30 s;
  - either configuration, read again: the session's own is then this one. One that is erased is a
    complete answer, its message saying so.

A NACK of the query's property refuses it. Its end is one `QueryResult` in `Output::queries`,
apart from the operations. It is complete when the reply reads as what was asked (`payloads`'
`StatusPayload`, `TimePayload` or `BleLinkParameters`), with the reply's payload.

Through the C ABI, `verisense_session_query` takes the query as a code
(`SHIMMER_VERISENSE_QUERY_*`), with the time to set for the clock's. The end is one event,
`SHIMMER_EVENT_VERISENSE_QUERY_RESULT`. Each binding has `query` and `setTime` in its own spelling;
`query` refuses the clock set, which needs its time.

*Added in C ABI 51 (DEV-1842), in every binding. Tests: `tests/verisense/session_queries.rs` drives
them against the firmware's replies and writes five session traces every binding replays. One of
them, `verisense_session_host_view`, is what a host does on connecting, for the recorded sensor to
answer. All but the clock set have run on an SR61-6 (v2.01.006) and an SR68-10 (v2.02.000), over BLE
from TypeScript.*

## The session's operations

A host can ask a session for these operations from READY. Each ends with one result in
`Output::operations`, the state left as it was.

### The calibration blob over the link

`read_calibration` and `write_calibration` carry the [calibration blob](#the-calibration-blob):
the read from firmware v2.00.004, the write from v2.00.006. docs/VERISENSE_CALIBRATION.md §7 is
the reference.

- **The read** is READ of CMD_AR_CFG_CALIB (`1D 00 00`), answered by one response holding the
  whole blob, joined from however many notifications carry it and waited for 8 s. It gives the
  blob's bytes and the `CalibrationBlob` they read as.
- **The write** sends the blob in chunks of 128 bytes, each a WRITE of CMD_AR_CFG_CALIB with the
  chunk's offset (u16, LSB first) before it. The next goes only once the device has ACKed the one
  before, each waited for 3 s. A NACK or a chunk unanswered ends it, the result saying the device
  holds a part-written blob until it is written again or restarts.

A write is refused unsent:

- unless the device reports v2.00.006 or later, the first firmware that supports it (firmware not
  known is refused too);
- for a blob that does not read as one;
- for one in a format other than version 2, which the firmware ACKs but drops for its defaults at
  its next start;
- for one over the firmware's 1280 bytes.

### The MAX86xxx PPG LED test

`max86xxx_led_test` sends debug mode 0x0E with 1 to light the PPG's LEDs or 0 to turn them off,
and passes on its ACK. The firmware NACKs it alike when the MAX86xxx does not answer, on a board
without one, and when it does not know the test. So the board decides what a NACK is
(`ppg_led_test`, with the firmware's rule for a MAX86xxx):

| What came | Board | Failure |
|---|---|---|
| a NACK | with one | `ppg-comms`: a PPG bus fault; the LEDs are not known to be dead |
| a NACK | without one | `not-supported` |
| a NACK | not known | `unknown` (inconclusive) |
| nothing after 3 s | any | `no-response` |
| the link lost | any | `unknown` |

### The debug commands

`debug_command` sends a `DebugCommand`, a FW_DEBUG write of a mode and its arguments, waited for
3 s. Each is also a request builder in `message`.

| Mode | Command | Reply |
|---|---|---|
| 0x0D | a status LED lit by index (0xFF all off) | ACK |
| 0x11 | the power profiler, run once the link closes | ACK |
| 0x13 | the system reset | ACK at once; the reset made when the link next closes |
| 0x14 | the ICs' power-consumption test, with its loops and stage interval | ACK |
| 0x15 | every BLE bond deleted | ACK; refused while a DFU request is pending |
| 0x0F | the payload CRC check, waited for 5 minutes, as the device reads every payload back first (about 9 ms each, so some 2.5 minutes with the flash full) | the bank indexes that fail, at most 4 (the firmware's limit, so a full list may leave some out) |
| 0x0C | the test lookup table, which erases the logged data | an answer; run only by firmware built with the table |
| 0x07 | the operational configuration's erase: the device records nothing until one is written | ACK |
| 0x08 | the production configuration's erase: the unit has no ID, name or passkey until one is written. It resets when the link closes | ACK |
| 0x09 | the pending events cleared | ACK |
| 0x0A | all the logged data erased, for good | ACK once it is done, waited for 60 s |
| 0x02 | the flash lookup table's erase | NACK: refused by the firmware |
| 0x04 to 0x06 | the flash erases | NACK: refused by the firmware |

The refused requests are there for completeness: 0x0A is the erase the firmware runs. A NACK says
why the firmware refuses each. The data transfer loop (0x0B) is
[the throughput test's](#for-production-and-service).

Through the C ABI: `verisense_session_read_calibration`, `_write_calibration`,
`_max86xxx_led_test` and `_debug_command` (the command by the firmware's debug mode,
`SHIMMER_VERISENSE_DEBUG_*`). Their events come in the session's queue after its own: the blob
read, the LED test's failure, a debug command's reply, the failing banks, and one result per
operation.

*Added in C ABI 23, in every binding. Tests: `tests/verisense/session_operations.rs` drives them
against a Verisense scripted after the firmware's handlers, and writes their traces
(`verisense_session_calibration_*`, `verisense_session_ppg_led_test*`,
`verisense_session_debug_commands`, `verisense_session_operations_link_lost`), which every binding
replays. The calibration read has run on a unit (the Verisense IMU above, 2026-11-24); the PPG LED
test, the debug commands and a calibration write not yet. Commands 0x07 to 0x0A were added in C ABI
53.*

### For production and service

What a bench or a service tool asks of a unit. Each is an operation like the others, and several
change or erase what the unit holds, so a host asks its user first.

- **`write_production_config`** writes the unit's identity: its ID, its board, its advertising name
  and its passkey. `ProductionConfig::from_fields` builds one from what a person types, refusing a
  field that is not right. The unit resets when the link closes, and always reports its own
  firmware version. A passkey that is set reads back as zeros, so a configuration read from a unit
  and written back would lock everyone out of pairing with it: the session doesn't send one until
  its passkey is six digits, or 0xFF for none.
- **`run_hardware_test`** runs one of the firmware's single tests and passes on its ACK. The
  [factory test report](#the-factory-test-report) tests more and says what it found.
  - **The long-term flash's test, and so `All`, erases a block of the logged data.**
  - A NACK is a failure or a refusal: the firmware answers the two alike, and refuses while a sensor
    records or streams.
  - **Ask only for the parts the board has.** Test 0x05, of an accelerometer that an SR61-6 does not
    have, restarted one on firmware v2.02.000 at once, 4 times of 4.
  - **On firmware v2.01.006 a single test stops an SR61-6 answering** until its watchdog restarts it,
    5 minutes later: tests 0x04 and 0x07 both did. On v2.02.000 they pass.
  - The firmware's protocol document lists tests 0x0A, 0x0C and 0x0D as well. The firmware has no
    code for them and answers each as passed, so the library does not offer them.
- **`enter_dfu_mode`** asks for [the firmware update](#the-firmware-update). Over BLE the DFU service
  is there from the next connection. Over USB the unit restarts in its bootloader, as another USB
  device.
- **`run_throughput_test`** has the unit send dummy data for up to 60 s, and gives the bytes, the
  chunks they came in and the rate, from the first chunk to the last.
- **`upload_hub_firmware`** sends a Pulse+'s algorithm hub a new application, a `.msbl` file, page by
  page.
  - **The hub's application is erased at the start.** An upload that doesn't finish leaves the unit
    without PPG and heart rate until one does.
  - A page the hub refuses, or doesn't answer in 30 s, is sent again, up to 5 times.
  - Over USB it needs firmware v2.02.001: earlier firmware loses part of what a serial port sends
    at once. Over BLE each write waits for its response, and any firmware takes it.
- **`stop_factory_test_report`** stops the report under way, and gives it as far as it came.

Through the C ABI: `verisense_session_` with each name, `verisense_session_enter_dfu_mode` and
`_upload_hub_firmware` taking the link the session runs over (`SHIMMER_VERISENSE_LINK_*`), and
`verisense_build_production_config`.

*Added in C ABI 53, in every binding. Tests: `tests/verisense/session_service.rs` drives them
against a Verisense scripted after the firmware's handlers, and writes their traces
(`verisense_session_provisioning`, `_dfu_mode`, `_throughput_test`, `_hub_firmware`,
`_debug_reads`, `_factory_test_report_stopped`), which every binding replays.*

## The firmware update

`verisense::dfu` is Nordic's Secure DFU as the Verisense bootloader answers it, over USB
(bootloader v3) and over BLE (v2 and v3).

**The library sends application-only packages and nothing else.** An init packet whose type is not
APPLICATION, or that carries a SoftDevice or a bootloader, is refused before anything is sent. The
library is given one init packet and its image, so what else a package's zip holds is the host's to
check, in its manifest (bindings/HOST.md).
Fielded units pin their bootloader at 0xF8000, and one linked for the other track's address is
copied there all the same, bricking the unit (verisense-firmware,
`docs/VERISENSE_DFU_AND_PROGRAMMING.md`). The combined package, for migrating units still on S140
6.0.0, stays with the tools made for it.

Each attempt asks the bootloader what it holds first:

- the init packet is sent only if the bootloader does not hold it already;
- the image resumes at the object the bootloader had reached. A Verisense's bootloader forgets that when
  its link ends (it keeps the init packet, in its flash), so after a lost link the image starts again;
- each object's CRC is checked before the object is executed, and the object is sent again if it
  fails.

A lost link, a stall or a write that fails twice ends the attempt as one worth another. The
bootloader's refusal ends it, named.

**After an update the unit's clock starts from 0 again,** so a host sets it (`set_time`). Its settings are kept.

Also there:

- `message::write_dfu_mode()`, the DFU-mode request (`WRITE_DFU_MODE` among the requests), and what
  its NACK over USB means, a unit on bootloader v2 that is updated over BLE
  (`verisense_usb_dfu_refused` reads it);
- the buttonless entry into the bootloader over BLE;
- the bootloaders' names and USB port;
- the attempts a host makes.

`bindings/HOST.md` says what a host does around it. TypeScript has one that does
(`updateVerisenseFirmware`).

*Added in C ABI 20, in every binding, as `VerisenseDfu`, its secure attempt and its buttonless
entry, and `VerisenseDfuAttempts`. Tests: every transfer runs against a bootloader played in
Rust (`tests/verisense/dfu.rs`), and the tests write the DFU traces every binding replays. Run from
TypeScript on an SR61-6 with bootloader v3, over USB and BLE
([bindings/TESTED.md](../bindings/TESTED.md#verisense)). Not yet run on bootloader v2.*

## The calibration blob

From firmware v2.00.004, a Verisense holds a per-device calibration and gives it to a host over
CMD_AR_CFG_CALIB. `verisense::calibration` reads and writes it byte for byte. The firmware is the
reference (docs/VERISENSE_CALIBRATION.md, `asm_calibration.c` and `.h`); the Java driver has no
such blob.

- **Its header** gives the format's version, the board and the firmware.
- **Each block** is a calibration sensor at one range: the LSM6DSV's accel and gyro, the LIS2DW12,
  the LSM6DS3's accel and gyro, or the LIS2MDL. It holds its quality and when it was calibrated (0
  for a seeded default). For an inertial sensor it also holds the bias, sensitivity and alignment,
  in float32.

Beside it: its CRC-16/CCITT, which each payload the device logs carries as its calibration's
version; the blob the firmware seeds for each generation, byte for byte; which calibration sensors
a board has; and whether a firmware has the blob.

`DataState::set_calibration` has the data blocks decoded with a device's blob. Each inertial
sensor's samples are calibrated with the block for the range the sensor is at, as
`alignment · K⁻¹ · (raw − bias)`, where K holds the sensitivities on its diagonal. Where the blob
has no such block, the sensor's default is used.
`data_file::read_data_file_calibrated` reads a file so. Without a blob, decoding is as before, so
the vectors are unchanged.

*Added in C ABI 20, in every binding, as `VerisenseCalibration`, which the stream and the files'
reader take; C# has the blob but no stream or files yet. Tests: checked against the doc's layout,
its seed (each value, and the whole by its CRC), its math, and decoding with the seed against the
defaults.*

## A host's utilities

A host's utilities are `verisense::identity` and `verisense::file_names`, with
`payloads::charger_status_text` and `FirmwareVersion`'s text:

- **Pairing:** the pairing PIN from a device's ID, as the firmware derives its clinical trials
  passkey: each of three digits modulo 10, so A to F give 0 to 5.
  `ProductionConfig::clinical_trial_passkey` gives it for a 12-digit ID. Also the fixed passkey of
  passkey ID `01`.
- **Names:** the advertised name `<prefix>-<passkey ID>-<ID>`, split into its parts (the prefix
  keeping its dashes) and built back from them. Also the MAC ID at the end of a name, and the
  four-digit tag a host puts in a device's file names.
- **Text:** the charger's status for its chip, and a firmware version as `major.minor.internal`.

The names of what a host writes:

| What | Its name |
|---|---|
| a synced binary file | `yyMMdd_HHmmss_00000.bin`, by its first payload's index |
| a calibration blob | `yyMMdd_HHmmss_XXXX.calib`, by its CRC |
| a parsed CSV file | `yyMMdd_HHmmss_<source>_00000.csv` |
| the folders | the trial, participant and sensor folders, and the `BinaryFiles`, `CalibrationParameters` and `SensorCalibration` folders under a sensor's |
| a duplicate | the suffix ` (n)` |

Through the C ABI, each utility that gives text keeps it on a messages handle, with the library's
refusal in `verisense_refusal`.

*Added in C ABI 23, in every binding, as `VerisenseUtilities`. Tests:
`tests/verisense/utilities.rs` holds them, and its cases are the `utilities` vectors every binding
replays.*

## Not yet supported

- **Through the C ABI:** the debug commands' request builders, the PPG LED test's and the
  calibration blob's requests, and the operational configuration's interlock and guard as functions
  of the bytes (the session sends them).
- **At all:** the MAX86150, payload designs before v8, a file's header configuration as settings,
  and a logged file decoded with the calibration its payloads' tag names.
