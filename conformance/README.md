# Conformance traces

How every binding shows it drives the core exactly as the core itself does, on every OS.

A trace records a run of the protocol: every call made into it, with the time on both clocks, and
everything that call produced (the writes, the events with every sample value to the last bit, the
next deadline). An SD trace records the same of an SD data file's reader: every chunk of the file
passed in, and the events each produced; a module update trace, of a Shimmer3R's Bluetooth module
update: every call into it, the steps each produced, and its next deadline; a dock trace, of the
dock protocol over a USB port: every call and query, and everything each produced; a smart dock
trace, of a multi-slot dock's own protocol on its command port, and of the dock protocol on its
Shimmer's UART: every call into either, and everything each produced; a Span trace, of the
NeuroLynQ Span over its USB port: every call and query, and everything each produced; an SD
session trace, of an
SD session's reader: the files chosen, each file started and its bytes passed in, and the events
each produced; a factory report trace, of the factory test report readers: each report's text,
and every record and failed test read from it; a file records trace, of the readers of the files
written beside a data file (an event file, an audio WAV's header, an audio fingerprint file): each
file's bytes, and every record read from it, or why it does not read; a button mode trace, of the
calls that show configuration byte 232's button mode as two settings: each call and what it gave;
a Verisense session trace, of a Verisense on one
link: every call into it and into its connection's retries, and everything each produced; a
Verisense DFU trace, of a Verisense's firmware update: every call into an attempt, a buttonless
entry or the attempts, and the steps each produced; a reconnect trace, of one reconnect after a
lost link (ABI 33): every call into it, the steps each produced, its deadline, tries and outcome,
and the plans for what to send once back. The Verisense vectors (`verisense/`, below) do
the same for a Verisense's own protocol: each request built, notifications joined, each payload
read, each operational configuration edited, each streamed data payload decoded, each logged file
read and each calibration blob read, and a host's utilities (its names, PINs and file names),
with what each gave. A binding passes when replaying each trace
and each vector file through its own API reproduces every line exactly. The traces are the specification of the interface's behaviour; the C header
(`include/shimmer_host_core.h`) is the specification of its form.

The traces in `traces/` are written by the core's Rust tests (`tests/logandstream/protocol.rs`,
`tests/logandstream/replay.rs`, `tests/logandstream/data_rate.rs`, `tests/logandstream/battery.rs`,
`tests/logandstream/status.rs`, `tests/logandstream/config_write.rs`,
`tests/logandstream/config_write_exg.rs`, `tests/logandstream/session_calibration_writes.rs`,
`tests/logandstream/sd_logging.rs`, `tests/logandstream/factory_test.rs`,
`tests/logandstream/command_results.rs`, `tests/logandstream/mac_address.rs`,
`tests/logandstream/calibration_read.rs`, `tests/if820/main.rs`, `tests/logandstream/dock.rs`,
`tests/smartdock/main.rs`, `tests/logandstream/sd_data_file.rs`,
`tests/logandstream/older_firmware_handshake.rs`, `tests/logandstream/older_firmware_timestamps.rs`,
`tests/logandstream/factory_test_after_status_read.rs`,
`tests/logandstream/streaming_and_logging.rs`, `tests/logandstream/sd_session.rs`,
`tests/logandstream/factory_test_report.rs`, `tests/verisense/session.rs`, `tests/verisense/dfu.rs`,
`tests/verisense/factory_test_report.rs`, `tests/logandstream/crc_mode.rs`,
`tests/logandstream/memory_by_address.rs`, `tests/logandstream/older_firmware_configuration.rs`,
`tests/logandstream/event_channel.rs`, `tests/logandstream/audio.rs`,
`tests/logandstream/sound_level.rs`, `tests/verisense/session_operations.rs`,
`tests/verisense/factory_test_run.rs`, `tests/logandstream/expansion_board.rs`,
`tests/logandstream/inquiry_and_status_bytes.rs`, `tests/neurolynq/span.rs`), which also check the
core against the Java driver's own output (see `tests/data/README.md`). They are regenerated, when
the core's behaviour changes on purpose, with `SHIMMER_UPDATE_TRACES=1 cargo test`; otherwise those
tests fail if a trace differs.

`traces/` has a folder for each product family, as the library's modules do
(`docs/ARCHITECTURE.md`). A trace's kind, its first line, decides which:

| Folder | Traces |
|---|---|
| `logandstream/` | A Shimmer3's and Shimmer3R's, and their single docks': protocol, SD, SD session, file records, button mode, dock and factory report traces |
| `verisense/` | A Verisense's session and DFU traces, and its factory reports (`factory_report_verisense_*`) |
| `smartdock/` | The Consensys Base6's and Base15's: smart dock traces |
| `if820/` | A Shimmer3R's Bluetooth module update |
| `neurolynq/` | The NeuroLynQ Span's |
| `common/` | The reconnector's, which every family's links use |

A trace's file name is unique across the folders, so a test can find a trace by its name alone.
Each binding replays every folder's traces. `tests/library/trace_folders.rs` fails on a trace in the
wrong folder, on a file outside the family folders, and on two traces with one name.

`library-traces/` holds the traces of calls the library has and the C ABI does not carry yet, in
the same formats. No binding replays the Verisense ones, and Python, Java and C# replay the LSL one. They move to `traces/<family>/` with the C ABI that carries their
calls. The recorded sensor (`bindings/HOST.md`) answers from them as from any trace. Today they are
the Verisense session's queries (`tests/verisense/session_queries.rs`) and the LSL stream clock
(`tests/library/stream_clock.rs`), whose C ABI calls (ABI 51) only Python, Java and C# wrap so far, and their `test_lsl.py`, `LslTest` and `LslTests` replay it. It moves to `traces/` when every binding does, because each one's replay asserts on a header it does not know:

| Library trace | What it covers |
|---|---|
| `verisense_session_status_read` | STATUS twice, the battery as measured once this connection both times, then STATUS2 twice, each measured afresh |
| `verisense_session_clock_read_and_set` | The clock read, set an hour ahead and ACKed, and read back; a time before 1970 not sent |
| `verisense_session_ble_link` | The BLE link's parameters read, its optimisation asked for (answered with the link as it still is, and what was asked for), and read again as the updates left it; then a unit on v1.04.022, neither sent |
| `verisense_session_queries_not_complete` | STATUS2 refused (NACK), the clock read unanswered for 3 s, and the link lost with a BLE link read under way |
| `verisense_session_host_view` | What a host does on connecting to a Verisense, in its order, for the recorded sensor to answer each request as often as a host asks it: the bootstrap; STATUS2, the clock, the BLE link and the calibration read; the link optimised twice and read until it settles; STATUS2 twice more, the battery a little lower each time; and the clock set and read back |
| `lsl_stream_clock` | The LSL stream's clock (`StreamClock`, a stream clock trace, below; `tests/library/stream_clock.rs`, C ABI 51): a default clock on 70 s of a 16 Hz link that drifts 80 ppm slow, arrives in bursts of 4 and stalls for 3 s (1,120 stamps, the drift fitted once the blocks span 30 s, the first second of each stream not yet warmed up); a packet repeated (5 ms back: not a restart, the clock keeps its fit); the device restarting (its clock goes back by more than a second, which starts the clock afresh); a clock offset of 250 ms set (every stamp after it earlier, kept through a reset) and taken off again; a reset; then a clock with the host's own settings (`newparams`) on 30 s of a link 50 ppm fast. Every stamp, and the offset and drift after it, to the last bit. `tests/ffi/abi.rs` replays it through the C ABI, Python's `tests/test_lsl.py`, Java's `LslTest` and C#'s `LslTests` through `StreamClock` |

| Trace | What it covers |
|---|---|
| `shimmer3r_session`, `shimmer3_session` | A whole recorded session replayed: the handshake against the real device's replies, then 10 s of streaming; every sample's 31 values |
| `shimmer3r_session_corrupted_packet` | The same Shimmer3R session with one byte of the stream corrupted: one packet dropped and reported, decoding resumes |
| `data_rate_test*` | The data-rate test after the recorded Shimmer3R handshake (`tests/logandstream/data_rate.rs`): a whole run and hand-back, a refusal, a stop's ACK that looks like test data, a lost link, a device that does not stop, an unanswered start, and misuse |
| `battery_read_*` | The battery read after the recorded Shimmer3R handshake (`tests/logandstream/battery.rs`), each reply a BATTERY event: a minute in READY, while streaming, a reply that never comes, and `read_battery` while READY and while streaming |
| `status_read_*`, `status_pushed_*`, `battery_and_status_read_while_streaming` | The status (`tests/logandstream/status.rs`), each reply a STATUS event. Keeping a READY link awake with GET_STATUS: every 5 s of quiet, a Shimmer3's one status byte, an unanswered read, none while streaming unless asked, 5 s from a data-rate test's stop. `read_status` while READY, while streaming (answered or not), and asked while starting. A status the device pushes unasked, while READY and while streaming. Late in-stream replies reported rather than taken for another command's ACK or reply, or framed between packets while streaming; battery and status replies in either order |
| `config_sampling_rate_*` | Setting the sampling rate after the recorded Shimmer3R handshake (`tests/logandstream/config_write.rs`), against a device simulated from the recording: the changed chunk written, the pause, the read-back and INITIALISED again; a rate the device has; a device logging to its SD card refusing it; a lost link; misuse |
| `config_sensor_turned_on`, `config_gsr_range`, `config_expansion_power`, `config_corrected_by_the_device` | Configurations edited from the recorded Shimmer3R's own and written (`tests/logandstream/config_write.rs`): a sensor turned on, a GSR range, GSR turning the expansion power on with it, and bytes the device corrects (the firmware's GSR rule) reported with the count it stored otherwise |
| `exg_registers_written` | Both ExG chips' registers written (SET_EXG_REGS) and the configuration read back (`tests/logandstream/config_write_exg.rs`) |
| `calibration_written`, `calibration_not_a_number`, `clock_read_and_set` | One sensor's calibration written as the device's whole calibration dump with it set, and one refused at once as not a number; the device's clock read (a REAL_TIME_CLOCK event) and set (`tests/logandstream/session_calibration_writes.rs`) |
| `clock_set_to_a_given_time` | The device's clock set to a time the host gives (`setclockat`, C ABI 27; `tests/logandstream/session_calibration_writes.rs`), after the recorded Shimmer3R handshake: 2026-01-01 00:00:00.123 UTC, SET_RWC with that time's ticks as the Java driver's writeRealWorldClock converts it, acknowledged with no event; then the same set behind a clock read still on its way, sent unchanged once the read is answered |
| `inquiry_asked_again` | The inquiry asked again on its own (`inquire`, C ABI 27; `tests/logandstream/session_calibration_writes.rs`): INQUIRY alone, CONFIGURING, then READY, INITIALISED and a COMMAND_RESULT (0x01) saying the reply is the one held before; then the device's divider halved by another host, the inquiry asked again, the sampling rate twice what it was and the result saying the channels are as the reply gives them; `inquiry` asked after each |
| `calibration_dump_read_again`, `calibration_dump_read_again_erased` | The calibration dump read again on its own (`readcalibdump`, C ABI 27; `tests/logandstream/session_calibration_writes.rs`): GET_CALIB_DUMP's four pages alone, CONFIGURING, then READY and a COMMAND_RESULT (0x9A), complete, with `calibdump` before and after (the gyro's calibration another host wrote, taken in); and a dump whose length reads 0xFFFF, its first page alone read, the result not complete and `calibdump` none |
| `handshake_crc_two_bytes`, `handshake_crc_off` | The checksum mode the handshake turns on, chosen before `connect` (`handshakecrc 2` and `handshakecrc 0`, C ABI 28; `tests/logandstream/crc_mode.rs`): the recorded Shimmer3R handshake with SET_CRC sent once with 2, or with 0 and its ACK a bare 0xFF, and every reply from it framed for that mode; `crc` then gives 2 or 0 with no failures; a status read and three packets of a stream after it, framed in that mode |
| `log_start_nack_opted_in_shimmer3r`, `log_start_nack_opted_in_shimmer3`, `log_start_nack_opted_in_start_sdbt_refused`, `log_start_nack_refused_by_firmware`, `log_start_nack_unanswered` | The handshake's opt-in to the NACK for a log start the device cannot carry out (`tests/logandstream/log_start_nack.rs`): SET_FEATURE with FEATURE_LOG_START_NACK and 1 (`b70401`) straight after SET_CRC, to firmware with SET_FEATURE (a Shimmer3 from LogAndStream v1.00.017, a Shimmer3R from v1.00.052). Acknowledged, a COMMAND_RESULT (0xB7) says the link is opted in, and a START_LOGGING_ONLY or START_SDBT then NACKed ends with a LOGGING_RESULT not complete, START_SDBT's STARTING going back to READY; NACKed, as by every released firmware, a COMMAND_RESULT, complete, says the firmware does not have it; unanswered, a DISCARDED after one command timeout, and the handshake goes on |
| `auto_clock_off` | The clock the core sets on its own turned off before `connect` (`autoclock 0`, C ABI 27; `tests/logandstream/sd_logging.rs`): the recorded Shimmer3R handshake without its SET_RWC, a logging start from READY that is START_LOGGING_ONLY alone, and then the host's own `setclock`, sent |
| `logging_started`, `logging_stopped`, `logging_start_unanswered`, `config_refused_while_logging`, `connected_while_logging`, `connected_status_unanswered` | SD logging (`tests/logandstream/sd_logging.rs`): started (the clock set, then the start, a LOGGING_RESULT, and the status read showing it), stopped on a device its status shows logging, a start left unanswered (the result not complete, the link kept READY), a configuration write the logging device refuses, then takes once logging stops; and the handshake with a device already logging (its clock not set) and with its status read unanswered (the clock left, the handshake carried on) |
| `factory_test_*` | The firmware's factory self-test (`tests/logandstream/factory_test.rs`, `tests/logandstream/factory_test_after_status_read.rs`), after the recorded handshakes, the device's status read first and answered at once, idle, unless said otherwise: each suite refused on the status of a device logging to its SD card, the command not sent; a device logging unknown to the host refused on its status; a test run after a status read unanswered; a Shimmer3R's chips suite passed, delivered a write at a time with the ACK and its checksum in the first read; everything failed, with the firmware's mask; the LEDs suite, with no verdict; a Shimmer3's chips suite; a report cut into 20-byte reads with a status pushed after its TEST END line in the same read; no ACK; a report past its suite's time, then swallowed to its end; one that goes quiet; a lost link; a suite the firmware does not run; and the LED states refused on a Shimmer3R before v1.00.031. From C ABI 27 each report also comes as `factorytestreporttext` events, one for each read that added to it, before its result; `factory_test_report_text` adds a line of noise and a byte that is not text before TEST START, and the TEST START line cut across two reads |
| `streaming_and_logging_*` | Streaming and logging together (`tests/logandstream/streaming_and_logging.rs`), after the recorded Shimmer3R handshake: the combined start, its ACK with the first packets, and the combined stop and its ACK; and the combined stop from READY on a device logging alone, which ends with a LOGGING_RESULT |
| `calibrations_read` | The device's calibrations (`tests/logandstream/calibration_read.rs`): none before the recorded Shimmer3R's handshake, then every one it has, by sensor ID then range, each named and with the calibration in force and the defaults |
| `bt_version_read*`, `red_led_*`, `sd_log_config_*`, `mac_address_*` | The commands with a COMMAND_RESULT and the MAC address (`tests/logandstream/command_results.rs`, `tests/logandstream/mac_address.rs`): the Bluetooth module's version as the recorded Shimmer3R sent it, in two notifications, and cut into pieces, and unanswered; the red LED toggled between two status reads, while streaming (its ACK among the packets), then a stop (the two ACKs in turn), unanswered from READY and while streaming; the SD configuration file update acknowledged, refused while logging, and unanswered; the MAC before and after the recorded handshake, and of a unit not provisioned |
| `sd_free_space*`, `sd_list_directory_paged`, `sd_file_info`, `sd_delete`, `sd_download_*`, `sd_refused_*`, `sd_paths_refused`, `sd_host_paths_refused`, `sd_backup_path`, `sd_card_browsed` | The SD card over Bluetooth (`tests/logandstream/sd_transfer.rs`), after the recorded Shimmer3R handshake against a card scripted after the firmware: the free space, and unanswered; a directory listed 16 entries at a time with a name cut at 64 characters, the card's root, and a path not there; a file's details, a directory's, and a file not there; a delete inside `data/`, and one outside refused; a file downloaded in two windows, resumed from an offset, a block that fails its CRC and one missing (each asked for again), a stalled window superseded, the last download's late frame passed over, three re-reads in a row and a fourth failure, not found, docked mid-window, aborted (answered, and after the wait; the abort's ACK before the window's status frame and after it, each followed by a status read that gets its own reply; a status frame and no ACK, ended after the wait; an abort that crosses the end of the file, complete and still taking its ACK; a frame that fails its CRC while aborting, not asked for again), a read's ACK after its window's last frame, waiting for a status read in flight and aborted before it was sent, unacknowledged, and the link lost; a busy device's refusals; a Shimmer3, v1.01.010 and bad paths refused unsent; a listing that names entries no host file can have (`..`, a `/`, a `\` or a `:` in one), each kept but flagged as one that cannot be opened by its name, and a download, a delete and a backup path of a path that would leave the host's folder refused, unsent and empty; where a downloaded file goes for Consensys; and what the Capture apps do in their SD card view (`bindings/CAPTURE.md`), which their recorded sensor answers |
| `sd_card_companions` | What the Capture apps add to `sd_card_browsed`'s in their SD card view for the files written beside a data file (`bindings/CAPTURE.md`; `tests/logandstream/sd_transfer.rs`), which their recorded sensor answers, this trace after that one in its list: the recorded Shimmer3R's handshake with the firmware version set to v1.01.026, as `events_and_audio_view` has it; `probeaudio` and `probeevents`, both yes; the card `sd_card_browsed` had with the `events/` and `audio/` trees the firmware writes beside it, its session counter carrying on from that trace's two reads: `events/DefaultTrial_1790927000/Shimmer_2F31-000` listed (two event files) and the same session's folder under `audio/` not found (FR_NO_PATH), as that trace's download with Consensys backup layout on lists them; then, with the layout off, `data/Trial_00` and its `Shimmer_2F31-000` listed, that session's folders under `events/` and `audio/` listed (the audio files in the card's order, not the order they are downloaded in), each of its two logged files downloaded followed by its event file (the event channel's worked example), its WAV and its fingerprint file (packed as the firmware packs them), and the eight deleted in that order, then the session's folders under `data/`, `events/` and `audio/` and the trial's under `data/` |
| `names_*`, `reboot_on_disconnect_armed` | The device's names (`tests/logandstream/names.rs`), after the recorded handshakes against an EEPROM scripted after the firmware: the stock record read, a blank one and a corrupted one read (not valid, and why), a read unanswered, one whose reply comes in 42-byte BLE notifications, one whose reply stops after the first; a write read back (on a Shimmer3 too), the stock names restored, a write refused while logging (NACK, no read-back), one not read back, one cut short by the link; names refused unsent (empty, too long, not printable ASCII, a comma, a Shimmer3's BLE prefix over 8); a Shimmer3R before v1.01.009 and a Shimmer3 on v1.01.003 refused; each name's limit, problem, preview and stock name on both platforms; the reboot on disconnect armed, disarmed and refused |
| `status_pushed_ahead_of_the_hardware_version`, `replies_and_pushes_in_one_read`, `status_answer_short_of_a_byte`, `shimmer3_status_read_while_streaming`, `reads_asked_while_stopping`, `stop_unacknowledged`, `inquiry_reply_cut_short`, `packets_before_the_start_ack`, `checksums_kept_across_a_stop`, `checksums_off_unanswered`, `status_push_on_v1_00_049`, `data_rate_test_status_lookalike_after_the_stop`; `sd_tcxo_real_time`, `sd_a_record_reordered_after_a_wrap`, `sd_shimmer3r_high_g_accel` | The firmware's edge cases in framing, sequencing, status and the data-rate test (`tests/logandstream/framing.rs`, `tests/logandstream/sequencing.rs`, `tests/logandstream/status_battery.rs`, `tests/logandstream/data_rate_links.rs`), and in SD data files (`tests/logandstream/sd_data_file_cases.rs`): status pushes and replies in one read, a status answer a byte short, a Shimmer3's status read while streaming, reads asked while stopping, a stop never ACKed, an inquiry reply cut short, packets before the start ACK, checksums kept across a stop, an unanswered SET_CRC off, a status push on v1.00.049, test bytes after a data-rate stop that look like a status push; SD: a TCXO's real time, a record reordered after a wrap, a Shimmer3R's high-g accel at its default calibration |
| the others | One each per protocol test: settling, a device left streaming, timeouts, the first command sent again, with a late reply to it or a late ACK before it, unsupported hardware and firmware, the BMP581 rule, a lost link, misuse |
| `pressure_raw_only_refused`, `pressure_raw_only_unanswered`, `pressure_raw_only_refused_shimmer3r` | A firmware that will not serve the pressure sensor's coefficients (`tests/logandstream/pressure_coefficients_unserved.rs`): a Shimmer3 on v0.16.6 streaming its BMP180, scripted after the firmware, that refuses GET_PRESSURE_CALIBRATION_COEFFICIENTS (NACK) and one that does not answer it, the handshake going on at once and after its 2 s, each with a DISCARDED event and three packets whose pressure and temperature are raw only, the calibrated values NaN; and the recorded Shimmer3R handshake with the command refused, which sends the commands it sends when the coefficients come |
| `crc_mode_*` | The link's checksum mode (`tests/logandstream/crc_mode.rs`, C ABI 21), after the recorded Shimmer3R handshake, the device answering in the mode it is in: off, two bytes and one byte each sent, acknowledged in the new mode and a status read framed in it, `crc` asked after each; two bytes and a mode above 2 refused unsent on v1.00.030, one byte then sent; and the frames that fail their checksum counted once each, a damaged packet and a damaged pushed status while streaming, and a reply to a command, then nothing counted with checksums off |
| `calibration_dump_applied_again*` | The calibration dump applied again (`tests/logandstream/session_calibration_writes.rs`, C ABI 21): UPD_CALIB_DUMP acknowledged, then the configuration, the dump and the channels read back, one configuration byte changed; and refused (NACK) while the device logs, what it holds still read back |
| `memory_*` | Memory by address (`tests/logandstream/memory_by_address.rs`, C ABI 21), after the recorded Shimmer3R handshake: 200 bytes of the configuration memory read in two chunks at their addresses, `memoryread` asked before and after; one byte written into it as a configuration write; the expansion board's EEPROM read over the name record and written in three chunks; a write refused (NACK) mid-way, the chunk before it kept; and a read outside the memory failing the protocol unsent |
| `older_configuration_*` | A Shimmer3 before LogAndStream v0.5.4 configured by its settings' own commands (`tests/logandstream/older_firmware_configuration.rs`, C ABI 21), against the scripted older device: its settings asked (`olderconfig`) and written as twelve commands in the Java driver's order, then an inquiry, and asked again; a command refused (NACK), the rest not sent and the settings read back; and the boundary, v0.5.3 written by SET_GSR_RANGE and an inquiry, v0.5.4 with no older settings and its configuration memory written |
| `event_channel_*` | The event channel (`tests/logandstream/event_channel.rs`, C ABI 22), after the recorded Shimmer3R handshake on v1.01.025 against a device scripted after the firmware, checksums at one byte: the probe acknowledged, `eventchannel` asked before and after and the firmware's checks made on configuration bytes before and after (`firmwarerules`: only the TCXO cleared, then byte 232 corrected and single touch cleared too, and bytes that make no configuration); the probe refused (NACK), and the status then not sent; v1.00.051, older than SET_FEATURE, not sent the probe, the opt-in or the reboot on disconnect; the status not sent before the probe, then read; the opt-in acknowledged with the inputs' state straight after its ACK in the same read, and the opt-out; records while idle, one to a read and two to a read; a record cut at each of its bytes across two reads; a record whose CRC fails dropped and reported; a record in front of a status reply in one read, and one behind a reply and cut across two reads; two records between data packets while streaming, whole and in 5-byte reads, every packet kept; the link lost with an opt-in under way; and an opt-out called while streaming, which fails the protocol |
| `events_and_audio_view` | What the Capture apps do in their event markers and audio view (`bindings/CAPTURE.md`; `tests/logandstream/event_channel.rs`, C ABI 22), which their recorded sensor answers, this trace first in its list: the recorded Shimmer3R's handshake with the firmware version set to v1.01.026, every other reply the recording's; `probeaudio`, answered yes by the version with nothing sent, and `probeevents`, its opt-out acknowledged; `audio` and `eventchannel` asked, both 1; the device's configuration with Button Mode set to every press recorded and logging untouched (`button_mode` 5), Record TTL Input turned on (`ttl_input` 1) and Audio Recording set to the fingerprint only (`audio_mode` 1), which changes bytes 232 and 233 alone (to 0x25 and 0x01), checked (`firmwarerules`, nothing to correct) and written as its one changed chunk, the device storing it and reading back the same bytes, with its calibration dump and its inquiry as recorded, INITIALISED again; `eventstream 1` acknowledged with the inputs' state straight after the ACK, then a button press 1.5 s later and its release 250 ms after that, which that button mode records, each a read of its own while READY; `readeventstatus` and `readaudiostatus` answered (the link opted in and the next sequence number 3; the fingerprint configured and the recorder off, every counter 0); and `eventstream 0` acknowledged. Sound Level is left as it is: a unit with the channel lists it in its inquiry from then on, and the recorded stream has no such channel. Nothing after the handshake reads the status or the battery, so the recorded sensor's answers to those stay the handshake's |
| `audio_*` | Audio recording (`tests/logandstream/audio.rs`, `tests/logandstream/sound_level.rs`, C ABI 22), after the recorded Shimmer3R handshake: on v1.01.025 the probe answered (`audio` asked before and after, and the firmware's checks made on configuration bytes before and after: only the TCXO cleared, then byte 233 corrected too); the probe unanswered for a second, which says no and leaves the link READY, the status then not sent and a status read still answered; v1.01.024 not asked and without it, v1.01.026 not asked and with it; the recorder's status not sent before the probe, then read; the link lost with the probe under way; the probe and the status read each called while streaming, refused unsent and the stream going on; a status pushed with audio recording set, one with audio fault and USB set, and one read with neither (`audio_status_pushed_with_its_bits`: the STATUS event's last two values); and `audio_sound_level_stream`, 200 packets a Shimmer3R streamed with the sound-level channel on, its inquiry listing the channel, the checksum turned off first as the capture had it: no level (NaN) while the capture settles, then the level in dB(A), and every channel after it |
| `file_records_*` | The files written beside a data file, as file records traces (below; `tests/logandstream/event_channel.rs`, `tests/logandstream/audio.rs`, C ABI 22), built as the firmware's documents and host tests build them. `file_records_event_files`: the firmware document's worked event file whole, one whose header gives an 80-byte header and 20-byte records, one cut short inside a record, a header alone; and no bytes, another magic, a later version, lengths too small and a header cut short, each refused. `file_records_audio_wav_headers`: a WAV closed normally; one cut short read from its header alone (no sample count), with the file's length (1000 samples and a byte over, and exactly its header), and from its own bytes; a closed one with a length given; and a WAV without the `shim` chunk, bytes with no RIFF header, too few bytes, a later version and no bytes, each refused. `file_records_audio_fingerprint_files`: a file of two chunks and three landmarks with a chunk skipped between them; one whose last chunk is cut short, with stray bytes after it; one with bytes after its header that are no chunk; and a WAV, a later layout, a header cut short and too few bytes, each refused |
| `reconnect_*` | Reconnecting after a lost link (`tests/logandstream/reconnect.rs`, C ABI 33), as reconnect traces (below): two failures then a connect, the waits growing; a try that overruns, abandoned, then connecting late and closed, and the next try connecting; a reconnect cancelled during a try, a late report changing nothing; one that gives up after its two tries; and every row of the stream-resume table |
| `if820_*` | The Bluetooth module's update (`tests/if820/main.rs`), against a module scripted after Infineon's OTA firmware upgrade service, as module update traces (below): an image sent whole and verified; the secure service; a device without the service; a first write refused and tried at 63 on the same link; a stalled link dropped, reconnected and finished at 63; one that will not come back; a reconnect given up on, answering late; PREPARE_DOWNLOAD refused; DOWNLOAD unanswered; CONTINUE mid-transfer; ABORT not taken; cancels before VERIFY, after it, and during a stalled write. And three protocol traces, `if820_shimmer3r_v1_01_022` (the recorded Shimmer3R's handshake, its firmware version set to v1.01.022, on which the update is offered; the recorded sensor's first trace), `if820_refused_before_v1_01_022` and `if820_refused_on_shimmer3`, each asked `if820unsupported` |
| `dock_*` | The dock protocol (`tests/logandstream/dock.rs`), as dock traces (below), against a device scripted after the firmware's dock handlers with the recorded units' identity and configuration: each unit identified (the MAC, the versions, the board, the configuration) and the name record its firmware has; the MAC asked again after a timeout, and unanswered twice; a firmware the library does not support; the battery and the clock read, set (stamped when sent, behind a read) and read again; the configuration read, written by its changed chunk only, unchanged, edited by name, and corrected by the device; a chunk refused (BAD_ARG) and the configuration read back; the expansion board memory read and written in chunks of 128; the Bluetooth module's version, and none; BAD_CMD, BAD_ARG and BAD_CRC; a request unanswered for 500 ms, with a late reply dropped; a damaged reply; malformed replies; a lost link ending every call waiting; a docked Shimmer3's factory test report, a call waiting for its end; a test refused and one unanswered; every reply cut a byte at a time and the report in 7-byte reads; a call before the device is identified, memory outside the EEPROM, a suite the firmware does not run and a configuration of another length, each failing the protocol; the names read, checked, built, written and read back; and (C ABI 21) the clock's set time read, the board's identity written and read back, the bootloader armed and cancelled on a Shimmer3R, and refused on a Shimmer3; and (C ABI 24, `dock_expansion_board_written`) the SR number written as the whole page and read back, a write that does not read back ending MALFORMED_REPLY, and an ID of 0 refused unsent with BAD_ARG's outcome; and (C ABI 31, `dock_configuration_clock_refused`, `dock_configuration_clock_off_then_on`) the clock set before each configuration write, as Consensys does, a clock refused leaving the configuration unwritten and read back, and the setting off then on; and (C ABI 36, `dock_calibrations_shimmer3r`, `dock_calibration_warning_stale_ln_accel_default`) the docked device's calibrations, their warnings and the bytes its firmware rewrites, none before the configuration is read, then the recorded Shimmer3R's (no warning) and the recorded Shimmer3's, whose configuration holds the pre-2025 low-noise accel default; and (C ABI 49, `dock_range_change_with_the_cards_calibration_file`) a docked Shimmer3's configuration given its card's calibration file: a range changed without the file (the range's default, no dump to write back) and with it (the unit's own record for the new range, a calibration typed for a third range held, and the dump to write back holding both), then written through the dock. And `dock_capture_view`, what each Capture app does over USB, which the recorded sensor answers on USB (`bindings/CAPTURE.md`) |
| `smart_dock_*` | A multi-slot dock's own protocol (`tests/smartdock/main.rs`), as smart dock traces (below), against a base scripted after the Java listener's comments (`SmartDockUartListener`): a Base6 and a Base15 identified, the version asked before and after; each call and its result, a slot selected without its SD card and with it, each left to settle (1500 and 6000 ms) before its result, then read back, and every slot released; `E` for a read and a slot change on each of their 15 tries, 2000 ms apart; a read unanswered for 1000 ms on each try, its late answer dropped, and a slot change for 10000 ms; a connection unanswered and refused on each try, of a malformed version and of unknown hardware, each failing; slots of another count and a slot the base does not have, malformed; a slot change answered with another slot or none, and a release with a slot, on each try; `smart_dock_sent_again`, the bench Base6 that refused at random: a select with the SD card refused five times and taken on the sixth try, the hand-back refused once, a read unanswered once, a late answer for another slot not taken and the slot's own answer taken before the next try, and a release refused once; a prototype Base15's slots mapped both ways; slot lines the base sends unasked, a line it drops, a line and an `E` with nothing asked, and its restart; a call before the base is identified, while it is, a second connect and a slot it does not have, each failing the protocol; a lost link ending every call waiting; lines cut a byte and three bytes at a time, empty lines, and bytes with no line end; calls waiting for a slot to settle. `smart_dock_slot_handed_over` holds both ports: slot 1 selected and settled, its Shimmer connected on the Shimmer's UART with the dock protocol and its link ended, then slot 4 and its Shimmer. And `smart_dock_capture_view`, what each Capture app does with a base, which the recorded base answers (`bindings/CAPTURE.md`) |
| `sd_shimmer3r_imu_gsr_bmp390`, `sd_shimmer3_imu_gsr_bmp280`, `sd_shimmer3r_exg_24bit` | SD data files: the header and first 200 records of three recordings, 4 KiB at a time; every sample's values (up to 42) |
| `sd_a_record_never_stamped_and_bytes_left_over` | A record dropped, and bytes at the end that are not a record |
| `older_shimmer3_*`, `sd_shimmer3_v0_5_3_2_byte_timestamps` | A Shimmer3 on older LogAndStream releases (`tests/logandstream/older_firmware_handshake.rs`), against a device scripted after the firmware: v0.5.3's handshake (the calibration, the BMP180's coefficients and both ExG chips' registers by their own commands; the calibrations at their ranges in use) and a stream whose 2-byte timestamp wraps; v0.2.0's, without the board; v0.5.15's configuration read and written at 0x1800; what v0.5.3 lacks, each refused unsent saying why, and (from C ABI 21) its sampling rate and ExG registers written by their own commands, whole configuration bytes that change what no command carries refused unsent; and v0.16.3's data-rate test refused and factory test failing the protocol. And an SD data file from v0.5.3 whose 2-byte timestamp wraps (`tests/logandstream/older_firmware_timestamps.rs`) |
| `sd_session_*` | SD sessions, as SD session traces (below; `tests/logandstream/sd_session.rs`), on Shimmer3 GSR+ files built after the firmware's header: three files listed out of order beside a name with a dot, chosen and read 100 bytes at a time, and the lists refused (a name that is not a number, a number given twice, none); a file whose trial ID is not the first's, refused, and the session going on; every file holding only its header, the last nothing, and no data |
| `factory_report_*` | Factory test reports read, as factory report traces (below; `tests/logandstream/factory_test_report.rs`): a Shimmer3R's, everything with three tests failing and with its faults; a Shimmer3's, passing and with its faults; and the cases the firmware's words mislead: a GSR+ board's model line, each Bluetooth module's version (a CYW20820's, an RN4678's, an RN42's and an RN41's over two lines), the SD card's maker and size, a Shimmer3's stack high-water, and a Shimmer3R's SD card failure added to the mask, read as the tests the firmware meant |
| `factory_report_verisense_*` | A Verisense's factory test reports, read through `verisense_factory_test_report_parse` into the same handle (`tests/verisense/factory_test_report.rs`): the firmware docs' SR68-9-0 report, failing on its battery and its pulse oximeter, and SR61-5-0 report, passing with the tests its board lacks not applicable, and a capture whose WARNING ran into the next line; a report in the numbering of firmware before v2.00.012; and reports cut short, after the model test, inside a test line before its words, and text that is no report |
| `verisense_session_*` | A Verisense on one link, as Verisense session traces (below; `tests/verisense/session.rs`), against a sensor scripted after the firmware's handlers: the bootstrap; a unit never provisioned, and an operational configuration not valid on one provisioned; a connection retried after a timeout and a lost link, a third attempt cancelled by the host's disconnect, and a fresh round's refusal, other failure and unexpected reply; streaming in 20-byte notifications and its stop, its tail and late ACK discarded, and a start unanswered; the operational configuration written as given, with both channels off (the comms interlock), with Bluetooth off on v2.01.002 (the guard), refused, and too short to send; the version read before a write that turns Bluetooth off; the logged data transferred with a payload refused for its CRC and one sent again after its ACK was lost; five refusals in a row, and a transfer that goes quiet; the link lost mid-transfer, while streaming and during the bootstrap; and a call out of place |
| `verisense_dfu_*` | A Verisense's firmware update, as Verisense DFU traces (below; `tests/verisense/dfu.rs`), against a bootloader played after nrf_dfu_req_handler: a whole image over USB and over BLE; a resume at the object reached, an init packet held already; an object whose CRC fails sent again, and one that fails every time; the bootloader's refusal of EXECUTE and a request unanswered; packages with a SoftDevice and a bootloader, or a bootloader, refused at the start; the link lost in the second object over BLE, the attempts giving another and the transfer resuming; a write failed and made again, a cancel; the buttonless entry done on Success and when the unit drops the link, refused, its write failed twice, and given up after 30 s; and the attempts at entering DFU mode |
| `verisense_session_calibration_*`, `verisense_session_ppg_led_test*`, `verisense_session_debug_commands`, `verisense_session_operations_link_lost` | The Verisense session's operations (`tests/verisense/session_operations.rs`, C ABI 23; in the library and in `library-traces/` before it), as Verisense session traces (below) with their calls (`readcalibration`, `writecalibration` and its blob, `ppgledtest` and 1 or 0, `debugcommand` and the command's request bytes) and events (`calibration` with its block count, or `none`, and its bytes; `ppgledtestfailed` with its reason and whether the board has a MAX86xxx, 1, 0 or `unknown`; `debugreply`, the command and its reply's bytes; `payloadcrcerrors`, the count and the bank indexes; `operation` with its name, whether complete, and its message): the calibration read whole, in 244-byte notifications, refused and unanswered; written in chunks and read back, a chunk refused, and a blob not sent; the PPG LED test started and stopped, refused with its MAX86xxx not answering, unanswered, refused on a board without one and on a unit never provisioned; the link lost mid-read, mid-write and mid-test; and each debug command the device ACKs, the payload CRC check with two failing banks, the test lookup table, a flash erase and the LEDs refused, one unanswered, and the system reset with the link closed after it |
| `verisense_session_factory_test_report*` | The Verisense factory test report run by the session (`tests/verisense/factory_test_run.rs`, C ABI 23), against a sensor scripted after the firmware (SR68-9, internal 0x0102), with the call `factorytestreport` and the events `factorytestreporttext`, `factorytestreport` and `operation`: a report of the chips, its ACK and banner in one read and the rest in 40-byte reads, its degree sign the byte 0xB0, a message after its last line discarded; a suite the firmware has none of, not sent; a report refused (NACK). `_given_up`: a report given up after a quiet period of 5 s counted from its last bytes, the device told to stop and its closing lines swallowed until its `TEST END` line, a message after it discarded; a start never ACKed, stopped all the same; and a quiet period of 10 ms taken as a second. `_link_lost`: control bytes left out of the text, then the link lost with the report under way, which ends it with what came and no stop |
| `button_mode_parts` | The button mode in two parts (`tests/logandstream/event_channel.rs`, C ABI 23), a button mode trace (below): all 256 values of byte 232 split; both press-recording settings joined with each of the four logging choices, two of them with no mode; which choices can go with recording; recording turned on in all 256 values, with Start Logging On Button Press off and on; and the choices offered, with their labels |
| `config_rewritten_by_the_firmware` | The configuration bytes the firmware rewrites (C ABI 34; `tests/logandstream/config_write.rs`): `rewrittenbytes` (a query: `start+length/mask` runs, mask in hex, or `none`); a write whose MAC and configuration-file flag the firmware puts back is not reported as stored otherwise |
| `configuration_read_again` | The configuration read again from the unit (`readconfig`, C ABI 34; `tests/logandstream/session_calibration_writes.rs`): the configuration's chunks and the inquiry, one COMMAND_RESULT (0x8E) saying how many bytes differ from what was held, and the held configuration replaced |
| `config_host_views_gsr`, `config_host_views_exg` | The configuration views a host shows (C ABI 34; `tests/logandstream/config_host_views.rs`), after the recorded Shimmer3R handshake (the second with its expansion board's reply changed to SR47-8-1). Four queries, each answered by one line after the call, doubles as their IEEE bits (16 hex digits) and `none` for NaN or no text, on a fresh configuration of the connected device with the call's `edits` made (`-` for none, or comma-separated `name=value` applied in order: `sensor:<key>=0\|1`, `exgmode=<index or -1>`, `eventchannel=0\|1`, `audio=0\|1`, `sampling=<hertz>`, or a setting's key and number): `sensorunavailable` (the key, the reason), `exgmodes` (the mode the chips are in, the labels joined by `\|`, the bytes after the edits), `raterows` (each row `sensor:hz bits:covers`, then the problems joined by `\|`) and `settinggate` (the key, the reason). |
| `expansion_board_written`, `expansion_board_not_read_back`, `expansion_board_no_board_refused` | The SR number (`tests/logandstream/expansion_board.rs`, C ABI 24), after the recorded Shimmer3R handshake, against an identity page scripted after the firmware: SR47-8-1 written as the whole 16-byte page (SET_DAUGHTER_CARD_ID, `[0x64][16][0][page]`) and read back (GET_DAUGHTER_CARD_ID), a COMMAND_RESULT (0x64), complete; the same write acknowledged but not made, as the firmware acknowledges one outside the page, the read-back SR232-8-1 and the result not complete; and an ID of 0 refused, not sent |
| `calibration_dump_written`, `calibration_dump_erased` | The calibration dump as the protocol holds it, and its write (`tests/logandstream/session_calibration_writes.rs`, C ABI 26), after the recorded Shimmer3R handshake against a device scripted after the firmware: `calibdump` before the handshake (none) and after it (the dump the recorded unit sent, its length's two bytes first); the device's dump with the gyro's calibration at ±250 dps set, written whole (`writecalibdump`, four SET_CALIB_DUMP chunks) and read back, the device holding one byte other than written, which the result counts and `calibdump` then shows; and UPD_CALIB_DUMP's read-back of a dump whose length reads 0xFFFF, as an erased calibration memory's does: its first page alone read, the result complete, and `calibdump` none |
| `inquiry_and_status_bytes` | The inquiry reply and the status as the protocol last read them (`tests/logandstream/inquiry_and_status_bytes.rs`, C ABI 26): `inquiry` and `statusbytes` before the handshake (none of either); after the recorded Shimmer3R handshake, its inquiry's payload and channel IDs, and its status read (not pushed); then a status pushed while READY (pushed), one read on request (not), one pushed while streaming (pushed) and one read while streaming (not), each asked after it |
| `sd_a_file_logged_with_sd_sync_is_refused`, `sd_shimmer3_firmware_older_than_v0_1_0_is_refused`, `sd_a_file_cut_inside_its_header` | Files the library does not read: one ERROR, then nothing |
| `timeline_shimmer3r_exact`, `timeline_shimmer3_estimated`, `timeline_shimmer3_estimated_first_packets_late`, `timeline_host_with_a_missed_wrap` | Each sample's time on the device's clock (`tests/logandstream/timeline.rs`, C ABI 32), the `RealTime` channel turned on before `connect` (`sensorclocktime 1`), after the recorded handshakes: a clock read on the Shimmer3R, then its stream placed to the tick; a clock read on the Shimmer3, then its stream placed from the read's midpoint against the packet with the least delay in its first 500 ms of arrivals, its samples held until then (once as recorded, once with its first data notification 60 ms late); and no read on the Shimmer3R, its stream placed on the first arrival, with 600 s of host time before the 20th notification and one wrap of the counter added back. `timeline` before a stream and after each |
| `calibration_warning_stale_ln_accel_default`, `calibration_warning_none`, `sd_calibration_warning_stale_ln_accel_default` | What to tell a person about the device's calibrations (`tests/logandstream/calibration_warnings.rs`, C ABI 30): `calibrationwarnings` before the recorded Shimmer3's handshake (none), then after it (the pre-2025 low-noise accel default its calibration dump holds); after the recorded Shimmer3R's (none); and the recorded Shimmer3's SD file, before its header (none) and after it (the same record in the header) |

The NeuroLynQ Span's traces (C ABI 41, `tests/neurolynq/span.rs`), from bytes captured from a Span and its
nodes, were staged (below) until every binding carried the Span. The recorded sensor does not
answer from them:

| Span trace | What it covers |
|---|---|
| `span_connect` | The Span identified (READ VER) and its settings read, the reply split across two reads; its version and settings as a host reads them before and after; connect again, discarded |
| `span_connect_not_a_span` | A version naming another device: an ERROR and FAILED, and a call after it not sent |
| `span_connect_unanswered` | READ VER unanswered, asked three times more, 2000 ms apart, then FAILED; the link lost after |
| `span_settings` | A channel written and read back as captured; a write read back otherwise (NOT_APPLIED); a channel outside 11 to 26 not sent; a read answered BAD_CRC and asked again; a read unanswered four times |
| `span_spectrum_scan` | A spectrum scan as captured (86 points, from 2400 MHz); one refused BAD_CMD on every try; a reply too short on every try (MALFORMED_REPLY) |
| `span_broadcast_poll` | GET_STATUS to every node, two nodes answering in one read; the sweep set to 2 nodes; GET_DATA to every node with a SYNC queued behind it and stamped when sent; replies split across reads, and two in one read |
| `span_node_commands` | GET_DATA to one node, ended by its answer and not by another node's; SYNC to a node that does not answer; recording start and stop, stop of everything, the test commands and a raw send, each to one node and to every node; five calls not sent (session 0, a test command past 5, payloads of 125 and 0 bytes, the Span's own address); unasked frames: one for another address, one too short, a SYNC reply, a reading and a status too short to read, a status without its used space, the Span's power-on notice, junk and a damaged frame; the link lost with two calls queued, and a call and bytes after it |
| `span_calls_before_ready` | Calls before connect, and one while connecting, each ended NOT_SENT |

`staged-traces/` holds the traces of calls the C ABI carries and not every binding does yet, in
the formats below. They move to `traces/<family>/` once every binding carries their calls, as the Span's
did, and the recorded sensor does not answer from them. Today they are a NeuroLynQ node's over its
own link, in `staged-traces/node/` (C ABI 42, `tests/neurolynq/node.rs` and
`tests/neurolynq/node_storage.rs`): the C ABI's own replay (`tests/ffi/abi.rs`), the WebAssembly's
(`run_traces.mjs`) and the TypeScript binding's (`test/traces.test.ts`) replay them; the other
bindings do not carry the node yet. The bytes are a ShimmerGQ's, captured in its dock,
apart from a Verisense node's identity, built from the node firmware's dock protocol, and its
storage's, built from the storage spec (verisense-firmware `docs/VERISENSE_NEUROLYNQ_STORAGE.md`
§7) by the test's simulation of the node, with its files laid out as the spec's §3 says.

| Node trace | What it covers |
|---|---|
| `node_connect` | A ShimmerGQ identified (READ VER, MAC, its identity page split across two reads, the stored radio settings); the query before and after; connect again, discarded |
| `node_connect_span` | A Span's version: an ERROR and FAILED, and a call after it not sent |
| `node_connect_unanswered` | READ VER unanswered for 500 ms, not asked again: FAILED; the link lost after |
| `node_connect_verisense` | A power-on notice before connect; a Verisense node identified; a LED write ACKed and read back; a bootloader entry in 5 s, ACKed |
| `node_reads` | The battery, the clock, the clock's set time and the live radio settings (zero, before the radio has started) asked at once and answered in turn; the stored settings read |
| `node_clock_set` | The clock set to the wall clock of the call that sent it |
| `node_radio_settings` | Channel 20 written and read back stored; the live settings still 19 (a GQ runs on its old ones until it next starts); a write read back otherwise (NOT_STORED); channel 10 and address 0xFFFF not sent |
| `node_led` | A LED held on, answered `CA B0` and read back; released, the `CA B0` split across reads; held off, read back otherwise (NOT_STORED); LED state 4 and a GQ's bootloader entry not sent; `CA B0` with no LED write under way |
| `node_infomem` | 200 bytes read in two requests; 150 written at 192 in two; a range past 512 and one of no bytes not sent; a read answered BAD_ARG |
| `node_failures` | Four calls queued: BAD_CRC, a reply too short (MALFORMED_REPLY), one unanswered, and a damaged reply after junk and a power-on notice; a LED state not taken; the link lost, and a call after it |
| `node_storage_list` | A Verisense node's storage INFO; a session read and one past the last (BAD_ARGUMENT); a session's files; the whole listing; files answered for another session (MALFORMED_REPLY) |
| `node_storage_read` | READ windows: whole, with its END; a frame lost (the rest past the gap); the END lost (a stall); a damaged frame; an earlier READ's END first; a window of no bytes not sent; one refused (BAD_ARGUMENT). Files read whole: across a lost frame, with the END lost, and of no bytes |
| `node_storage_read_failures` | A file read whole that fails (READ_FAILED): nothing six windows running, a CRC-32 that disagrees six times, a page the node cannot read, a size the node gives otherwise |
| `node_storage_download` | A download of three sessions, one empty, into the Backup tree; refused (REFUSED) while the node logs, for a file off another device, and for a folder name that climbs out of the tree; the link lost part way |
| `node_storage_erase_format` | Erases of one session and up to one, ACKed; a scope past ALL not sent; one refused (BAD_ARGUMENT) and one unanswered for 2 s; a quick format polled through FORMATTING and CHECKING; a mode past FULL not sent |
| `node_storage_gq` | Every storage call to a ShimmerGQ not sent: its sessions are on its SD card |

## Replaying

| Binding | Traces | Verisense vectors |
|---|---|---|
| C ABI (Rust, as a C host would) | `tests/ffi/abi.rs` | `tests/ffi/abi.rs` |
| Java (JNA) | `bindings/java/src/test/java/com/shimmerresearch/hostcore/TraceReplayTest.java` | `verisense/VerisenseVectorsTest.java`, beside it |
| Python (ctypes) | `bindings/python/tests/test_traces.py` | `bindings/python/tests/test_verisense_vectors.py` |
| WebAssembly (Node) | `run_traces.mjs` | `run_traces.mjs` |
| TypeScript (over the WebAssembly, in Node) | `bindings/typescript/test/traces.test.ts` | `bindings/typescript/test/verisenseVectors.test.ts` |
| Android (the Java binding, on an emulator or device) | `bindings/android/src/androidTest/java/com/shimmerresearch/hostcore/AndroidTraceReplayTest.java`, through the Java's replay | `verisense/AndroidVerisenseVectorsTest.java`, beside it, through the Java's replay |
| Swift (over the XCFramework) | `bindings/swift/Tests/ShimmerHostCoreTests/TraceReplayTests.swift` | `VerisenseVectorTests.swift`, beside it |
| C# (P/Invoke) | `bindings/csharp/tests/ShimmerResearch.HostCore.Tests/TraceReplayTests.cs` | `utilities` only, through `VerisenseUtilities` (C ABI 23): the binding has no Verisense messages, configuration, stream or files classes yet |
| Dart (`dart:ffi`, for Dart and Flutter) | `bindings/dart/test/traces_test.dart`: the dock's through `DockProtocol`, the bases' through `SmartDockProtocol`, the SD sessions' through `SdSession`, the factory reports' through `FactoryTestReport` (a Verisense's with `parseVerisense`), the Verisense sessions' through `VerisenseSession` and `VerisenseConnectRetry`, the DFUs' through `VerisenseDfu` and `VerisenseDfuAttempts`, and the Span's through `SpanProtocol` | `verisense_vectors_test.dart`, beside it |

The traces C ABI 22 added (`event_channel_*`, `events_and_audio_view`, `audio_*` and `file_records_*`), and the eleven
values of every trace's status lines, are replayed by every binding above, each at C ABI 22. The
traces C ABI 23 added (the Verisense session's operations, moved from `library-traces/`, its
factory test report run, and `button_mode_parts`) and the `utilities` vectors are replayed by every
binding above at C ABI 23. The traces C ABI 24 added (`expansion_board_*` and
`dock_expansion_board_written`) are replayed by every binding above at C ABI 24. The traces C ABI 26
added (`calibration_dump_written`, `calibration_dump_erased` and `inquiry_and_status_bytes`) are
replayed by every binding above at C ABI 26. The traces C ABI 27 added (`clock_set_to_a_given_time`,
`inquiry_asked_again`, `calibration_dump_read_again`, `calibration_dump_read_again_erased`,
`auto_clock_off` and `factory_test_report_text`), and the `factorytestreporttext` lines it added to
the `factory_test_*` traces, are replayed by every binding above at C ABI 27. The traces C ABI 28
added (`handshake_crc_two_bytes` and `handshake_crc_off`) are replayed by every binding above at C
ABI 28. The traces C ABI 34 added (`config_host_views_exg`, `config_host_views_gsr`,
`config_rewritten_by_the_firmware` and `configuration_read_again`) are replayed by every binding above
at C ABI 34. The traces C ABI 36 added (`dock_calibrations_shimmer3r` and
`dock_calibration_warning_stale_ln_accel_default`) are replayed by every binding above at C ABI 36. C ABI 37 added a sixth value to the `timeline`
lines of three traces (`timeline_shimmer3r_exact`, `timeline_shimmer3_estimated` and
`timeline_host_with_a_missed_wrap`), replayed by every binding above at C ABI 37. The traces C ABI 38
added (`keep_alive_off` and `keep_alive_paused_while_logging`), and the deadlines it moved in the
traces of a device that logs to its SD card (no keep-alive status read while it does), are replayed
by every binding above at C ABI 38, as are the traces of a call refused in the wrong state. The seven
traces C ABI 39 added, of the streaming keep-alive (`stream_keep_alive_*`), are replayed by every
binding above at C ABI 39. The ten traces of the first command after a Shimmer3R's handshake
waiting for the host's side of the link to be quiet (`first_stream_quiet_*`: off by default, a first
stream, a first data-rate test, a first SD listing, a first logging start and a first battery read
held, a start after the quiet spell and a link's second stream not held, a Shimmer3 not held, and
the link lost while a start is held) are replayed by every binding above at C ABI 40. C ABI 40 added
seven; the other three came when the wait was widened from a stream's start to any first command,
with no change to the ABI. The handshake's log-start NACK opt-in came later with no change to the C
ABI: it added three lines to every handshake trace (the SET_FEATURE write, the NACK of firmware
without the feature, and its COMMAND_RESULT) and five traces (`log_start_nack_*`), all replayed at
C ABI 39. Turning the opt-in off (`set_log_start_nack(false)`) is a Rust call only, with no `op`, so
no trace has it; `tests/logandstream/log_start_nack.rs` covers it. The eight Span traces (`span_*`),
C ABI 41's, were staged until the Swift and Dart bindings carried the Span, and are replayed by
every binding above at C ABI 42. The trace C ABI 49 added
(`dock_range_change_with_the_cards_calibration_file`, its `hostcalibrations` queries) is replayed by
every binding above at C ABI 49. The Swift
replays were written without their toolchain and are still to be run (`bindings/TESTED.md`).

For each `call` line: make that call, then collect what it produced in the trace's form, and
compare it with the lines up to the next `call` line. One protocol object serves the whole trace;
for an SD trace (its first line says so, below), one SD data file reader; for a module update
trace, one update; for a dock trace, one dock; for a smart dock trace, one base, and a dock for
its Shimmer's UART at each `uartconnect`; for an SD session trace, one session's reader; for a
factory report trace, a report for each call; for a file records trace, a handle for each call;
for a button mode trace, no handle (its calls are pure); for a stream clock trace, one clock (made afresh at each `new`); for a Verisense session trace, a session (made afresh
at each `new`) and a connection's retries; for a Verisense DFU trace, an attempt or buttonless entry
(each made afresh at its call) and a run of attempts; for a reconnect trace, one reconnect (made at
the `new` line), and no handle for a plan.

## Format, version 1

UTF-8 text, LF line endings. The first line is `shimmer-host-core-trace<TAB>1`. Every other line is
fields separated by tabs (text fields contain no tabs or newlines). Bytes are lowercase hex, two
digits each, no separators. Times are decimal milliseconds.

**Calls.** `call  <op>  <monotonic_ms>  <wall_ms>  [argument]`:

| op | The call | argument |
|---|---|---|
| `connect` | `shimmer_host_core_logandstream_connect` | |
| `receive` | `shimmer_host_core_logandstream_receive` | the bytes, hex |
| `tick` | `shimmer_host_core_logandstream_tick` | |
| `start` | `shimmer_host_core_logandstream_start_streaming` | |
| `stop` | `shimmer_host_core_logandstream_stop_streaming` | |
| `ratetest` | `shimmer_host_core_logandstream_start_data_rate_test` | the duration, decimal milliseconds |
| `samplingrate` | `shimmer_host_core_logandstream_set_sampling_rate` | the rate in Hz, as the 16 lowercase hex digits of its IEEE 754 bits |
| `writeconfig` | `shimmer_host_core_logandstream_write_configuration` | the configuration bytes, hex |
| `writeexg` | `shimmer_host_core_logandstream_write_exg_registers` | the 20 register bytes, hex |
| `writecalibration` | `shimmer_host_core_logandstream_write_calibration` | three fields: the sensor ID and the range, decimal, then 15 values as the 16 lowercase hex digits of their IEEE 754 bits, separated by spaces: the offset (3), the sensitivity (3) and the alignment (9, by rows) |
| `readclock` | `shimmer_host_core_logandstream_read_real_time_clock` | |
| `setclock` | `shimmer_host_core_logandstream_set_real_time_clock` | |
| `setclockat` | `shimmer_host_core_logandstream_set_real_time_clock_at` (ABI 27) | the time, milliseconds since the Unix epoch, decimal |
| `autoclock` | `shimmer_host_core_logandstream_set_auto_clock` (ABI 27); it sends nothing, so only the deadline follows | 1 or 0 |
| `keepalive` | `shimmer_host_core_logandstream_set_keep_alive` (ABI 38); it sends nothing, so only the deadline follows | 1 or 0 |
| `streamkeepalive` | `shimmer_host_core_logandstream_set_stream_keep_alive` (ABI 39); it sends nothing, so only the deadline follows | 1 or 0 |
| `firststreamquiet` | `shimmer_host_core_logandstream_set_first_stream_quiet` (ABI 40); it sends nothing, so only the deadline follows | 1 or 0 |
| `sensorclocktime` | `shimmer_host_core_logandstream_set_sensor_clock_time` (ABI 32); it sends nothing, so only the deadline follows | 1 or 0 |
| `handshakecrc` | `shimmer_host_core_logandstream_set_handshake_crc_mode` (ABI 28); it sends nothing, so only the deadline follows | 0, 1 or 2 |
| `readbattery` | `shimmer_host_core_logandstream_read_battery` | |
| `readstatus` | `shimmer_host_core_logandstream_read_status` | |
| `startlogging` | `shimmer_host_core_logandstream_start_logging` | |
| `stoplogging` | `shimmer_host_core_logandstream_stop_logging` | |
| `startstreamingandlogging` | `shimmer_host_core_logandstream_start_streaming_and_logging` (ABI 19) | |
| `stopstreamingandlogging` | `shimmer_host_core_logandstream_stop_streaming_and_logging` (ABI 19) | |
| `factorytest` | `shimmer_host_core_logandstream_start_factory_test` | the suite, decimal |
| `readbtversion` | `shimmer_host_core_logandstream_read_bluetooth_module_version` | |
| `toggleled` | `shimmer_host_core_logandstream_toggle_led` | |
| `updatesdlogconfig` | `shimmer_host_core_logandstream_update_sd_log_config` | |
| `crcmode` | `shimmer_host_core_logandstream_set_crc_mode` (ABI 21) | the mode, decimal |
| `updatecalibdump` | `shimmer_host_core_logandstream_update_calibration_dump` (ABI 21) | |
| `readconfig` | `shimmer_host_core_logandstream_read_configuration` (ABI 34) | |
| `inquire` | `shimmer_host_core_logandstream_inquire` (ABI 27) | |
| `readcalibdump` | `shimmer_host_core_logandstream_read_calibration_dump` (ABI 27) | |
| `writecalibdump` | `shimmer_host_core_logandstream_write_calibration_dump` (ABI 26) | the dump, hex |
| `runsettings` | `shimmer_host_core_logandstream_write_running_settings` (ABI 35) | four fields: the rate as the 16 lowercase hex digits of its IEEE 754 bits (all zero: unchanged), the sensors as hex or `-` for none, the GSR range, decimal (-1: unchanged), the internal expansion power, decimal (-1: unchanged) |
| `readinfomem` | `shimmer_host_core_logandstream_read_configuration_memory` (ABI 21) | two fields: the offset and the length, decimal |
| `writeinfomem` | `shimmer_host_core_logandstream_write_configuration_memory` (ABI 21) | two fields: the offset, decimal, then the bytes, hex |
| `readcardmem` | `shimmer_host_core_logandstream_read_expansion_board_memory` (ABI 21) | two fields: the host offset and the length, decimal |
| `writecardmem` | `shimmer_host_core_logandstream_write_expansion_board_memory` (ABI 21) | two fields: the host offset, decimal, then the bytes, hex |
| `configure` | `shimmer_host_core_logandstream_configure` (ABI 21) | the bytes, hex |
| `writeboard` | `shimmer_host_core_logandstream_write_expansion_board` (ABI 24) | three fields: the board's ID, revision and special revision, decimal |
| `probeevents` | `shimmer_host_core_logandstream_probe_event_channel` (ABI 22) | |
| `eventstream` | `shimmer_host_core_logandstream_set_event_stream` (ABI 22) | 1 to opt in, 0 to opt out |
| `readeventstatus` | `shimmer_host_core_logandstream_read_event_channel_status` (ABI 22) | |
| `probeaudio` | `shimmer_host_core_logandstream_probe_audio` (ABI 22) | |
| `readaudiostatus` | `shimmer_host_core_logandstream_read_audio_status` (ABI 22) | |
| `sdfreespace` | `shimmer_host_core_logandstream_sd_free_space` | |
| `sdlist` | `shimmer_host_core_logandstream_sd_list_directory` | two fields: the start, decimal, then the path, text |
| `sdinfo` | `shimmer_host_core_logandstream_sd_file_info` | the path, text (possibly empty) |
| `sddelete` | `shimmer_host_core_logandstream_sd_delete` | the path, text |
| `sddownload` | `shimmer_host_core_logandstream_sd_download` | two fields: the offset, decimal, then the path, text |
| `sdabort` | `shimmer_host_core_logandstream_sd_abort` | |
| `readnames` | `shimmer_host_core_logandstream_read_names` | |
| `writenames` | `shimmer_host_core_logandstream_write_names` | four fields: the Bluetooth Classic, BLE, USB product and USB manufacturer names, text |
| `restorestocknames` | `shimmer_host_core_logandstream_restore_stock_names` | |
| `rebootondisconnect` | `shimmer_host_core_logandstream_set_reboot_on_disconnect` | 1 to arm, 0 to disarm |
| `macaddress` | `shimmer_host_core_logandstream_mac_address`, a query: what it produced is its answer, then the deadline | |
| `calibrations` | `shimmer_host_core_logandstream_calibration_count`, then for each calibration its sensor ID, range, sensor key, range label and values: a query, like `macaddress` | |
| `timeline` | `shimmer_host_core_logandstream_timeline_values`, a query: `timeline  <values>`, its six values as a sample's are written (ABI 32; five before ABI 37, which added the skew) | |
| `calibrationwarnings` | `shimmer_host_core_logandstream_calibration_warning_count`, then for each warning `calibrationwarning  <key>  <message>` (`_calibration_warning_key`, `_calibration_warning`): a query (ABI 30) | |
| `sdbackuppath` | `shimmer_host_core_logandstream_sd_backup_path`: a query, like `macaddress` | two fields: the import stamp, then the card's path, text |
| `names` | `shimmer_host_core_logandstream_names_valid`, then each of the four `shimmer_host_core_logandstream_names`: a query | |
| `namecheck` | `shimmer_host_core_logandstream_name_limit`, `_name_problem`, `_name_preview` and `_stock_name` of one name: a query | two fields: the name (`SHIMMER_NAME_*`, decimal), then the text |
| `if820unsupported` | `shimmer_host_core_if820_unsupported`, a query: `if820unsupported  <why, or none>` | |
| `crc` | `shimmer_host_core_logandstream_crc_mode` and `_crc_failures`, a query (ABI 21) | |
| `memoryread` | `shimmer_host_core_logandstream_memory_read` and `_memory_read_values`, a query (ABI 21) | |
| `olderconfig` | `shimmer_host_core_logandstream_config_new_from_older_device`, then its `config_bytes`, a query (ABI 21) | |
| `eventchannel` | `shimmer_host_core_logandstream_event_channel`, a query (ABI 22) | |
| `audio` | `shimmer_host_core_logandstream_audio`, a query (ABI 22) | |
| `calibdump` | `shimmer_host_core_logandstream_calibration_dump`, a query (ABI 26) | |
| `inquiry` | `shimmer_host_core_logandstream_inquiry_response` and `_inquiry_channel_ids`, a query (ABI 26) | |
| `statusbytes` | `shimmer_host_core_logandstream_status_bytes` and `_status_pushed`, a query (ABI 26) | |
| `firmwarerules` | `shimmer_host_core_logandstream_config_new` of the argument's bytes for the connected device (its hardware version, firmware major, minor and internal, and expansion board ID, revision and special revision, each as `shimmer_host_core_logandstream_device` gives it), then `shimmer_host_core_logandstream_config_apply_firmware_rules` on it with this protocol, then its `config_bytes`; the configuration freed. A query (ABI 22) | the configuration bytes, hex |
| `linklost` | `shimmer_host_core_logandstream_link_lost` | the reason, text (possibly empty) |

The two clocks have different origins (monotonic time starts at 1000), so a binding that swapped
them fails.

**What a call produced**, in this order:

1. Each write, in order: `write  <bytes>`.
2. Each event, in order:
   - `event  state  <STATE>`, with the state's name: DISCONNECTED, CONNECTING, READY, STARTING,
     STREAMING, STOPPING, FAILED, TESTING, CONFIGURING, FACTORY_TESTING or TRANSFERRING.
   - `event  initialised  <text>`, followed by the channel list, one line per channel in order:
     `channel  <CAL|UNCAL>  <units>  <name>`.
   - `event  sample  <packet>  <values>`: the data packet as received (hex), then every value, in
     channel order, as the 16 lowercase hex digits of its IEEE 754 bits, separated by spaces.
     Values are compared by their bits, so NaN, infinities and the sign of zero all count.
   - `event  error  <text>`, `event  discarded  <text>`, `event  linklost  <text>`.
   - `event  rateprogress  <values>` and `event  rateresult  <values>  <text>`: the seven values
     of the data-rate events, as a sample's are written.
   - `event  configresult  <values>  <text>`: a configuration write's two values (complete, and
     the sampling rate afterwards), as a sample's are written.
   - `event  battery  <values>  <text>` and `event  status  <values>  <text>`: the battery's three
     values and the status's eleven (in the C ABI's order, see the header; nine before ABI 22,
     which added audio recording and audio fault), as a sample's are written, then the summary.
   - `event  clock  <value>`: the device's clock, in milliseconds since the Unix epoch, as a
     sample's values are written.
   - `event  loggingresult  <values>  <text>`: a logging start's or stop's two values (complete,
     and 1 for a start or 0 for a stop), as a sample's are written, then the text.
   - `event  factorytest  <values>  <report>`: a factory test's five values (complete, the
     outcome, the suite, the verdict and the failure mask; see the header), as a sample's are
     written, then the report the device printed as hex (it has line breaks and tabs), possibly
     empty.
   - `event  factorytestreporttext  <text>`: a part of a factory test's report as it came (ABI 27),
     hex, as the Verisense session's event of the same name is written. The parts before a
     `factorytest` line, joined, are its report.
   - `event  commandresult  <values>  <text>`: a command result's two values (complete, and the
     command's opcode), as a sample's are written, then the text: the Bluetooth module's version
     for a version read that is complete. A module's text can hold a line break (an RN4678's ends
     in CR LF); the traces use replies without one.
   - `event  sdresult  <values>  <text>`: an SD call's values (complete, the command, the status
     or -1, then its figures; see the header), as a sample's are written, then the text; followed
     by its entries, one line each in order: `sdentry  <values>  <name>`, the entry's four values
     (`sd_entry_values`) as a sample's are written, then its name (`sd_entry_name`).
   - `event  sddata  <offset>  <bytes>`: a download's bytes, the offset as a sample's values are
     written, then the bytes, hex.
   - `event  namesresult  <values>  <text>`: a names read's or write's three values (complete, the
     command, and the record's validity, 1, 0 or -1), as a sample's are written, then the text.
   - `event  eventstream  <values>  <text>` (EVENT_STREAM_RESULT, ABI 22): an event channel probe's
     or opt-in's two values (complete, and enabled: 1 for an opt-in, 0 for an opt-out or the
     probe), as a sample's are written, then the text.
   - `event  eventrecord  <values>  <text>` (EVENT_RECORD, ABI 22): a record's seven values (its
     type, flags, sequence number, ticks, channel, state and dropped count), as a sample's are
     written, then what it says.
   - `event  eventstatus  <values>  <text>` (EVENT_CHANNEL_STATUS, ABI 22): the event channel's
     status's ten values (the inputs enabled, streaming, file open, file error, TTL armed, TTL
     throttled, the inputs' state, the next sequence number, the edges dropped this session and
     the records lost on the link), as a sample's are written, then the summary.
   - `event  audiosupport  <value>  <text>` (AUDIO_SUPPORT, ABI 22): an audio probe's one value
     (1 yes, 0 no, -1 not finished), as a sample's values are written, then the text.
   - `event  audiostatus  <values>  <text>` (AUDIO_STATUS, ABI 22): the audio recorder's status's
     twelve values (the version, mode, state, fault, seconds, silence samples, escape drains,
     write errors, ADF errors, ADF saturation, fingerprint chunks and chunks skipped), as a
     sample's are written, then the summary.
3. For a `macaddress` call, its answer, before the deadline: `macaddress  <12 hex digits>`, or
   `macaddress  none`. For a `calibrations` call, a line per calibration, before the deadline:
   `calibration  <sensor ID>  <range>  <sensor key>  <range label>  <values>`, the 33 values as a
   sample's are written (none before the handshake). For an `sdbackuppath` call, its answer:
   `sdbackuppath  <path>`. For a `names` call: `names  none` before a record is read, else
   `names  <1 or 0>  <Classic>  <BLE>  <USB product>  <USB manufacturer>`. For a `namecheck` call:
   `namecheck  <limit>  <problem, or none>  <preview>  <stock name>`. For a `crc` call:
   `crc  <mode>  <failures>`, decimal. For a `memoryread` call: `memoryread  none` before a read
   by address, else `memoryread  <command>  <offset>  <bytes>`, the command and offset decimal and
   the bytes hex. For an `olderconfig` call: `olderconfig  <bytes>`, hex, or `olderconfig  none`.
   For an `eventchannel` call: `eventchannel  <1, 0 or -1>`, and for an `audio` call:
   `audio  <1, 0 or -1>`, as the query returned it. For a `firmwarerules` call:
   `firmwarerules  <changed>  <bytes>`, what `config_apply_firmware_rules` returned, decimal, and
   the configuration's bytes afterwards, hex; or `firmwarerules  none` where `config_new` gave no
   configuration. For a `calibdump` call: `calibdump  <bytes>`, hex, or `calibdump  none`. For an
   `inquiry` call: `inquiry  <payload>  <channel IDs>`, both hex (the IDs empty for an inquiry that
   lists none), or `inquiry  none`. For a `statusbytes` call: `statusbytes  <bytes>  <1 or 0>`, the
   status bytes hex and whether the status was pushed, or `statusbytes  none`.
4. The next deadline afterwards: `deadline  <monotonic_ms>`, or `deadline  none`.

Event texts are the core's, in English, and are compared exactly.

## SD traces, version 1

The same, but for an SD data file's reader (ABI 3). The first line is
`shimmer-host-core-sd-trace<TAB>1`, and the file name starts with `sd_`.

**Calls.** `call  receive  <bytes>` (`shimmer_host_core_logandstream_sd_data_file_receive`, the next chunk of
the file, hex) and `call  finish` (`shimmer_host_core_logandstream_sd_data_file_finish`). No clocks: a file
has none. And a query, `call  calibrationwarnings` (ABI 30): what to tell a person about the
header's calibrations, `sd_data_file_calibration_warning_count`, then each warning's key and
message.

**What a call produced:** each event, in order, as above (`initialised` with its channel list,
`sample` with the record and its values, `error`, `discarded`); then the records read so far and
those dropped, `records  <records>  <dropped>` (`sd_data_file_records`,
`sd_data_file_dropped_records`). The query produces only its warnings,
`calibrationwarning  <key>  <message>` each, and no events or records.

## Reconnect traces, version 1

Reconnecting after a lost link (ABI 33), and what to send once back. The first line is
`shimmer-host-core-reconnect-trace<TAB>1`, and the file name starts with `reconnect_`. The second
is the policy: `new  <initial delay>  <retry delay>  <backoff factor>  <max delay>  <try timeout>
<settle>  <max tries or -1>  <max duration or -1>  <now>`, for
`shimmer_host_core_reconnector_new_with_policy`; every time is monotonic milliseconds.

**Calls:** `call  tick  <now>`, `call  succeeded  <try>  <now>`, `call  failed  <try>  <now>` and
`call  cancel`: `reconnector_tick`, `_attempt_succeeded`, `_attempt_failed` and `_cancel`. And
`call  resume  <streaming>  <logging>  <streaming after>  <logging after>`: `plan_stream_resume`,
before as 1 or 0, after as 1, 0 or -1 for unknown.

**What a call produced:** each action, in order (`reconnector_next_action`,
`reconnector_action_values`): `action  start  <try>`, `action  abandon  <try>  <timeout|cancelled>`,
`action  failed  <try>  <1 timed out, 0 not>  <next try's wait or none>`, `action  closelate  <try>`,
`action  finished  <connected|cancelled|gaveup>`; then `deadline  <time or none>`
(`reconnector_next_deadline`). A `resume` produces `resume  <none|start|startandlog>` alone.

## Module update traces, version 1

The same, for a Shimmer3R's Bluetooth module update (ABI 16). The first line is
`shimmer-host-core-if820-trace<TAB>1`, and the file name starts with `if820_`. The second is
`new  <image>  <first chunk>`: the image, hex, and the first write's size (0 for 512), for
`shimmer_host_core_if820_update_new`.

**Calls,** each with its monotonic time last but for `openfailed`'s reason: `call  start  <t>`,
`call  opened  <attempt>  <1 secure, 0 plain>  <t>`,
`call  openfailed  <attempt>  <1 transient, 0 not>  <t>  <why>`, `call  written  <id>  <1 taken, 0
failed>  <t>`, `call  status  <byte>  <t>`, `call  linklost  <t>`, `call  cancel  <t>` and
`call  tick  <t>`: `shimmer_host_core_if820_update_start`, `_opened`, `_open_failed`, `_written`,
`_status`, `_link_lost`, `_cancel` and `_tick`.

**What a call produced:** each step, in order (`shimmer_host_core_if820_update_next_step`):
`step  open  <attempt>`, `step  reconnect  <attempt>`, `step  drop`,
`step  write  <id>  <1 data, 0 control point>  <bytes, hex>`, `step  progress  <sent>  <total>`,
`step  status  <text>`, and `step  finished  <complete>  <cancelled>  <transient>  <status or -1>
<bytes>  <crc32>  <chunk>  <service: -1, 0 plain, 1 secure>  <duration ms>  <message>`, the numbers
decimal; then `deadline  <ms>` or `deadline  none` (`if820_update_next_deadline`).

## Dock traces, version 1

The same, for the dock protocol (ABI 17): a Shimmer3R over its USB-C port, or a Shimmer3 in its
dock. The first line is `shimmer-host-core-dock-trace<TAB>1`, and the file name starts with
`dock_`. One dock handle (`shimmer_host_core_logandstream_dock_new`) serves the whole trace. They are written
by `tests/logandstream/dock.rs`, against a device scripted after the firmware's dock handlers.

**Calls,** `call  <op>  <monotonic_ms>  <wall_ms>  [argument]`, as a protocol trace's:

| op | The call | argument |
|---|---|---|
| `connect`, `receive`, `tick`, `linklost` | `shimmer_host_core_logandstream_dock_connect`, `_receive`, `_tick`, `_link_lost` | as a protocol trace's |
| `readbattery`, `readclock`, `setclock`, `readconfig` | `dock_read_battery`, `dock_read_real_time_clock`, `dock_set_real_time_clock`, `dock_read_configuration` | |
| `writeconfig` | `dock_write_configuration` | the configuration bytes, hex |
| `clockwithconfig` | `dock_set_clock_with_configuration` (ABI 31); it sends nothing, so only the deadline follows | 1 or 0 |
| `readmemory` | `dock_read_expansion_board_memory` | two fields: the host offset and the length, decimal |
| `writememory` | `dock_write_expansion_board_memory` | two fields: the host offset, decimal, then the bytes, hex |
| `readbtversion` | `dock_read_bluetooth_module_version` | |
| `factorytest` | `dock_start_factory_test` | the suite, decimal |
| `readclocksettime` | `dock_read_clock_set_time` (ABI 21) | |
| `writeboardid` | `dock_write_expansion_board_id` (ABI 21) | two fields: the offset into the identity page, decimal, then the bytes, hex |
| `enterbootloader` | `dock_enter_bootloader` (ABI 21) | the seconds, decimal |
| `writeboard` | `dock_write_expansion_board` (ABI 24) | three fields: the board's ID, revision and special revision, decimal |
| `clocksettime` | a query: `dock_clock_set_time` (ABI 21) | |
| `identity` | a query: `dock_mac_address`, each `dock_device` item and `dock_configuration` | |
| `namesunsupported` | a query: `dock_names_unsupported` | |
| `readnames` | a query: `dock_read_names` of these bytes, then each `dock_names` and `dock_names_problem` | the record, hex |
| `buildnames` | a query: `dock_build_names` | four fields: the Bluetooth Classic, BLE, USB product and USB manufacturer names |
| `namecheck` | a query: `dock_name_limit`, `_name_problem`, `_name_preview` and `_stock_name` of one name | two fields: the name (`SHIMMER_NAME_*`), then the text |
| `calibrations` | a query (ABI 36): `dock_calibration_count`, then for each calibration its sensor ID, range, sensor key, range label and values, answered as a protocol trace's `calibrations` | |
| `calibrationwarnings` | a query (ABI 36): `dock_calibration_warning_count`, then each warning's key and message, answered as a protocol trace's | |
| `rewrittenbytes` | a query (ABI 36): `dock_config_rewritten_range_*`, answered as a protocol trace's | |
| `hostcalibrations` | a query (ABI 49): a new configuration of the docked device (`config_new_from_dock`), given the card's calibration file (`config_apply_calibration_dump`), then each edit in order, then `config_bytes` and `config_calibration_dump`; the configuration is freed after | two fields: the file, hex, or `-` for none (nothing given); then `-` for no edits, or edits joined by `,`: a setting's key and number, `<key>=<n>` (`config_set`), or a calibration typed for a range, `calibration:<sensor ID>:<range>:<time ms>=<offset x;y;z;sensitivity x;y;z;alignment by rows, 15 values joined by ;>` (`config_set_calibration_for_range`) |

**What a call produced:** a query's answer first:
`identity  <MAC, or none>  <the eight SHIMMER_DEVICE_ items, or none>` and
`configuration  <bytes, or none>`; `namesunsupported  <why, or none>`;
`names  <1 or 0>  <the four names>  <why it is not valid, or none>`; `record  <bytes, or none>`;
`namecheck  <limit>  <problem, or none>  <preview>  <stock name>`;
`clocksettime  <ms>` (as a sample's values are written) or `clocksettime  none`; a line per
`calibration` or `calibrationwarning`, and `rewrittenbytes  <runs, or none>`, as a protocol trace
writes them (ABI 36); `hostcalibrations  <records taken>  <bytes>  <dump, or none>` (ABI 49): the
records the file gave, the configuration's bytes after the edits and the dump to write back, hex.
Then each write
(`write  <bytes>`), each event, and `deadline  <ms>` or `deadline  none`. The events are a
protocol trace's where they are the same kind (`state`, `initialised` with no channel lines,
`error`, `discarded`, `linklost`, `battery`, `clock`, `factorytest`), and two of the dock's own:
`event  memory  <offset>  <bytes>` (EXPANSION_BOARD_MEMORY: the offset as a sample's values are
written, then the bytes, hex) and `event  dockresult  <values>  <text>` (DOCK_RESULT: the request
and the outcome, `SHIMMER_DOCK_REQUEST_*` and `SHIMMER_DOCK_*`, as a sample's values are written,
then the text).

## Smart dock traces, version 1

The same, for a multi-slot dock's own protocol (ABI 18): a Base6's or a Base15's command port, and
the dock protocol on the Shimmer's UART, its other port. The first line is
`shimmer-host-core-smart-dock-trace<TAB>1`, and the file name starts with `smart_dock_`. One
base handle (`shimmer_host_core_smartdock_new`) serves the whole trace. They are written by
`tests/smartdock/main.rs`, against a base scripted after the Java listener's comments.

**Calls,** `call  <op>  <monotonic_ms>  <wall_ms>  [argument]`, as a protocol trace's:

| op | The call | argument |
|---|---|---|
| `connect`, `receive`, `tick`, `linklost` | `shimmer_host_core_smartdock_connect`, `_receive`, `_tick`, `_link_lost` | as a protocol trace's |
| `readoccupancy`, `readactiveslot`, `disconnectall` | `smartdock_read_occupancy`, `smartdock_read_active_slot`, `smartdock_disconnect_all_slots` | |
| `selectslot` | `smartdock_select_slot` | two fields: the slot and the access (`SHIMMER_SLOT_*`), decimal |
| `base` | a query: each `smartdock_base` item and `smartdock_slot_count` | |
| `uartconnect` | a new dock handle (`shimmer_host_core_logandstream_dock_new`) for the Shimmer's UART, freeing the one before, then `dock_connect` | |
| `uartreceive`, `uarttick`, `uartlinklost` | `dock_receive`, `dock_tick` and `dock_link_lost` of that dock | as a dock trace's |

**What a call produced.** A base call's: a query's answer first,
`base  <the five SHIMMER_DEVICE_ items, HARDWARE_VERSION to FIRMWARE_INTERNAL, or none>  <slot
count>`; then each write (`write  <bytes>`), each event, and `deadline  <ms>` or `deadline  none`
(`smartdock_next_deadline`). The events are a protocol trace's where they are the same kind
(`state`, `initialised` with no channel lines, `error`, `discarded`, `linklost`), and four of the
base's own, their values written as a sample's are: `event  occupancy  <values>` (OCCUPANCY: one
per slot, 1 or 0), `event  activeslot  <values>` (ACTIVE_SLOT: the slot and the access, or 0 and
-1), `event  restarted` (SMARTDOCK_RESTARTED) and `event  baseresult  <values>  <text>` (SMARTDOCK_RESULT:
the request and the outcome, `SHIMMER_SMARTDOCK_REQUEST_*` and `SHIMMER_SMARTDOCK_*`, then the text). A
`uart` call's is a dock trace's: that dock's writes, events and deadline.

## Span traces, version 1

The same, for the NeuroLynQ Span (ABI 41): the 802.15.4 dongle that polls NeuroLynQ's nodes, over
its USB port. The first line is `shimmer-host-core-span-trace<TAB>1`, and the file name starts with
`span_`. One Span handle (`shimmer_host_core_neurolynq_span_new`) serves the whole trace. They are written
by `tests/neurolynq/span.rs`, from bytes captured from a Span and its nodes, and are in
`traces/neurolynq/` (above).

**Calls,** `call  <op>  <monotonic_ms>  <wall_ms>  [arguments]`, as a protocol trace's, the
arguments decimal unless said otherwise:

| op | The call | arguments |
|---|---|---|
| `connect`, `receive`, `tick`, `linklost` | `shimmer_host_core_neurolynq_span_connect`, `_receive`, `_tick`, `_link_lost` | as a protocol trace's |
| `readsettings`, `spectrumscan` | `neurolynq_span_read_settings`, `neurolynq_span_spectrum_scan` | |
| `writesettings` | `neurolynq_span_write_settings` | four fields: the channel, group, address and window in ticks |
| `send` | `neurolynq_span_send` | two fields: the destination, and the payload, hex; an empty payload is an empty last field, so the line ends in a tab |
| `requestdata`, `requeststatus`, `stoprecording`, `stopall`, `sync` | `neurolynq_span_request_data`, `neurolynq_span_request_status`, `neurolynq_span_stop_recording`, `neurolynq_span_stop_all`, `neurolynq_span_sync` | the destination (65535: every node) |
| `startrecording` | `neurolynq_span_start_recording` | two fields: the destination and the session |
| `testcommand` | `neurolynq_span_test_command` | three fields: the destination, the sub-command and the LED byte |
| `sweep` | `neurolynq_span_set_sweep` (which sends nothing; its times are only the line's) | two fields: the window in ticks and the highest node address |
| `span` | a query: each `neurolynq_span_version` item and each `neurolynq_span_settings` item | |

**What a call produced.** A query's answer first, `span  <the five SHIMMER_DEVICE_ items,
HARDWARE_VERSION to FIRMWARE_INTERNAL, or none>  <the four SHIMMER_NEUROLYNQ_SPAN_SETTING_ items, or none>`
(one `none` for each part, not one for each item);
then each write (`write  <bytes>`), each event, and `deadline  <ms>` or `deadline  none`
(`neurolynq_span_next_deadline`). The events are a protocol trace's where they are the same kind (`state`,
`initialised` with no channel lines, `error`, `discarded`, `linklost`), and seven of the Span's
own, their values written as a sample's are:

| Event | Line |
|---|---|
| NEUROLYNQ_SPAN_SETTINGS | `event  spansettings  <values>`: the channel, group, address and window in ticks |
| NEUROLYNQ_SPECTRUM | `event  spectrum  <values>`: 86 values in dBm, NaN for a point not measured |
| NEUROLYNQ_NODE_DATA | `event  nodedata  <values>  <bytes>`: the frame's seven values (destination, source, AM id, raw RSSI, RSSI in dBm, and the monotonic and wall times of the read that ended the frame), then the GSR range, the GSR ADC value and the heart rate (-1: none); then `neurolynq_span_event_bytes`, hex |
| NEUROLYNQ_NODE_STATUS | `event  nodestatus  <values>  <bytes>`: the frame's seven, then the status, the battery ADC value, the charger and the used space in KiB (-1: not sent); then the bytes |
| NEUROLYNQ_RADIO_FRAME | `event  radioframe  <values>  <bytes>`: the frame's seven, then the bytes |
| NEUROLYNQ_POWER_ON_RESET | `event  poweronreset` |
| NEUROLYNQ_SPAN_RESULT | `event  spanresult  <values>  <text>`: the request and the outcome, `SHIMMER_NEUROLYNQ_SPAN_REQUEST_*` and `SHIMMER_NEUROLYNQ_SPAN_*`, then the text |

## Node traces, version 1

The same, for a NeuroLynQ node over its own link (ABI 42): a ShimmerGQ in its dock, or a Verisense
running NeuroLynQ's node firmware over USB. The first line is `shimmer-host-core-node-trace<TAB>1`,
and the file name starts with `node_`. One node handle (`shimmer_host_core_neurolynq_node_new`) serves the
whole trace. They are written by `tests/neurolynq/node.rs` and, for a Verisense node's storage,
`tests/neurolynq/node_storage.rs`, and are in `staged-traces/node/` (above).

**Calls,** `call  <op>  <monotonic_ms>  <wall_ms>  [arguments]`, as a Span trace's:

| op | The call | arguments |
|---|---|---|
| `connect`, `receive`, `tick`, `linklost` | `shimmer_host_core_neurolynq_node_connect`, `_receive`, `_tick`, `_link_lost` | as a protocol trace's |
| `readbattery`, `readclock`, `setclock`, `readclocksettime` | `neurolynq_node_read_battery`, `neurolynq_node_read_real_time_clock`, `neurolynq_node_set_real_time_clock`, `neurolynq_node_read_clock_set_time` | |
| `readradiosettings`, `readliveradiosettings` | `neurolynq_node_read_radio_settings`, `neurolynq_node_read_live_radio_settings` | |
| `writeradiosettings` | `neurolynq_node_write_radio_settings` | four fields: the channel, group, address and window in ticks |
| `readinfomem` | `neurolynq_node_read_infomem` | two fields: the offset and the length |
| `writeinfomem` | `neurolynq_node_write_infomem` | two fields: the offset, and the bytes, hex; no bytes is an empty last field |
| `setled` | `neurolynq_node_set_led` | the LED state, `SHIMMER_NEUROLYNQ_NODE_LED_*` |
| `enterbootloader` | `neurolynq_node_enter_bootloader` | the delay in seconds |
| `readstorageinfo`, `liststorage` | `neurolynq_node_read_storage_info`, `neurolynq_node_list_storage` | |
| `readstoragesession` | `neurolynq_node_read_storage_session` | the index |
| `readstoragefiles` | `neurolynq_node_read_storage_files` | the session's handle |
| `readstoragewindow` | `neurolynq_node_read_storage_window` | four fields: the handle, the file, the offset and the length |
| `readstoragefile` | `neurolynq_node_read_storage_file` | three fields: the handle, the file and its size |
| `downloadstorage` | `neurolynq_node_download_storage` | the stamp |
| `erasestorage` | `neurolynq_node_erase_storage` | two fields: the scope, `SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_*`, and the handle |
| `formatstorage` | `neurolynq_node_format_storage` | the mode, `SHIMMER_NEUROLYNQ_NODE_STORAGE_FORMAT_*` |
| `node` | a query: `neurolynq_node_kind`, each `neurolynq_node_version` item, `neurolynq_node_mac`, each `neurolynq_node_board` item, each `neurolynq_node_stored_settings` item and `neurolynq_node_clock_set_time` | |

**What a call produced.** A query's answer first, `node  <kind>  <the five SHIMMER_DEVICE_ items>
<the MAC>  <the three SHIMMER_NEUROLYNQ_NODE_BOARD_ items>  <the four SHIMMER_NEUROLYNQ_SPAN_SETTING_ items>  <the
clock's set time>`, each part `none` while unknown (one `none` for each part, not one for each item);
then each write, each event, and the deadline (`neurolynq_node_next_deadline`), as a Span trace's. The events
are a protocol trace's where they are the same kind (`state`, `initialised`, `error`, `discarded`,
`linklost`, `battery`, `clock`, `poweronreset`), and the node's own:

| Event | Line |
|---|---|
| NEUROLYNQ_NODE_INFOMEM | `event  nodeinfomem  <values>  <bytes>`: the offset; then `neurolynq_node_event_bytes`, hex |
| NEUROLYNQ_NODE_RADIO_SETTINGS | `event  noderadiosettings  <values>`: the channel, group, address and window in ticks, then 1 for InfoMem's (stored) or 0 for the radio's own |
| NEUROLYNQ_NODE_RESULT | `event  noderesult  <values>  <text>`: the request and the outcome, `SHIMMER_NEUROLYNQ_NODE_REQUEST_*` and `SHIMMER_NEUROLYNQ_NODE_*`, then the text |
| NEUROLYNQ_NODE_STORAGE_INFO | `event  nodestorageinfo  <values>`: INFO's 18 values, `SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_*` in order |
| NEUROLYNQ_NODE_STORAGE_SESSION | `event  nodestoragesession  <values>  <text>`: the total, index, handle, state, flags, session number, folder number, file count and bytes; then `<trial folder>/<session folder>` |
| NEUROLYNQ_NODE_STORAGE_FILES | `event  nodestoragefiles  <values>`: the handle, then each file's number and size |
| NEUROLYNQ_NODE_STORAGE_WINDOW | `event  nodestoragewindow  <values>  <bytes>`: the handle, file, offset, complete, CRC-32 mismatch, duplicates, frames past a gap, damaged frames, 1 if the END came (else 0), and the END's bytes sent, file size, CRC-32 and status (each -1 without an END); then the bytes kept, hex |
| NEUROLYNQ_NODE_STORAGE_PROGRESS | `event  nodestorageprogress  <values>`: the handle, file, the file's bytes so far, its size, the download's bytes so far and its total |
| NEUROLYNQ_NODE_STORAGE_PLAN | `event  nodestorageplan  <values>  <text>`: the files and bytes; then `<stamp>/<mac folder>` |
| NEUROLYNQ_NODE_STORAGE_DATA | `event  nodestoragedata  <values>  <bytes>`: the handle and file; then the file, hex |
| NEUROLYNQ_NODE_STORAGE_FILE | `event  nodestoragefile  <values>  <path>  <bytes>`: its place in the plan, the handle, file and size; then its path below the Backup root, and the file, hex |

## SD session traces, version 1

The same, for an SD session's reader (ABI 19): a logging session's files read as one recording. The
first line is `shimmer-host-core-sd-session-trace<TAB>1`, and the file name starts with
`sd_session_`. One session handle (`shimmer_host_core_logandstream_sd_session_new`) serves the whole trace.

**Calls:**

| Call | The call | What it produced |
|---|---|---|
| `call  choosefiles  [name  ...]` | `sd_session_choose_files` with the names, an LF between each two (none: an empty string) | `files  [name  ...]`, each `sd_session_file_name` in order; or `refused  <why>`, `sd_session_refusal` |
| `call  startfile  <name>` | `sd_session_start_file` | Its events, then `records  <records>  <dropped>` |
| `call  receive  <bytes>` | `sd_session_receive`, the open file's next chunk, hex | As `startfile` |
| `call  finishfile` | `sd_session_finish_file` | As `startfile` |
| `call  finish` | `sd_session_finish` | As `startfile` |

The events are an SD trace's (`initialised` with its channel list, `sample`, `error`, `discarded`),
and the records the session's so far (`sd_session_records`, `sd_session_dropped_records`).

## Factory report traces, version 1

The factory test report reader (ABI 19). The first line is
`shimmer-host-core-factory-report-trace<TAB>1`, and the file name starts with `factory_report_`.

**Calls.** `call  parse  <text>`: `shimmer_host_core_logandstream_factory_test_report_parse` of the report's
text, given as the hex of its UTF-8, into a report of its own, freed after. `call  verisenseparse
<text>` (ABI 20): the same with `shimmer_host_core_verisense_factory_test_report_parse`, a
Verisense's report.

**What it produced:** each record in order, `record  <i>` from 0 (the report, then each test), then
each of its fields in order: `number  <key>  <bits>` (`factory_test_report_field_number`, as a
sample's values are written) or `text  <key>  <text>` (`factory_test_report_field_text`, as the hex
of its UTF-8, since a test's `detail` holds line feeds); then each failed test,
`failed  <number>  <test, or none>` (`factory_test_report_failed_number` and `_failed_test`).

## File records traces, version 1

The readers of the files written beside a data file (ABI 22). The first line is
`shimmer-host-core-file-records-trace<TAB>1`, and the file name starts with `file_records_`.

**Calls,** each into a handle of its own, freed after (`shimmer_host_core_file_records_free`):

| Call | The call |
|---|---|
| `call  eventfile  <bytes>` | `shimmer_host_core_logandstream_event_file_parse` of the file's bytes, hex (possibly none) |
| `call  audiowav  <file length>  <bytes>` | `shimmer_host_core_logandstream_audio_wav_header_parse` of the bytes, hex (possibly none), with the file length, decimal (0 where the host does not know it) |
| `call  audiofingerprint  <bytes>` | `shimmer_host_core_logandstream_audio_fingerprint_file_parse` of the file's bytes, hex |

**What it produced:** for a file that does not read, one line, `refused  <why>`
(`file_records_refusal`, which is NULL for a file that reads; its record count is then 0).
Otherwise each record in order, `record  <i>` from 0 (the header, then each record of the file),
then each of its fields in order: `number  <key>  <bits>` (`file_records_field_number`, as a
sample's values are written) or `text  <key>  <text>` (`file_records_field_text`, as the hex of its
UTF-8), as a factory report trace writes them.

## Verisense session traces, version 1

A Verisense on one link (ABI 20). The first line is
`shimmer-host-core-verisense-session-trace<TAB>1`, and the file name starts with
`verisense_session_`. Times are monotonic milliseconds.

**Calls:**

| Call | The call | What it produced |
|---|---|---|
| `call  connect  <t>`, `tick`, `linklost`, `start`, `stop`, `sync` | `verisense_session_connect`, `_tick`, `_link_lost`, `_start_streaming`, `_stop_streaming`, `_sync` | Each write, `write  <1 with response, 0 without>  <bytes>` (`verisense_session_next_write`, `_write_with_response`); each event; then `deadline  <ms>` or `deadline  none` |
| `call  receive  <t>  <bytes>` | `verisense_session_receive` | As `connect` |
| `call  writeconfig  <t>  <bytes>` | `verisense_session_write_operational_config` | As `connect` |
| `call  new` | the session freed, and a new one made (`verisense_session_new`) | Nothing |
| `call  retry  <retries>` | `verisense_connect_retry_new` | Nothing |
| `call  retrybegin`, `call  retrycancel` | `verisense_connect_retry_begin`, `_cancel` | Nothing |
| `call  retryfailed  <cause>` | `verisense_connect_retry_failed`, the cause `timeout`, `linklost`, `unexpectedreply`, `refused` (`SHIMMER_VERISENSE_CAUSE_*`) or `other` (-1) | `again  <retry>  <reason>` (`_again`, `_reason`), `cancelled` or `giveup` |
| `call  readcalibration  <t>` | `verisense_session_read_calibration` (ABI 23) | As `connect` |
| `call  writecalibration  <t>  <blob>` | `verisense_session_write_calibration` (ABI 23) | As `connect` |
| `call  ppgledtest  <t>  <1 or 0>` | `verisense_session_max86xxx_led_test` (ABI 23) | As `connect` |
| `call  debugcommand  <t>  <request>` | `verisense_session_debug_command` (ABI 23): the command's request bytes, `[header][length, 2 bytes][mode][arguments]`, stand for it; the command is the mode (`SHIMMER_VERISENSE_DEBUG_*`), `arg0` the little-endian value of the one or two bytes after it, `arg1` that of the two after those, 0 where there are none | As `connect` |
| `call  factorytestreport  <t>  <hardware major>  <hardware minor>  <hardware internal>  <suite>  <quiet ms>` | `verisense_session_run_factory_test_report` (ABI 23) | As `connect` |
| `call  query  <t>  <query>  [time ms]` | `VerisenseSession::query` (the library only, `library-traces/`): the query by its name, `status`, `status2`, `time`, `set_time` (with the time it sets, milliseconds since 1970), `ble_link_parameters` or `ble_link_optimisation` | As `connect` |

**The events:** `event  state  <STATE>` (a protocol trace's names); `event  ready`, then
`production  <fields>` and each of the production configuration's fields, `number  <key>  <bits>` or
`text  <key>  <text>` (`verisense_session_production_field_*`), then `operational  <bytes>` or
`operational  none` (`verisense_session_operational`); `event  result  <request>  <complete>  <text>`,
the request `start_streaming`, `stop_streaming` or `write_operational_config`; `event  stream
<bytes>`; `event  syncdata  <index>  <bytes>`; `event  syncresult  <complete>  <payloads>  <text>`;
`event  discarded  <text>`; `event  error  <cause>  <text>`. And the operations' (ABI 23), each
after the session's own events of the same call: `event  calibration  <blocks or none>  <bytes>`
(VERISENSE_CALIBRATION, -1 blocks written `none`); `event  ppgledtestfailed  <reason>  <1, 0 or
unknown>` (VERISENSE_PPG_LED_TEST_FAILED, the reason by its code `ppg-comms`, `not-supported`,
`no-response` or `unknown`, and -1 written `unknown`); `event  debugreply  <command>  <bytes>`
(VERISENSE_DEBUG_REPLY); `event  payloadcrcerrors  <count>  <bank indexes, joined by commas>`
(VERISENSE_PAYLOAD_CRC_ERRORS, its values); `event  factorytestreporttext  <text>` and `event
factorytestreport  <outcome>  <text>` (VERISENSE_FACTORY_TEST_REPORT_TEXT and _REPORT, the text as
the hex of its UTF-8, since it holds tabs and line ends; the outcome a `SHIMMER_FACTORY_TEST_*`);
and `event  operation  <name>  <complete>  <text>` (VERISENSE_OPERATION_RESULT, the operation by its
code `read_calibration`, `write_calibration`, `start_ppg_led_test`, `stop_ppg_led_test` or
`factory_test_report`, and a debug command by its own name, from the third value). A debug
command's name, by its code: 0x02 `erase_flash_lookup_table`, 0x04 `erase_long_term_flash`, 0x05
`erase_short_term_flash_1`, 0x06 `erase_short_term_flash_2`, 0x0C `load_test_lookup_table`, 0x0D
`led_test`, 0x0F `check_payload_crc_errors`, 0x11 `power_profiler`, 0x13 `system_reset`, 0x14
`ic_power_consumption_test`, 0x15 `delete_all_bonds`. And a query's end, the library only, after
the operations': `event  query  <query>  <complete>  <bytes or none>  <text>`, the reply's payload,
`none` for the clock set and for a query not answered. Numbers are decimal.

## Button mode traces, version 1

The button mode in two parts (ABI 23): configuration byte 232's button mode shown as whether every
press is recorded and what a press does to logging. The first line is
`shimmer-host-core-button-mode-trace<TAB>1`, and the file name starts with `button_mode_`. Its
calls are pure, with no handle. A logging choice is its `SHIMMER_BUTTON_LOGGING_*` code: 0 as
before, 1 none, 2 a single press, 3 a double press. Numbers are decimal.

| Call | The call | What it gave |
|---|---|---|
| `call  split  <value>` | `button_mode_records_presses` and `button_mode_logging` of a value of byte 232 | `split  <1 or 0>  <logging>` |
| `call  join  <1 or 0>  <logging>` | `join_button_mode` | `join  <mode>`, or `join  none` for SHIMMER_ERROR_REFUSED |
| `call  canrecord  <logging>` | `can_record_presses_with` | `canrecord  <1 or 0>` |
| `call  withrecording  <value>  <1 or 0>` | `with_press_recording`, with Start Logging On Button Press (byte 217 bit 5) | `withrecording  <value>` |
| `call  options` | `button_logging_option_count`, then each `_value` and `_label` | `option  <logging>  <label>`, each |

## Stream clock traces, version 1

The LSL stream's clock (ABI 51): the map from a sample's time on the device's clock to the
host's. The first line is `shimmer-host-core-stream-clock-trace<TAB>1`, and the file name starts
with `lsl_stream_clock`. One clock serves the trace, made afresh at each `new` or `newparams`. Every
float, in a call and in what it gave, is its IEEE 754 bits as 16 lowercase hex digits, so that a
binding is held to the last bit; a NaN is `7ff8000000000000`. Non-finite times are not in a trace:
the C ABI answers NaN for them and learns nothing.

| Call | The call | What it gave |
|---|---|---|
| `call  new` | `shimmer_host_core_stream_clock_new`, the clock before it freed | Nothing |
| `call  newparams  <window_s>  <block_s>  <min_baseline_s>  <fit_span_s>  <max_drift>  <slew>  <warmup_s>` | `shimmer_host_core_stream_clock_new_with_params` | Nothing |
| `call  stamp  <device_s>  <arrival_s>` | `shimmer_host_core_stream_clock_stamp`, then `_offset`, `_drift_ppm` and `_warmed_up` | `stamp  <stamp>  <offset>  <drift_ppm>  <warmed_up: 0 or 1>` |
| `call  latency  <offset_ms>` | `shimmer_host_core_stream_clock_set_latency` with the offset in seconds (a binding takes milliseconds, and divides by 1000), then `_latency`, times 1000 | `latency  <offset_ms read back>` |
| `call  reset` | `shimmer_host_core_stream_clock_reset`, then `_offset`, `_drift_ppm` and `_warmed_up` | `reset  <offset>  <drift_ppm>  <warmed_up>` |

## Verisense DFU traces, version 1

A Verisense's firmware update (ABI 20). The first line is
`shimmer-host-core-verisense-dfu-trace<TAB>1`, and the file name starts with `verisense_dfu_`.
Times are monotonic milliseconds.

**Calls:**

| Call | The call | What it produced |
|---|---|---|
| `call  secure  <serial or ble>  <write size>  <packet gap ms>  <ping id>  <object attempts>  <request timeout ms>  <init packet>  <image>` | `verisense_dfu_new`, the DFU before it freed | Nothing |
| `call  buttonless` | `verisense_dfu_new_buttonless`, the DFU before it freed | Nothing |
| `call  start  <t>`, `linklost`, `cancel`, `tick` | `verisense_dfu_start`, `_link_lost`, `_cancel`, `_tick` | Each step, in order; then `deadline  <ms>` or `deadline  none` |
| `call  received  <t>  <bytes>` | `verisense_dfu_received` | As `start` |
| `call  written  <id>  <1 made, 0 failed>  <t>` | `verisense_dfu_written` | As `start` |
| `call  writesize` | `verisense_dfu_write_size`, a query | `writesize  <bytes>` |
| `call  attempts  <enterdfumode or transfer>  <total>` | `verisense_dfu_attempts_new`, the attempts before them freed | `attempt  <attempt>  <total>` (`_attempt`, `_total`) |
| `call  attemptfailed  <complete>  <cancelled>  <transient>` | `verisense_dfu_attempts_failed` | `retry  <attempt>  <delay ms>  <status>` (`SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS`, `_status`) or `retry  none`; then `attempt  <attempt>  <total>` |

**The steps:** `step  write  <id>  <channel>  <bytes>`, the channel `serial`, `controlpoint`, `packet`
or `buttonless`; `step  progress  <init or firmware>  <sent>  <total>`; `step  status  <text>`;
`step  log  <text>`; `step  finished  <complete>  <cancelled>  <transient>  <result or -1>
<extended error or -1>  <firmware bytes>  <message>`. Numbers are decimal.

## Verisense vectors, version 1

A Verisense speaks its own protocol, not LogAndStream. Its messages, payloads, configuration, data
and calibration are calls rather than a run, so their vectors record calls; its session and firmware
update are runs, and have traces of their own (above). They are written by `tests/verisense/vectors.rs`
from the Java driver's reference data (`tests/data/java_verisense_messages.txt`,
`tests/data/verisense_operational_config_devices.txt`, `tests/data/java_verisense_data.txt`),
ASM_PC's (`tests/data/java_verisense_files.txt`) and the cases of the Verisense tests, and
regenerated, like the traces, with `SHIMMER_UPDATE_TRACES=1 cargo test`.

| File | What it covers |
|---|---|
| `requests` | Every request: those that take nothing; the time, from the reference's whole milliseconds, and before 1970 refused; the production configurations of the reference and each length from 0 to 100 bytes, refused outside 11 to 56; the operational configurations of the reference and each length, refused under 50; the BLE link's two, with the reference's production configurations and ones made each side of firmware v1.04.023, an erased major, none, and bytes that are not one |
| `received` | Notifications joined into messages: the reference's scenarios (one message in one notification and across several, a header split, the rest of one notification starting the next message, gaps, stream messages back to back), each from a reset; the firmware's framing (a stream message whole, cut short, in 5-byte notifications, after garbage and leading zeros, corrupted then a good one, 2,005 bytes in 244-byte notifications), a reply's payload byte equal to its header, a status cut short and kept across an ACK until a reset, the firmware's NACKs and its newer properties, and the host's own requests, which a device never sends; and the reference's data payloads through the CRC check |
| `payloads` | Every payload kind empty; the reference's 114 statuses, and one built from the firmware's layout at every length from 23 to 66 bytes, with each charger status; the reference's production configurations, one of 56 bytes at every length from 10, its optional fields, each board's charger chip, the DFU flag, an erased one; the reference's times, pending events, record buffers, RWC schedules (and one at each length where a field arrives), event logs (the recorded one among them, and every event code), flash lookup tables (but its 50,692-byte one) and CRC-error banks; the BLE link's parameters |
| `operational_config` | Operational configurations made: each of the reference's devices (its configuration on its board and firmware), each board on firmware v2.01.003, and each firmware where a field or rule arrives on a board that shows it; then every sensor turned on and off. Every setting set, on a first-generation board, both second-generation boards and the passkey's firmware; Bluetooth and USB kept as the firmware keeps them; values held to their fields; the codes the firmware reserves, and settings and sensors a board does not have, refused; configurations from 50 to 93 bytes; and bytes or versions that make none. Then the algorithm hub (ABI 29): on a Pulse+ from revision 9 on v2.01.005 and of no known version, whether its PPG needs the hub, and the hub's issues with the PPG alone, the hub on, its report mode 0, its automatic exposure control off, and the hub off again; and on an SR68-8 and an SR61-5, which have no hub. Then the firmware's own PPG (`ppg_fw_control`, GEN_CFG_3's bit 7) on an SR68-10: on v2.02.000 byte 4 0x82 read as it and LED mode 2, the bit cleared and set with the rest of the byte kept, the hub's issues with green on (none) and with the hub on; on v2.01.005, which ignores the bit, no such setting, and the PPG alone needing the hub |
| `data_blocks` | Streamed data payloads decoded, a stream per case of the reference, its payloads in turn: the LIS2DW12 and the LSM6DS3; the GSR on each front end, with the battery and the GSR+'s charge carried from block to block; the battery behind the second generation's divider; the charging voltage; the MAX86916 with all four channels and on the dev board; the second generation's PPG through the algorithm hub, before firmware v2.02.000 and from it, its count and the channels on (green and red with signed values at full scale, the least and -1, IR alone at 200 Hz, all three), and at 25 Hz on earlier firmware whatever PPG_SR holds, its values unsigned; the firmware's own PPG (`ppg_fw_control` on v2.02.000), three samples a block, at PPG_SR's rate over SMP_AVE's samples, PPG_SR stepped down as the firmware steps it, for the shared vectors V7-V15 (25, 50, 200, 200 from 400 Hz, 200 from 1000 / 4, 125, 31.25, 1.5625 and 12.5 Hz), and with the hub on as well at 200 Hz; the LSM6DSV with its accel, gyro and mag on both second-generation boards; the ambient light, with and without its dark channel; the skin temperature. The payloads the core refuses: sensor IDs without a decoder, the second generation's on a first-generation board, a sensor off, a rate off, samples not whole, an LSM6DSV entry count past its bytes, a hub PPG count its bytes are not and a hub PPG block with no count, a PPG on a board without one, and the reference's payloads cut too short for a block or for a PPG's LED currents; two it decodes, half a FIFO and none. And ten blocks whose ticks wrap twice, the minutes counted across them |
| `firmware_update` | The DFU-mode request (ABI 20), and which replies to it over USB say the unit cannot take its update there: NACKs of DFU_MODE, generic and of its property, and not a NACK of its command, its ACK, its response or a NACK of another property |
| `calibration` | Calibration blobs (ABI 20, `tests/verisense/calibration.rs`): one read back as written, its own block dated and of good quality beside a default, and each block's calibration at its range or none; the blobs the core refuses; each seed, on a first-generation board and both second-generation ones; CRCs, each board's calibration sensors, and the firmware with the blob. A streamed LIS2DW12 block decoded with a device's blob at its range, with one lacking its range (the default kept) and with none; a logged file of the second generation's LSM6DSV read with a blob given a bias, and without |
| `utilities` | A host's utilities (ABI 23, `tests/verisense/utilities.rs`'s cases): the pairing PIN from IDs, trimmed and with a leading `Verisense-` in either case, and IDs refused; a passkey ID's passkey; advertised names split, their prefix keeping its dashes, and names that are none; names built, trimmed, and none with a part empty; the MAC ID and the file tag; a synced binary file's, a calibration blob's and a parsed CSV file's names, on a leap day, 1970's second before and a year past 2099, and an empty source refused; the folders under a sensor's; the trial, participant and sensor folders, trimmed, and each refused empty or with a path separator; a duplicate's suffix, refused under 2, and the next name free among those already there, a gap filled; each board's charger status text for every value; and firmware versions as text |
| `data_files` | Logged files read, from ASM_PC's reference: a GSR+'s three payloads of LIS2DW12, GSR and battery; the first generation's PPG; the second generation's LSM6DSV, ambient light and skin temperature, and its PPG through the hub, before firmware v2.02.000 with its HUB_PPG_COLUMNS warning and counted from it, its values signed (green and red; IR alone at 200 Hz, a block after it found by its count; all three); the firmware's own PPG, built from the firmware's storage format, its six vectors (header byte 29's bit 7 with the LED drive of bytes 23-27 at 10, 40 and 127.5 mA, the hub on, v2.01.005, and no channel on; PPG_SR at 200 Hz, SMP_AVE 1), then its rate as header bytes 21 (the PPG_SR the firmware ran) and 22 (SMP_AVE) record it for the shared vectors V7-V15 (V9 and V10 recorded alike); payload designs v8 and v11. Each restart (a configuration change, a reset, midday between payloads), a run started at midday between blocks, a block split at midnight. Each problem: a payload whose CRC fails, the run after it a gap; a file cut short; an erased bank; a payload before design v8; one whose blocks cannot be walked; a block with no decoder; the ambient light's rate field reserved. Then RTC recovery over a boot's files, another boot's file left on its own clock, and within one file |

The format is the traces': UTF-8 text, LF line endings, fields separated by tabs, bytes as
lowercase hex, two digits each, and doubles as the 16 lowercase hex digits of their IEEE 754 bits.
The first line is `shimmer-host-core-verisense-vectors<TAB>1`. One messages handle
(`shimmer_host_core_verisense_new`) serves a whole file; an operational configuration lives from
its `config` call to the next, a stream from its `stream` call to the next, files from their
`files` call to the next, and a calibration from its `calibration` call to the next. For each `call` line: make that call, then write what it gave, in the form
below, and compare it with the lines up to the next `call` line.

| Call | The call | What it gave |
|---|---|---|
| `call  request  <name>  <time_ms>  <bytes>` | `verisense_request` with the request (`read_status` is SHIMMER_VERISENSE_REQUEST_READ_STATUS, and so on), the time (decimal) and the bytes, which a request that takes none ignores | `request  <bytes>`, `verisense_request_bytes`; or `refused  <why>`, `verisense_refusal` |
| `call  receive  <bytes>` | `verisense_receive` | Everything `verisense_next_received` then gives, in order: `message  <header>  <payload>` (the header as two hex digits, the payload possibly empty) or `dropped  <bytes skipped>` |
| `call  reset` | `verisense_reset` | Nothing |
| `call  payload  <kind>  <bytes>` | `verisense_parse_payload` with the kind (`status` is SHIMMER_VERISENSE_PAYLOAD_STATUS, then `production_config`, `time`, `pending_events`, `rwc_schedule`, `record_buffer_details`, `event_log`, `flash_lookup_table`, `crc_error_bank_indexes`, `ble_link_parameters`) | `refused  <why>`; or each record, `record  <i>` from 0, then each of its fields in order: `number  <key>  <bits>` or `text  <key>  <text>` |
| `call  crccheck  <bytes>` | `verisense_crc_check` | `crccheck  <1 or 0>` |
| `call  config  <hardware major>  <hardware minor>  <firmware major>  <firmware minor>  <firmware internal>  <bytes>` | `verisense_config_new` (the numbers decimal; some out of range on purpose) | `config  none` for NULL; else `bytes  <bytes>`, then each setting, `setting  <key>  <label>  <value>` (`verisense_config_get`) followed by each of its options, `option  <value>  <label>`; then each sensor, `sensor  <key>  <1 or 0>` |
| `call  set  <key>  <value>` | `verisense_config_set` | `ok` and each note, `note  <text>`; or `refused  <why>`, `verisense_config_refusal`. Then `bytes  <bytes>` |
| `call  get  <key>` | `verisense_config_get` | `value  <value>`, or `refused  <why>` |
| `call  sensor  <key>  <1 or 0>` | `verisense_config_set_sensor_enabled` | As `set` |
| `call  ppgneedshub` | `verisense_config_ppg_needs_algorithm_hub` (ABI 29) | `ppgneedshub  <1 or 0>` |
| `call  hubissues` | `verisense_config_issue_count` (ABI 29), then `verisense_config_issue_key` and `verisense_config_issue` for each | `issues  <count>`, then each `issue  <key>  <message>` |
| `call  stream  <hardware major>  <hardware minor>  <firmware major>  <firmware minor>  <firmware internal>  <bytes>` | `verisense_config_new` (the numbers decimal), then `verisense_stream_new` from it; the configuration is then freed | Nothing |
| `call  decode  <bytes>` | `verisense_stream_decode` | `refused  <why>`, `verisense_stream_refusal`; or the block, `verisense_stream_block`, as below |
| `call  files` | `verisense_files_new` | Nothing |
| `call  read  <bytes>` | `verisense_files_read` | The file just read, as below |
| `call  recover` | `verisense_files_recover_rtc` | Every file, in order, as below |
| `call  usbdfurefused  <header>` | `verisense_usb_dfu_refused`, the header as two hex digits (ABI 20) | `usbdfurefused  <1 or 0>` |
| `call  calibration` | `verisense_calibration_new` (ABI 20) | Nothing |
| `call  parsecalibration  <bytes>` | `verisense_calibration_parse` | `refused  <why>` (`verisense_calibration_refusal`); or the blob, as below |
| `call  seed  <hardware major>  <hardware minor>  <firmware major>  <firmware minor>  <firmware internal>` | `verisense_calibration_seed` | The blob, as below |
| `call  imu  <sensor ID>  <range>` | `verisense_calibration_imu` | `imu  <values>` (the 15 values as a sample's are written in the traces), or `imu  none` |
| `call  calibrationcrc  <bytes>` | `verisense_calibration_crc` | `crc  <crc>`, decimal |
| `call  calibrationsensors  <hardware major>  <hardware minor>` | `verisense_calibration_sensor_count`, then each `_sensor` | `sensors  [ID  ...]` |
| `call  hasblob  <firmware major>  <firmware minor>  <firmware internal>` | `verisense_calibration_firmware_has_blob` | `hasblob  <1 or 0>` |
| `call  streamcalibration  <1 or 0>` | `verisense_stream_set_calibration` on the stream, with the calibration (1) or null (0) | Nothing |
| `call  filescalibration  <1 or 0>` | `verisense_files_set_calibration` on the files, likewise | Nothing |
| `call  pairingpin  <ID>` | `verisense_pairing_pin` (ABI 23) | `pin  <PIN>`, or `refused  <why>` (`verisense_refusal`) |
| `call  defaultpasskey  <passkey ID>` | `verisense_default_passkey` | `passkey  <passkey>`, or `passkey  none` |
| `call  parsename  <name>` | `verisense_advertised_name_part`, parts 0, 1 and 2 | `name  <prefix>  <passkey ID>  <ID>`, or `name  none` |
| `call  buildname  <prefix>  <passkey ID>  <ID>` | `verisense_build_advertised_name` | `name  <name>`, or `name  none` |
| `call  macid  <name>` | `verisense_mac_id_from_name` | `macid  <MAC ID>`, or `macid  none` |
| `call  filetag  <ID or name>` | `verisense_device_file_tag` | `filetag  <tag>`, the tag possibly empty |
| `call  binaryfilename  <time_ms>  <first payload index>` | `verisense_binary_file_name` | `filename  <name>` |
| `call  calibrationfilename  <time_ms>  <CRC>` | `verisense_calibration_file_name` | `filename  <name>` |
| `call  csvfilename  <time_ms>  <source>  <first payload index>` | `verisense_parsed_csv_file_name` | `filename  <name>`, or `refused  <why>` |
| `call  folders` | The folders under a sensor's, `SHIMMER_VERISENSE_BINARY_FILES_FOLDER`, `_CALIBRATION_PARAMETERS_FOLDER` and `_SENSOR_CALIBRATION_FOLDER` | `folders  <each>` |
| `call  sensorfolders  <trial ID>  <participant ID>  <sensor ID>` | `verisense_sensor_folder`, folders 0, 1 and 2 | `segments  <each>`, or `refused  <why>` |
| `call  duplicate  <file name>  <n>` | `verisense_duplicate_file_name` | `filename  <name>`, or `refused  <why>` |
| `call  nextavailable  <file name>  [<a name already there>  ...]` | `verisense_next_available_file_name`, the names already there each ended by a NUL | `filename  <name>` |
| `call  chargerstatus  <hardware major>  <hardware minor>  <hardware internal>  <value>` | `verisense_charger_status_text` | `charger  <text>` |
| `call  firmwaretext  <major>  <minor>  <internal>` | `verisense_firmware_version_text` | `firmware  <text>` |

A block is written as its fields, as a payload's record's are (`number  <key>  <bits>` or
`text  <key>  <text>`, `verisense_block_field_`); then each of its channels,
`channel  <name>  <units>  <1 or 0>` (`verisense_block_channel_has_raw`); then
`times  <values>`, `calibrated  <values>` and `raw  <values>` (`verisense_block_times`,
`verisense_block_calibrated`, `verisense_block_raw`), the values as a sample's are written in the
traces, channel by channel, and empty for a block of no samples. A file is `file  <i>`; then each of
its payloads, `payload  <p>` and its fields, then each of the payload's blocks, `block  <b>` and the
block; then each problem, `problem  <k>` and its fields. A calibration blob is `bytes  <bytes>`
(`verisense_calibration_bytes`), `header  <values>` (`_values`, as a sample's are written), then each
block, `block  <i>  <values>  <data>` (`_block_values`, `_block_data`).

Text is the C ABI's, in English, and compared exactly; a NUL in it is a space, as in every string
the C ABI returns (a passkey the firmware masks reads as six). A text input (an ID, a name, a
source) is the field as it stands, its spaces and emptiness included.
