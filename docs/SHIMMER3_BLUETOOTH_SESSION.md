# Shimmer3 and Shimmer3R: the Bluetooth session

`LogAndStreamProtocol` (`src/protocol.rs`) is one link's session with a Shimmer3 or Shimmer3R over
Bluetooth Classic or BLE. It covers the handshake that identifies and configures the device, then
streaming, the commands a host sends, and what keeps the link healthy. The session is the same over
either link. Only the transport differs, and [bindings/HOST.md](../bindings/HOST.md) gives each
binding's transport. The states it moves through are drawn in
[ARCHITECTURE.md](ARCHITECTURE.md#the-logandstream-session).

The protocol is the firmware's: log-and-stream-common's
[Bluetooth communication protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md) and
[timekeeping](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_TIMEKEEPING.md). What a session does with a configuration is in
[SHIMMER3_CONFIGURATION.md](SHIMMER3_CONFIGURATION.md), and how a sample is decoded is in
[SHIMMER3_DEVICE_MODEL.md](SHIMMER3_DEVICE_MODEL.md).

## The checksum mode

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

## The checksum mode the handshake turns on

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

## The battery

**The battery**: as the Java driver does, the core reads it with GET_VBATT in the handshake and
every minute after (the driver's TIMER_READ_BATT_STATUS_PERIOD), and Batt_Percentage reports it,
converted as `ShimmerBattStatusDetails` converts it: checked against the Java on 20 ADC values, to
the last bit. A Shimmer3R's packets often carry no battery voltage, so until now it reported none.
The reply is always in-stream, `[ACK][0x8A][0x94][adc u16][charger status]`, so while streaming it
is taken from among the data packets. So is a status frame (below), which the firmware also pushes
unasked when its state changes (docked, the button, a low-battery stop); other in-stream replies
are dropped as noise.

## The battery and the status, for the host

**The battery and the status, for the host** (DEV-1268, C ABI 5): every battery reply is a BATTERY
event (volts, percent, the charger's status byte), and every status a STATUS event (docked, sensing,
RTC set, SD logging, streaming, SD card present, SD error, red LED, and on a Shimmer3R from v1.00.024
USB), parsed as the Java driver's `ShimmerBattStatusDetails` and `parseStatusByte` parse them,
however the reply came: to the core's own reads, to the host's, late, or pushed unasked, streaming or
not. The host can read either now, as the Java driver's `readBattery` and `readStatusLogAndStream`:
`read_battery` and `read_status` send at once while READY with the link free or while streaming
(the reply then comes among the packets), and otherwise once the device is READY or streaming again.
A read that goes unanswered while streaming is given up after 2 s with a DISCARDED.

## Keeping the link awake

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

## Keeping a stream awake on Android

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

## Each streamed sample's time on the device's clock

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

## Logging to the SD card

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

## Streaming and logging together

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

## The data-rate test

**The data-rate test** (SET_DATA_RATE_TEST, the firmware's throughput test): from READY, the
device sends counter packets as fast as the link carries them for a given time, and the core
reports the rate (KiB/s), the packets missing by their counters, and
the bytes not in a whole packet, then hands the link back READY. Its rules, above all finding the
stop's ACK in a stream that the stop cuts mid-packet, were worked out on the bench; the cases
that decide them are traces.

## The factory test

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
source, and malformed ones. The dock runs the same test ([the dock protocol](SHIMMER3_DOCKS.md#the-dock-protocol)).

## The Bluetooth module's version, the red LED, the SD configuration file and the MAC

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

## What C ABI 27 adds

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

## Reconnecting after a lost link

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

## The Bluetooth module's update (Shimmer3R)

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

## On real units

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
