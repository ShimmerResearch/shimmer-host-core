# Shimmer3 and Shimmer3R: the Bluetooth session

`LogAndStreamProtocol` (`src/logandstream/protocol.rs`) is one link's session with a Shimmer3 or Shimmer3R over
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

Terms used below: the device acknowledges a command with an ACK (0xFF) or refuses it with a NACK.
An **in-stream reply**, `[ACK][0x8A][opcode][payload]`, is one the firmware can send among the data
packets. When **the protocol fails**, an ERROR event says why and the state is FAILED. A DISCARDED
event is for information: something dropped or ignored.

## The checksum mode

Each frame from the device can end with a checksum of 1 or 2 bytes, or none, so that a damaged
frame can be told from a good one.

### The mode the handshake turns on

The handshake turns on 1 byte by default, as the Java driver's initializeShimmer3or3R does.
`set_handshake_crc_mode` chooses another: 1, 2, or 0 for none, for which the handshake sends
SET_CRC 0, as the driver's disableBtCommsCrc does. So a host gets its own mode from the handshake,
without sending SET_CRC a second time once READY (`set_crc_mode`), and a host that wants none gets
none.

Set the mode before `connect`: a handle serves one link, and the setting is read when the firmware
version arrives in the handshake. The call sends nothing. A mode above 2 is SHIMMER_ERROR_ARGUMENT,
and the setting is kept. `handshake_crc_mode` gives the setting, and `crc_mode` the mode in force.

**Off is sent, not assumed.** The firmware turns its mode off only at boot and on a disconnect it
sees. So a device reached again over a link whose drop it never saw (Web Bluetooth's
`disconnect()`, iOS) keeps the last link's mode until told (log-and-stream-common
`docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §3.3, §8.1). It answers SET_CRC 0 with a bare ACK, its
mode switched first.

**With none, nothing from the device is checked:**

- a damaged data packet is decoded as a good sample;
- a 0xFF met while finding the next frame can be taken for an ACK, an SD download's too;
- a STOP's ACK cannot be told from the stream.

The firmware still decides, as it always has ([below](#what-each-firmware-takes)).

*Added in C ABI 28, in every binding. Tests: `tests/logandstream/crc_mode.rs` replays the recorded
Shimmer3R handshake in each mode and frames the replies from SET_CRC for it, with a status read and
a stream after it. It also covers the releases that keep their own mode or have no SET_CRC.
`tests/logandstream/crc_mode_stale_device.rs` brings a device still in a previous link's mode into
step with each handshake. Traces: `handshake_crc_two_bytes` and `handshake_crc_off`. Not yet run on
a device.*

### Changing the mode once READY

`set_crc_mode`, from READY, sends SET_CRC with 0 (off), 1 or 2, as the Java driver's
`writeBtCommsCrcMode` does, and ends with a COMMAND_RESULT. The device answers already in the new
mode, so the library frames for it from the command on. Not while streaming.

### What each firmware takes

A mode the firmware does not take is refused unsent, with the reason, as the Java driver refuses
it:

| Firmware | `set_crc_mode` refuses | The handshake sends |
|---|---|---|
| Before version code 8 (a Shimmer3 before LogAndStream v0.13.7), which has no SET_CRC | Any mode | No SET_CRC |
| A Shimmer3R before v1.00.011, which drops checksums when sensing stops | 1 and 2 | SET_CRC 0 for none, otherwise no SET_CRC |
| A Shimmer3R from v1.00.024 to v1.00.049, whose pushed status overruns its buffer with a 2-byte checksum | 2 | 1 byte where the host chose 2 |

Any mode above 2 is refused too.

### Damaged frames

`crc_failures` counts the frames from the device that failed their checksum on the link:

- packets and in-stream replies while streaming, each dropped;
- replies to commands, reported but not enforced, as the Java driver does not check them.

Each damaged frame counts once. The Java driver keeps no such count.

*`set_crc_mode` and `crc_failures` were added in C ABI 21 (DEV-1134), in every binding. Tests:
`tests/logandstream/crc_mode.rs` holds what is sent, the framing after it, each release's modes and
the count. Not yet run on a device.*

## The battery and the status

The library reads the battery and the status itself, and every reply is an event however it came:
to the library's own reads, to the host's, late, or pushed unasked, streaming or not.

### The battery

As the Java driver does, the library sends GET_VBATT during the handshake and then once a minute
(the driver's TIMER_READ_BATT_STATUS_PERIOD), so a host gets a level without asking. It reports the
level as the Batt_Percentage channel. This matters most on a Shimmer3R, whose data packets often
carry no battery voltage. The ADC value is converted to a percentage as the Java driver's
`ShimmerBattStatusDetails` converts it, checked against it on 20 ADC values to the last bit.

Every reply is also a BATTERY event: the volts, the percent, and the charger's status byte. It is
always an in-stream reply, `[ACK][0x8A][0x94][adc u16][charger status]`, so while streaming the
library picks it out from among the data packets. It does the same for a status frame. Any other
in-stream reply is dropped as noise.

### The status

Every status reply is a STATUS event, parsed as the Java driver's `parseStatusByte` parses it:
docked, sensing, RTC set, SD logging, streaming, SD card present, SD error, red LED and, on a
Shimmer3R from v1.00.024, USB. The reply is `[ACK][0x8A][0x71][status]`, with one status byte on a
Shimmer3 and two on a Shimmer3R from LogAndStream v1.00.024. The firmware also pushes a status
unasked when its state changes: docked, the button pressed, or a stop for low battery.

### Reading them on demand

`read_battery` and `read_status` read either now, as the Java driver's `readBattery` and
`readStatusLogAndStream` do. They send at once while READY with the link free, or while streaming
(the reply then comes among the packets), and otherwise once the device is READY or streaming
again. A read unanswered while streaming is given up after 2 s with a DISCARDED.

*The events and the reads were added in C ABI 5 (DEV-1268).*

### Late and unasked frames

An in-stream frame that the command awaiting its reply did not ask for, such as a late reply to a
status or battery read already given up, or a pushed status, is taken whole and reported. Its 0xFF
is never taken for that command's ACK, as the firmware documents.

While streaming, the framer, which splits the incoming bytes into frames, knows a status frame's
length too. So a pushed status or a late reply is framed between packets rather than dropped byte
by byte, where a Shimmer3R's second status byte, usually 0x00, could pass for a packet's header.

The firmware can also push a status without its ACK prefix: `[0x8A][0x71][status]`, with the
checksum over those bytes. It does so where an earlier host turned the prefix off
(SET_INSTREAM_RESPONSE_ACK_PREFIX_STATE, which the library never sends) and the firmware never saw
that link drop (log-and-stream-common `docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §5.4). Such a
push is read the same way, while READY, before a command's ACK and between packets. Its checksum
must check out or, with checksums off, the bytes after it must start a frame, as after a packet.

*Before this, such a push was dropped as noise and, with checksums off, cost the packet before it
too, or came through as part of a sample.*

## Keeping the link awake

The library writes to a quiet link to keep it awake: a READY link by default, and a stream on
Android when the host asks.

### A quiet READY link

While READY, once the link has carried nothing for 5 s, the library sends GET_STATUS, as the Java
driver reads the status every 5 s while not streaming (its TIMER_READ_STATUS_PERIOD). The reply is
a STATUS event.

A Bluetooth Classic link left quiet for 10-20 s answers its next command only after about 1.8 s, a
Shimmer3 and a Shimmer3R alike (Windows), against the 2 s every command waits. On a Shimmer3, the
battery read after a quiet minute came at 2.0 s and was given up, and START_STREAMING after 40 s
took 1.6-1.9 s. With the reads, START_STREAMING took 40-52 ms.

BLE does not slow, so a host turns the reads off for a BLE link (`set_keep_alive`). Each binding's
BLE link does so for it. Whichever it is, none is sent while the device logs to its SD card, whose
own work the read would only interrupt. `read_status` reads whenever the host asks.

*`set_keep_alive` was added in C ABI 38.*

### Keeping a stream awake on Android

Android's Bluetooth stack puts a Classic link into sniff mode, where the link is active only at
intervals, once the phone has written nothing to it for 5 s. Data arriving from the device does not
count, so a stream sniffs every 5.4-5.9 s. A device whose radio accepts sniff (the RN4678) then
holds its data for up to about 0.9 s each time, and drops samples. A Shimmer3 RN4678 streaming at
256 Hz to an Android phone lost 4-5 % in gaps 5.9 s apart, against none over BLE or to a PC. The
RN42 refuses sniff.

With `set_stream_keep_alive` on, the library writes to the device every 2 s while streaming:

- **DUMMY_COMMAND (0xB5)** where the firmware takes it unanswered: Shimmer3 LogAndStream v1.00.013
  and later, Shimmer3R v1.00.046 and later (log-and-stream-common d4d5428). Earlier firmware ACKs
  DUMMY_COMMAND, and an ACK while streaming would be taken for the answer to a command in flight.
- **GET_STATUS** otherwise, on firmware that answers it, skipped while another reply is awaited.
  Its reply is a STATUS event.

It is off by default. A host turns it on for an Android Classic link (the Java binding's
`Transport.streamKeepAlive()`). A PC's Bluetooth stack does not sniff a streaming link (Windows, by
its HCI log), and BLE has no sniff mode.

*Added in C ABI 39.*

## A Shimmer3R's first command on a Mac

On a Mac, a Shimmer3R over BLE can lose every write after the first time it is made busy, and the
library can hold the link's first command back so that it does not (DEV-1622). The fault is the
unit's, and this is a way round it until the unit answers.

macOS reads a connected device's GAP Device Name by itself, once the app has written nothing for
about 1.1 s. On the Mac it was measured on, the read came at most 2.06 s after the app's last
write. A Shimmer3R that is streaming hard when the read arrives often never answers it: seen at
256 Hz on macOS's 30 ms connection interval, and not at 51.2 Hz. The Mac's Bluetooth stack then
holds every later write behind the unanswered read. So the stop never leaves the Mac, the unit
streams on, and macOS drops the link 30 s later. An idle unit answers the read every time, and
macOS reads once per link.

Streaming is not the only way to be busy when the read comes. On Shimmer3R-EB67 (LogAndStream
v1.01.031, 51.2 Hz), from the same Mac, an SD download's abort failed whenever the read landed just
after the unit had sent a window of the file. A logging start hung the link the same way. With a
3 s pause after the handshake, the read came in the pause and was answered, and the same
download's six aborts all passed
([bindings/test-runs/2026-12-14-macmini-m4-hil-python-sd-abort.md](../bindings/test-runs/2026-12-14-macmini-m4-hil-python-sd-abort.md)).
So the wait holds whatever command comes first, rather than a list of the commands that make the
unit busy.

With `set_first_stream_quiet` on, the library lets the read come and be answered first:

- **The first command after a Shimmer3R's handshake waits,** whichever it is, until the host has
  written nothing to the device for 2.5 s (`FIRST_STREAM_QUIET_MS`). The call that queues it
  changes state as it does: `start_streaming` goes to STARTING at once, `start_data_rate_test` to
  TESTING. The command is written when the wait ends, and its reply is timed from then.
- **No event says so.** `next_deadline` is when the command goes.
- **Nothing waits once the link has had such a quiet spell.** A command made 2.5 s or more after
  the handshake goes at once, and so does every command after a link's first. The handshake's own
  commands are never held.
- **A Shimmer3 is never held,** because its module answers the read.

The setting's name, `first_stream_quiet`, is the first case it covered. Holding every first
command, not only a stream's start, changed no call, so the C ABI stayed at 40.

It is off by default, and can be changed at any time without sending anything. A host turns it on
for a BLE link on macOS. Each binding's BLE link says whether it is on a Mac, and its session turns
the wait on from that ([bindings/HOST.md](../bindings/HOST.md#the-links-every-binding-offers) lists
them).

*Added in C ABI 40 (DEV-1622), in every binding; widened from a stream's start to any first command
at the same ABI. Tests: `tests/logandstream/first_stream_quiet.rs`; 10 traces
(`first_stream_quiet_*`) carry it to every binding. On Shimmer3R-EB67 (LogAndStream v1.01.031,
256 Hz) from a Mac, the Swift BLE HIL's quick group failed 4 of 6 items without it, and passed 6 of
6 in each of three runs with it. React Native's HIL passed 5 of 5 in each of two runs with it, on
the same unit and Mac ([bindings/TESTED.md](../bindings/TESTED.md)).*

## The device's clock

The library sets the device's clock on its own, as the Java driver does: in the handshake, and
before a logging start from READY. A host can also set it, and turn those two sets off.

- **`set_real_time_clock_at(at_ms)`**, from READY, sends SET_RWC with that time in the device's
  ticks, as the Java driver's `writeRealWorldClock(long)` converts it over the dock (its Bluetooth
  `writeRealTimeClock` writes the PC's time, as `set_real_time_clock` does). It goes as
  `set_real_time_clock` goes: no event, and unanswered the protocol fails. The firmware takes any
  time.
- **`set_auto_clock(false)`** stops the library's own two sets, so the clock is set only when the
  host asks. It sends nothing, can change at any time, and is on by default.

**A clock set while sensing.** From LogAndStream_Shimmer3R v1.01.028, a set that comes while the
device is sensing is applied when sensing stops, as if made when it came (log-and-stream-common
`ShimRtc_setRwc`). Earlier firmware applies it at once, stepping the timestamps of a stream or log
that is running.

*Added in C ABI 27, in every binding. Tests: `tests/logandstream/session_calibration_writes.rs` (a
given time) and `tests/logandstream/sd_logging.rs` (the sets turned off), against a device scripted
after the firmware; traces `clock_set_to_a_given_time` and `auto_clock_off`. Not yet run on a
device.*

## The clock drift

A device's crystal runs a little fast or slow, so its clock drifts from the host's. Two
connections days apart would show it; a host can measure it in an hour or two over one link, by
reading the device's clock every so often and fitting the readings. `ClockDriftMonitor` does the
fitting, and guards the fit against the two things that spoil it. It has no I/O and no timer: the
host owns the reads and both of its clocks.

**A reading** is the device's clock (`read_real_time_clock`, the REAL_TIME_CLOCK event's value)
with three things from the host:

- its wall clock at the middle of the read's round trip, which bounds the link's latency to half
  the round trip either way;
- the round trip itself, kept so that an outlier can be explained;
- its monotonic clock, which is what tells a host step from a device step.

Both clocks are in seconds since the Unix epoch. The device's resolves to 1/32768 s, so a
reading's noise is the round trip's jitter, tens of milliseconds, which the fit averages out.

**The fit** (`ppm`) is the least-squares slope of the offset, device less host, against the
host's time. Both are seconds, so the slope times 1e6 is the crystal's error in ppm: positive for
a device that runs fast. There is no fit until the series has two readings at different times.
`elapsed_minutes` is the time the series spans.

**What `add` says a reading showed:**

| Event | When | What the monitor does |
|---|---|---|
| `Reading` | Neither of the below | Adds it to the series |
| `HostStep` | The wall clock's time since the last reading and the monotonic clock's differ by more than 0.5 s: the host's clock was set (NTP) | Starts the series again from this reading, and counts it in `host_steps` |
| `DeviceStep` | The offset moved by more than 1 s since the last reading | Counts it in `device_steps`; the reading stays in the series |

A host step is looked for first, and the first reading of a series is never a step. Each step
event gives its size in seconds. A step exactly at a threshold is not one, and
`with_thresholds` takes other thresholds. A host's clock being set matters because the fit cannot
tell it from drift: a correction of -1.4 s in a run of readings bent one fit from 1,020 ppm to
1,077 (DEV-844).

**After the host writes the device's clock**, it calls `rebaseline`: the write moves the offset,
so no earlier reading belongs in the fit. The readings go and the step counts stay. `reset` drops
both, for a new measurement.

**The readings as CSV** (`csv_rows`, or `csv_row` a row at a time): a row of names,
`host_iso,host_unix_s,device_unix_s,offset_s,rtt_ms,perf_monotonic_s`, then a row per reading.
The columns are:

- the host's time, as ISO 8601 in UTC to the millisecond;
- the host's clock and the device's, in seconds, to 3 and 5 places;
- the offset in seconds, to 3 places;
- the round trip in milliseconds;
- the monotonic clock in seconds, to 3 places.

A figure rounds a half away from zero. `csv_metadata_row` makes a `# name: value`
row to go before the names, so that a saved file says what it came from (the device, the link,
the fit). A value's line breaks become one space.

*Added in C ABI 50 (DEV-1833), in every binding (`ClockDriftMonitor`). Tests:
`tests/library/clock_drift.rs` and `tests/ffi/clock_drift.rs`. Not run on a device: the monitor
takes readings from the host and needs none.*

## Each streamed sample's time on the device's clock

With `set_sensor_clock_time` on, a stream gets the `RealTime` channel: ms since 1970 on the device's
clock, as log-and-stream-common's docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream. It is off by
default, and set before `connect`. `Timestamp` is unchanged, as the Java driver computes it.

The last clock read before the stream (`read_real_time_clock`) anchors it:

| Device | How the stream is placed |
|---|---|
| A Shimmer3R | Exactly: its packet timestamp is the low 24 bits of that clock. |
| A Shimmer3 | Estimated, from the read's midpoint against the packet with the least delay in the stream's first 500 ms of arrivals. Its first samples are held until then. The uncertainty is half the read's round trip. |
| Either, with no read or a clock never set | The first packet's arrival on the host's clock. |

A packet arrives with the read that carried its last byte. That holds with the link's checksums off
too, where the next frame's first byte is what confirms it (DEV-1646). A gap longer than half the
counter's period has its hidden wraps added back from the host's clock.

`timeline_values` says how the stream was placed. From C ABI 37 (DEV-1688) it also gives the
device's clock minus the host's, from the clock read: the value read against the host's clock at the
read's midpoint, give or take half its round trip. It is NaN on the host's clock.

*Added in C ABI 32 (DEV-1643). Tests: `tests/logandstream/timeline.rs` and four traces. The
estimated placement has run on Shimmer3s over BLE on 2026-12-01, each stream within its stated
uncertainty (`bindings/test-runs/2026-12-01-windows11-laptop-estimate-by-least-delay.md`).*

## Logging to the SD card

`start_logging` and `stop_logging` tell the device to log to its SD card, or to stop, as the Java
driver's `startSDLogging` and `stopSDLogging` do. Both go from READY or while streaming, but not
while a stream is starting or stopping.

### From READY

`start_logging` sets the device's clock first (SET_RWC), unless the device is known to be logging
already, then sends START_LOGGING_ONLY. `stop_logging` sends STOP_LOGGING_ONLY. The device then
logs on its own, the link stays READY, and each call ends with one LOGGING_RESULT.

### While streaming

The firmware adds a log to the running stream, or takes it away, and sends the command's ACK
between two packets. The library sends the command at once: START_LOGGING_ONLY alone, the clock not
set under a running stream. It takes the ACK from among the packets, on every link and in
every checksum mode. The state stays STREAMING and no packet is lost. A NACK ends a start not
complete, as does an ACK that has not come after 2 s, and the stream carries on.

### A start the device cannot carry out

Released firmware refuses neither the start nor the stop. It acknowledges a start it cannot carry
out (no SD card, a bad file, docked or on USB) all the same, so the device's STATUS says whether it
logs.

Firmware with SET_FEATURE's FEATURE_LOG_START_NACK (log-and-stream-common DEV-1701) NACKs such a
start instead, and starts nothing, for a link that asked. The handshake asks, with SET_FEATURE 4, 1
straight after SET_CRC, on firmware with SET_FEATURE: a Shimmer3 from LogAndStream v1.00.017, and a
Shimmer3R from v1.00.052 (DEV-1701). `set_log_start_nack(false)`, in Rust only, leaves it out.

A NACK of the opt-in means firmware without the feature, and the handshake goes on either way. A
COMMAND_RESULT says which, and `log_start_nack` says whether the link is in. Opted in, a refused
start ends not complete, and START_SDBT's STARTING goes back to READY
(`tests/logandstream/log_start_nack.rs`).

### Other rules

- **Unanswered:** a command left unanswered ends not complete and keeps the link, as the driver's
  ACK timer does.
- **While the device logs,** it refuses configuration, ExG and calibration writes, and each result
  says so.
- **A device found logging when the host connects keeps its clock.** The handshake reads the status
  (GET_STATUS) and sets the clock only if the device is not logging, as the Java driver does
  (`processInstreamResponse`). If the status does not come, the clock is left as it is. The library
  leaves out the driver's setting of the clock when a later status says it is not set (a device
  that stopped logging, say).

*Added in C ABI 8 (DEV-1339). Checked against the Java driver on both recorded units: what each call
sends, the logging state the driver takes after each ACK, after silence and after a status, and
whether the handshake's status sets the clock (54 cases, `tests/data/java_sd_logging.txt`). Run on
Shimmer3R-2F31 (v1.01.026) on 2026-11-13: logging started and stopped while streaming, 5 of 5, each
acknowledged (`bindings/test-runs/2026-11-13-windows11-laptop-event-audio-gaps-2f31.md`).*

### Streaming and logging together

`start_streaming_and_logging`, from READY, sends START_SDBT, as the Java driver's
`startDataLogAndStreaming` does. It goes as `start_streaming` goes: STARTING, its ACK, then
STREAMING. Its ACK is taken for logging too, as the driver takes it. The firmware starts each of the
two it can, so the device's STATUS says whether it logs.

`stop_streaming_and_logging` sends STOP_SDBT, as `stopStreamingAndLogging` does. The firmware takes
it as "stop whichever runs":

- while streaming, it goes as `stop_streaming` goes, whether the device logs or not;
- from READY, it stops logging alone and ends with one LOGGING_RESULT, as `stop_logging` does.

The firmware pushes no status after either. Every LogAndStream release has both, as the driver
sends them on any.

*Added in C ABI 19, in every binding. Checked against the recorded Shimmer3R's stream and a v0.1.0
Shimmer3 scripted after the firmware. Not yet run on a device.*

## The data-rate test

The data-rate test (SET_DATA_RATE_TEST) is the firmware's throughput test. From READY, the device
sends counter packets as fast as the link carries them for a given time. The library then reports
the rate (KiB/s), the packets missing by their counters, and the bytes not in a whole packet, and
hands the link back READY.

Its rules, above all finding the stop's ACK in a stream that the stop cuts mid-packet, were worked
out on the bench. The cases that decide them are traces.

## The factory test

`start_factory_test(suite)`, from READY, runs the firmware's factory self-test (SET_FACTORY_TEST).
The Java driver has no factory test over Bluetooth, so the firmware is the reference
(log-and-stream-common `Comms/shimmer_bt_uart.c` and `Test/shimmer_test.c`, and each platform's
`hal_FactoryTest.c`). The dock runs the same test ([the dock protocol](SHIMMER3_DOCKS.md#the-dock-protocol)).

| Suite | What it tests |
|---|---|
| 0 | Everything |
| 1 | The LEDs |
| 2 | The chips |
| 3 | The LEDs, walked through the device's operating states |

The everything and chips suites test the SD card by creating, writing, reading and deleting a file
on it. A suite the firmware would acknowledge and then print nothing for fails the protocol: any
above 3, and the LED states on a Shimmer3R before LogAndStream v1.00.031.

### Running a test

`start_factory_test` reads the device's status first (GET_STATUS). If it says the device is sensing,
the command is not sent, a DISCARDED says why, and the test ends refused. If the read goes
unanswered, the command is sent all the same, and a device that is sensing refuses it with its NACK.

The device acknowledges the command, then runs the suite with its main loop blocked and prints its
report on the link as plain text, not as packets. The library collects it from its TEST START line
to the end of its TEST END line, however the bytes arrive, and takes what follows that line as
replies. The state is FACTORY_TESTING meanwhile. The test ends with one FACTORY_TEST_RESULT:

- **complete;**
- **refused:** a NACK, while the device is sensing;
- **unanswered:** no ACK within 2 s;
- **incomplete:** not finished within its suite's time, or quiet for 10 s once started. What is left
  of a report given up is swallowed until it ends or the link is quiet, so that none of it is taken
  for replies;
- **the link lost.**

The result carries the suite, the verdict of the report's Overall Result line (the LED suites print
none), the failure mask that line prints, raw, and the report. Only that envelope is read; the
tests' own lines are left as printed.

*Added in C ABI 9 (DEV-1396); the status read first from C ABI 19. Checked with reports built from
what the firmware prints, after both recorded units' handshakes. Not yet run on a device.*

### The report as it comes

A FACTORY_TEST_REPORT_TEXT event comes for each read that adds to the report: the TEST START line
whole, once it has ended, then the text as it arrives, without the bytes that are not text. Joined
in order, the parts are the FACTORY_TEST_RESULT's report, which follows them, unchanged. None comes
for what is swallowed of a report given up.

A host that stops waiting for a test needs no call. The library keeps the link FACTORY_TESTING until
the report ends, goes quiet for 10 s after TEST START, or runs out its suite's time and the rest is
swallowed, as for one given up. The link is READY then.

*Added in C ABI 27, in every binding. Tests: `tests/logandstream/factory_test.rs`, against a device
scripted after the firmware; trace `factory_test_report_text`, and the `factory_test_*` traces
gained the report's parts and nothing else. Not yet run on a device.*

### Reading the report

`factory_test_report` reads the report line by line. In every binding it is `FactoryTestReport`: the
report's fields, then a record of fields per test, and the failed tests. It gives:

- **The board that printed it.** A Shimmer3R numbers its tests, S3R_TEST_00nn; a Shimmer3 numbers
  none.
- **Each test:** its number; which test it is, known by its words (a Shimmer3R line without words by
  its number); its verdict; its values; and its text.
  - The verdict is pass, fail, warning, not applicable, a line that reports without judging, or none
    where the report was cut mid-line. A test printed over several lines, as the ExG chips and the
    LED walk are, is one result with the worst of their verdicts.
  - The values are each rail's reading and limits, the temperatures, the LSE crystal's error, limit
    and caps, the charger's status, a chip's failure, and the model's name and SR revision, a GSR+
    board's included.
- **The MCU's lines**, a Shimmer3's stack high-water among them, and the I/O status.
- **The SD card's maker, size and date.** From firmware that prints them, also the card model its
  table matched and every field of the CID.
- **The Bluetooth module's version** as each module answers (a Shimmer3R's CYW20820, a Shimmer3's
  RN4678, RN42 or RN41), and a Shimmer3's Bluetooth fault counts.
- **The mask**, as printed and as the firmware meant it. Each bit of the meant mask is named through
  the numbers the report printed, or by print order where it printed none.

From LogAndStream v1.00.019, a Shimmer3R whose SD card fails its read and write adds 0x40 to the
mask before setting the SD test's bit. That sets a bit no test failed, or carries through the bits
above it. The meant mask takes it out.

Nothing is refused. Lines the firmware ran together are split, the degree sign is read however the
host decoded it, and a line no rule reads is kept as it came.

*Added in C ABI 19, in every binding. Checked with reports built from the firmware's source, and
malformed ones.*

## The Bluetooth module's version, the red LED, the SD configuration file and the MAC

Three commands and one property. Each command ends with one COMMAND_RESULT: complete, the command's
opcode, and a text. Unanswered from READY, each fails the protocol, as the Java driver drops the
connection.

- **`read_bluetooth_module_version`**, from READY, reads GET_BT_VERSION_STR. The text is the
  module's own, whole: an RN4678's banner on a Shimmer3, the IF820's version on a Shimmer3R. It is
  kept as the Java driver's `parseBtModuleVerBytes` keeps it, however the reply is split. The
  firmware also answers it while streaming, but not in-stream, so the library sends it from READY
  only. `bluetooth_module_label` (C ABI 48) names the module from that text the way every host
  shows it (below).
- **`toggle_led`** flips the firmware's red-LED override (TOGGLE_LED), from READY or while
  streaming, when its ACK is taken from among the packets. A toggle unanswered while streaming is
  given up after 2 s. There is no command to set it, but the STATUS carries it (red LED on), so a
  host reads the status and toggles if it differs.
- **`update_sd_log_config`** has the device rewrite the configuration file on its SD card
  (UPD_SDLOG_CFG). The device does so if its configuration has changed since the file was written,
  it has an SD card in and it is not docked. It refuses the command while logging.
- **`mac_address`** is the device's Bluetooth MAC from configuration bytes 224-229, as the Java
  driver's `getMacIdFromInfoMem` gives it (`E747AA7D2F31`). It is none for a unit not provisioned
  (all 0xFF), where the driver gives `FFFFFFFFFFFF`.

*Added in C ABI 10 (DEV-1397). Checked against the Java driver
(`tests/data/java_bt_version_mac_led.txt`) on the text it keeps from 22 replies on four firmware:
the recorded units', each module it knows, and bytes that are not UTF-8. Also checked: what it
sends, the red LED as it reads it from the status, the link kept or dropped when no reply comes,
and the MAC of 70 configurations on both platforms.*

## Reading the inquiry and the calibration dump again

A host that drives the device itself can make either read again on its own. Both hold CONFIGURING
so that nothing shares the link with them: the dump's buffer is the one a configuration write reads
back into.

- **`inquire`**, from READY, sends INQUIRY alone, as a configuration write's read-back ends. It takes
  the reply in as the handshake does: CONFIGURING, then READY, INITIALISED and one COMMAND_RESULT
  (0x01).
- **`read_calibration_dump`**, from READY, reads GET_CALIB_DUMP's pages alone, as the Java driver's
  `readCalibrationDump` does, and takes the dump in: CONFIGURING, then READY and one COMMAND_RESULT
  (0x9A). It is complete when a whole dump is held, not one whose length reads 0xFFFF, as an erased
  calibration memory's does. A Shimmer3 before LogAndStream v0.6.7, without the dump, is not sent it.

*Added in C ABI 27, in every binding. Tests: `tests/logandstream/session_calibration_writes.rs`,
against a device scripted after the firmware; traces `inquiry_asked_again`,
`calibration_dump_read_again` and `calibration_dump_read_again_erased`. Not yet run on a device.*

## Reconnecting after a lost link

A device out of range or switched off ends the link. A host reconnects by the platform's id for the
same device (BLE), or by reopening the same serial port (Classic), with no picker. The library gives
the policy around it (`src/common/reconnect.rs`, and `src/logandstream/stream_resume.rs` for
what to send once back):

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

TypeScript's session has an optional reconnect over it (`ReconnectingSession`). Still to come, on
DEV-1484: an optional reconnect in the other bindings' sessions, and the setting in each Capture app.

*In the C ABI from 33 (DEV-1484): `reconnector_*` and `plan_stream_resume`, wrapped in every
binding. Tests: `tests/logandstream/reconnect.rs` holds the cases, and its reconnect traces hold
every binding to them.*

## The Bluetooth module's update (Shimmer3R)

A Shimmer3R's IF820 module (an Infineon CYW20820 running EZ-Serial) can be updated over BLE,
through Infineon's OTA firmware upgrade service (`wiced_bt_ota_firmware_upgrade`). The service is
two GATT characteristics beside the Shimmer byte stream: a control point, which takes commands and
notifies one status byte, and a data characteristic. The Shimmer3R's MCU cannot reflash the module,
since it reaches only the module's PUART, so the host does it, on the BLE link it is already
connected on. The Java driver has none of it.

`If820Update` (`src/if820/mod.rs`) runs one update with no I/O, as `SdDownload` runs a download.
Calls come in (`opened`, `open_failed`, `written`, `status`, `link_lost`, `cancel`, `due`), and
steps go out (`Open`, `Reconnect`, `Drop`, `Write` to a characteristic, `Progress`, `Status`,
`Finished`).

### The sequence

PREPARE_DOWNLOAD, then DOWNLOAD with the image's size (u32, little-endian). Then the image goes to
the data characteristic in chunks, each written with response, and last comes VERIFY with the
image's CRC-32/IEEE. Each command waits for one status, and any status but OK ends the update.
CONTINUE and MORE_DATA are flow-control hints: they are taken mid-transfer, and never as a command's
answer.

### The chunk size

How large a write the module takes depends on the radio packet the link agreed, which no host API
reports: 512 bytes after a power-on, and 63 after a soft reset. A write too large is not refused but
never answered, and the link stalls. So:

- The update starts at 512.
- A first write refused, on a link still up, is ABORTed, and the update starts again at 63 on the
  same link.
- A first write unanswered for 4 s, or lost with the link, means the link has stalled. The link is
  dropped and reconnected, and the update goes on at the next size. Reconnecting has five tries,
  each 2 s after the last and each bounded at 10 s. The tries are numbered, so one given up on that
  ends late is not taken.
- 20 bytes, which the default MTU takes, is the last size.

### Time limits, cancelling and the end

- **Time limits.** Opening the service, each write and each answer get 10 s, and VERIFY's answer
  30 s. A write unanswered drops the link. An answer that does not come drops it too, after ABORT,
  so that no late answer reaches a later update. A refusal is a whole answer, and the link is kept.
- **Before VERIFY,** a failure or a cancel sends ABORT on a link that is up, and the module keeps
  its firmware. An ABORT not taken within 500 ms means the link has stalled, and it is dropped. A
  cancel with a write under way waits up to 500 ms for the write to settle, then sends ABORT, or
  drops the link if the write does not settle.
- **After VERIFY,** the module may already be switching images, which ABORT cannot undo. So a
  cancel has no effect, and the update runs to its end. A failure without a status means the module
  may have taken the image: read its version back.
- **The end.** A good VERIFY resets the module, which drops the link. From v1.01.022 the MCU then
  reboots and reads the module's new version.
- **Beside a stream.** The session refuses to start streaming while an update runs, and refuses the
  update while a stream start awaits its ACK.

### Which sensor, and which module

- **`unsupported`** allows a Shimmer3R on LogAndStream v1.01.022 or later. That is the first release
  that recovers by itself once the module restarts on a new image, and the first to repair the SPP
  MTU that an update to v1.4.18.x leaves broken. A sensor whose versions are not known is refused.
- **`module_version`** reads the IF820's banner, as GET_BT_VERSION_STR returns it
  (`CYW20820 app=v01.04.18.18, …`).
- **`update_available`** offers an image only to an older IF820, never to another module.
- **`module_build`** reads the Infineon test build an IF820 runs (C ABI 48). Every build of one
  EZ-Serial version reports the same version: test_249, test_250 and the public release all answer
  `app=v01.04.18.18`. From LogAndStream v1.01.027 a Shimmer3R adds the name its module's boot
  banner gives (`…, hardware=0x50, build=test_249`). A public release has none, and neither does a
  module on earlier firmware, so it reads as a public release.
- **`update_offered`** (C ABI 48) takes an image's version, its build (none for a public release)
  and the builds of its own version it replaces, "release" for the public one. An older version is
  always offered it, and a newer one never. The same version is offered it only when the build the
  module runs is listed and is not the image's own. Test builds' names can't be put in order, so
  the image says what it replaces. `update_available` is `update_offered` with no build and an
  empty list.
- **`update_installed`** (C ABI 48) says when the module runs an image: a newer version, or the
  same version and the same build. A host reads the module's version back once an update has run,
  and the same version on another build is the old image still running.
- **`unsupported_for`** (C ABI 48) is `unsupported` for an image that may be a test build. A test
  build's image needs LogAndStream v1.01.027 or later (BUILD_NOT_REPORTED), the first that names
  the build. On earlier firmware a module on that build reads as the public release, so the update
  would be offered again once it had run.
- **`if820_crc32`** is the CRC-32 the update's VERIFY carries, for a host that checks a downloaded
  image against the CRC its source gives before it sends it (C ABI 47).
- **`if820_unsupported_reason`** gives why a device's module may not be updated as a code (C ABI
  47): the versions are not known yet, the device is not a Shimmer3R, its firmware is not
  LogAndStream, or its LogAndStream is before v1.01.022. A firmware update mends the last two, so
  a host can offer one for those and not for the others. `if820_unsupported` is the same reason in
  words. `if820_unsupported_reason_for` and `if820_unsupported_for` (C ABI 48) add BUILD_NOT_REPORTED,
  for a test build's image, which a firmware update mends too.

### The module's label

`logandstream_bluetooth_module_label` (and the dock's, C ABI 48) names the module from
`read_bluetooth_module_version`'s text, so that every app shows it the same way
(`src/logandstream/bluetooth_module.rs`):

| Module | Text | Label |
|---|---|---|
| IF820, a public release | `CYW20820 app=v01.04.18.18, stack=…` | `IF820 v1.4.18.18` |
| IF820, a test build | `…, hardware=0x50, build=test_249` | `IF820 v1.4.18.18 test_249` |
| RN42 | `Ver 4.77 RN-42 01/05/10 …` | `RN42 v4.77` |
| RN4678 | `RN4678 V1.23 06/30/2021 …` | `RN4678 v1.23` |

- **The module's name, not its chip's.** The IF820 is Ezurio's module around Infineon's CYW20820,
  as the RN modules are Microchip's. Its version is written as Ezurio writes it, without the
  firmware's zero padding.
- **The RN modules** are the Java driver's table (`BluetoothModuleVersionDetails`): the first row
  whose banner the text contains wins, so an RN42 on 4.77 is not taken for an RN41.
- **A text no rule knows** is shown as it came, on one line: its line breaks and runs of spaces
  become one space, and the NULs a fixed buffer leaves are dropped.
- **An empty text** is no label: the firmware read no module.

### The update in the C ABI

Through the C ABI it is a handle of its own (`shimmer_host_core_if820_update_*`), fed what a link's
update channel reports and drained of its steps, with `if820_unsupported`,
`if820_unsupported_reason`, `if820_module_version`, `if820_update_available` and `if820_crc32`.
C ABI 48 adds `if820_module_build`, `if820_update_offered`, `if820_update_installed`,
`if820_unsupported_reason_for` and `if820_unsupported_for`. The BLE links of TypeScript (Web Bluetooth), Swift (CoreBluetooth) and
Python (bleak) reach the service, and their sessions run the update (`bindings/HOST.md`). The
TypeScript and Swift Capture apps have an update view.

*Added in C ABI 16 (DEV-1134). Tests: `tests/if820/main.rs` drives it against a module scripted
after the service; 17 traces carry it to every binding. Not yet run on a device.*

### Not yet supported

- **No module image is bundled** anywhere: an app takes one from a file the user picks.
- **The image is not checked** beyond its size, because the module checks it at VERIFY.
- **Signed images** (the secure service) are sent the same way. Nothing is known yet of the checks
  they carry.

## On real units

### BLE on Windows

Both devices streamed 10 s at 51.2 Hz with none missing by device timestamp, through the Rust host
(`tools/ble-device-test`, over the Java driver's `shimmerble` transport) and the Python binding
(`bindings/python/examples/stream_ble.py`, over bleak):

- Shimmer3R-2F31: about 517 samples, handshake 750 ms.
- Shimmer3-3E36: about 520, 900 ms.

At rest the Shimmer3R reads 9.64-9.67 m/s^2 and the Shimmer3 11.25-11.28. Both units hold only
nominal calibration, and the Java driver reads the same.

The data-rate test, 5 s each, none missing:

| Unit | Over `shimmerble` | Through the Python binding over bleak |
|---|---|---|
| Shimmer3R-2F31 | 88.4 KiB/s (MTU 517) | 85.3 KiB/s |
| Shimmer3-3E36 | 3.06 KiB/s (MTU 160), about 1.2 KB still arriving 350 ms after the stop | 5.30 KiB/s |

Run it with `cargo run --release -- <name> 5 --rate-test` in `tools/ble-device-test`, or
`examples/stream_ble.py <name> 5 --rate-test` in the Python binding. The Shimmer3's difference is
the subscription: bleak takes its data characteristic's notifications, while btleplug on Windows
takes its indications, each acknowledged before the next can be sent.

### BLE on macOS

Through the Swift binding over CoreBluetooth (`hil/swift-ble`), with the HIL's checks, both units
passed `stream.rest`, `link.start_on_connected`, `stream.in_stream` and `link.reconnect_loop`:

- Shimmer3R-86F8: IF820 CYSPP, MTU 515, LogAndStream v1.01.025, 51.2 Hz.
- Shimmer3-3E36: RN4678, MTU 160, v1.01.009, 256 Hz.

None was missing but 2 Shimmer3 samples, where its in-stream replies came (DEV-1297). The
Shimmer3's data-rate test passed at 4.8-6.7 KiB/s, stopping 276 ms after the stop.

The Shimmer3R's did not stop when it was the first thing run on a new connection, 13 runs in 13
(DEV-1392). CoreBluetooth sent SET_DATA_RATE_TEST 0 on time, the host was never more than 3 ms
behind, and the CYSPP RX flow characteristic never changed. Even so, the unit went on sending at about
20-30 KiB/s for the 12 s it was listened to after the stop, until the link closed. Through the
Python binding over bleak on the same Mac, the same (3 of those 13, the unit charging): not the
Swift link, and not the battery. Run after a 10 s stream and its stop on the same connection (the
Capture app's check), it stopped normally, 3 runs in 3, at 16-20 KiB/s, the rate that check had
measured on this unit. So it is not the link's throughput either, but something a stream's start
and stop resets.

### Bluetooth Classic

Over Bluetooth Classic (the serial port Windows makes for a paired device), with nothing changed:

- **A Shimmer3R** (ECG/EMG/Resp, LogAndStream v1.01.021) streamed 10 s with none missing, and ran
  the data-rate test at 55.6 KiB/s, against 15.6 KiB/s over BLE on the same unit.
- **A Shimmer3** (Shimmer3-3E36: GSR+, LogAndStream v1.01.005, an RN4678 module, so BLE as well)
  streamed 10 s at 256 Hz with none missing, and ran the data-rate test at 33.8 KiB/s, against
  5.3 KiB/s over BLE through bleak. Right after it was paired, it answered nothing over Classic for
  a few minutes, and BLE was unreliable meanwhile. From then on both worked every time.

Shimmer Capture (`bindings/python/examples/capture`) streams several devices at once over either: a
Shimmer3R over BLE and another over Classic, 15 s at 51.2 Hz each, none missing, each CSV row for
row as received.

In LogAndStream Capture, the Shimmer3 over Classic ran beside a Shimmer3R over BLE, both at 256 Hz
for 15 s. The Shimmer3R lost no samples (each within 45 ms), while the Shimmer3 lost 2, 12 and 86 in
three runs (97.7-99.9% reception, up to 458 ms late). With both running the data-rate test at once,
Classic carried 11.9-13.3 KiB/s and BLE 59.3-59.7 KiB/s: on this PC's shared radio, Classic gets
the smaller share.

### The handshake's first command, sent twice

In that same Capture setup, once in two runs, the Shimmer3R's first command over BLE
(GET_SHIMMER_VERSION_COMMAND_NEW, 0x3F) went unanswered for its 2 s, and the connection failed. So
the handshake sends that command once more before it fails, as the Java driver also asks again
(with the deprecated GET_SHIMMER_VERSION) rather than give up.

It does so whenever the reply has not come, even after an ACK, which may be a late one to the
optional SET_CRC_OFF before it (sent when the handshake found the device still streaming). If the
first sending's reply was only late, the device answers both. The first reply is taken, and the
second, arriving where the next command's is awaited, is dropped.

*Traces: `the_first_command_*`, `a_late_reply_to_the_first_command_*` and
`a_late_ack_to_checksums_off_*`.*
