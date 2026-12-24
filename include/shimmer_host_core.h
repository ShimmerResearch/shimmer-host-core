/*
 * shimmer_host_core.h: the C interface to shimmer-host-core (ABI version 46).
 *
 * The Shimmer LogAndStream protocol (Shimmer3 from LogAndStream v1.01.003, and Shimmer3R) as an
 * I/O-free state machine, with the device model behind it: configuration, calibration and
 * decoding; a reader for the files the same firmware logs to its SD card, one at a time or a
 * session's together (see "SD data files" and "SD sessions" below); a reader for the factory
 * test's report (see "The factory test report" below); and readers for the files the firmware
 * writes beside a data file, the event file and the audio files (see "The files written beside a
 * data file" below). And a Verisense's own BLE protocol: its messages and payloads, and its operational
 * configuration (see "Verisense" below), and its sensors' data, streamed or in the files it logs
 * (see "A Verisense's data" below). Every language binds this one interface; the core itself is
 * Rust (src/ffi.rs, and src/ffi/ by family).
 *
 * Names, from ABI 44: each name says which product family it is for.
 *   shimmer_host_core_logandstream_*, ShimmerLogAndStream*, SHIMMER_LOGANDSTREAM_* and
 *     SHIMMER_EVENT_LOGANDSTREAM_*: a Shimmer3 or Shimmer3R, over Bluetooth or its dock.
 *   shimmer_host_core_smartdock_*, ShimmerSmartDock, SHIMMER_SMARTDOCK_* and
 *     SHIMMER_EVENT_SMARTDOCK_*: a Consensys Base6 or Base15's own command port.
 *   shimmer_host_core_verisense_*, ..._neurolynq_* (and its node_, span_ and port_probe_),
 *     ..._if820_*: a Verisense, NeuroLynQ, and a Shimmer3R's Bluetooth module's update.
 *   Unprefixed: what more than one family shares, the version and buffers, the states,
 *     errors and device fields, the factory test report, file records, the reconnector, the
 *     clock-drift monitor, the recorded sensor, and the events every protocol gives.
 * docs/C_ABI_RENAMES.md lists each name ABI 44 changed; nothing else changed with them. Below,
 * a call is named without its shimmer_host_core_ prefix, and a LogAndStream call without its
 * logandstream_ too: dock_connect is shimmer_host_core_logandstream_dock_connect.
 *
 * The host owns the transport and the clocks. It creates one protocol per link and calls:
 *
 *   connect         once the link is open
 *   receive         with every chunk of bytes the device sends, in order
 *   tick            whenever next_deadline is due
 *   start_streaming / stop_streaming
 *   start_data_rate_test
 *   set_sampling_rate / write_configuration
 *   write_exg_registers / write_calibration / write_calibration_dump
 *   read_battery / read_status
 *   read_real_time_clock / set_real_time_clock / set_real_time_clock_at
 *   start_logging / stop_logging
 *   start_streaming_and_logging / stop_streaming_and_logging
 *   start_factory_test
 *   read_bluetooth_module_version / toggle_led / update_sd_log_config
 *   set_crc_mode / update_calibration_dump / read_configuration
 *   inquire / read_calibration_dump
 *   write_running_settings
 *   read_configuration_memory / write_configuration_memory
 *   read_expansion_board_memory / write_expansion_board_memory
 *   configure
 *   write_expansion_board
 *   probe_event_channel / set_event_stream / read_event_channel_status
 *   probe_audio / read_audio_status
 *   link_lost       if the link goes; the protocol then stays DISCONNECTED
 *
 * and, at any time, set_auto_clock to keep the core from setting the device's clock on its own
 * (ABI 27; see "The device's clock"), and set_keep_alive to keep it from reading the status of a
 * quiet link (ABI 38; see "The battery and the status"), and set_stream_keep_alive to have it write
 * to a streaming link every 2 s (ABI 39), and set_first_stream_quiet to have the first command
 * after a Shimmer3R's handshake wait for the host's side of the link to be quiet (ABI 40); and,
 * before connect, set_handshake_crc_mode to choose the checksum mode the handshake turns on (ABI
 * 28; see set_crc_mode).
 *
 * A configuration to write is built with a ShimmerLogAndStreamConfiguration (see "Editing a configuration").
 *
 * After each of those calls it drains what the call produced: every write, which it sends to the
 * device as one write each (next_write until it returns NULL); then every event (next_event until
 * it returns SHIMMER_EVENT_NONE, reading each event with the event_ accessors). Nothing calls back
 * into the host, and nothing blocks, sleeps or reads a clock.
 *
 * Time. Every input takes the time on two clocks:
 *   monotonic_ms  a clock that never jumps (e.g. QueryPerformanceCounter, CLOCK_MONOTONIC,
 *                 System.nanoTime, performance.now), in milliseconds from any origin. Timeouts and
 *                 next_deadline use it.
 *   wall_ms       milliseconds since the Unix epoch. The device's clock is set from it (SET_RWC),
 *                 and it is each sample's PC timestamp. The handshake sets the clock only if its
 *                 status read (GET_STATUS) says the device is not logging to its SD card, as the
 *                 Java driver does, so that a log under way keeps its time; and not at all once a
 *                 host has turned that off (set_auto_clock, ABI 27).
 *
 * Samples. Once the handshake has read the device's channel list (from the INITIALISED event on),
 * channel_count/_name/_units/_format describe the columns of every sample. They change only with a
 * configuration write, which ends with a new INITIALISED: read them again then. A SAMPLE event's
 * values are one double per column, in that order. The names, units and order are the Java
 * driver's (ObjectCluster's channels, each calibrated and then raw).
 *
 * Configuration writes. From READY, set_sampling_rate sets the sampling rate as the Java driver
 * does: corrected to a rate the device's clock divides to, with every sensor's own rate re-derived
 * so that each enabled sensor keeps up. The changed configuration chunks are written
 * (SET_INFOMEM), then the configuration is read back and the device asked for its channels, as
 * the handshake does; the state is CONFIGURING meanwhile. It ends with an INITIALISED, then exactly
 * one CONFIGURATION_RESULT, and READY again (unless the link was lost or the protocol failed; then
 * the result comes, not complete, before the error or LINK_LOST). The result's event_values are two
 * doubles, complete (1 if every change was written, else 0) and the sampling rate afterwards in Hz,
 * and its event_text says what was written, or why not: the device refuses a configuration (a NACK)
 * while it is logging to its SD card. A rate the device already has writes nothing, and the result
 * comes at once, with no change of state.
 *
 * write_configuration writes configuration bytes the host built, as the Java driver's
 * writeConfigBytes does: the device's whole configuration (configuration returns it, as the
 * handshake read it), with the host's changes in it, e.g. from a Java device model's
 * configBytesGenerate. device gives what such a model needs to read those bytes: the hardware
 * version, the firmware and the expansion board. It is written, read back and reported as
 * set_sampling_rate is (the result's text names "configuration"). Bytes of another length than the
 * device's configuration fail the protocol, as an argument a call does not take does.
 *
 * write_exg_registers (ABI 7) writes the two ExG chips' registers, 20 bytes, chip 1's ten then
 * chip 2's (configuration bytes 10-29), as the Java driver's writeEXGConfiguration: each chip that
 * differs from the device's is sent (SET_EXG_REGS). write_calibration (ABI 7) writes one sensor's
 * calibration at one range, as the Java driver writes one: the device's whole calibration dump, as
 * the handshake read it, with that calibration set, written in chunks (SET_CALIB_DUMP); the device
 * also takes it into its configuration's calibration blocks. Both are read back and reported as
 * set_sampling_rate is; a calibration the device has no place for, or a value that is not a
 * number, ends with a result that is not complete, and nothing is written.
 *
 * Editing a configuration (ABI 7). A ShimmerLogAndStreamConfiguration is a device's configuration bytes under
 * edit, changed as the Java driver changes them: a connected device's (config_new_from_device, once
 * the handshake has read them), or bytes read some other way with the device's versions and board
 * (config_new). Each change is edited into the bytes the device holds; only the fields it owns
 * change, and nothing reaches the device until the host writes config_bytes with
 * write_configuration. Settings are numbers or text, by name ("gyro_range", "gsr_range",
 * "device_name", "exg_gain", ...): config_setting_count and the config_setting_ accessors list
 * those this device has, each with the Java driver's label, its options where it is a choice
 * (value and label), and why it is read-only where it is; config_get/config_set and
 * config_get_text/config_set_text read and change them. A range change also writes the device's
 * calibration for the new range, as the driver does. Sensors are turned on and off by name
 * ("gyro", "gsr", "ecg", ...) with the driver's rules: config_set_sensor_enabled turns off the
 * sensors a change conflicts with, applies each sensor's defaults (an ExG sensor's registers) and
 * the expansion power, and says what else it changed in its notes. config_problem_count and
 * config_problem say what the bytes as they stand break (sensors on that conflict, a sensor the
 * board lacks, an IMU slower than the sampling rate). A change that is refused (no such setting
 * or sensor, a read-only setting, a value it does not take) returns SHIMMER_ERROR_REFUSED and
 * changes nothing; config_message says why. The settings and their options can change with an
 * edit (a rate's options follow its low-power mode): list them again after one. The SD sync
 * settings are not offered.
 *
 * The unit's calibrations, given by the host (ABI 49). A unit read through a dock or its USB port
 * (config_new_from_dock, config_new) gives its configuration and no calibration dump, so a range
 * change can only write the new range's default. Its calibrations are in the file it keeps on its
 * SD card, /Calibration/calib_<XXXX> (the last four hex digits of its MAC), a calibration dump
 * byte for byte, which the host reads once the card is a drive. Docked, that file is the unit's
 * calibration: at undock the unit sets each block from it. config_apply_calibration_dump takes it:
 * the blocks for the ranges in use take its records, and a range change then writes the unit's own
 * calibration for the new range. config_set_calibration_for_range holds a calibration a person
 * typed, for any range; once one is typed, the host writes config_calibration_dump to the same
 * file after the configuration is written through the dock, or the unit sets the block back from
 * the file at undock. With no file given there is no dump to write, and the unit writes its own
 * file at undock.
 *
 * The data-rate test. From READY, start_data_rate_test runs the firmware's SET_DATA_RATE_TEST for
 * the given time: the device sends test packets as fast as the link carries them and the core
 * counts what arrives, to measure the link itself. The state is TESTING meanwhile. DATA_RATE_PROGRESS
 * events come every 250 ms, then exactly one DATA_RATE_RESULT, and the state is READY again (unless
 * the link was lost or the protocol failed). Both events' event_values are seven doubles: bytes,
 * elapsed ms, KiB/s (bytes / 1024 per second), whole packets, packets missing by their counters,
 * bytes not in a whole packet, and complete (1 if the test measured for its whole duration and the
 * device then stopped, else 0; always 0 in progress). DATA_RATE_RESULT's event_text gives the
 * figures, or why the test ended early: the device refuses it (a NACK) while logging to its SD card.
 *
 * The battery and the status. A BATTERY event comes with every reply to GET_VBATT: the handshake
 * reads the battery, the core reads it again every minute, and read_battery reads it now. A STATUS
 * event comes with every reply to GET_STATUS (the handshake reads the status, the core sends one
 * while READY whenever the link has been quiet for 5 s, unless a host turned that off with
 * set_keep_alive or the device logs to its SD card, and read_status sends one now), and whenever
 * the device pushes its status
 * unasked (a dock, the button). Both replies are in-stream, so while streaming they come among the
 * packets. read_battery and read_status send at once while READY with the link free or while
 * streaming; otherwise once the device is READY or streaming again; never twice for one reply
 * still awaited. A read that goes unanswered while streaming is given up after 2 s with a
 * DISCARDED. BATTERY's event_values are three doubles: volts, percent (-1 if the reading is not a
 * battery's) and the charger's status byte (0xC0 suspended, 0x40 fully charged, 0x80 charging,
 * 0x00 bad battery, as the Java driver reads it). STATUS's are eleven (nine before ABI 22), each 1
 * or 0: docked, sensing, RTC set, SD logging, streaming, SD card present, SD error, red LED on, USB
 * plugged in, and from ABI 22 audio recording and audio fault. The last three are -1 where the
 * firmware does not send the status byte that holds them: only a Shimmer3R from LogAndStream
 * v1.00.024 does. Firmware that does not record audio sends 0 for the audio two, so a 0 is the
 * device's word only where audio is 1. Audio fault stays set after logging stops, until the next
 * session starts. Both events have an event_text summary; a STATUS's does not name the audio two.
 *
 * The device's clock (ABI 7). read_real_time_clock, from READY, asks for the device's clock
 * (GET_RWC): a REAL_TIME_CLOCK event when the reply comes, its event_values one double, the clock
 * in milliseconds since the Unix epoch as the Java driver reads it. set_real_time_clock, from READY,
 * sets the clock to wall_ms (SET_RWC), as the handshake does for a device not logging.
 * set_real_time_clock_at (ABI 27), from READY, sets it to a time the host gives, at_ms
 * milliseconds since the Unix epoch, as the Java driver's writeRealWorldClock(long) does over the
 * dock: the same command with that time in the device's ticks ((long) (at_ms * 32.768)), and it
 * goes as set_real_time_clock goes. Neither ends with an event: acknowledged, the link stays READY;
 * unanswered, the protocol fails. Firmware from LogAndStream_Shimmer3R v1.01.028 applies a set
 * that comes while it is sensing when sensing stops, as if made when it came; earlier firmware
 * applies it at once, stepping the timestamps of a stream or log that is running.
 *
 * The core also sets the clock on its own, as the Java driver does: at the handshake (above), and
 * before a logging start from READY (start_logging, below). set_auto_clock (ABI 27) with on 0
 * stops both, and the clock is then set only when the host asks; any other value restores them,
 * the default. It sends nothing, can be called at any time (before connect, for the handshake),
 * and takes effect at the next of the two. auto_clock gives it: 1, 0, or -1 for a null or failed handle.
 *
 * Each streamed sample's time on the device's clock (ABI 32), as log-and-stream-common's
 * docs/SHIMMER3_TIMEKEEPING.md §7.1 places a stream on an absolute timeline. set_sensor_clock_time
 * with on not 0 gives a stream the RealTime channel (calibrated, ms since 1970), last of the
 * channels; off by default. It takes effect when the channels are next listed, so a host sets it
 * before connect. The last clock read before the stream (read_real_time_clock) anchors it:
 *   - a Shimmer3R, exact: its packet timestamp is the low 24 bits of the clock GET_RWC reads, so the
 *     first packet is the value congruent to it nearest the read plus the host's elapsed time;
 *   - a Shimmer3, estimated: the clock is the counter plus an offset the firmware never sends over
 *     Bluetooth, taken from the read's midpoint against a packet's arrival. Each arrival is late by
 *     its packet's delay, so the stream takes the earliest offset any packet gives in its first
 *     500 ms of arrivals, and its samples are held until then (until a tick at
 *     next_deadline, or sooner if anything else comes, the stream stops or the link is lost).
 *     Half the read's round trip is the uncertainty, to which that packet's own delay adds;
 *   - no read since the clock was last set (SET_RWC), or a status saying the clock was never set:
 *     the first packet's arrival on the host's clock, as System_Timestamp_Plot.
 * Samples are spaced by the device's counter in every case, and a gap longer than half the
 * counter's period has its hidden wraps added back from the host's clock (Timestamp is left as
 * the Java driver computes it). timeline_values says how the stream was placed and, from ABI 37,
 * how far the device's clock was from the host's at the read.
 *
 * SD logging (ABI 8). start_logging, from READY or while streaming, tells the device to log to its
 * SD card, as the Java driver's startSDLogging: from READY, the device's clock set to wall_ms first
 * (SET_RWC), unless the core knows the device is logging already or the host has turned that off
 * (set_auto_clock, ABI 27), then START_LOGGING_ONLY (0x92).
 * stop_logging, from READY or while streaming, tells it to stop (STOP_LOGGING_ONLY, 0x93). The
 * device then logs, or stops, on its own: the state stays as it was (READY, or STREAMING with the
 * stream going on), and the host can stream, disconnect, or come back later to stop it. While
 * streaming, the command is sent at once and its ACK taken from between two packets, as
 * toggle_led's is; the clock is not set first (the handshake set it, and set again it would step
 * under the running stream), and a NACK there ends the call not complete. Neither is taken while a
 * stream is starting or stopping: the call is refused unsent, as any call in the wrong state is. Each call ends
 * with exactly one LOGGING_RESULT: its event_values are two doubles, complete (1 if the device
 * acknowledged the command, else 0) and start (1 for start_logging's, 0 for stop_logging's), and
 * its event_text says what happened. A device that cannot log (docked, on USB, no SD card or a
 * bad one, or logging turned off in its configuration) may refuse a start (a NACK): the result
 * then comes at once, not complete, saying why, the device is not taken to be logging, and the
 * state stays as it was. Firmware that does not refuse such a start acknowledges it and does not
 * log, so an acknowledged start does not say the device logs: it starts only if it can, and pushes
 * no status after a change the host asked for, so read_status says whether it does (a STATUS
 * event, SD logging). The firmware does not refuse a stop. If the device does not acknowledge
 * within 2 s, the result is not complete and the link is kept, as the Java driver keeps it; if the
 * link is lost or the protocol fails first, the result comes, not complete, before the LINK_LOST
 * or ERROR. While
 * the device logs it refuses configuration, ExG and calibration writes and the data-rate test (a
 * CONFIGURATION_RESULT or DATA_RATE_RESULT that is not complete, whose text says so).
 *
 * Streaming and logging together (ABI 19). start_streaming_and_logging, from READY, starts both
 * (START_SDBT, 0x70), as the Java driver's startDataLogAndStreaming: it goes as start_streaming
 * goes (STARTING, its ACK, then STREAMING; unanswered, the protocol fails), and its ACK is taken
 * for logging too. Firmware that acknowledges it starts each of the two it can (logging only with
 * an SD card in and usable, the device not docked) and says nothing more, so read_status says
 * whether it logs. Firmware that refuses a start it cannot log for (a NACK) starts nothing, not
 * even the stream: STARTING goes back to READY, with one LOGGING_RESULT, not complete, saying why.
 * stop_streaming_and_logging stops whichever of the two runs (STOP_SDBT, 0x97), as the Java
 * driver's stopStreamingAndLogging: while streaming it goes as stop_streaming goes (STOPPING, its
 * ACK among the packets, then READY); from READY it stops logging alone, and ends as stop_logging
 * ends, with exactly one LOGGING_RESULT. Either way its ACK is taken for logging stopped.
 *
 * The factory test (ABI 9). start_factory_test, from READY, runs the firmware's factory self-test
 * (SET_FACTORY_TEST, 0xA8) with a suite: 0 everything, 1 the LEDs, 2 the chips, 3 the LEDs in the
 * device's operating states. The everything and chips suites test the SD card by creating,
 * writing, reading and deleting a file on it. The device acknowledges the command, then runs the
 * suite, which blocks its firmware until it ends (the LEDs suite about 18 s, the LED states about
 * 75 s), and prints its report on the link as plain text, not as packets; the core collects it, from
 * its TEST START line to the end of its TEST END line, however the bytes arrive, and takes any
 * bytes after that line as replies. The state is FACTORY_TESTING meanwhile: a call that needs READY
 * is refused unsent, and read_battery and read_status wait for READY. It ends with exactly one
 * FACTORY_TEST_RESULT, then READY again (unless the link was lost or the protocol failed). Its
 * event_values are five doubles: complete (1 if the TEST END line came, else 0), the outcome
 * (SHIMMER_FACTORY_TEST_*), the suite, the verdict (SHIMMER_FACTORY_TEST_VERDICT_*: the report's
 * Overall Result line, which the LED suites do not print) and the failure mask that line prints
 * (FAIL (0x...): a bit per test, bit n-1 for test n; 0 when it prints none). The mask is the
 * firmware's own, passed on raw: its SD test can set a bit no test failed. Its event_text is the
 * report as far as it came (TAB, CR, LF and printable ASCII; other bytes dropped), possibly empty.
 * The device refuses the test (a NACK) while it is sensing: streaming, or logging to its SD card.
 * So the device's status is read first (GET_STATUS, ABI 19), and a device whose status says it is
 * sensing is not sent the test: a DISCARDED event says why, and the test ends refused. A status
 * read unanswered within 2 s does not stop the test, whose command is then sent all the same.
 * Without an ACK within 2 s the test ends unanswered. A report not finished within its suite's time
 * (90, 45, 60 and 120 s from the command) ends incomplete, and what is left of it, which the device
 * still prints, is swallowed, still FACTORY_TESTING, until its TEST END line or until the link has
 * been quiet for 10 s; one quiet for 10 s once started ends incomplete, and READY at once. A suite
 * the firmware does not run (above 3, and 3 on a Shimmer3R before LogAndStream v1.00.031) fails the
 * protocol, and nothing is sent; one that is not a byte is SHIMMER_ERROR_ARGUMENT.
 * From ABI 27 the report also comes as it is collected: a FACTORY_TEST_REPORT_TEXT event for each
 * part, its event_text the text the core took from that call's bytes (the TEST START line whole,
 * once it has ended; then the bytes as they come, without those that are not text), no values.
 * Joined in order, the parts are the FACTORY_TEST_RESULT's event_text, which follows them; none
 * comes after it, so none for what is swallowed of a report given up. A host that stops waiting
 * for a test (a Cancel) need do nothing: the core keeps the link FACTORY_TESTING until the report
 * has ended, or gone quiet for 10 s after TEST START, or the suite's time has run out and the rest
 * been swallowed, as for a report given up, and READY then.
 *
 * Commands with a result (ABI 10). Each of these ends with exactly one COMMAND_RESULT: its
 * event_values are two doubles, complete (1 if the device answered, else 0) and the command's
 * opcode (0xA1, 0x06 or 0x9C), and its event_text says what happened, or why not.
 *   read_bluetooth_module_version, from READY: GET_BT_VERSION_STR (0xA1), as the Java driver's
 *     readBtFwVersion. Complete, event_text is the Bluetooth module's own version text, as the
 *     driver keeps it: whole (an RN4678's ends in CR LF), or empty if the firmware has none.
 *   toggle_led, from READY or while streaming: TOGGLE_LED (0x06), as the driver's toggleLed. It
 *     flips the firmware's red-LED override, which STATUS reports (red LED on); there is no command
 *     to set it, so to turn it on or off, read the status and toggle if it differs. While
 *     streaming, the ACK comes among the packets; if it does not come within 2 s, the result is not
 *     complete and the stream carries on.
 *   update_sd_log_config, from READY: UPD_SDLOG_CFG (0x9C). The device rewrites the configuration
 *     file on its SD card if its configuration has changed since the file was written, it has an
 *     SD card in and it is not docked. It refuses it (a NACK; not complete, the link kept READY)
 *     while it logs to its SD card.
 * From READY, a command the device does not answer within 2 s fails the protocol, as the Java
 * driver drops the connection; if the link is lost or the protocol fails first, the result comes,
 * not complete, before the LINK_LOST or ERROR.
 *
 * The last small commands (ABI 21), each from READY, a call in another state refused unsent:
 *   set_crc_mode sets the link's checksum mode as the Java driver's writeBtCommsCrcMode: SET_CRC
 *     (0x8B) with 0 (off), 1 or 2, the bytes of CRC every frame from the device then carries. The
 *     device answers already in the new mode, so the core frames for it from the command on. It
 *     ends with a COMMAND_RESULT (0x8B). A mode the firmware does not take (none before version
 *     code 8, a Shimmer3 before LogAndStream v0.13.7; on not before a Shimmer3R's v1.00.011; 2 bytes
 *     not on a Shimmer3R from v1.00.024 to v1.00.049; nothing above 2) ends with one at once, not
 *     complete, saying why, and nothing is sent; a mode that is not a byte is
 *     SHIMMER_ERROR_ARGUMENT. crc_mode gives the mode in force (the handshake turns 1 byte on where
 *     the firmware keeps it); crc_failures counts the frames whose checksum failed on this link:
 *     data packets and in-stream replies, each dropped, and replies to commands, reported but not
 *     enforced, a damaged frame once. With checksums off nothing is checked, and it stays 0.
 *     set_handshake_crc_mode (ABI 28) chooses the mode the handshake turns on, for a host that
 *     wants the link in its own mode from the start without a second SET_CRC: 1 byte by default,
 *     as the Java driver's initializeShimmer3or3R; 2; or 0 for none, for which the handshake sends
 *     SET_CRC 0, as the driver's disableBtCommsCrc. That cannot be left out: the firmware turns
 *     its mode off only at boot and on a disconnect it sees, so a device reached again over a link
 *     whose drop it never saw (Web Bluetooth's disconnect(), iOS) keeps the last link's mode until
 *     told. It answers with a bare ACK (0xFF), its mode switched first. With none, nothing from
 *     the device is checked: a damaged data packet is decoded as a good sample, a 0xFF met while
 *     finding the next frame can be taken for an ACK (an SD download's too), and a STOP's ACK
 *     cannot be told from the stream. SET_CRC 0 goes only where the firmware has the command
 *     (version code 8), 1 or 2 only where it keeps checksums (above), and 1 byte where it refuses
 *     2. handshake_crc_mode gives the setting. Call it before connect: a handle serves one link,
 *     and the setting is read when the firmware version arrives in the handshake. It sends
 *     nothing, and a mode above 2 is SHIMMER_ERROR_ARGUMENT, the setting left as it was.
 *   update_calibration_dump has the device apply its calibration dump again (UPD_CALIB_DUMP,
 *     0x9B), to its configuration bytes and SD header, then reads the configuration back as a
 *     configuration write does: CONFIGURING, INITIALISED, one CONFIGURATION_RESULT, its text saying
 *     how many configuration bytes changed, and READY. The device refuses it while it logs (not
 *     complete; what it holds is still read back). A Shimmer3 before LogAndStream v0.6.7, without
 *     the calibration dump, is not sent it: a CONFIGURATION_RESULT at once, not complete.
 *   read_configuration (ABI 34) reads the device's whole configuration memory again, in chunks of
 *     128 (the handshake's own read, GET_INFOMEM, then the inquiry for the channels), and replaces
 *     the configuration the library holds with it: CONFIGURING, INITIALISED, one COMMAND_RESULT
 *     (0x8E; its text says how many bytes differ from what was held) and READY. Nothing is written.
 *     From READY only: while streaming it is refused unsent, as a write is. A Shimmer3 before LogAndStream
 *     v0.5.4 is not sent it: a COMMAND_RESULT at once, not complete, saying why. The calibration dump is
 *     read again by read_calibration_dump (below).
 *   write_running_settings (ABI 35) sets the sampling rate, the sensors, the GSR range and the
 *     internal expansion power by the setting commands the Java driver sends to a running device,
 *     not by a configuration write (SET_INFOMEM in chunks, read back). `rate_hz` is the sampling
 *     rate (not above zero: unchanged), corrected as set_sampling_rate corrects it and sent as
 *     SET_SAMPLING_RATE; `sensors` is `sensors_len` bytes, 0 (unchanged) or 3, the three bytes of
 *     the configuration's enabled-sensors bitmap (bytes 3 to 5), sent as SET_SENSORS; `gsr_range` is
 *     0 to 7 (SET_GSR_RANGE) and `internal_exp_power` 0 or 1 (SET_INTERNAL_EXP_POWER_ENABLE), -1
 *     for either: unchanged. Each command goes only if its value differs from what the device runs
 *     (the configuration the library holds, then what these calls last set). The channels are then
 *     asked for again, as after a configuration write: CONFIGURING, INITIALISED, one
 *     CONFIGURATION_RESULT (its text names the settings sent) and READY. The firmware copies each
 *     value into its configuration image, as a SET_INFOMEM write does, so a later read of the
 *     configuration returns them, and so do Consensys and SD logging; whether the unit keeps them
 *     across a power cycle is not established here. The configuration the library holds
 *     (`configuration`) is not changed: read_configuration takes it afresh, so an edit made from
 *     the held copy is made against what the device held before these calls. A device that logs to
 *     its SD card refuses them (not complete). The derived sensors (a PPG or other derived
 *     channel's bits) have no command. READY only: while streaming they are refused unsent, as a write is. A
 *     value outside those above is SHIMMER_ERROR_ARGUMENT and nothing is sent. A Shimmer3 before
 *     LogAndStream v0.5.4 has no stored configuration: its settings are what these calls write.
 *   Memory by address, in chunks of 128 as the Java driver's readMem and writeMem cut them. A range
 *     outside the memory, or of no bytes, fails the protocol and is not sent (the firmware answers
 *     one with a bare ACK and nothing more).
 *     read_configuration_memory reads the configuration memory from offset (0 its first byte;
 *       GET_INFOMEM at the firmware's addresses) and leaves the configuration the handshake read as
 *       it is; read_expansion_board_memory reads the expansion board's EEPROM from host offset (0 to
 *       2031, after its identity page; GET_DAUGHTER_CARD_MEM). Each ends with a COMMAND_RESULT (0x8E
 *       or 0x69), and then memory_read gives the bytes and memory_read_values the command and the
 *       offset.
 *     write_expansion_board_memory writes the EEPROM (SET_DAUGHTER_CARD_MEM), each chunk
 *       acknowledged before the next; it ends with a COMMAND_RESULT (0x67), not complete if a chunk
 *       was refused (while logging, or an EEPROM write that failed), the chunks after it not sent.
 *       Nothing is read back. A write over the name record forgets the names read.
 *     write_configuration_memory puts bytes into the device's configuration at offset and writes it
 *       as write_configuration does, ending as it ends.
 *     The configuration memory's calls are refused on a Shimmer3 before LogAndStream v0.5.4, the
 *     expansion board's before v1.00.003: a COMMAND_RESULT (a CONFIGURATION_RESULT for
 *     write_configuration_memory) at once, not complete, saying why.
 *
 * The SR number (ABI 24): the board's identity, the expansion board's 16-byte identity page (the
 * EEPROM's first bytes, before the memory above), whose ID, revision and special revision the
 * firmware keys its hardware on (log-and-stream-common docs/SHIMMER3_BOARD_REVISIONS.md). A
 * Shimmer3R has no separate expansion board: its page names the main board itself.
 *   write_expansion_board, from READY, programs it as Consensys's factory build does: the whole
 *     page, [board_id, revision, special_revision, 0xFF x 13] (the Java driver's
 *     ExpansionBoardDetails.generateExpBrdIdArray), by SET_DAUGHTER_CARD_ID (0x64,
 *     [0x64][16][0][page], which the Java driver does not name), then read back by
 *     GET_DAUGHTER_CARD_ID and taken into the device (device: SHIMMER_DEVICE_EXPANSION_BOARD_*).
 *     It ends with a COMMAND_RESULT (0x64), complete only if the board read back is the one
 *     written, since the firmware acknowledges a write outside the page without making it; its
 *     text says what was written and what read back. The device refuses it (NACK) while it logs,
 *     and nothing is read back. An ID of 0 or 255 (the "no board" patterns) ends with one at once,
 *     not complete, saying why, and nothing is sent; so does a firmware before LogAndStream v0.3.0,
 *     which cannot read the board back. A value that is not a byte is SHIMMER_ERROR_ARGUMENT. The
 *     device keeps what it decided from its old board at boot (its sensors, its pressure sensor,
 *     whether ExG is fitted) until it restarts.
 *   dock_write_expansion_board writes the same page over the dock (below).
 *   sr_board_count, sr_board_id, sr_board_name and sr_board_label list the boards a host offers
 *     for a device of a hardware version, in SR order, as Consensys lists them ("ECG/EMG/Resp
 *     (SR47)"): for a Shimmer3R (10) its five fourth-generation boards (SR31, SR38, SR47, SR48,
 *     SR49); for any other value, a Shimmer3 or a hardware not known, the Shimmer3's sensor boards,
 *     never a dock or the Span. They need no handle.
 *
 * Reading them again (ABI 27), each from READY, a call in another state refused unsent:
 *   inquire asks for the channels again (INQUIRY, 0x01), as a configuration write's read-back
 *     ends and as the Java driver's inquiry asks: the reply is taken in as the handshake takes it
 *     (inquiry_response, below). CONFIGURING meanwhile, so nothing else shares the link; then
 *     READY, INITIALISED (read the channels again) and one COMMAND_RESULT (0x01), its text saying
 *     whether the reply is the one held before.
 *   read_calibration_dump reads the calibration dump again (GET_CALIB_DUMP, 0x9A, its pages from
 *     address 0 for as long as its first two bytes say), as the handshake reads it and the Java
 *     driver's readCalibrationDump does, and takes it in, the calibrations in use with it.
 *     CONFIGURING meanwhile, calibration_dump NULL until the read is whole; then READY and one
 *     COMMAND_RESULT (0x9A), complete (1) if a whole dump is now held (calibration_dump), not
 *     when its length reads more than a dump holds (an erased calibration memory's 0xFFFF) or its
 *     first reply is too short to say; its text says which. A Shimmer3 before LogAndStream v0.6.7,
 *     without the dump, is not sent it: its COMMAND_RESULT comes at once, not complete.
 *   The firmware answers both while it logs. Unanswered, the protocol fails, as for any command
 *   from READY; if the link is lost or the protocol fails first, the COMMAND_RESULT comes, not
 *   complete, before the LINK_LOST or ERROR.
 *
 * The bytes the protocol last read (ABI 26), for a host with its own device model to read itself.
 * Each points at the handle's own copy, NULL with *len 0 until it has been read.
 *   calibration_dump is the device's calibration dump as the handshake, or the read-back after a
 *     configuration, ExG, calibration or dump write, read it (GET_CALIB_DUMP from address 0): its
 *     two length bytes (least significant first, not counting themselves), then as many bytes as
 *     they say, as the device sent them; the Java driver's calibByteDumpParse reads the same
 *     bytes. NULL while no complete dump is held: on a Shimmer3 before LogAndStream v0.6.7, which
 *     has none; before the handshake reads it; from the start of a write until its read-back has
 *     read it again; and when its first page gives a length that is not read, as an erased
 *     calibration memory's 0xFFFF is (the dump is then left unapplied, as by the Java driver).
 *   write_calibration_dump, from READY, writes a dump the host built, as the Java driver's
 *     writeCalibrationDump: the whole dump, in calibration_dump's form, in chunks of 128 from
 *     address 0 (SET_CALIB_DUMP), each acknowledged and followed by the driver's pause. The
 *     firmware applies the dump once it has as many bytes as its first two say, to its
 *     configuration too, so the configuration and the dump are read back and the channels asked
 *     for again, as for write_calibration: CONFIGURING, INITIALISED, one CONFIGURATION_RESULT
 *     (its text says how many bytes the device holds other than written) and READY. The device
 *     refuses it while it logs (not complete; what it holds is still read back); a Shimmer3
 *     before LogAndStream v0.6.7 is not sent it (a result at once, not complete). No bytes write
 *     nothing (a result at once, complete). Nor is a dump the firmware would not take whole sent
 *     (a result at once, not complete): one outside 10 to 1024 bytes, or whose first two bytes
 *     say another number follow them than do. The firmware NACKs a start declaring more than its
 *     1024-byte calibration memory or less than the 8-byte version header, and applies a dump as
 *     soon as it has as many bytes as declared.
 *   inquiry_response is the last inquiry reply, the handshake's or the one after a configuration
 *     write: its payload, after the response's opcode (0x02) and without the link's checksum. That
 *     is the sampling rate's divider (2 bytes, least significant first), the sensors'
 *     configuration bytes (4 on a Shimmer3, 7 on a Shimmer3R), the channel count, the buffer
 *     size, then the channel IDs, one byte each, in the order of the data packet.
 *     inquiry_channel_ids gives those channel IDs alone, as the core read them; a device with no
 *     sensor on has none (*len 0, and the pointer is not NULL).
 *   status_bytes is the last status the device sent, the reply to a GET_STATUS or a status it
 *     pushed unasked: its status bytes as received, without the frame's ACK, 0x8A and 0x71 before
 *     them or the link's checksum after them (1 byte on a Shimmer3, 2 on a Shimmer3R from
 *     LogAndStream v1.00.024). It is the latest status received as of the last call that gave the
 *     core input (receive, tick or a command), not necessarily the STATUS event being handled:
 *     two statuses in one receive (a read's reply and a push in one notification) are two STATUS
 *     events, and while the first is handled status_bytes and status_pushed already give the
 *     second's. status_pushed says which it was: 1 pushed by the firmware, 0 the reply to a
 *     GET_STATUS the core sent (the handshake's, read_status's, the factory test's or the 5 s
 *     keep-alive's), -1 before a status.
 *     The firmware frames the two alike, so the core tells them by when they come: a status that
 *     arrives while a GET_STATUS is awaited is taken as its reply, even one the firmware pushed
 *     then, and one that arrives when none is awaited is taken as pushed, even the late reply to a
 *     read the core gave up waiting for (after 2 s).
 *
 * A Shimmer3 before LogAndStream v0.5.4 (ABI 21) has no configuration memory: configuration and
 * config_new_from_device give nothing. Its settings, as the handshake read them by their own
 * commands, are config_new_from_older_device's, in the configuration's layout, offering only the
 * settings and sensors a command carries (no names, trial or Bluetooth settings, no derived
 * channels). configure writes them as the Java driver's configureFromClone writes such a release:
 * each setting that changed by its own command, in the driver's order (SET_SAMPLING_RATE,
 * SET_ACCEL_SENSITIVITY, SET_GSR_RANGE, SET_MPU9150_GYRO_RANGE, SET_MAG_GAIN,
 * SET_BMP180_PRES_RESOLUTION, SET_LSM303DLHC_ACCEL_HRMODE and _LPMODE, SET_ACCEL_SAMPLING_RATE,
 * SET_MPU9150_SAMPLING_RATE, SET_MAG_SAMPLING_RATE, SET_EXG_REGS per chip,
 * SET_INTERNAL_EXP_POWER_ENABLE, SET_SENSORS last), each acknowledged and taken into the device,
 * then an INQUIRY reads them back; it ends as write_configuration ends. A refusal (NACK) ends the
 * commands there, with a result that is not complete; bytes that change what no command carries end
 * with a result at once, not complete, saying which, and nothing is sent. On such a release
 * set_sampling_rate, write_configuration and write_exg_registers write through configure too. On
 * v0.5.4 and later, configure is write_configuration.
 *
 * The event channel (ABI 22). Firmware with the event channel records the user button's and the
 * TTL input's edges, each with its own RTC time (32768 ticks a second), in an event file beside
 * every SD data file, and sends them to a Bluetooth host that opts in. No version says whether a
 * firmware has it (the builds that do report the release before them), so a host asks. Each call
 * is from READY, a call in another state refused unsent:
 *   probe_event_channel asks without changing anything (SET_FEATURE, 0xB7, with the event stream
 *     off, as a link starts): an EVENT_STREAM_RESULT, its event_values complete (1 if the device
 *     acknowledged it, else 0) and enabled (0), its event_text what happened. A NACK says the
 *     firmware has none; firmware older than SET_FEATURE (a Shimmer3 before LogAndStream v1.00.017,
 *     a Shimmer3R before v1.00.052) is not sent it, and has none. event_channel then answers 1 or
 *     0; -1 until the device has been asked.
 *   set_event_stream opts this link in (enabled non-zero) or out: an EVENT_STREAM_RESULT
 *     (complete, and enabled as asked). Once in, each record comes as an EVENT_RECORD, the inputs'
 *     state at the opt-in first, then every button and TTL edge and every loss, whether the device
 *     is idle, streaming, logging or sending a file from its card; not during the data-rate test
 *     or the factory test, so opt out before either. It lasts for this link only. A record can
 *     come after packets sampled later than its edge: order by its ticks.
 *     EVENT_RECORD's event_values are seven: the record's type (1 an edge, 2 the inputs' state, 3
 *     a heartbeat, 4 edges lost), its flags (bit 0 a time latched by hardware, bit 1 an edge put
 *     back by the debounce, bit 2 read late, bit 7 the last record of a file), its sequence number
 *     (the link's own, from 0 at the opt-in: a gap is records the link lost), its ticks, its
 *     channel (0 the button, 1 the TTL input, 255 none), every input's state after it (bit 0 the
 *     button held, bit 1 the TTL input high) and the edges dropped since the opt-in. Its
 *     event_text says what it is ("Button pressed", "TTL low", "Initial state").
 *   read_event_channel_status reads the status (GET_EVENT_CHANNEL_STATUS, 0xB9): an
 *     EVENT_CHANNEL_STATUS, its event_values ten: the inputs the configuration enables (bit 0 the
 *     button, bit 1 the TTL input); five flags, each 1 or 0 (streaming to this link, an event file
 *     open, the event file stopped by an error, the TTL input armed, the TTL input switched off
 *     after a flood); each input's state now; the link's next sequence number; the edges dropped
 *     this session; and the records the link lost. Its event_text is a summary. It is sent only
 *     once the device has said it has the event channel; otherwise a DISCARDED says so.
 * If the link is lost or the protocol fails first, the EVENT_STREAM_RESULT comes, not complete,
 * before the LINK_LOST or ERROR.
 *
 * Audio recording (ABI 22). A Shimmer3R whose firmware records audio captures its microphone while
 * it logs to its SD card, into files beside each data file: the raw 16 kHz audio (a WAV), its
 * fingerprint (landmark hashes, no audio), or both, as configuration byte 233 says. Raw audio
 * records speech: ask the user before writing a mode that keeps it (audio_mode_records_speech),
 * and everyone near the device needs to know. Each call is from READY:
 *   probe_audio asks whether the firmware records audio: an AUDIO_SUPPORT, its event_values one,
 *     1 yes, 0 no, -1 if the probe could not finish (the link lost, the protocol failed), its
 *     event_text what happened. LogAndStream v1.01.026 is the first release with it and is not
 *     asked: its version says yes, as every earlier release's and every Shimmer3's says no. Only
 *     v1.01.025, which the builds before that release report, is sent GET_AUDIO_STATUS (0xBC): a
 *     reply within a second says yes, silence no, and does not fail the protocol. audio then
 *     answers 1 or 0; -1 until the device has been asked.
 *   read_audio_status reads the recorder's status: an AUDIO_STATUS, its event_values twelve: the
 *     payload's version (1), the mode configured (0 off, 1 the fingerprint, 2 the fingerprint and
 *     raw audio, 3 raw audio), the state (0 off, 1 starting, 2 recording, 3 stopped, 4 stopped by
 *     a fault), the session's first fault (0 none, 1 a file could not be made, 2 the microphone
 *     would not start, 3 a write failed, 4 the card fell behind and silence was written, 5 the
 *     fingerprint fell behind and skipped chunks), the seconds recorded, the samples written as
 *     silence, the escape drains, the write errors, the ADF errors, those of them that were
 *     saturation, the fingerprint chunks and those skipped. Its event_text is a summary. It is
 *     sent only once the device has said it records audio; otherwise a DISCARDED says so.
 * The STATUS event carries the recorder too, in its last two values, audio recording and audio
 * fault, which a device pushes whenever either changes.
 *
 * What a configuration's device does with bytes 232 and 233 (ABI 45), for a host to show beside
 * the settings: config_board_support says whether the board passes presses to the firmware and
 * has the TTL input (a Shimmer3R with an SR48-6-0 board has neither, and the firmware drops them
 * from byte 232); config_button_log_mode_behaviour says what byte 232 does as it stands (a press
 * starts and stops logging, with a double press or not; presses recorded; undocking starts
 * logging; nothing can start it; the button does nothing), where the configuration has the event
 * channel; and sound_level_supported_by_readback says, from byte 233 as written and as read back,
 * whether the firmware has the sound-level channel (it clears bit 4 where it has not). With them
 * (ABI 45): config_default_text, what a name becomes when it is set empty, for the field's
 * placeholder, and config_blank, whether the bytes were never written.
 *
 * Configuration bytes 232 and 233 (ABI 22). Byte 232 holds the event channel's settings:
 * button_mode (what a press does, and whether presses are recorded), log_triggers (what else
 * starts SD logging) and ttl_input (whether the TTL input is recorded). Byte 233 holds a
 * Shimmer3R's audio_mode and sound_level (the microphone's A-weighted level, a channel in the
 * data). A configuration offers a byte's settings only where the firmware has the byte:
 * config_new_from_device's where the device had said so when the handle was made (probe first),
 * and bytes read some other way (config_new, config_new_from_dock) once the host says so with
 * config_set_event_channel and config_set_audio; list the settings again after either.
 * config_apply_firmware_rules makes on a configuration the checks the connected device's firmware
 * will make when it takes it, so that what is written is what reads back: the TCXO setting
 * cleared, always; where the device has said it has the event channel, byte 232 corrected, single
 * touch cleared and Start Logging On Button Press held at the button mode's nearest equivalent
 * (and on an SR48-6-0 board no press recording and no TTL input); where it has said it records
 * audio, byte 233 corrected. It returns how many bytes it changed. Call it before
 * write_configuration.
 *
 * The files written beside a data file (ABI 22). Each kind has a root of its own on the card, with
 * the data file's path under it: events/ for the event file, which has the data file's name, and
 * audio/ for the WAV and the fingerprint file, which add .WAV and .AFP to it.
 * sd_companion_kind_count, _kind_name, _extension_count and _extension list them;
 * sd_companion_path gives a data path's companion (a folder's folder, or a file's file with one of
 * the kind's extensions), and sd_data_path_for_companion the data path a companion belongs with.
 * Pairing by path is a first guess: a copied file is paired by its header, whose file_open_ticks
 * or data_file_ticks is the data file's own initial timestamp. An SD header says what the firmware
 * acted on for its file: sd_data_file_button_log_mode and _audio_mode (and sd_session_'s two) give
 * its bytes 225 and 226, configuration bytes 232 and 233, raw.
 * Each file is read once from its bytes into a ShimmerFileRecords: records of named fields, read
 * as a factory test report's are (file_records_record_count, _field_count, _field_key,
 * _field_number, _field_text). A file that does not read has no records, and file_records_refusal
 * says why. A flag is 1 or 0, and ticks are the Shimmer clock's, 32768 a second.
 *   event_file_parse reads an event file, whole. Record 0 is its header: version, header_length,
 *     record_length, hardware_version, file_open_ticks (the data file's initial timestamp),
 *     rtc_offset_ticks (a Shimmer3's offset to real-world time, added to a record's ticks),
 *     config_time, firmware_identifier, firmware_major, firmware_minor, firmware_internal,
 *     first_seq, opened_for (1 the session's start, 2 a split) and inputs; then trailing_bytes
 *     (bytes after the last whole record) and complete (1 if it ends with a final record; a file
 *     without one was cut short). Each record after it is one event record: kind, flags, seq,
 *     ticks, channel, state and dropped, as an EVENT_RECORD's values, then describe, text, what
 *     it says.
 *   audio_wav_header_parse reads a WAV's header from the file's first 512 bytes or more of it.
 *     file_length is the whole file's length in bytes, from which a file cut short has its sample
 *     count; 0 where it is not known, and then the count is from len where more than the header
 *     was given. One record: format_version, hardware_version, mode, opened_for (0 the session's
 *     start, 1 a split), file_number, data_file_ticks, config_time, firmware_identifier,
 *     firmware_major, firmware_minor, firmware_internal, mac (text), decimation, gain, closed (0
 *     for a file cut short, whose sizes and summary are not to be trusted), fault, escape_drains,
 *     write_errors, adf_errors, adf_saturation and adf_overflow; then data_offset,
 *     samples_in_header, data_bytes_in_header, samples (the samples the file holds; not there
 *     where that is not known), first_sample_ticks, last_sample_ticks and silence_samples.
 *   audio_fingerprint_file_parse reads a fingerprint file, whole. Record 0 is its header: the
 *     same fields from format_version to adf_overflow, then layout_version, header_length,
 *     sample_rate_hz, frame_hop_samples, chunk_header_length, record_length, chunk_samples,
 *     chunk_hop_samples, first_chunk_ticks, chunks, last_chunk_ticks, records and chunks_skipped;
 *     then last_chunk_truncated (1 where the last chunk holds fewer records than it says: ignore
 *     that chunk) and trailing_bytes. Then, in the file's order, a record per chunk, its kind the
 *     text CHUNK, with index, start_ticks, declared_records and records (those the file holds),
 *     each followed by a record per landmark of it, its kind the text LANDMARK, with raw, t1, dt,
 *     df, f1, hash (audfprint's) and record_ticks (when it occurred).
 *
 * The MAC address (ABI 10). mac_address is the device's Bluetooth MAC from its configuration, as the
 * Java driver gives it: 12 upper-case hex digits, e.g. "E747AA7D2F31". NULL before the handshake
 * has read the configuration, and for a unit not provisioned (all 0xFF).
 *
 * The device's calibrations (ABI 13). calibration_count lists the device's inertial calibrations:
 * one for every sensor and range it has, by the calibration dump's sensor ID then range, as the
 * handshake read them (the calibration dump, and the configuration's calibration blocks for the
 * ranges in use) over each sensor's defaults, as the Java driver holds them; 0 before the
 * handshake. It lists them afresh each time (a calibration write is read back), and the other
 * calibration_ calls read that list. Each has its sensor ID and range, as write_calibration takes
 * them; its sensor, as config_sensor_key names it; its range, as the configuration's range setting
 * labels it; and calibration_values: the calibration in force, then the defaults (each an offset,
 * a sensitivity and an alignment, write_calibration's order), whether the device's own is in
 * force, where it was read (SHIMMER_CALIBRATION_FROM_*) and when it was calibrated. Each of the
 * three parts falls back to its default on its own, as in the Java; "own" means all three are the
 * device's.
 *
 * What to tell a person about those calibrations (ABI 30). calibration_warning_count finds, from what
 * the handshake read, each calibration the device holds that a host should warn about, and
 * calibration_warning_key and calibration_warning read each: its key, stable for a host to tell them
 * apart, and what to tell a person. Today there is one: "stale_ln_accel_default", a Shimmer3 whose
 * own low-noise accel calibration is the pre-2025 default record (offset 2253 and sensitivity 92 on
 * every axis, with the Kionix alignment), which LogAndStream wrote before DEV-4 (February 2025;
 * ShimCalib_setDefaultKionixCalib) and which reads about 17 % high, as the Java driver warns of it
 * (SensorKionixAccel). The record stays in force, so decoded values are unchanged: a host shows the
 * warning once a connection, and the user recalibrates. An SD data file's header is checked the same
 * way (sd_data_file_calibration_warning_count, _key and the message).
 *
 * Calibrations apart from a device (ABI 46), for a host to show, edit and save calibrations with
 * no device connected. A calibration codec handle (calibration_codec_new) holds a calibration dump
 * as bytes, in the form calibration_dump gives and write_calibration_dump takes:
 * calibration_codec_parse_dump reads one (leniently, as the Java driver's calibByteDumpParse does:
 * any bytes are read, holding what records they can; an all-zero dump holds none, and a record cut
 * short ends them), and calibration_codec_start_dump starts one of a device's version, to which
 * calibration_codec_add_record adds records. calibration_codec_dump_header gives its stated
 * length and version, the record_ calls each record (sensor ID, range, time, calibration bytes)
 * as it stands, whatever the sensor, and calibration_codec_dump its bytes. A record's time is 8
 * bytes of 32768 Hz ticks, LSB first, all zero for an undated calibration (the firmware's mark
 * for its defaults). calibration_codec_parse_record reads an inertial sensor's 21-byte record into
 * write_calibration's 15 values and calibration_codec_record writes one from them (the Java
 * driver's parseCalParamByteArray and generateCalParamByteArray: offsets truncated toward zero,
 * sensitivities and alignment rounded half up), each with the sensor's sensitivity scale
 * (calibration_sensitivity_scale: 100 for a gyro, 1 otherwise). Each sensor's defaults are by IMU
 * (SHIMMER_LOGANDSTREAM_IMU_*), sensor ID and range: default_calibration_ranges says which ranges
 * have them, default_calibration_range which range's apply (the range asked if it has them, else
 * the sensor's default range), and calibration_codec_default gives them; calibration_unit names
 * the sensor's calibrated units.
 *
 * The SD card over Bluetooth (ABI 14): a Shimmer3R's card listed, read and deleted without docking
 * it, as log-and-stream-common's docs/SHIMMER3R_SD_FILE_TRANSFER.md specifies. Only a Shimmer3R on
 * LogAndStream v1.01.011 or later (v1.01.009 and .010 corrupt every block; a Shimmer3 ignores the
 * commands); paths are 1 to 96 characters of printable ASCII, "/" for the card's root. Each call
 * is from READY and ends with exactly one SD_RESULT. Its event_values are complete (1 if the device
 * did it, else 0), the command (SHIMMER_SD_COMMAND_*), the device's status (-1 for none: refused
 * before sending, unanswered, cut short), then the command's figures; its event_text says what
 * happened, or why not. A device or path that cannot take the call is refused at once, nothing
 * sent and the link kept READY. The device refuses them all while it senses, logs or streams
 * (status 0xF1), and while docked or on USB (0xF0); a one-shot's other statuses are 0xF2 (bad
 * arguments) or the card's FatFs result (1 to 19).
 *   sd_free_space: SD_FREE_SPACE (0xC8). Figures: the free and total KiB. The device mounts and
 *     reads the card's filesystem, which can take seconds; it is given 20 s.
 *   sd_list_directory: SD_LIST_DIR (0xCC), up to 16 entries from the start'th. Figures: the start,
 *     and 1 if more entries follow (ask again from start plus the entries given). The entries are
 *     read with sd_entry_count, sd_entry_name and sd_entry_values while the SD_RESULT is current:
 *     a directory (1 or 0), whether it cannot be opened by its name (1 or 0: the card cut it at 64
 *     characters, or it is a name no file on a host can have, such as `..` or one with a `/`, a `\`
 *     or a `:`, which no FAT card holds and only a device that is not what it says sends), its
 *     size in bytes, and when it was last written, ms since the Unix epoch (the card's FAT date and
 *     time read as UTC; 0 for none).
 *   sd_file_info: SD_FILE_STAT (0xC2). No figures; complete, its one entry is the file or
 *     directory, named by its path.
 *   sd_delete: SD_DELETE (0xCA), a file or an empty directory inside data/, or inside events/ on
 *     firmware with the event channel and audio/ on firmware that records audio (else 0xF2). No
 *     figures. A path that would leave a host's folder (see sd_backup_path) is not sent.
 *   sd_download: SD_FILE_READ (0xC4), the file from offset (0, or the bytes already held, to
 *     resume) to its end, in windows of 128 KiB of 512-byte blocks, each frame with its own CRC.
 *     TRANSFERRING from the call; each verified run of bytes comes as an SD_DATA, in order: event_values is its offset in the file, event_packet its bytes. A block
 *     that fails its CRC or its sequence, or a window with nothing for 6 s, is asked for again from
 *     the last byte held (superseding it), three times in a row at most. Its SD_RESULT's status is
 *     how the last window ended (0 delivered, 1 end of file, 2 aborted, 3 card lost: docked or on
 *     USB, 4 filesystem error, 6 denied, 7 not found), complete only at the end of the file; its
 *     figures the end (the offset after the last byte held, where to resume), the windows, the
 *     re-reads and the start offset. Then READY. An ACK owed to the download is taken even after
 *     the window's last frame (an abort that crosses it is ACKed then), so the download keeps the
 *     link until every ACK owed to it has come, at most 2 s from its last command, and none is
 *     taken for a later command's; a status pushed meanwhile, with its ACK prefix, is no ACK, and
 *     with the link's checksum on, neither is a 0xFF without the ACK's checksum. The first window
 *     waits for a command in flight, as any command does; without its ACK within 5 s the download
 *     ends unfinished, READY. A path that would leave a host's folder (see sd_backup_path) is not
 *     sent.
 *   sd_abort: SD_TRANSFER_ABORT (0xC7) for a download under way; the window's status frame and
 *     the abort's ACK, in either order, end it, or 2 s with no data frame of the window, counted
 *     from the abort or the window's last data frame after it, at most 20 s from the abort (the
 *     device sends what it had queued first, which over a slow link can take seconds). A frame
 *     that fails its check meanwhile is not asked for again. Before its first window is sent, it ends at once.
 *     Nothing if none, or once one has been asked for.
 * Unanswered, a one-shot fails the protocol, as any command from READY does; if the link is lost
 * or the protocol fails first, the result comes, not complete, before the LINK_LOST or ERROR.
 * sd_backup_path says where a downloaded file goes for Consensys to import it ("Import Data From
 * Backup Directory"): <import stamp>/<the device's MAC, 12 lower-case hex digits>/<the card's
 * path>, the stamp the host's local time as yyyy-MM-dd_HH.mm.ss; without a MAC, the session
 * folder's device name (<name>-NNN), else Unknown_Shimmer. NULL for a card path that would leave
 * the folder a host chose: one of its names empty, `.` or `..`, ending in a dot or a space, holding
 * a `\`, a `:`, a `*`, a `?`, a `"`, a `<`, a `>`, a `|` or a control character, or a name Windows
 * keeps for a device (CON, PRN, AUX, NUL, COM0-9, LPT0-9). A host writes no file for it, and
 * checks besides that the file it writes lies inside its folder.
 *
 * The device's names (ABI 15): the brand record in the expansion board's EEPROM, 80 bytes at host
 * offset 1936, from which the device takes the names it advertises over Bluetooth Classic and BLE
 * and presents over USB, as log-and-stream-common's docs/SHIMMER3_EEPROM_MEMORY_MAP.md specifies.
 * Four names (SHIMMER_NAME_*): the Bluetooth Classic, BLE and USB product names, each a prefix the
 * device completes with its MAC's last four hex digits, and the USB manufacturer, as it is. Only a
 * Shimmer3R on LogAndStream v1.01.009 or later, or a Shimmer3 on v1.01.004 or later, has the record;
 * on another the calls say so at once and send nothing. Each is from READY.
 *   read_names: GET_DAUGHTER_CARD_MEM (0x69). A NAMES_RESULT: complete (1 if the device answered),
 *     the command (0x69 or 0x67), and 1 if the record read is one the firmware takes (0 if not,
 *     when it uses its stock names; -1 if none was read); its event_text says what was read, or why
 *     not. The record's names, as far as they could be read, are names(field) afterwards, and
 *     names_valid says whether it is valid.
 *   write_names: the record built of the four names, stamped with this device's platform, written
 *     (SET_DAUGHTER_CARD_MEM, 0x67), then read back: a NAMES_RESULT, complete if the record read
 *     back is the one written. A name the device would not take (name_problem) is refused at once,
 *     nothing sent. The device refuses the write (a NACK) while it is logging to its SD card. It
 *     takes the names at its next Bluetooth start: reboot it, or arm the reboot on disconnect.
 *   restore_stock_names: this hardware's stock names, written as write_names writes.
 *   set_reboot_on_disconnect: SET_FEATURE (0xB7) with the reboot on disconnect armed (arm non-zero)
 *     or disarmed: one-shot, and skipped if the device is sensing when the link drops. A
 *     COMMAND_RESULT (command 0xB7); a firmware without the feature refuses it (a NACK).
 * Unanswered, a read or write fails the protocol, as any command from READY does; if the link is
 * lost or the protocol fails first, its result comes, not complete, before the LINK_LOST or ERROR.
 * Apart from the device: name_limit is the most characters this hardware carries (the record's
 * widths, 16, 10, 16 and 24, but 8 for a Shimmer3's BLE prefix, and before the handshake);
 * name_problem why a text cannot be a name (empty, too long, not printable ASCII, a comma);
 * name_preview the name a text makes on this device (a Shimmer3R's <Classic>-ABCD-BT and
 * <BLE>-ABCD-BLE, a Shimmer3's <Classic>-ABCD and <BLE, 8 at most>-ABCD, <product> ABCD; XXXX before
 * the MAC is known); and stock_name this hardware's stock names.
 *
 * The Bluetooth module's update (ABI 16). A Shimmer3R's IF820 takes a new image over BLE through
 * Infineon's OTA firmware upgrade service, beside the serial service on the same connection: a
 * control point (commands in, one status byte a notification out) and a data characteristic
 * (bindings/HOST.md names them). A ShimmerIf820Update runs one update with no I/O: the host feeds
 * it what its BLE link's update channel reports, and after each call drains its steps
 * (if820_update_next_step and the step_ accessors), doing each in order:
 *   OPEN [attempt]: find the service (plain or secure), its two characteristics, and subscribe to
 *     the control point; then if820_update_opened, or if820_update_open_failed saying why.
 *   RECONNECT [attempt]: connect to the same device again, then as OPEN. A reconnect the update has
 *     given up on may yet finish: its attempt is not current, and its opened is not taken.
 *   DROP: drop the link (it stalled, or a late answer on it must not reach a later update).
 *   WRITE [id, 1 data or 0 control point] and its bytes: write with response; then
 *     if820_update_written with the id, ok 1 if taken.
 *   PROGRESS [sent, total]; STATUS and its text: for showing.
 *   FINISHED [complete, cancelled, transient, status or -1, bytes, crc32, chunk, service -1/0/1,
 *     duration ms] and its message: the end.
 * if820_update_status passes each status byte the control point notifies, if820_update_link_lost a
 * loss the update did not ask for, if820_update_cancel a cancel (ABORT before VERIFY; after it the
 * update runs to its end), and if820_update_tick the time at if820_update_next_deadline. The
 * update: PREPARE_DOWNLOAD, DOWNLOAD with the size, the image in chunks of 512 bytes (first_chunk
 * 0), VERIFY with its CRC-32; a first write refused is tried at 63 on the same link, one unanswered
 * for 4 s drops the link and reconnects (five tries) to go on at the next size (63, then 20); each
 * answer is bounded (10 s, VERIFY 30 s). An empty image makes an update whose start finishes it.
 * Apart from it: if820_unsupported says why this device's module may not be updated (it may on a
 * Shimmer3R on LogAndStream v1.01.022 or later), and if820_unsupported_reason (ABI 47) gives that
 * reason as a code, for a host that offers a firmware update where the firmware is what is
 * missing; if820_module_version reads an IF820's version from the read_bluetooth_module_version
 * text; if820_update_available says whether an image of a version is an update for that module
 * (only for an older IF820); and if820_crc32 (ABI 47) is the CRC-32 VERIFY carries, to check a
 * downloaded image against what its source says of it.
 * An image may be an Infineon test build (ABI 48). Every build of one EZ-Serial version reports
 * the same version, and a Shimmer3R from LogAndStream v1.01.027 adds the build's name to the
 * text (", build=test_249"), which if820_module_build reads. if820_update_offered takes the
 * image's version, build and the builds of its own version it replaces (test builds can't be put
 * in order by name); if820_update_installed says when the module runs the image; and
 * if820_unsupported_reason_for and if820_unsupported_for refuse a test build's image to a sensor
 * before v1.01.027, which would not name the build. logandstream_bluetooth_module_label (and the
 * dock's) is the module's name as every host shows it: "IF820 v1.4.18.18 test_249".
 *
 * Reconnecting after a lost link (ABI 33). A device out of range or switched off ends the link; a
 * host reconnects by the platform's id for the same device (BLE) or by reopening the same serial
 * port (Classic), each try a new link and a new protocol handle. A ShimmerReconnector, made when
 * the link is lost (reconnector_new for the default policy: tries at 1 s, then 2, 4, 8 and every
 * 15 s after that, each allowed 30 s, until cancelled; or reconnector_new_with_policy), is driven
 * like the protocol: the host's monotonic time to every call, reconnector_tick when
 * reconnector_next_deadline is due, and reconnector_attempt_succeeded or _attempt_failed for each
 * try it started; reconnector_cancel stops it. Each call queues actions, read in order with
 * reconnector_next_action and reconnector_action_values (SHIMMER_RECONNECT_ACTION_*): start try n;
 * abandon try n (it overran, or was cancelled) and release what it holds, then report it failed
 * once it has unwound; try n failed, with the wait to the next or -1 when giving up; close try n's
 * link, which connected after it was abandoned; and the reconnect over, connected, cancelled or
 * given up. No I/O and no clock, as everywhere in the core.
 *
 * Once back, plan_stream_resume says what to send: the firmware stops the stream on a lost link and
 * leaves an SD log running (log-and-stream-common Comms/shimmer_bt_uart.c, Sensing/shimmer_sensing.c),
 * so a stream comes back as a stream, and as stream and log only when the status read after the
 * reconnect says the log ended too; with no status it never starts a second log
 * (SHIMMER_STREAM_RESUME_*).
 *
 * The clock drift (ABI 50): how fast a device's clock runs against its host's, measured over a
 * live link. The host reads the device's clock every so often and gives each reading to a
 * ShimmerClockDrift (clock_drift_new) with clock_drift_add: its own wall clock at the middle of
 * the read's round trip and the device's clock, in seconds since the Unix epoch; the round trip
 * in ms; and its monotonic clock in ms. clock_drift_ppm is the least-squares slope of (device
 * less host) against the host's time, times 1e6: positive for a device that runs fast, NaN until
 * two readings at different times. Two things would spoil the fit, and clock_drift_add says which
 * a reading showed (SHIMMER_CLOCK_DRIFT_*), clock_drift_last_step_s by how much:
 *   HOST_STEP: the host's wall clock was set (NTP), seen as the wall clock and the monotonic one
 *     disagreeing about the time since the last reading by more than 0.5 s. The series starts
 *     again from this reading, and clock_drift_host_steps counts it.
 *   DEVICE_STEP: the offset moved by more than 1 s between readings, so the device's clock
 *     stepped. clock_drift_device_steps counts it, and the reading stays in the series.
 * clock_drift_new_with_thresholds takes other thresholds. A host that writes the device's clock
 * calls clock_drift_rebaseline: the write moves the offset, so the readings are dropped and the
 * counts kept. clock_drift_reset drops both, for a new measurement. clock_drift_reading_count and
 * clock_drift_reading give the series; clock_drift_elapsed_minutes the time it spans.
 * clock_drift_csv_row gives it as CSV, row 0 the names and then a row per reading: the host's
 * time as ISO 8601 in UTC, the two clocks in seconds to 3 and 5 places, the offset to 3, the
 * round trip, and the monotonic clock in seconds to 3. clock_drift_csv_metadata_row makes a
 * "# name: value" row to go before them, so that a saved file says what it came from. No I/O and
 * no clock: the host owns the timer, the read and both of its clocks.
 *
 * The dock protocol (ABI 17). A Shimmer3R's USB-C port, and a Shimmer3's dock through its UART,
 * speak a different protocol from the Bluetooth one, as log-and-stream-common's
 * docs/SHIMMER3_DOCK_PROTOCOL.md specifies and the Java driver's CommsProtocolWiredShimmerViaDock
 * speaks it: frames of '$', a command, a length, a component and a property, a payload and a
 * CRC-16; one request at a time, answered with a reply or an ACK, or refused. It has no streaming,
 * no calibration dump and no LED. A ShimmerLogAndStreamDock (dock_new) is one serial port's, fed and drained as
 * a protocol is: dock_connect once the port is open, dock_receive with every chunk it reads,
 * dock_tick at dock_next_deadline, dock_link_lost when the port goes; after each, every write
 * (dock_next_write, each one write to the port) and every event (dock_next_event and the
 * dock_event_ accessors). Its events are a protocol's kinds where they are the same thing, with the
 * same values and text: STATE_CHANGED (DISCONNECTED, CONNECTING, READY, FAILED, FACTORY_TESTING),
 * INITIALISED (no channels follow), ERROR, DISCARDED, LINK_LOST, BATTERY, REAL_TIME_CLOCK and
 * FACTORY_TEST_RESULT; and two of its own, EXPANSION_BOARD_MEMORY and DOCK_RESULT.
 *   dock_connect identifies the device as the Java dock does: READ MAC (sent once more if it
 *     fails), READ VER (a Shimmer3 from LogAndStream v1.01.003, or a Shimmer3R), the expansion
 *     board's identity, then the configuration in three chunks of 128. Then INITIALISED, its text
 *     naming the device and its MAC, and READY; if any fails, an ERROR and FAILED. dock_mac_address,
 *     dock_device, dock_configuration and config_new_from_dock then give what it read.
 *   Each of these, from READY, ends with exactly one DOCK_RESULT, in the order they were made: its
 *     event_values are two doubles, the request (SHIMMER_DOCK_REQUEST_*) and the outcome
 *     (SHIMMER_DOCK_*: complete; refused by the device with BAD_CMD, BAD_ARG or BAD_CRC; no reply
 *     within 500 ms; its reply's CRC failed; its reply does not hold what the property holds; or
 *     unfinished, the link lost or the protocol failed first), and its event_text says what was
 *     done, or why not. Calls made while one is under way wait their turn.
 *       dock_read_battery: READ BAT VALUE; a BATTERY first, as over Bluetooth.
 *       dock_read_real_time_clock: READ CURR_LOCAL_TIME; a REAL_TIME_CLOCK first.
 *       dock_set_real_time_clock: WRITE RTC_CFG_TIME, the wall clock when it is sent.
 *       dock_read_configuration: the configuration again, as dock_connect reads it.
 *       dock_write_configuration: the device's whole configuration, as write_configuration takes
 *         it (bytes of another length fail the protocol): the 128-byte chunks that differ from what
 *         the device holds, each acknowledged before the next, then read back. Its text counts the
 *         chunks written and the bytes the device stored otherwise; a chunk refused ends the
 *         writes, and what the device holds is still read back. From ABI 31 the device's clock is
 *         set to the wall clock first (WRITE RTC_CFG_TIME, stamped when sent), as Consensys writes
 *         a docked device's configuration (BasicDock.CallableWriteConfig), even when no chunk
 *         differs; if the device does not acknowledge the clock, no chunk is sent, and the text
 *         says so. dock_set_clock_with_configuration turns that off (on by default; a write takes
 *         the setting as it is when called), and dock_clock_with_configuration reads it.
 *       dock_read_expansion_board_memory / dock_write_expansion_board_memory: the expansion board's
 *         EEPROM past its identity page, host offsets 0 to 2031, in chunks of 128; a read gives an
 *         EXPANSION_BOARD_MEMORY first (event_values its offset, dock_event_bytes the bytes). A
 *         range outside it, or of no bytes, fails the protocol.
 *       dock_read_bluetooth_module_version: READ RADIO_BLUETOOTH BT_FW_VER; complete, event_text is
 *         the module's own text, as read_bluetooth_module_version gives it (empty if the firmware
 *         has none).
 *       dock_read_clock_set_time (ABI 21): READ RTC_CFG_TIME, the time the device's clock was last
 *         set to, as the Java driver's readRealWorldClockConfigTime; event_text gives it, and
 *         dock_clock_set_time then (ms since 1970; NaN before).
 *       dock_write_expansion_board_id (ABI 21): WRITE CARD_ID, bytes into the expansion board's
 *         16-byte identity page at offset (0 to 15), as the Java driver's writeDaughterCardId; the
 *         page is then read back and the board it names taken into the device (dock_device), and
 *         event_text names it. A range outside the page, or of no bytes, fails the protocol; an
 *         offset that is not a byte is SHIMMER_ERROR_ARGUMENT.
 *       dock_enter_bootloader (ABI 21): WRITE ENTER_BOOTLOADER, a Shimmer3R's reboot into its
 *         bootloader seconds from now (0 cancels one armed before), as the Java driver's
 *         writeJumpToBootloaderMode; the device goes on until then. A Shimmer3, and a Shimmer3R
 *         before LogAndStream v1.00.027, are not sent it: SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND at once, saying
 *         why. Seconds that are not a byte are SHIMMER_ERROR_ARGUMENT.
 *       dock_write_expansion_board (ABI 24): the SR number, the board's ID, revision and special
 *         revision, as Consensys's factory build programs it (DockManager.writeExpansionBoardId):
 *         the whole page at offset 0, [board_id, revision, special_revision, 0xFF x 13], written
 *         and read back as dock_write_expansion_board_id does, its result that request's
 *         (SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID). An ID of 0 or 255 is not sent:
 *         SHIMMER_LOGANDSTREAM_DOCK_BAD_ARGUMENT at once, saying why. A value that is not a byte is
 *         SHIMMER_ERROR_ARGUMENT.
 *       Either identity write whose page reads back other than written (an EEPROM write that
 *         failed) ends SHIMMER_LOGANDSTREAM_DOCK_MALFORMED_REPLY (ABI 24), event_text saying what was written
 *         and what read back; the device still takes the board it read.
 *   dock_start_factory_test, from READY, runs the factory self-test's suite, as start_factory_test
 *     does over Bluetooth, with the same report and the same times: FACTORY_TESTING, then exactly
 *     one FACTORY_TEST_RESULT (refused for an error reply, unanswered without an ACK within
 *     500 ms), then READY; calls made meanwhile wait for its end. A docked Shimmer3 does not test
 *     its ExG chips, and says so with a FAIL line.
 *   A call before READY, or with an argument it does not take (a suite the firmware does not run,
 *   configuration bytes of another length, memory outside the EEPROM), fails the protocol, and
 *   nothing is sent; a suite that is not a byte, or an offset that is not 16 bits, is
 *   SHIMMER_ERROR_ARGUMENT. After dock_link_lost the handle is DISCONNECTED for good.
 *   The names over the dock. The name record (see "The device's names") is 80 bytes of that
 *   memory at host offset 1936. dock_names_unsupported says why this firmware has none; the host
 *   reads the record with dock_read_expansion_board_memory and gives its bytes to dock_read_names
 *   (1 if the firmware takes it, then dock_names and dock_names_problem, and from ABI 47
 *   dock_names_platform, the platform that wrote it); dock_build_names builds
 *   the record of four names, stamped with this device's platform, which the host writes there.
 *   dock_name_limit, dock_name_problem, dock_name_preview and dock_stock_name are name_limit,
 *   name_problem, name_preview and stock_name for this device. The device takes new names at its
 *   next Bluetooth start.
 *   The docked device's calibrations (ABI 36), as a connection's (see "The device's calibrations"):
 *   dock_calibration_count and the other dock_calibration_ calls list the calibrations the
 *   configuration's blocks hold (for the ranges in use) over each sensor's defaults, since the dock
 *   reads no calibration dump; dock_calibration_warning_count, _key and the message say what to
 *   tell a person about them; and dock_config_rewritten_range_count and the rest give the bytes the
 *   firmware rewrites on a write. A dock never inquires, so the calibrations and their warnings wait
 *   on the configuration, not on the channels: none before dock_connect has read it. The rewritten
 *   ranges wait on the device's versions.
 *
 * A multi-slot dock's own protocol (ABI 18). A Base6 or a Base15 holds six or fifteen Shimmer3s.
 * It is an FTDI FT4232 with four serial ports, two of which a host opens: the base's command port,
 * and the Shimmer's UART, which the base routes to the slot it selects and which speaks the dock
 * protocol above. A ShimmerSmartDock (smartdock_new) is the command port's, fed and drained as a
 * protocol is: smartdock_connect once the port is open, smartdock_receive with every chunk it
 * reads, smartdock_tick at smartdock_next_deadline, smartdock_link_lost when the port goes;
 * after each, every write (smartdock_next_write) and every event (smartdock_next_event and the
 * smartdock_event_ accessors). The commands are ASCII, each ending '$', and the base answers each
 * with one line ending CR LF, or E for one it refuses, as Consensys's SmartDockUart and
 * SmartDockUartListener speak them. Its events are a protocol's kinds where they are the same
 * thing, with the same text: STATE_CHANGED (DISCONNECTED, CONNECTING, READY, FAILED), INITIALISED
 * (no channels follow), ERROR, DISCARDED and LINK_LOST; and four of its own: OCCUPANCY
 * (event_values one per slot, slot 1 first, each 1 if it holds a Shimmer), ACTIVE_SLOT
 * (event_values the slot, from 1, and SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD or _WITH_SD_CARD; 0 and -1 for
 * none), SMARTDOCK_RESTARTED (it printed its start-up line, and routes no slot) and SMARTDOCK_RESULT.
 *   smartdock_connect sends SDV$, the base's version (a hardware of 1 is a Base15, 2 a Base6;
 *     another fails the connection), then SDQ$: an OCCUPANCY, READY, and INITIALISED, its text
 *     naming the base. If either fails, an ERROR and FAILED. smartdock_base gives the version's
 *     items (SHIMMER_DEVICE_HARDWARE_VERSION to _FIRMWARE_INTERNAL) and smartdock_slot_count the
 *     slots.
 *   Each of these, from READY, ends with exactly one SMARTDOCK_RESULT, in the order they were made:
 *     its event_values are two doubles, the request (SHIMMER_SMARTDOCK_REQUEST_*) and the outcome
 *     (SHIMMER_SMARTDOCK_*: complete; refused, E to the last try; no answer to the last try within
 *     1000 ms, or 10000 ms for a slot change; a reply of the command's kind that does not hold
 *     what it holds; a slot change whose last try the base answered with another slot, or none;
 *     or unfinished, the link lost or the protocol failed first), and its event_text says what
 *     was done, or why not. One command is in flight at a time; calls made meanwhile wait their
 *     turn. A base can refuse commands at random (a Base6 on the bench did, from one day on and
 *     through a power cycle), so a command whose try fails is sent again 2000 ms later, up to 15
 *     tries in all, smartdock_connect's commands too. A try fails on E, on no answer in time,
 *     or, for a slot change, on an answer naming another slot (or a slot, for SDD$): it may be a
 *     late answer to an earlier command, and is not taken. Each failed try but the last is a
 *     DISCARDED saying which try it was, and smartdock_next_deadline is when it is sent again.
 *     Consensys sends each command once. A call refused every time ends after 28 s; one
 *     unanswered every time, after 43 s, or 178 s for a slot change.
 *       smartdock_read_occupancy: SDQ$; an OCCUPANCY first.
 *       smartdock_read_active_slot: SDP$; an ACTIVE_SLOT first.
 *       smartdock_select_slot: SDP,NN$ without the slot's SD card, SDC,NN$ with it. Once the base
 *         confirms the slot, it is left to settle (1500 ms without the SD card, 6000 ms with it,
 *         as the Java dock waits); then an ACTIVE_SLOT and the result. From a complete result
 *         until the next slot change, the Shimmer's UART is that slot's Shimmer's: the host
 *         connects a new ShimmerLogAndStreamDock on it, and ends that dock with dock_link_lost before it makes
 *         the next slot change. A prototype Base15 (firmware identifier 1, v0.0.0 to v0.0.5)
 *         numbers its slots otherwise on the wire; the library maps them, and the host always
 *         names slots from 1 as the base's labels do.
 *       smartdock_disconnect_all_slots: SDD$; an ACTIVE_SLOT of none first.
 *   A slot line the base sends unasked (S,) is an OCCUPANCY; its start-up line is a
 *   SMARTDOCK_RESTARTED. A call before READY, or a slot the base does not have, fails the protocol, and
 *   nothing is sent; a slot that is not a byte, or another access, is SHIMMER_ERROR_ARGUMENT.
 *   After smartdock_link_lost the handle is DISCONNECTED for good.
 *
 * The NeuroLynQ Span (ABI 41). A Span is the USB dongle that polls NeuroLynQ's nodes (ShimmerGQ
 * and Verisense NeuroLynQ) over an 802.15.4 radio. The host speaks the dock protocol's '$' frames
 * to it at 230400 baud, 8N1, RTS on and DTR off: on an SR9 the FT2232H's second port (the first is
 * its bootloader's), on the nRF52840 Span its one port. A ShimmerNeuroLynqSpan (neurolynq_span_new)
 * is fed and drained
 * as a protocol is: neurolynq_span_connect once the port is open, neurolynq_span_receive with every
 * chunk it reads, neurolynq_span_tick at neurolynq_span_next_deadline, neurolynq_span_link_lost
 * when the port goes; after each, every write (neurolynq_span_next_write) and every event
 * (neurolynq_span_next_event and the span_event_ accessors). The Java Span driver the NeuroLynQ
 * desktop application runs is the reference, and the Span's firmware where it is silent or wrong.
 * Its events are a protocol's kinds where they are the same thing, with the
 * same text: STATE_CHANGED (DISCONNECTED, CONNECTING, READY, FAILED), INITIALISED (no channels
 * follow), ERROR, DISCARDED and LINK_LOST; and seven of its own: NEUROLYNQ_SPAN_SETTINGS
 * (event_values the channel, group, address and window in ticks of 32768 Hz), NEUROLYNQ_SPECTRUM
 * (86 values, dBm from 2400 MHz in 1 MHz steps, NaN for a point the Span could not measure),
 * NEUROLYNQ_NODE_DATA, NEUROLYNQ_NODE_STATUS and NEUROLYNQ_RADIO_FRAME (below),
 * NEUROLYNQ_POWER_ON_RESET (the Span restarted, and holds the settings it stored) and
 * NEUROLYNQ_SPAN_RESULT. neurolynq_span_connect sends READ VER, which must name a Span (hardware 7,
 * firmware identifier 11; another fails the connection), then READ SETTINGS: a
 * NEUROLYNQ_SPAN_SETTINGS, INITIALISED, its text naming the firmware and the settings, and READY.
 * If either fails, an ERROR and FAILED. neurolynq_span_version gives the version's items
 * (SHIMMER_DEVICE_HARDWARE_VERSION to _FIRMWARE_INTERNAL) and neurolynq_span_settings the settings
 * as last read.
 *   Each of these, from READY, ends with exactly one NEUROLYNQ_SPAN_RESULT, in the order they were
 *     made: its event_values are two doubles, the request (SHIMMER_NEUROLYNQ_SPAN_REQUEST_*) and
 *     the outcome (SHIMMER_NEUROLYNQ_SPAN_*), and its event_text says what was done, or why not.
 *     One request is in flight at a time; calls made meanwhile wait their turn. A call before
 *     READY, or with an argument the Span or the nodes do not take, ends NOT_SENT and sends
 *     nothing, and the session
 *     goes on: at once if no call is under way, otherwise in its turn, so the order holds. A value that does not fit its parameter's field is SHIMMER_ERROR_ARGUMENT.
 *       neurolynq_span_read_settings: READ SETTINGS; a NEUROLYNQ_SPAN_SETTINGS first.
 *       neurolynq_span_write_settings: WRITE SETTINGS, which the Span applies at once and stores,
 *         then READ SETTINGS; a NEUROLYNQ_SPAN_SETTINGS of what was read back first, and
 *         NOT_APPLIED if it differs from what was written. A channel outside 11 to 26 is not sent.
 *       neurolynq_span_spectrum_scan: READ SPECTRUM_SCAN; a NEUROLYNQ_SPECTRUM first.
 *     A request to the Span waits 2000 ms for its reply and is sent again up to 3 times, as the
 *     Java driver does; BAD_CMD, BAD_ARG and BAD_CRC end a try too, and the last try's ends the
 *     call. The rest are radio commands, sent with SEND_RAW_CMD, which the Span answers on its
 *     port only to refuse one (BAD_CRC for a damaged frame). Each goes to one node (its address) or to every node (0xFFFF); 0x0000, the Span's
 *     own address, is not sent. To one node, a command ends with the node's answer, or UNANSWERED
 *     2000 ms on, and is never sent again, as the Java driver never sends one again. To every
 *     node, it ends once the nodes' slots are over (the sweep: by default 50 slots of 131 ticks,
 *     200 ms; neurolynq_span_set_sweep sets the window the nodes hold and the highest address), and
 *     its text counts the nodes that answered meanwhile. The nodes' answers are events as they
 *     come. neurolynq_span_request_data: GET_DATA; a node answers RSP_DATA (NEUROLYNQ_NODE_DATA),
 *     or RSP_STATUS while it starts sensing, which an idle node does on its first GET_DATA.
 *       neurolynq_span_request_status: GET_STATUS, answered RSP_STATUS (NEUROLYNQ_NODE_STATUS).
 *       neurolynq_span_start_recording (session 1 to 65535), neurolynq_span_stop_recording (the
 *       node keeps sensing), neurolynq_span_stop_all (sensing, recording and streaming): STARTSTOP,
 *       answered RSP_STATUS.
 *       neurolynq_span_test_command: TEST_COMMAND, its sub-command 1 to 5 (SD and LED test start,
 *         SD test stop, LED test, heart rate reset, set LED with the led byte after it), answered
 *         RSP_STATUS.
 *       neurolynq_span_sync: SYNC, the host's time as ticks of 32768 Hz since 1970, stamped with
 *         the wall clock of the call that sends it. A node answers SYNC only while recording with
 *         time sync on.
 *       neurolynq_span_send: any radio payload, its AM id first, 1 to 116 bytes (a longer one would
 *         overrun the MSP430 Span's radio transmit buffer, and the nRF52840 Span refuses it). To
 *         one node it ends 100 ms after it is written, or sooner with the Span's refusal; the next
 *         request waits for it, so that a refusal is not taken for that request's reply.
 *   Every radio frame the Span receives addressed to it (its settings' address) is an event as it
 *   comes: NEUROLYNQ_NODE_DATA for a node's reading, NEUROLYNQ_NODE_STATUS for its status,
 *   NEUROLYNQ_RADIO_FRAME for any other. Each one's event_values start [destination, source, am,
 *   rssi_raw, rssi_dbm, monotonic_ms, wall_ms], the RSSI in dBm the raw byte less 45 and the times
 *   those neurolynq_span_receive was given with the frame's last byte; NEUROLYNQ_NODE_DATA's go on
 *   [gsr_range, gsr_adc, heart_rate] (-1: no heart rate), NEUROLYNQ_NODE_STATUS's [status,
 *   battery_adc, charger, used_kib] (-1: the node sent no used space). neurolynq_span_event_bytes
 *   gives the radio payload after its AM id. A frame addressed to another node is a DISCARDED, as
 *   the Java driver drops it. A frame whose CRC fails is dropped and counted in a
 *   DISCARDED, and does not end the request in flight: its reply may yet come. After
 *   neurolynq_span_link_lost the handle is DISCONNECTED for good: a request made after it produces
 *   nothing, not even a NEUROLYNQ_SPAN_RESULT, and neurolynq_span_connect only an ERROR.
 *
 * A NeuroLynQ node over its own link (ABI 42): a ShimmerGQ in its dock (the dock's FT2232H, second
 * port, at 115200 baud, 8N1, DTR and RTS on), or a Verisense running NeuroLynQ's node firmware over
 * its USB port. Both answer the dock protocol's '$' frames with one command set; the ShimmerGQ's
 * firmware is the reference for the bytes, and the node firmware's documentation for a node. A
 * ShimmerNeuroLynqNode (neurolynq_node_new) is fed and drained as the Span is
 * (neurolynq_node_connect, neurolynq_node_receive, neurolynq_node_tick, neurolynq_node_link_lost;
 * neurolynq_node_next_write, neurolynq_node_next_event and the node_event_ accessors). Its events
 * are a protocol's kinds where they are the same thing, with the same values and text:
 * STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST, BATTERY (event_values volts, percent and
 * the charger's status byte, which a Verisense node sends in its own encoding) and REAL_TIME_CLOCK
 * (ms since 1970); the Span's NEUROLYNQ_POWER_ON_RESET (the node started docked, or a node's port
 * was opened), at any time; and three of its own: NEUROLYNQ_NODE_INFOMEM (event_values [offset],
 * neurolynq_node_event_bytes the bytes), NEUROLYNQ_NODE_RADIO_SETTINGS (event_values [channel,
 * group, address, window_ticks, stored], stored 1 for the settings InfoMem holds, 0 for the radio's
 * own) and NEUROLYNQ_NODE_RESULT. neurolynq_node_connect sends READ VER, which must name a node:
 * firmware identifier 9 with hardware 57 or 56 (a ShimmerGQ) or 61 to 68 (a Verisense node);
 * another device fails the connection after its version, a Span's ERROR saying so. Then READ MAC,
 * READ CARD_ID (the identity page's 16
 *     bytes) and InfoMem 0x0100 (the stored radio settings): a NEUROLYNQ_NODE_RADIO_SETTINGS
 *     (stored), INITIALISED, its text naming the node, and READY. If any fails, an ERROR and
 *     FAILED. neurolynq_node_kind, neurolynq_node_version, neurolynq_node_mac, neurolynq_node_board
 *     and neurolynq_node_stored_settings give what it read.
 *   Each of these, from READY, ends with exactly one NEUROLYNQ_NODE_RESULT, in the order made, with
 *     the Span's rules: event_values [request (SHIMMER_NEUROLYNQ_NODE_REQUEST_*), outcome
 *     (SHIMMER_NEUROLYNQ_NODE_*)], event_text what was done or why not; one frame in flight at a
 *     time, others waiting their turn; NOT_SENT for a call before READY or with an argument the
 *     node does not take. A request waits 500 ms for its reply and is never sent again, as the dock
 *     protocol's; a frame whose CRC fails while a reply is awaited ends the request DAMAGED_REPLY.
 *     neurolynq_node_read_battery: a BATTERY first. neurolynq_node_read_real_time_clock: a
 *     REAL_TIME_CLOCK first.
 *       neurolynq_node_set_real_time_clock: the wall clock of the call that sends it.
 *       neurolynq_node_read_clock_set_time: when the clock was set (neurolynq_node_clock_set_time;
 *         0 if not since the node started).
 *       neurolynq_node_read_infomem, neurolynq_node_write_infomem: offsets 0 to 511, in requests of
 *         up to 128 bytes; a read's NEUROLYNQ_NODE_INFOMEM first. The node keeps its own MAC (224
 *         to 229) whatever is written.
 *       neurolynq_node_read_radio_settings: InfoMem 0x0100, what the node is set to.
 *       neurolynq_node_read_live_radio_settings: the radio's own. A ShimmerGQ's are zero until its
 *         radio first starts (a GQ docked since it was powered never starts it), and its old ones
 *         after a write.
 *       neurolynq_node_write_radio_settings: WRITE RADIO_802154 SETTINGS, then InfoMem 0x0100 read
 *         back; a NEUROLYNQ_NODE_RADIO_SETTINGS (stored) of it first, and NOT_STORED if it differs.
 *         A node applies them at once; a ShimmerGQ runs on its old settings until it next starts,
 *         and the text says so. A channel outside 11 to 26, and address 0x0000 or 0xFFFF, are not
 *         sent.
 *       neurolynq_node_set_led: WRITE TOGGLE_LED0 (SHIMMER_NEUROLYNQ_NODE_LED_RELEASE, _HOLD_OFF,
 *         _HOLD_ON), then read back, NOT_STORED if it differs. A node ACKs the write; a ShimmerGQ
 *         answers with the two bytes CA B0 (the CRC of an empty reply, with no '$'), which is its
 *         reply here.
 *       neurolynq_node_enter_bootloader: a Verisense node restarts into its bootloader, and the
 *         link goes with it. A ShimmerGQ has no such command: NOT_SENT.
 *   A Verisense node's storage (component 0x0C; verisense-firmware
 *   docs/VERISENSE_NEUROLYNQ_STORAGE.md section 7). A ShimmerGQ keeps its sessions on its SD card
 *   and its dock has no storage component, so every one of these is NOT_SENT to a GQ:
 *   neurolynq_node_read_storage_info: INFO, a NEUROLYNQ_NODE_STORAGE_INFO (its 18 values,
 *   SHIMMER_NEUROLYNQ_NODE_STORAGE_ INFO_ in order).
 *       neurolynq_node_read_storage_session: SESSION of one index, oldest first, a
 *         NEUROLYNQ_NODE_STORAGE_SESSION; BAD_ARGUMENT past the last.
 *         neurolynq_node_read_storage_files: FILES of one session, asked for 40 at a time, a
 *         NEUROLYNQ_NODE_STORAGE_FILES. neurolynq_node_list_storage: INFO, then SESSION and FILES
 *         for each.
 *       neurolynq_node_read_storage_window: one READ, answered by a burst of data frames and an
 *         END. The library listens until the END, a gap of 1000 ms between frames, or the window's
 *         budget (5000 ms plus 1 ms for every 100 bytes), and keeps the bytes that came in order
 *         however
 *         the burst ended (NEUROLYNQ_NODE_STORAGE_WINDOW): a lost frame, END or stall does not fail
 *         it, a refusal does. A length of 0 or past 16 MiB is not sent.
 *       neurolynq_node_read_storage_file: a file whole, in windows of up to 512 KiB, each from the
 *         first byte not yet held; a NEUROLYNQ_NODE_STORAGE_PROGRESS after each, then a
 *         NEUROLYNQ_NODE_STORAGE_DATA. READ_FAILED if the END gives another size, or six windows
 *         running bring nothing usable (no data, a CRC-32 the bytes contradict, a page the node
 *         cannot read); the text says which. Only a window that arrives whole is checked by its
 *         END's CRC-32; the bytes before a gap are kept on their frames' own CRC-16s.
 *       neurolynq_node_download_storage: every session into the Backup tree (below) under the
 *         host's stamp. INFO, REFUSED in a state neurolynq_node_storage_refusal names; the listing;
 *         the plan (neurolynq_node_backup_plan_*, a NEUROLYNQ_NODE_STORAGE_PLAN), REFUSED for a
 *         folder name it cannot lay out; then each file read whole and checked
 *         (neurolynq_node_backup_plan_verify) before its NEUROLYNQ_NODE_STORAGE_FILE, which carries
 *         its path below the Backup root and its bytes; REFUSED for a file that fails. Publish the
 *         files on COMPLETE only. Erasing is the host's, after
 *         the publish: neurolynq_node_erase_storage (ONE) for each session listed, the empty ones
 *           included.
 *       neurolynq_node_erase_storage: ERASE (SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_ONE, _UP_TO,
 *         _ALL); the node may take 2000 ms, and refuses (BAD_ARGUMENT) a session open for logging.
 *       neurolynq_node_format_storage: FORMAT (SHIMMER_NEUROLYNQ_NODE_STORAGE_FORMAT_QUICK, _FULL),
 *         then INFO every 250 ms, a NEUROLYNQ_NODE_STORAGE_INFO each, until past FORMATTING and
 *         CHECKING; a poll unanswered is made again. UNANSWERED after 120 s; NOT_STORED if the
 *         store is then in any state but READY. On a node holding stock Verisense data no host has
 *         fetched, this destroys it.
 *   After neurolynq_node_link_lost the handle is DISCONNECTED for good.
 *
 * A NeuroLynQ node's files (ABI 42). A Verisense NeuroLynQ node logs each session into its own
 * storage as the files a ShimmerGQ writes to its SD card, and a host downloads them over the node's
 * '$' link into NeuroLynQ's Backup tree, from which NeuroLynQ imports them as it does a GQ's card:
 *   <Backup>/<yyyy-MM-dd_HH.mm.ss>/<mac>/data/<trialName>_<configTime>/<shimmerName>-<NNN>/<NNN>
 * (verisense-firmware docs/VERISENSE_NEUROLYNQ_STORAGE.md section 2). What a download needs that no
 * node has to be at hand for is here; the storage component's requests are a node's session's.
 * neurolynq_gq_file_check reads a GQ-format file whole from its bytes (the storage spec's section
 * 3, after the GQ's own writer, shimmerGQ-firmware SR56_GQ_802154/main.c Config2SdHead): a 256-byte
 * header, then blocks of records, each block a 9-byte sync field first when the header's byte 16
 * bit 2 says so, and N = floor((512 - 9 sync) / S) records of S bytes, as NeuroLynQ's importer cuts
 * them. A node's record size follows from its header: an SR61 logs GSR (S 5), an SR68 GSR, a 24-bit
 * count for each PPG channel its mask enables and the heart rate (S 9, 12 or 15). A ShimmerGQ's own
 * file carries channels not modelled here, so its record size is the caller's (13 with GSR, ECG and
 * the heart rate). The handle holds the header's and the check's fields, read as a file's records'
 * are (gq_file_field_*): period_ticks, rate_hz, sensors, gsr_range, ppg_mask, trial_config0,
 * time_sync (0 or 1), mac (text: twelve lower-case hex digits, as NeuroLynQ names the device's
 * folder), hardware_id (57 a GQ, 61 or 68 a node), trial_id, units, firmware_id (9),
 * firmware_major, firmware_minor, firmware_internal, derived_channels, rtc_difference_ticks,
 * config_time, daughter_card_id, daughter_card_revision, daughter_card_special, session_number,
 * initial_timestamp, is_node_file (0 or 1), ppg_channels; then, where the record size is known,
 * record_bytes, sync_bytes, records_per_block and block_bytes; then blocks, records, synced_blocks
 * (blocks whose sync field carries a SYNC) and wraps (of the 24-bit timestamp, every 512 s); then,
 * where there is a record, first_timestamp, last_timestamp, min_spacing_ticks and
 * max_spacing_ticks. A field not known is left out, so find a field by its key.
 * neurolynq_gq_file_problem gives each reason the file should not be imported, none for a good
 * file: a MAC not the device's, a sample period a node never writes, a node's header that
 * contradicts itself, no record size, bytes past the last whole block, no whole block, a sync field
 * whose sign byte is not 0 or 1, a first record more than a second after the header's initial
 * timestamp, and a record stamped the same as the one before or more than half the 24-bit range
 * after it (a step back, which NeuroLynQ takes for a wrap, moving everything after it 512 s):
 *     the first ten such records each, and the rest counted in one problem. A node's file has its
 *     records decoded too, every whole block's, each column of them in bulk
 *     (neurolynq_gq_file_records, SHIMMER_NEUROLYNQ_GQ_RECORD_*): the timestamp, the GSR word, the
 *     heart rate (255 for none, NaN on an SR61) and each PPG channel the file logs, in green, IR,
 *     red order.
 *   A ShimmerNeuroLynqNodeBackupPlan (neurolynq_node_backup_plan_new) plans a download: add each
 *     session the node listed in the order it listed them (neurolynq_node_backup_plan_add_session,
 *     with SESSION's handle, session number and folder names), each followed by its files
 *     (neurolynq_node_backup_plan_add_file, with FILES's number and size); then
 *     neurolynq_node_backup_plan_make with the device's MAC and the import stamp, which refuses a
 *     MAC that is not six bytes of hex; a stamp that is not one folder's name; a folder name the
 *     node should never have sent: one a host's folder cannot have (it could climb out of the
 *     Backup tree), one longer than a node's 24 bytes, or one that is not <trialName>_<n> and
 *     <shimmerName>-<NNN> as NeuroLynQ splits them, at the last '_' and the last '-'; and two files
 *     that would be written to one path, without regard to case (a file or a session listed twice,
 *     or folders alike but for case). The plan gives each file's path below the Backup root and the
 *     handle and number READ takes for it. neurolynq_node_backup_plan_verify checks each file once
 *     it is
 *     downloaded whole, before it is staged: neurolynq_gq_file_check's problems with the device's
 *     MAC and the record size the node's header gives, and its header's configuration time and
 *     session number against the trial folder and the session it was listed under. A download
 *     publishes nothing unless every file passes, and erases the sessions it published (ERASE, one
 *     at a time, the empty ones included) only after the publish.
 *   neurolynq_node_storage_refusal says why a download cannot run in the state and flags INFO
 *     gives: the orphaned flag (0x10), stock Verisense data (1), logging (3), formatting or
 *     checking (4, 6), or any state but READY (2) and UNFORMATTED (0).
 *
 * A NeuroLynQ trial's plan (ABI 42), as the NeuroLynQ desktop application makes it when a trial
 * starts; no handle holds a session, and nothing is sent. A spectrum crosses as 86 doubles, dBm
 * from 2400 MHz in 1 MHz steps, NaN for a point not measured: a NEUROLYNQ_SPECTRUM event's values.
 * Channels a selection may use cross as a mask, bit n for channel n (SHIMMER_NEUROLYNQ_CHANNELS_ALL
 * for 11 to 26), and the metric is SHIMMER_NEUROLYNQ_CHANNEL_METRIC_OCCUPIED (the loudest of the
 * centre and 1 MHz either side, inside the channel; a point not measured among them leaves it
 * unrated) or _CENTRE (the centre alone, as the application rated before). Slots: a node answers a
 * broadcast (low byte of its address - 1) x window after it, the window in ticks of 32768 Hz
 * (neurolynq_slot_index, neurolynq_slot_offset_ms, neurolynq_window_ms, neurolynq_window_ticks,
 * neurolynq_sweep_duration_ms, neurolynq_addresses_collide), and one Span polls 1 / (rate x window)
 * nodes (neurolynq_max_nodes_per_span: 50 at 5 Hz and 4 ms). A ShimmerNeuroLynqSlotFit
 * (neurolynq_slot_fit_new) fits the window from reply offsets by least squares
 * (neurolynq_slot_fit_add each, neurolynq_slot_fit_values the fit): check its residual before its
 * window, since a fit answers any input, and replies through an FTDI bridge with its latency timer
 * at 16 ms fit a window and a residual of 5 ms where the window is 4.
 *   Channels: neurolynq_channel_value gives how a spectrum rates a channel
 *     (SHIMMER_NEUROLYNQ_CHANNEL_ items), neurolynq_channel_ranked the allowed channels quietest
 *     first, a channel without a rating after every one with and a tie to 15, 20, 25 or 26 and then
 *     the lower channel, neurolynq_channel_rated whether any channel is rated (none when no real
 *     reading came back, and then no channel is assigned), and neurolynq_channel_assigned the
 *     channel each Span gets as the Spans pick in turn, each a different one; span 0's is the
 *     quietest. Past the rated channels a Span gets an unrated one, as the application's does.
 *   The survey: the application ranks not one sweep but more than 200, each frequency reduced to
 *     its 99th percentile (Apache Commons Math's legacy estimation), a near-peak that a bursty
 *     neighbour reaches and one sweep mostly misses. A ShimmerNeuroLynqSpectrumSurvey
 *     (neurolynq_spectrum_survey_new with SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET and
 *     SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE) takes each NEUROLYNQ_SPECTRUM's values
 *     (neurolynq_spectrum_survey_add), is complete after more than samples_to_get, and reduces to a
 *     spectrum the calls above take (neurolynq_spectrum_survey_reduce), a frequency read in fewer
 *     than half the sweeps NaN.
 *   Pairing: a ShimmerNeuroLynqTrialPlan (neurolynq_trial_plan_new; neurolynq_trial_plan_set and
 *     neurolynq_trial_plan_add_id_in_use for another window, polling rate, trial limit or addresses
 *     already in use) deals nodes across Spans in order, each to the Span with the fewest nodes
 *     that has room, and numbers each with
 *     the lowest address free on its Span's channel, 1 to 99: the address is the node's slot.
 *     Addresses belong to the channel, so two Spans on one channel share them, and a trial limit of
 *     N admits N + 1, as the application does. neurolynq_trial_plan_pair takes the Spans' channels;
 *     neurolynq_trial_plan_plan gives each Span a channel from a spectrum first, and a Span left
 *     without one takes no nodes. neurolynq_trial_plan_value, neurolynq_trial_plan_span,
 *     neurolynq_trial_plan_node and neurolynq_trial_plan_node_text read the plan, the nodes in the
 *     order given.
 *
 * A serial port's probe (ABI 42): what is at the other end, before anything else speaks to it. A
 * ShimmerNeuroLynqPortProbe (neurolynq_port_probe_new, with the port's USB IDs) is fed and drained
 * as a protocol is:
 * neurolynq_port_probe_start once the port is open, neurolynq_port_probe_receive with every chunk
 * read, neurolynq_port_probe_tick at neurolynq_port_probe_next_deadline, and after each, every
 * write (neurolynq_port_probe_next_write).
 * neurolynq_port_probe_role is -1 until it has decided: SPAN, GQ or VERISENSE_NEUROLYNQ by READ VER
 * (hardware 7 and firmware identifier 11 a Span; firmware identifier 9 with hardware 56 or 57 a
 * ShimmerGQ, 61 to 68 a Verisense NeuroLynQ node), UNKNOWN for any other `$` reply,
 * VERISENSE_NATIVE for a Verisense answering its own protocol, VERISENSE_DFU for its bootloader
 * (1915:521F), sent nothing, and SILENT. The order is a matter of safety: `$` (0x24) is a write of
 * the operational configuration to a Verisense, so on Nordic's vendor ID (whatever native_first
 * says) and on a port with no IDs, READ STATUS (11 00 00) goes first and `$` READ VER only once
 * that has gone unanswered, for SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS at least whatever timeout_ms
 * says; a Verisense reply that has begun by then, after any whole `$` frame or stray byte, keeps
 * `$` from the port (VERISENSE_NATIVE), and a Nordic port whose product ID is 0 (not known), which
 * may be a bootloader, is never sent `$` (SILENT if READ STATUS goes unanswered). Behind an FTDI
 * bridge (0403:6010 a Span or a dock, 0403:6011 a base) READ VER goes first. A power-on reset and a
 * relayed RX_DATA are never the answer, and bytes that start no frame are passed over.
 * neurolynq_port_probe_version gives the READ VER reply's items, neurolynq_port_probe_step_count
 * and neurolynq_port_probe_step_text the steps taken, the evidence for the role.
 * neurolynq_usb_port_kind says what a port's IDs alone say about it.
 *
 * SD data files. A ShimmerLogAndStreamSdDataFile reads one file a LogAndStream device logged to its SD card
 * (000, 001, ... in a session's folder), as Consensys imports it: the header configures the
 * device, then every record decodes to the same channels as a streamed packet, with the SD
 * clocks in place of the Bluetooth-only channels. The host passes the file's bytes in order, in
 * chunks of any size (sd_data_file_receive), then calls sd_data_file_finish at the end, and after
 * each call drains the events (sd_data_file_next_event and its event_ accessors): INITIALISED
 * once the header is read, when the channels are known; a SAMPLE per record; DISCARDED for a
 * record the firmware never stamped, or bytes at the end that are not a whole record; and ERROR
 * for a file this library does not read: one from unsupported hardware or firmware, one whose
 * header is cut short, and one logged with SD sync (several nodes synchronised while logging),
 * which is not supported; Consensys PRO imports those. After an ERROR the reader takes nothing
 * more. A SAMPLE's event_packet is the record as the file holds it. One reader per file: each
 * file of a session carries its own header and clocks.
 *
 * SD sessions (ABI 19). A ShimmerLogAndStreamSdSession reads the files of one logging session (000, 001, ...:
 * the firmware opens a new one every hour of sampling) one after another as one recording, as
 * Consensys imports a session. sd_session_choose_files chooses the files from the names in the
 * session's folder, one per line (an LF between each two), in the order of their numbers (999
 * before 1000): a name with a dot is left out, and every other name must be a number, given once;
 * it returns how many it chose (each sd_session_file_name), or SHIMMER_ERROR_REFUSED with why in
 * sd_session_refusal, for any other name, a number given twice, or no data file. The host then
 * starts each file in turn (sd_session_start_file with its name, which what the events say about
 * the file names), passes its bytes in order, in chunks of any size (sd_session_receive), ends it
 * (sd_session_finish_file, or the next start), and ends the session (sd_session_finish); after
 * each call it drains the events as from an SD data file's reader. INITIALISED comes once, for the
 * first file; every later file's header must match it (the MAC address, the sampling rate, the
 * enabled sensors, the trial ID, and so the channels), or the file is refused, an ERROR naming it
 * and saying why, and the rest of it ignored; so is a file an SD data file's reader refuses. A
 * file holding only its header, or nothing, adds nothing. sd_session_finish gives an ERROR if no
 * file held a sample. Each file keeps its own clocks; the records counted and dropped are the
 * session's. Which folder to read, and what to do about a file refused, are the host's.
 *
 * The factory test report (ABI 19). factory_test_report_parse reads the report a Shimmer3 or
 * Shimmer3R printed for its factory test (a FACTORY_TEST_RESULT's event_text, whole or cut short;
 * NULL for a NULL string or one that is not UTF-8) into a ShimmerFactoryTestReport: nothing is
 * refused, and text that is no report reads as a report not started. Its results are records of
 * named fields, read as a Verisense payload's are (factory_test_report_field_count, _key, _number,
 * _text): an enum's value is text, its name in capitals, a flag is 1 or 0, and a value the report
 * did not print is not there. Record 0 is the report: started and complete; board (SHIMMER3R,
 * SHIMMER3 or VERISENSE, as what it printed shows); firmware, date, time_utc, temperature_low_c and
 * temperature_high_c; the model, model_name and model_sr_revision; the MCU's lines, mac_id,
 * device_id, revision_id, unique_id, last_reset_reason, lse_drive, stack_high_water and stack_size;
 * its I/O status, docked, bt_connected, button_pressed and usb_connected; the Overall Result line's
 * verdict (PASS or FAIL); then always failure_mask (as printed), failure_mask_meant (the mask the
 * firmware meant: a Shimmer3R adds 0x40 to it where its SD card fails its read and write, which
 * sets or carries into another test's bit, and that is taken out) and failed_by_print_order (1
 * where the report printed no numbers, as a Shimmer3's, and its bits were read by the order of its
 * tests); then the report's own values (charging_status, sd_manufacturer, sd_size_gb,
 * sd_manufacture_date; where the firmware prints the card's model and CID, sd_model_recognised,
 * sd_model, sd_cid_available, sd_mid, sd_oid, sd_pnm, sd_prv and sd_psn; bt_module_version, and
 * a Shimmer3's Bluetooth fault counts). Each record
 * after it is one test, in the order printed: number (S3R_TEST_00nn, where printed), test (MODEL,
 * LSE_CRYSTAL, VREF, VCORE, VBATT_PIN, BATTERY_VOLTAGE, MCU_TEMPERATURE, CHARGER, SD_CARD,
 * BLUETOOTH, ADS7028, LSM6DSV, BMP390, ADXL371, LIS3MDL, LIS2DW12, ADS1292R, LIS2MDL, LSM303,
 * MPU9X50, BMPX80, EEPROM, I2C4, GSR_SIGNAL, MICROPHONE, LED or LED_STATES; not there for a test the
 * reader does not know), verdict (PASS, FAIL, WARNING, NOT_APPLICABLE, INFO or MISSING), detail
 * (its lines, an LF between each two), then the values its lines give (as vref_mv or
 * temperature_c), and for a test the reader does not know each "name = number" it printed, as
 * printed_<name>. The failed tests are the meant mask's bits (factory_test_report_failed_count):
 * each its number, n for bit n - 1 (factory_test_report_failed_number), and the test it names, as a
 * test record's test names it, or NULL for none (factory_test_report_failed_test).
 *
 * Verisense (ABI 11). A Verisense speaks its own protocol over BLE, not LogAndStream: messages of a
 * header byte (the command in its high nibble, the property in its low), a payload length (two
 * bytes, LSB first) and the payload. Which reply answers which request, and when to give up
 * waiting, are the host's for now. A ShimmerVerisenseMessages (verisense_new) is one link's:
 *   verisense_request builds a request to write to the device as one write
 *     (verisense_request_bytes): SHIMMER_VERISENSE_REQUEST_, each as the Java driver's
 *     VerisenseProtocolByteCommunication writes it, or the firmware's protocol document gives it
 *     where the driver has none (READ_STATUS2, READ_PENDING_EVENTS and the BLE link's). WRITE_TIME
 *     takes time_ms, milliseconds since 1970 on the clock the device is to keep; the two
 *     configuration writes take the configuration's bytes; READ_BLE_LINK_PARAMETERS and
 *     WRITE_BLE_LINK_OPTIMISATION take the production configuration the device sent, whose firmware
 *     decides. A request the firmware would refuse is refused, SHIMMER_ERROR_REFUSED with why in
 *     verisense_refusal: a time before 1970; a production configuration outside 11 to 56 bytes, an
 *     operational one under 50; the BLE link's requests before firmware v1.04.023, or where the
 *     firmware is not known (no production configuration, or bytes that are not one).
 *   verisense_receive takes each notification as it arrived (or each chunk of a USB serial port),
 *     and verisense_next_received then drains what it completed, in order, until
 *     SHIMMER_VERISENSE_RECEIVED_NONE: each MESSAGE (verisense_received_header and
 *     verisense_received_payload), and the bytes DROPPED before one (verisense_received_dropped):
 *     bytes no message the device sends can start with, a length impossible for its header, a
 *     stream message whose CRC fails. A message may arrive across notifications, and several in
 *     one; one not finished is kept until verisense_reset, which the host calls as it writes each
 *     request, so that a reply no longer awaited cannot take the next reply's bytes.
 *   verisense_parse_payload reads a message's payload, SHIMMER_VERISENSE_PAYLOAD_: the status, the
 *     production configuration, the time, the pending events, and the debug reads (the RWC
 *     schedule, the record buffers, the event log, the flash lookup table, the payloads' CRC-error
 *     bank indexes, the BLE link's parameters). Every payload is read the same way, as records of
 *     named fields: record 0 holds the payload's own fields, and each record after it one of its
 *     entries (a record buffer, an event-log entry, a bank of the lookup table, a bank index). A
 *     field is a number (verisense_payload_field_number) or text (verisense_payload_field_text,
 *     NULL for a number), by its name (verisense_payload_field_key), the same in every release and
 *     binding; a field the payload does not hold (a status too short for it, say) is not there. A
 *     flag is 1 or 0; an enum's value is text, its name as the Java driver and the firmware write it
 *     (CHARGING, BATTERY_VOLTAGE). Each field is read where the payload holds it whole, as the
 *     firmware tells hosts to; a payload shorter than the firmware ever sends, or of a shape it
 *     never sends, is refused (SHIMMER_ERROR_REFUSED, verisense_refusal says why), with no records.
 *     The production configuration also gives what its board decides: the charger chip (where the
 *     configuration holds the hardware's internal version) and whether the battery is a fixed LiPo.
 *   verisense_crc_check says whether a data response's payload passes its CRC: the host answers it
 *     with WRITE_LOGGED_DATA_ACK, or WRITE_LOGGED_DATA_NACK when it fails.
 *
 * A Verisense's operational configuration (ABI 11). A ShimmerVerisenseConfig is the operational
 * configuration a device sent (READ_OPERATIONAL_CONFIG) under edit, on the board and firmware its
 * production configuration gives (verisense_config_new; NULL for a board that is not a Verisense's,
 * fewer than the 50 bytes the firmware takes, or bytes that are not one). It is padded to the
 * second-generation layout's 92 bytes, so that every field is there, and the host writes
 * verisense_config_bytes with WRITE_OPERATIONAL_CONFIG. Settings are numbers by name
 * ("accel1_rate", "bluetooth_enabled", ...), those the board and firmware have, each with a label
 * and its options where it is a choice, worded as the firmware's documentation words them; every
 * one can be set. verisense_config_set writes a setting into its field alone, a value past the
 * field's limits held to them. Sensors are turned on and off by name ("accel1", "gsr", ...): a
 * sensor turned on whose rate is off gets a rate, and a rate is turned off with the last sensor
 * sharing it. After any change Bluetooth and USB are kept as the firmware keeps them: never both
 * off, and Bluetooth on for firmware before v2.01.003 or of no known version. What else a change
 * made is in its notes (verisense_config_note_count, verisense_config_note). A change that is
 * refused (no such setting or sensor, a code the firmware reserves) returns SHIMMER_ERROR_REFUSED
 * and changes nothing; verisense_config_refusal says why.
 *
 * A Verisense's algorithm hub (ABI 29). On a Pulse+ from revision 9 the PPG front end is behind the
 * MAX32674C algorithm hub, and firmware before v2.02.000 measures the PPG only while the hub's
 * algorithm runs: verisense_config_ppg_needs_algorithm_hub says whether this board and firmware
 * need "algo_hub" on for the PPG, where the board offers "algo_hub" (0 where it does not).
 * Turning "algo_hub" on gives it the WHRM operating mode, report mode Basic and the AFE's
 * automatic exposure control where each is off, and off again with it.
 * verisense_config_issue_count finds, in the bytes as they are, what leaves the hub sending
 * nothing or the PPG empty or saturated: "ppg_without_algorithm_hub" (a PPG channel on without
 * "algo_hub" where it is needed), "algorithm_report_mode_off" ("algo_hub" on with report mode 0)
 * and "algorithm_afe_off" ("algo_hub" on with the control off); verisense_config_issue_key and
 * verisense_config_issue read each, its key and what it means. Nothing is changed: a host shows
 * them and the user decides. Firmware from v2.02.000 runs the hub's algorithm for every PPG start,
 * and needs none of this for the PPG.
 *   From firmware v2.02.000 the setting "ppg_fw_control" (GEN_CFG_3's bit 7) has the firmware run
 *     the PPG itself, the hub only a bridge, where "algo_hub" is off and one of green, IR and red
 *     is on: no algorithm runs, the PPG runs at "ppg_sample_rate"'s rate over
 *     "ppg_sample_average"'s samples (1.5625 to 200 Hz: a rate the AFE cannot keep up with steps
 *     "ppg_sample_rate" down a code at a time, as the firmware does, so 200 Hz at most), which is
 *     how a stream's blocks are timed and a logged payload's from its header, and the PPG needs
 *     no "algo_hub", so no "ppg_without_algorithm_hub" is found. "ppg_led_default_current", the two
 *     "ppg_led_max_current_" settings, "ppg_agc_target_percent", "ppg_led_pilot_current" and
 *     "ppg_proximity_detection_mode" then set how the firmware drives the LEDs. With "algo_hub" on
 *     the algorithm runs and the setting is ignored; earlier firmware ignores it, and has no such
 *     setting here.
 *   From firmware v2.02.000 the setting "ppg_both_pds" (GEN_CFG_3's bit 6) has the PPG block hold
 *     both photodiodes of each of green, IR and red that is on, whoever runs the PPG and at either
 *     rate: each channel is followed by its second photodiode's, PPG_Green_PD3, PPG_IR_PD1 and
 *     PPG_Red_PD1, which nothing regulates and which can read full scale. Earlier firmware ignores
 *     it, and has no such setting here.
 *
 * A Verisense's data (ABI 12). Its sensors' data blocks, decoded into samples as the Java driver
 * decodes them, each value calibrated with its sensor's default calibration. A block is a
 * ShimmerVerisenseBlock, which the stream or files it came from own, read with the verisense_block_
 * calls. First its fields, read as any record of named fields is (verisense_block_field_count,
 * _key, _number, _text): sensor_id; end_ticks and end_time_ms, its last sample's; sampling_rate,
 * the rate its samples are timed at; and continuous, 1 if it follows on from the sensor's block
 * before it by the sensor's gap window, 0 if not, and not there for the sensor's first. Then its
 * samples, in bulk: its channels once (verisense_block_channel_count, _name and _units, the Java
 * driver's, and _has_raw, 0 for a channel the driver computes), in the order the samples first
 * hold them; every sample's time in milliseconds (verisense_block_times); and every channel's
 * calibrated and raw values, channel by channel (verisense_block_calibrated, verisense_block_raw:
 * channel c's value of sample s at c * samples + s). A value is NaN where the sample does not hold
 * the channel (an LSM6DSV block holds its accel's samples, then its gyro's, then its mag's, each
 * timed on its own), and a raw value where the channel has none.
 *   A ShimmerVerisenseStream (verisense_stream_new) decodes a stream. Made from an operational
 *     configuration (a copy, with its board and firmware), it takes the payload of each STREAMING
 *     message in turn (verisense_stream_decode), carrying what one block passes to the next: the
 *     minutes the ticks have wrapped, counted from the stream's first block, so that its times are
 *     on the microcontroller's clock from then; the battery's charge; each sensor's last block.
 *     verisense_stream_block is the block decoded. A payload the core cannot decode (too short for
 *     a block, a sensor ID with no decoder, a sensor the configuration has off, a rate that is off,
 *     samples that are not whole) is refused, SHIMMER_ERROR_REFUSED with why in
 *     verisense_stream_refusal, and there is no block. A new stream starts afresh.
 *   A ShimmerVerisenseFiles (verisense_files_new) reads the binary files a Verisense logs, as
 *     ASM_PC's file parser reads them. verisense_files_read reads one file's bytes, alone, as file
 *     verisense_files_count - 1: into its payloads (verisense_files_payload_count), each a record of
 *     fields (verisense_files_payload_field_count, _key, _number, _text: its offset in the file, its
 *     header, its footer, its times, and restart, CONFIGURATION_CHANGED, RESET or
 *     MIDDAY_OR_MIDNIGHT, where the parser starts afresh; on a Pulse+ from revision 9 from firmware
 *     v2.02.000 its header's ppg_fw_control, 1 where the firmware ran the PPG itself, and then its
 *     LEDs' drive, ppg_led_green_ma, ppg_led_ir_ma and ppg_led_red_ma; and ppg_both_pds, 1 where
 *     its PPG blocks hold both photodiodes of each colour) with its blocks
 *     (verisense_files_block_count, verisense_files_block), timed on the real-world clock, whose
 *     fields add index (its place in the payload), uc_end_time_ms (from payload design v10), run
 *     (START, GAP or MIDDAY_OR_MIDNIGHT, where a new run of the sensor's samples starts) and
 *     split_at (the first of its samples after midday or midnight); and its problems
 *     (verisense_files_problem_count, then each a record of fields, its kind first: CUT_SHORT,
 *     ERASED, CRC, UNSUPPORTED_DESIGN, UNREADABLE, NOT_DECODED, LIGHT_RATE, CLOCK_NOT_RECOVERED,
 *     HUB_PPG_COLUMNS, the last a warning, with its text, that a Pulse+'s hub PPG before firmware
 *     v2.02.000 holds other measurements than two of its channels' names).
 *     A file is always read; what cannot be read is a problem. verisense_files_recover_rtc reads
 *     every file read so far again, together, as one device's files in order, with ASM_PC's RTC
 *     recovery: a boot's payloads stored before its clock was set take the real-world clock's
 *     offset of the boot's next payload with it set.
 * Every field is a number or text by its name, the same in every release and binding; one a block
 * or payload does not have is not there.
 *
 * A Verisense on one link (ABI 20). A ShimmerVerisenseSession (verisense_session_new) drives one
 * Verisense over its BLE link (or a USB serial port), fed and drained as a protocol is:
 * verisense_session_connect once the link is open, verisense_session_receive with every
 * notification, verisense_session_tick at verisense_session_next_deadline, verisense_session_link_lost
 * when the link goes; after each, every write (verisense_session_next_write, each one write, made
 * with response where verisense_session_write_with_response is 1: a stream's stop, and from ABI 53
 * the algorithm hub's firmware) and every event
 * (verisense_session_next_event and the event_ accessors). Its states are a protocol's:
 * DISCONNECTED, CONNECTING (the bootstrap), READY, STREAMING, TRANSFERRING (the logged data's
 * transfer) and FAILED, each a STATE_CHANGED. Its events are a protocol's where they are the same
 * thing (STATE_CHANGED, DISCARDED, and ERROR, its value the cause, SHIMMER_VERISENSE_CAUSE_*, after
 * which it is FAILED), and five of its own:
 *   VERISENSE_READY: the bootstrap read the production configuration, then the operational one.
 *     verisense_session_production_field_* then give the production configuration's fields, read
 *     as verisense_parse_payload reads one (none where it is erased), and
 *     verisense_session_operational its operational configuration (none where it is erased: the
 *     device records nothing until one is written). A unit never provisioned has both erased. An
 *     operational configuration neither valid nor erased on a unit provisioned, a read unanswered
 *     for 3 s, a reply of another property, or the link lost, fails the bootstrap (an ERROR whose
 *     cause a ShimmerVerisenseConnectRetry weighs). Before ABI 53 an erased one failed it too.
 *   VERISENSE_RESULT [request, complete] and its text: the end of verisense_session_start_streaming
 *     (from READY; its ACK makes it STREAMING, none within 3 s is not complete),
 *     verisense_session_stop_streaming (written with response, READY at once, its ACK not waited
 *     for; what streams after it is DISCARDED) or verisense_session_write_operational_config (from
 *     READY: the comms interlock and the Bluetooth-off guard applied to its bytes, with the version
 *     the device reported, which is read first where the bytes would turn Bluetooth off and none is
 *     known; the text names what they changed). The request is SHIMMER_VERISENSE_SESSION_*.
 *   VERISENSE_STREAM and its bytes: a stream payload, as the device sent it, to decode with a
 *     ShimmerVerisenseStream.
 *   VERISENSE_SYNC_DATA [index] and its bytes: verisense_session_sync (from READY) transfers the
 *     logged data, each data response that passes its CRC handed over whole (as ASM_PC writes it to
 *     its file) and acknowledged, one that fails refused (a NACK), a repeat of the last index (its
 *     ACK lost) acknowledged again but not handed over twice; nothing for 5 s asks again.
 *   VERISENSE_SYNC_RESULT [complete, payloads] and its text: the transfer's end, the device's ACK
 *     of DATA; five refusals in a row, or the link lost, end it not complete.
 * A call out of place (verisense_session_sync while streaming, say) fails the session, as a
 * protocol's does. A ShimmerVerisenseConnectRetry (verisense_connect_retry_new) says whether a host
 * tries a connection again across its sessions: verisense_connect_retry_begin starts a round,
 * verisense_connect_retry_failed with each failed attempt's ERROR cause (-1 for any other failure)
 * says AGAIN (verisense_connect_retry_again and _reason say which retry and why), GIVE_UP or
 * CANCELLED, which it is once verisense_connect_retry_cancel says the host disconnected while an
 * attempt ran. A timeout, a lost link and an unexpected reply are retried, the retries given.
 *
 * A Verisense's firmware update (ABI 20). Nordic's Secure DFU, as the Verisense bootloader answers
 * it over USB (SLIP-framed, bootloader v3) and over BLE (its control point and packet
 * characteristics, both bootloaders; bindings/HOST.md names them). The way in: over USB,
 * SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE on the application's port; a v3 unit ACKs and reboots
 * into its bootloader's port, and one on bootloader v2 NACKs (verisense_usb_dfu_refused of the
 * reply's header is 1) and is updated over BLE. Over BLE, WRITE_DFU_MODE turns the application's
 * DFU service on, and the buttonless entry (verisense_dfu_new_buttonless) asks it to reboot into
 * the bootloader, which advertises as Verisense-DFU-XXXX (v3) or Verisense-BL-XXXX (v2). A
 * ShimmerVerisenseDfu (verisense_dfu_new) is one attempt at sending a package's init packet and
 * image, over the bootloader's port or its BLE service; it, or the buttonless entry, is fed what
 * the link reports (verisense_dfu_start once it is open, verisense_dfu_received with each
 * notification or the port's bytes, verisense_dfu_written with each write's report,
 * verisense_dfu_link_lost, verisense_dfu_cancel, verisense_dfu_tick at verisense_dfu_next_deadline),
 * and after each call drained of its steps (verisense_dfu_next_step and the step_ accessors):
 *   WRITE [id, channel] and its bytes: make the write (SHIMMER_VERISENSE_DFU_CHANNEL_*: the port;
 *     the control point or the buttonless characteristic, with response; the packet characteristic,
 *     without), then verisense_dfu_written with the id. One at a time.
 *   PROGRESS [object, sent, total]; STATUS and its text, for the person watching; LOG and its text,
 *     protocol detail (an object sent again, a frame ignored).
 *   FINISHED [complete, cancelled, transient, result or -1, extended error or -1, firmware bytes
 *     executed] and its message: the end. Transient is 1 where another attempt is worth making (the
 *     link lost or stalled, a write failed twice), 0 for the bootloader's refusal or a package it
 *     cannot take.
 * Only an application-only package is sent: one whose init packet carries a SoftDevice or a
 * bootloader finishes at its start, nothing sent, as the firmware's rule against bricking units
 * says. An attempt asks the bootloader what it holds first: the init packet is sent only if it is
 * not there, and the image resumes at the object it had reached (a Verisense's keeps that only until
 * the link ends, so the image starts again after a lost link); each object is checked by its CRC
 * before it is executed, and sent again if that fails. A ShimmerVerisenseDfuAttempts
 * (verisense_dfu_attempts_new) says whether to make another attempt after one finishes
 * (verisense_dfu_attempts_failed with FINISHED's first three values): only after one worth another,
 * SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS later, saying verisense_dfu_attempts_status, up to its total.
 *
 * A Verisense's calibration blob (ABI 20). Each inertial sensor's calibration at each of its
 * ranges, as the device holds it and gives it to a host (from firmware v2.00.004:
 * verisense_calibration_firmware_has_blob). A ShimmerVerisenseCalibration
 * (verisense_calibration_new) holds one blob: read from the device's bytes
 * (verisense_calibration_parse; refused, with why in verisense_calibration_refusal, where its
 * lengths do not add up), or the one the firmware seeds for a board and firmware
 * (verisense_calibration_seed). verisense_calibration_bytes gives its bytes, the same bytes it was
 * read from; verisense_calibration_values its header; verisense_calibration_block_count and the
 * block_ calls each block (its calibration sensor, SHIMMER_VERISENSE_CALIBRATION_*, its range,
 * quality and time, and its data); verisense_calibration_imu a sensor's calibration at a range.
 * verisense_calibration_crc is a blob's CRC, which each payload the device logs carries, and
 * verisense_calibration_sensor_count and _sensor the calibration sensors a board's blob holds.
 * verisense_stream_set_calibration and verisense_files_set_calibration then calibrate a stream's or
 * files' inertial sensors' samples with it: each with the blob's block at the range it is at, and
 * with its default where the blob has none.
 *
 * The Verisense factory test report (ABI 20). verisense_factory_test_report_parse reads the report
 * a Verisense printed for its factory test (whole or cut short; NULL for a NULL string or one that
 * is not UTF-8) into a ShimmerFactoryTestReport, read and freed with the factory_test_report_ calls
 * as a Shimmer's is. Record 0 is the report: started and complete; board (VERISENSE);
 * firmware_major, firmware_minor and firmware_internal, and numbering (CURRENT, or LEGACY before
 * v2.00.012); temperature_low_c and temperature_high_c; the MCU's lines, mac_id, device_id, part,
 * variant, last_reset, last_reset_reasons and boot_count; the model's, model_name, hardware_major,
 * hardware_minor, hardware_internal, manufacturing_order_number, mac_id_short, advertising_prefix,
 * passkey_id and passkey_kind (the passkey itself is kept nowhere); the Overall Result line's
 * verdict; then always failure_mask; then unread and split, the lines no rule read and the lines
 * the firmware ran together, where there are any. Each record after it is one test, in the order
 * printed: number (WS_TEST_00nn), test (VCORE, MCU_TEMPERATURE, LF_CRYSTAL, USB_POWER_GOOD, EEPROM,
 * SHIMMER_MODEL, BATTERY_VOLTAGE, BATTERY_CHARGER, LIGHT_SENSOR, THERMAL_SENSOR, ALGORITHM_HUB,
 * PULSE_OXIMETER, ACCELEROMETER, IMU, MAGNETOMETER, LONG_TERM_FLASH, SHORT_TERM_FLASH_1,
 * SHORT_TERM_FLASH_2, STATUS_LED, BATTERY_LED, NAND_HEALTH or BOOTLOADER, known by its words; not
 * there for one the reader does not know), verdict, detail and its values. The failed tests are the
 * mask's bits, each named by the test the report printed with its number, or by the report's
 * numbering where it printed none.
 *
 * A Verisense session's operations (ABI 23). From READY, beside streaming and the transfer, a host
 * asks a session for one operation at a time; each ends with one VERISENSE_OPERATION_RESULT
 * [operation, complete, command] and its text, the operation a SHIMMER_VERISENSE_OPERATION_* (and
 * for a debug command its SHIMMER_VERISENSE_DEBUG_*, -1 for the others), the state left as it was.
 * Its other events come before the result, after the session's own events of the same call:
 *   verisense_session_read_calibration reads the calibration blob (READ of CMD_AR_CFG_CALIB,
 *     firmware v2.00.004 on; earlier firmware NACKs it), the whole blob waited for 8 s however
 *     many notifications carry it: a VERISENSE_CALIBRATION [blocks] (-1 where the bytes do not
 *     read as a blob, the result saying why) and its bytes (verisense_session_event_bytes), to read
 *     with verisense_calibration_parse.
 *   verisense_session_write_calibration writes one in chunks of 128 bytes, each once the device has
 *     ACKed the one before, each waited for 3 s; a NACK or a chunk unanswered ends it, the device
 *     then holding a part-written blob until it is written again or restarts. Refused unsent, the
 *     result saying why: unless the device reports v2.00.006 or later, the first firmware that
 *     supports it; a blob that does not read as one, one
 *     in a format other than version 2, and one over the firmware's 1280 bytes.
 *   verisense_session_max86xxx_led_test lights the MAX86xxx PPG's LEDs (start non-zero) or turns
 *     them off, complete on the device's ACK. Otherwise a VERISENSE_PPG_LED_TEST_FAILED [failure,
 *     support] comes first: the failure a SHIMMER_VERISENSE_PPG_LED_TEST_*, support whether the
 *     board has a MAX86xxx (1, 0, -1 not known). The firmware NACKs the test alike when the
 *     MAX86xxx does not answer, on a board without one and when it does not know the test, so the
 *     board decides: PPG_COMMS on a board with one (a PPG bus fault; its LEDs are not known to be
 *     dead), NOT_SUPPORTED on one without, UNKNOWN on a board not known and for the link lost,
 *     NO_RESPONSE after 3 s. Show an operator the failure, not "LEDs dead".
 *   verisense_session_debug_command sends a debug command (FW_DEBUG), its code the firmware's
 *     debug mode, SHIMMER_VERISENSE_DEBUG_*, waited for 3 s: complete on its ACK, or for the two
 *     the device answers, on its reply, a VERISENSE_DEBUG_REPLY [command] and the reply's bytes
 *     first. The payload CRC check's reply is followed by a VERISENSE_PAYLOAD_CRC_ERRORS whose
 *     values are the bank indexes that fail (at most SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST, the
 *     firmware's limit, so a full list may leave some out). The test lookup table erases the
 *     logged data, and only firmware built with it runs it. The system reset is complete on its
 *     ACK: the device resets when the link next closes. The flash erases are refused by the
 *     firmware, there for completeness. A NACK ends one, saying why the firmware refuses it.
 *   verisense_session_run_factory_test_report runs the factory test report (test mode 0xFE) with
 *     the board's hardware version, the device's own as its production configuration reports it
 *     (the firmware takes the board from the request), and the suite (0 everything, 1 the LEDs, 2
 *     the chips, 3 the LED states; another is not sent, the result saying why). After its ACK,
 *     waited for 3 s, every byte the link carries is the report's text until the end of its
 *     TEST END line: VERISENSE_FACTORY_TEST_REPORT_TEXT and its text as it comes (each byte a
 *     character, the firmware's degree sign 0xB0 included, control bytes but TAB, CR and LF
 *     left out), then VERISENSE_FACTORY_TEST_REPORT [outcome] (a SHIMMER_FACTORY_TEST_* outcome)
 *     and the report as far as it came, to read with verisense_factory_test_report_parse, then the
 *     result. It is given up once the link has been quiet for quiet_ms
 *     (SHIMMER_VERISENSE_REPORT_QUIET_MS unless the host has another; at least
 *     SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS), counted from the last bytes received, never from the
 *     start, so a long report that keeps printing runs to its end: the device is then told to stop
 *     (test mode 0x00), and what it still sends is swallowed before the result, INCOMPLETE. That
 *     can take half a minute, as the device ends the group of tests it is in first, over BLE with
 *     nothing more said: a read of its clock is written with the stop, and its reply says that the
 *     device is free (ABI 53; 3 s of quiet did before). A device silent for 60 s is not waited for
 *     any longer. A NACK ends it REFUSED (the firmware runs no test while
 *     a sensor records or streams); a start never ACKed is stopped all the same, UNANSWERED; the
 *     link lost ends it LINK_LOST with what came, and no stop.
 * Another call while one runs, or one out of READY, fails the session, as any call out of place
 * does.
 *
 * A Verisense session's operations for production and service (ABI 53). Operations as those of ABI
 * 23 are, for a bench or a service tool:
 *   verisense_session_stop_factory_test_report stops the report under way: the device told to stop,
 *     then, once it is free again (which can take it half a minute, as above), the report as far as
 *     it came (INCOMPLETE) and the result, not complete. It does nothing where no report is under
 *     way, as one can end of itself just before a host stops it.
 *   verisense_session_write_production_config writes the production configuration, 11 to 56 bytes,
 *     its ACK waited for 3 s; the device then resets when the link next closes, and reports its own
 *     firmware version whatever is written. verisense_build_production_config builds one from its
 *     fields. A configuration the device sent gives a passkey that is set as six zero bytes, so one
 *     read and written back would leave a unit that nobody can pair with: it is not sent, the
 *     result saying why, until it holds six digits, or 0xFF for none.
 *   verisense_session_run_hardware_test runs one of the firmware's single hardware tests, a
 *     SHIMMER_VERISENSE_HARDWARE_TEST_*, for the board whose hardware version is given, the
 *     device's own: complete if it passed, answered once the test is over and waited for 30 s. A
 *     NACK is a failure or a refusal, which the firmware answers alike while a sensor records or
 *     streams. LONG_TERM_FLASH, and so ALL, erases a block of the logged data. A test of a part the
 *     board does not have can restart the device, and firmware v2.01.006 can stop answering at any
 *     of them for 5 minutes (docs/VERISENSE.md). The factory test report tests more, and says what
 *     it found.
 *   verisense_session_enter_dfu_mode asks the device to take a firmware update, over the
 *     SHIMMER_VERISENSE_LINK_* the session runs on: complete on its ACK. Over BLE its DFU service
 *     is there from the next connection; over USB it restarts in its bootloader about 300 ms later,
 *     as another USB device, and this link goes. The update is then a verisense_dfu's.
 *   verisense_session_run_throughput_test has the device send dummy data for duration_ms, and
 *     counts it: a VERISENSE_THROUGHPUT [bytes, chunks, elapsed ms, bytes a second], the chunks as
 *     the link gave them and the time from the first to the last, once the link has been quiet for
 *     a second after the time asked for.
 *   verisense_session_upload_hub_firmware gives a Pulse+'s algorithm hub a new application, a
 *     .msbl file: a VERISENSE_HUB_FIRMWARE_PROGRESS [page, pages] as it takes each page, a
 *     VERISENSE_HUB_FIRMWARE_VERSION and its text once it runs. A page refused, or not answered in
 *     30 s, is sent again, up to 5 times. The hub's application is erased at the start, so an
 *     upload that does not finish leaves it with none, and the unit without PPG and heart rate,
 *     until one does. Not sent, the result saying why: a file that is not the hub's, a board known
 *     to have no hub, and over USB unless the device reports firmware v2.02.001 or later, as
 *     earlier firmware loses part of it. Its writes are made with response, in order.
 * The debug commands of ABI 53 erase: the operational configuration (the device then records
 * nothing until one is written), the production configuration (its ID, its board's version, its
 * Bluetooth name and its passkey, until one is written), all the logged data, for good (ACKed once
 * it is done, waited for 60 s), and the pending events.
 *
 * A Verisense session's queries (ABI 51). From READY, verisense_session_query asks the device for
 * what it answers at once, a SHIMMER_VERISENSE_QUERY_*, its reply waited for 3 s. Each ends with
 * one VERISENSE_QUERY_RESULT [query, complete, answered] and its text (what was read, or why not),
 * the state left as it was. Answered is 1 where the device gave a payload: verisense_session_event_bytes
 * gives it, to read with verisense_parse_payload as the kind named here:
 *   STATUS (PAYLOAD_STATUS) the battery as the device measured it once this connection, the same on
 *     every later read, its storage and its state; STATUS2 the same, the battery measured afresh.
 *     A host that shows the battery while connected asks for STATUS2.
 *   TIME (PAYLOAD_TIME) the device's clock. SET_TIME sets it to time_ms, milliseconds since 1970 on
 *     the clock the host means the device to keep (its files are named and stamped by it): ACKed,
 *     with no payload, and not sent before 1970.
 *   BLE_LINK_PARAMETERS (PAYLOAD_BLE_LINK_PARAMETERS) the BLE link's ATT MTU, data length,
 *     connection interval and PHYs. BLE_LINK_OPTIMISATION asks the device to speed the link up, and
 *     is answered with the parameters as they still are and what was asked for: read them again
 *     for what the link then has. Neither is sent before firmware v1.04.023, or with no firmware
 *     known; over USB the device refuses them.
 *   From ABI 53, PENDING_EVENTS (PAYLOAD_PENDING_EVENTS) which properties the device has news of,
 *     and its debug reads: EVENT_LOG (PAYLOAD_EVENT_LOG) the event log, which reading empties on
 *     the device; RECORD_BUFFER_DETAILS (PAYLOAD_RECORD_BUFFER_DETAILS); RWC_SCHEDULE
 *     (PAYLOAD_RWC_SCHEDULE) the clock and the wake-ups scheduled on it; and FLASH_LOOKUP_TABLE
 *     (PAYLOAD_FLASH_LOOKUP_TABLE) the flash's banks and what each holds, up to 50 KB, waited for
 *     30 s. And the two configurations read again, as after an erase or a write:
 *     PRODUCTION_CONFIG (PAYLOAD_PRODUCTION_CONFIG) and OPERATIONAL_CONFIG (its payload the
 *     configuration's bytes), which verisense_session_production_field_* and
 *     verisense_session_operational then give. One that is erased is complete, its text saying so.
 * One not sent, refused (a NACK) or unanswered is not complete, its text saying which; the session
 * goes on. Like an operation, a query out of READY or while another call runs fails it.
 *
 * The button mode in two parts (ABI 23). Configuration byte 232's button_mode (bits 0-2) holds two
 * settings a host can show apart: whether every press and release is recorded, and what a press
 * does to logging (SHIMMER_BUTTON_LOGGING_*: as before, where Start Logging On Button Press
 * decides; none; a single press; a double press). button_mode_records_presses and
 * button_mode_logging split a value of the byte, read as the firmware reads it (corrected first);
 * join_button_mode joins the two into the mode to set (SHIMMER_BUTTON_MODE_*), refused where the
 * firmware has no mode for them together: presses are recorded only with no press or a double
 * press (can_record_presses_with). with_press_recording turns recording on in a value of the byte,
 * a single press moving to a double press, and as before to what Start Logging On Button Press
 * (byte 217 bit 5) made of it. button_logging_option_count, _value and _label list the choices of
 * what a press does, as a setting offers them.
 *
 * A Verisense host's utilities (ABI 23). What a host does around a Verisense, named by the library
 * so that every host does it the same. Finding a unit by its advertised name,
 * <prefix>-<passkey ID>-<ID>: verisense_advertised_name_part splits it, the prefix keeping its
 * dashes; verisense_build_advertised_name builds it; verisense_mac_id_from_name gives the MAC ID at
 * its end. Pairing: verisense_pairing_pin, the PIN a unit with no passkey set pairs with, from its
 * ID; verisense_default_passkey, the fixed passkey of passkey ID 01. Naming what it syncs, which
 * stays the host's to write: verisense_binary_file_name, verisense_calibration_file_name and
 * verisense_parsed_csv_file_name by the time the host passes (ms since 1970, written as UTC: pass
 * the device's clock to name them by local time); verisense_sensor_folder, the trial, participant
 * and sensor folders, each refused where it is empty or holds a path separator, with the
 * SHIMMER_VERISENSE_*_FOLDER folders under the sensor's; verisense_duplicate_file_name and
 * verisense_next_available_file_name, a duplicate's " (n)"; and verisense_device_file_tag, the tag
 * a host puts in a device's file names. verisense_charger_status_text says what a charger status
 * means on a board's charger, and verisense_firmware_version_text writes a firmware version. Each
 * that gives text of its own keeps it on a messages handle (verisense_new), NULL where there is
 * none, and where the library refused, verisense_refusal says why (empty after every other).
 *
 * The recorded sensor (ABI 25). A Shimmer3 or Shimmer3R, a dock, a base or a Verisense that
 * answers from the conformance traces, for trying a host with no hardware: every binding's
 * recorded sensor is one, and only keeps time and moves bytes. A ShimmerRecordedSensor
 * (recorded_new) is one device, which lasts across the links a host opens to it: recorded_add_trace
 * for each trace, the first taking precedence where two record a write (a trace with no first line
 * is a protocol trace's writes and receives); recorded_answers says what it answers. Then for each
 * link: recorded_open, recorded_write with each write the host makes, and recorded_close or
 * recorded_drop. After each call, every action (recorded_next_action and the recorded_action_
 * accessors), which the host carries out in order:
 *   SEND: send recorded_action_bytes to the host's side after recorded_action_after_ms, then call
 *     recorded_sent with recorded_action_id and carry out the actions it gives (it gives some
 *     from ABI 43, and gave none before). That is how a STOP
 *     knows where the stream it ends got to, and how a write made while replies to earlier writes
 *     were still on their way is answered: once they have all been sent, each reply at its recorded
 *     time from then, as a device answers in the order it is written to. A START's stream is no
 *     reply to wait for, only its first SEND: a command made while streaming is answered among the
 *     packets.
 *   CANCEL: cancel every SEND not yet sent.
 *   LOST: the link has ended: tell the host's side, with recorded_action_text.
 *   DROP_AFTER: after recorded_action_after_ms, recorded_drop with recorded_action_text.
 *   UPDATE_OPENED, UPDATE_WRITTEN, UPDATE_STATUS (recorded_action_status): the module update
 *     channel opened, its oldest pending write written, a status it sent; each after its delay.
 * Each write is answered as the first trace that recorded it answered it, in turn, the last again
 * after that, and failing that as the first recorded write of its kind (its opcode; a dock frame's
 * command, length, component and property; a Verisense request's header, and a debug command's
 * mode); one with no record goes unanswered. A stream is cut to whole packets or messages, and a
 * STOP ends it after the packet in flight. A LogAndStream device keeps, across links, what a replay
 * cannot give: the link's checksum mode (a new link has none), every reply framed for it; its four
 * memories by address (the configuration, the calibration dump, the expansion board's memory and
 * ID page), each what the recordings read with the host's writes over it, a read answered from it
 * at any address; its clock, which runs from when it was set or first read; the red LED in its
 * status; and its Bluetooth module's version after an update (recorded_set_version_after_update).
 * The inquiry and the stream stay as recorded. A write the device's state takes and no recording
 * makes is acknowledged. Its test hooks: recorded_hold holds the answers to the writes that start
 * with a prefix until recorded_release (recorded_held counts them), answering those of the link
 * still open; recorded_fail_next answers the next such write with a given reply; recorded_push
 * sends bytes unasked; recorded_drop drops the link. On LogAndStream a fail_next reply and a push
 * are frames, given without the checksum, which the device adds as the link's mode has it. Its
 * module update channel, a healthy IF820's: recorded_update_open, _reconnect, _write, _close;
 * recorded_set_option makes it stall, slow, restart late or refuse VERIFY.
 *
 * Memory. A handle owns everything it returns. A returned pointer stays valid until the next
 * call that replaces it (next_write for a write; next_event for an event's text, values and
 * packet; configuration for the configuration; calibration_dump, inquiry_response,
 * inquiry_channel_ids and status_bytes for theirs; for a configuration handle, the next edit for its
 * bytes, the next config_get_text for text, config_set_sensor_enabled for its notes,
 * config_problem_count for its problems, the next change for its message; for a Verisense's
 * messages, the next verisense_request for a request, the next verisense_next_received for what was
 * received, the next verisense_parse_payload for a payload's fields, and either for the refusal; for
 * an operational configuration, the next change for its bytes, notes and refusal; for a stream, the
 * next verisense_stream_decode for its block and refusal; for files, the next verisense_files_read
 * or verisense_files_recover_rtc for all they hold, their blocks among it; for a dock, as for a
 * protocol, with its own queries and name calls as each says; for a base, as for a protocol; for an
 * SD session, as for an SD data file, and the next sd_session_choose_files for its files and
 * refusal; for a factory test report or a file's records, everything it holds, which never changes;
 * for sd_companion_path and sd_data_path_for_companion, the next call of each; for a Verisense
 * session, as for a protocol, its production fields and operational configuration until the next
 * input call; from ABI 23, a messages handle's utilities' text until its next utility call; for a
 * recorded sensor, the next recorded_next_action for an action's bytes and text; for a
 * DFU, as for the module update; for a connection's retries or the DFU attempts,
 * the next failed call; for a calibration, the next parse or seed for its bytes and refusal, the
 * next of the value calls for their values) or until the handle is freed; a configuration handle's setting and sensor names, labels and option labels last
 * as long as the handle. Copy what you keep.
 *
 * Lengths, counts and indices are uint32_t, the same width on every platform.
 *
 * Threads. A handle is not thread-safe: call it from one thread at a time. Separate handles are
 * independent.
 *
 * Errors. Input calls and shimmer_host_core_logandstream_state return SHIMMER_OK (0) or a negative code. A
 * protocol failure (a timeout, an unsupported device) is not an error code: it is an ERROR event
 * and the FAILED state; a file this library does not read is an ERROR event too.
 * SHIMMER_ERROR_INTERNAL means a bug in the core; that handle refuses all further calls (queries
 * return their "none" value). No panic or exception crosses this interface.
 */

#ifndef SHIMMER_HOST_CORE_H
#define SHIMMER_HOST_CORE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SHIMMER_HOST_CORE_ABI_VERSION 53

#define SHIMMER_OK 0
#define SHIMMER_ERROR_ARGUMENT (-1) /* a null handle or pointer */
#define SHIMMER_ERROR_INTERNAL (-2) /* a bug in the core; the handle can no longer be used */
#define SHIMMER_ERROR_REFUSED (-3)  /* ABI 7: a configuration change refused; config_message says why.
                                     ABI 11: also a Verisense request, payload or operational
                                     configuration change; verisense_refusal or
                                     verisense_config_refusal says why. ABI 12: also a
                                     Verisense's streamed data payload;
                                     verisense_stream_refusal says why. ABI 20: also a
                                     Verisense calibration blob;
                                     verisense_calibration_refusal says why */

/* States, as returned by shimmer_host_core_logandstream_state and shimmer_host_core_logandstream_event_state. */
#define SHIMMER_STATE_DISCONNECTED 0
#define SHIMMER_STATE_CONNECTING 1 /* the handshake is in progress */
#define SHIMMER_STATE_READY 2      /* configured, not streaming */
#define SHIMMER_STATE_STARTING 3
#define SHIMMER_STATE_STREAMING 4
#define SHIMMER_STATE_STOPPING 5
#define SHIMMER_STATE_FAILED 6
#define SHIMMER_STATE_TESTING 7 /* the data-rate test is running */
#define SHIMMER_STATE_CONFIGURING 8 /* a configuration is being written and read back; from ABI
                                       27, also an inquiry or calibration dump read again */
#define SHIMMER_STATE_FACTORY_TESTING 9 /* ABI 9: the factory test is running */
#define SHIMMER_STATE_TRANSFERRING 10   /* ABI 14: an SD file is downloading */

/* The device's names (ABI 15): names, name_limit, name_problem, name_preview, stock_name. */
#define SHIMMER_LOGANDSTREAM_NAME_BT_CLASSIC 0
#define SHIMMER_LOGANDSTREAM_NAME_BLE 1
#define SHIMMER_LOGANDSTREAM_NAME_USB_PRODUCT 2
#define SHIMMER_LOGANDSTREAM_NAME_USB_MANUFACTURER 3
/* ABI 47. The platform that wrote a name record (names_platform, dock_names_platform): the
   record's flags, recorded by the firmware that wrote the names and never enforced. */
#define SHIMMER_LOGANDSTREAM_NAME_PLATFORM_UNKNOWN 0
#define SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3 1
#define SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R 2
#define SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER4_SDK 3

/* Events, as returned by shimmer_host_core_logandstream_next_event. */
#define SHIMMER_EVENT_NONE 0
#define SHIMMER_EVENT_STATE_CHANGED 1 /* event_state: the new state */
#define SHIMMER_EVENT_INITIALISED 2   /* event_text: a summary; the channels are known */
#define SHIMMER_EVENT_LOGANDSTREAM_SAMPLE 3        /* event_values, event_packet */
#define SHIMMER_EVENT_ERROR 4         /* event_text: why the protocol failed */
#define SHIMMER_EVENT_DISCARDED 5     /* event_text: what was dropped or ignored, for information */
#define SHIMMER_EVENT_LINK_LOST 6     /* event_text: the reason given to link_lost */
#define SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_PROGRESS 7 /* event_values: the data-rate test so far (see above) */
#define SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_RESULT 8   /* event_values, event_text: how the test ended */
#define SHIMMER_EVENT_LOGANDSTREAM_CONFIGURATION_RESULT 9 /* event_values, event_text: how a write ended (above) */
#define SHIMMER_EVENT_BATTERY 10 /* event_values, event_text: the battery (above) */
#define SHIMMER_EVENT_LOGANDSTREAM_STATUS 11  /* event_values (eleven from ABI 22), event_text: the device's status (above) */
#define SHIMMER_EVENT_REAL_TIME_CLOCK 12 /* event_values: the device's clock (ABI 7, above) */
#define SHIMMER_EVENT_LOGANDSTREAM_LOGGING_RESULT 13  /* event_values, event_text: how a logging call ended (ABI 8) */
#define SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_RESULT 14 /* event_values, event_text: a factory test's end and report (ABI 9) */
#define SHIMMER_EVENT_LOGANDSTREAM_COMMAND_RESULT 15  /* event_values, event_text: how a command ended (ABI 10) */
#define SHIMMER_EVENT_LOGANDSTREAM_SD_RESULT 16 /* event_values, event_text, sd_entry_*: how an SD call ended (ABI 14) */
#define SHIMMER_EVENT_LOGANDSTREAM_SD_DATA 17   /* event_values (the offset), event_packet: a download's bytes (ABI 14) */
#define SHIMMER_EVENT_LOGANDSTREAM_NAMES_RESULT 18 /* event_values, event_text: how a names read or write ended (ABI 15) */
#define SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_REPORT_TEXT 42 /* event_text: the factory test report's next part (ABI 27) */

/* An SD_RESULT's command, its second value (ABI 14). */
#define SHIMMER_LOGANDSTREAM_SD_COMMAND_FREE_SPACE 0xC8
#define SHIMMER_LOGANDSTREAM_SD_COMMAND_LIST_DIRECTORY 0xCC
#define SHIMMER_LOGANDSTREAM_SD_COMMAND_FILE_INFO 0xC2
#define SHIMMER_LOGANDSTREAM_SD_COMMAND_DELETE 0xCA
#define SHIMMER_LOGANDSTREAM_SD_COMMAND_DOWNLOAD 0xC4

/* A factory test's outcome, FACTORY_TEST_RESULT's second value (ABI 9). */
#define SHIMMER_FACTORY_TEST_COMPLETE 0   /* the TEST END line came */
#define SHIMMER_FACTORY_TEST_REFUSED 1    /* a NACK: the device is sensing */
#define SHIMMER_FACTORY_TEST_UNANSWERED 2 /* no ACK within 2 s */
#define SHIMMER_FACTORY_TEST_INCOMPLETE 3 /* not finished in time, or the protocol failed */
#define SHIMMER_FACTORY_TEST_LINK_LOST 4
/* Its verdict, the fourth value. */
#define SHIMMER_FACTORY_TEST_VERDICT_NONE 0
#define SHIMMER_FACTORY_TEST_VERDICT_PASS 1
#define SHIMMER_FACTORY_TEST_VERDICT_FAIL 2

/* Where a calibration was read, calibration_values' 32nd value (ABI 13). */
#define SHIMMER_LOGANDSTREAM_CALIBRATION_FROM_NONE 0          /* not read: the defaults */
#define SHIMMER_LOGANDSTREAM_CALIBRATION_FROM_SD_HEADER 1     /* an SD data file's header */
#define SHIMMER_LOGANDSTREAM_CALIBRATION_FROM_CONFIGURATION 3 /* the configuration's calibration blocks */
#define SHIMMER_LOGANDSTREAM_CALIBRATION_FROM_DUMP 4          /* the calibration dump */

/* Channel formats, as returned by shimmer_host_core_logandstream_channel_format. */
#define SHIMMER_LOGANDSTREAM_FORMAT_CALIBRATED 0
#define SHIMMER_LOGANDSTREAM_FORMAT_RAW 1 /* as the device sent it */

/* What shimmer_host_core_logandstream_device returns (ABI 6). */
#define SHIMMER_DEVICE_HARDWARE_VERSION 1     /* 3 Shimmer3, 10 Shimmer3R */
#define SHIMMER_DEVICE_FIRMWARE_IDENTIFIER 2  /* 3 LogAndStream */
#define SHIMMER_DEVICE_FIRMWARE_MAJOR 3
#define SHIMMER_DEVICE_FIRMWARE_MINOR 4
#define SHIMMER_DEVICE_FIRMWARE_INTERNAL 5
#define SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID 6       /* e.g. 48 for SR48-8-1 */
#define SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION 7 /* 8 */
#define SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL 8  /* 1 */

/* A Verisense's requests, for shimmer_host_core_verisense_request (ABI 11). */
#define SHIMMER_VERISENSE_REQUEST_READ_STATUS 1
#define SHIMMER_VERISENSE_REQUEST_READ_STATUS2 2 /* the battery measured afresh */
#define SHIMMER_VERISENSE_REQUEST_READ_PENDING_EVENTS 3
#define SHIMMER_VERISENSE_REQUEST_START_STREAMING 4
#define SHIMMER_VERISENSE_REQUEST_STOP_STREAMING 5
#define SHIMMER_VERISENSE_REQUEST_WRITE_TIME 6 /* time_ms */
#define SHIMMER_VERISENSE_REQUEST_READ_TIME 7
#define SHIMMER_VERISENSE_REQUEST_READ_LOGGED_DATA 8
#define SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_ACK 9
#define SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_NACK 10
#define SHIMMER_VERISENSE_REQUEST_WRITE_PRODUCTION_CONFIG 11 /* data: 11 to 56 bytes */
#define SHIMMER_VERISENSE_REQUEST_READ_PRODUCTION_CONFIG 12
#define SHIMMER_VERISENSE_REQUEST_READ_OPERATIONAL_CONFIG 13
#define SHIMMER_VERISENSE_REQUEST_WRITE_OPERATIONAL_CONFIG 14 /* data: 50 bytes or more */
#define SHIMMER_VERISENSE_REQUEST_WRITE_DISCONNECT_DEVICE_SIDE 15
#define SHIMMER_VERISENSE_REQUEST_READ_RWC_SCHEDULE 16
#define SHIMMER_VERISENSE_REQUEST_READ_FLASH_LOOKUP_TABLE 17
#define SHIMMER_VERISENSE_REQUEST_READ_SENSOR_EVENT_LOG 18
#define SHIMMER_VERISENSE_REQUEST_READ_RECORD_BUFFER_DETAILS 19
#define SHIMMER_VERISENSE_REQUEST_READ_BLE_LINK_PARAMETERS 20   /* data: the production configuration */
#define SHIMMER_VERISENSE_REQUEST_WRITE_BLE_LINK_OPTIMISATION 21 /* data: the production configuration */
#define SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_PRODUCTION_CONFIGURATION 22
#define SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_OPERATIONAL_CONFIGURATION 23
#define SHIMMER_VERISENSE_REQUEST_WRITE_CLEAR_PENDING_EVENTS 24
#define SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_LOGGED_DATA 25 /* and the flash lookup table */
#define SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE 26 /* ABI 20: see the firmware update, above */

/* What shimmer_host_core_verisense_next_received returns (ABI 11). */
#define SHIMMER_VERISENSE_RECEIVED_NONE 0
#define SHIMMER_VERISENSE_RECEIVED_MESSAGE 1 /* verisense_received_header, verisense_received_payload */
#define SHIMMER_VERISENSE_RECEIVED_DROPPED 2 /* verisense_received_dropped: bytes skipped */

/* A Verisense's payloads, for shimmer_host_core_verisense_parse_payload (ABI 11). */
#define SHIMMER_VERISENSE_PAYLOAD_STATUS 1 /* STATUS and STATUS2 */
#define SHIMMER_VERISENSE_PAYLOAD_PRODUCTION_CONFIG 2
#define SHIMMER_VERISENSE_PAYLOAD_TIME 3
#define SHIMMER_VERISENSE_PAYLOAD_PENDING_EVENTS 4
#define SHIMMER_VERISENSE_PAYLOAD_RWC_SCHEDULE 5
#define SHIMMER_VERISENSE_PAYLOAD_RECORD_BUFFER_DETAILS 6 /* an entry per buffer */
#define SHIMMER_VERISENSE_PAYLOAD_EVENT_LOG 7               /* an entry per event */
#define SHIMMER_VERISENSE_PAYLOAD_FLASH_LOOKUP_TABLE 8      /* an entry per bank */
#define SHIMMER_VERISENSE_PAYLOAD_CRC_ERROR_BANK_INDEXES 9  /* an entry per bank index */
#define SHIMMER_VERISENSE_PAYLOAD_BLE_LINK_PARAMETERS 10

typedef struct ShimmerLogAndStream ShimmerLogAndStream;
typedef struct ShimmerLogAndStreamSdDataFile ShimmerLogAndStreamSdDataFile;
typedef struct ShimmerLogAndStreamConfiguration ShimmerLogAndStreamConfiguration;
typedef struct ShimmerVerisenseMessages ShimmerVerisenseMessages; /* ABI 11 */
typedef struct ShimmerVerisenseConfig ShimmerVerisenseConfig;     /* ABI 11 */
typedef struct ShimmerVerisenseStream ShimmerVerisenseStream;     /* ABI 12 */
typedef struct ShimmerVerisenseFiles ShimmerVerisenseFiles;       /* ABI 12 */
typedef struct ShimmerVerisenseBlock ShimmerVerisenseBlock;       /* ABI 12: a stream's or files' */
typedef struct ShimmerLogAndStreamSdSession ShimmerLogAndStreamSdSession;                 /* ABI 19 */
typedef struct ShimmerFactoryTestReport ShimmerFactoryTestReport; /* ABI 19 */

/* The library */
/* SHIMMER_HOST_CORE_ABI_VERSION of the library loaded */
uint32_t shimmer_host_core_abi_version(void);
/* The library's version, e.g. "0.1.0" */
const char *shimmer_host_core_version(void);
/* A buffer in the library's memory, for hosts that must place input there (WebAssembly). Free it
 * with the same len; NULL is ignored. */
uint8_t *shimmer_host_core_buffer_alloc(uint32_t len);
void shimmer_host_core_buffer_free(uint8_t *buffer, uint32_t len);

/* A protocol's life */
ShimmerLogAndStream *shimmer_host_core_logandstream_new(void);
void shimmer_host_core_logandstream_free(ShimmerLogAndStream *protocol); /* NULL is ignored */

/* Input */
int32_t shimmer_host_core_logandstream_connect(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                     uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_receive(ShimmerLogAndStream *protocol, const uint8_t *data, uint32_t len,
                                     uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_tick(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                  uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_start_streaming(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                             uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_stop_streaming(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                            uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_start_data_rate_test(ShimmerLogAndStream *protocol, uint32_t duration_ms,
                                                  uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_set_sampling_rate(ShimmerLogAndStream *protocol, double rate_hz,
                                               uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 5 */
int32_t shimmer_host_core_logandstream_read_battery(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                          uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_read_status(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                         uint64_t wall_ms);
/* ABI 6: the device's whole configuration, len bytes (see shimmer_host_core_logandstream_configuration) */
int32_t shimmer_host_core_logandstream_write_configuration(ShimmerLogAndStream *protocol, const uint8_t *data,
                                                 uint32_t len, uint64_t monotonic_ms,
                                                 uint64_t wall_ms);
/* ABI 7: 20 bytes, chip 1's registers then chip 2's */
int32_t shimmer_host_core_logandstream_write_exg_registers(ShimmerLogAndStream *protocol, const uint8_t *data,
                                                 uint32_t len, uint64_t monotonic_ms,
                                                 uint64_t wall_ms);
/* ABI 7: the Java driver's sensor ID and range; offset[3], sensitivity[3], alignment[9] by rows
 * (the doubles need not be aligned) */
int32_t shimmer_host_core_logandstream_write_calibration(ShimmerLogAndStream *protocol, uint32_t sensor_id,
                                               uint32_t range, const double *offset,
                                               const double *sensitivity, const double *alignment,
                                               uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 7 */
int32_t shimmer_host_core_logandstream_read_real_time_clock(ShimmerLogAndStream *protocol,
                                                  uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_set_real_time_clock(ShimmerLogAndStream *protocol,
                                                 uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 27: at_ms milliseconds since the Unix epoch */
int32_t shimmer_host_core_logandstream_set_real_time_clock_at(ShimmerLogAndStream *protocol, uint64_t at_ms,
                                                    uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 27: on 0 the core never sets the device's clock on its own, otherwise as the Java driver does
 * (the default); at any time, sending nothing (see "The device's clock") */
int32_t shimmer_host_core_logandstream_set_auto_clock(ShimmerLogAndStream *protocol, int32_t on);
/* ABI 27: 1 or 0 as set_auto_clock left it; -1 for a null or failed handle */
int32_t shimmer_host_core_logandstream_auto_clock(ShimmerLogAndStream *protocol);
/* ABI 38: on 0 the core never reads the status of a quiet READY link on its own, otherwise it sends
 * GET_STATUS once the link has carried nothing for 5 s (the default), as the Java driver does. A
 * byte stream (Bluetooth Classic, USB) left quiet answers its next command late; BLE does not, so a
 * host turns it off for BLE. Either way nothing is sent while the device logs to its SD card, and
 * read_status still reads. At any time, sending nothing (see "The battery and the status") */
int32_t shimmer_host_core_logandstream_set_keep_alive(ShimmerLogAndStream *protocol, int32_t on);
/* ABI 38: 1 or 0 as set_keep_alive left it; -1 for a null or failed handle */
int32_t shimmer_host_core_logandstream_keep_alive(ShimmerLogAndStream *protocol);
/* ABI 39: on any value but 0 the core writes to the device every 2 s while streaming, so that the
 * link never goes quiet from the host's side; 0 (the default) it does not. Android puts a Bluetooth
 * Classic link into sniff mode once the phone has written nothing to it for 5 s, data from the
 * device not counting, and a device whose radio accepts sniff (the RN4678) then holds its data and
 * loses samples; a host turns it on for an Android Classic link. A PC does not sniff a streaming
 * link, and BLE has no sniff mode. It writes DUMMY_COMMAND (0xB5) where the firmware takes it
 * unanswered (Shimmer3 LogAndStream v1.00.013 and later, Shimmer3R v1.00.046 and later), otherwise
 * GET_STATUS, whose reply is a STATUS event, on firmware that answers it and with no other reply
 * awaited, and nothing on earlier firmware. Streaming and logging together, it writes all the same.
 * At any time, sending nothing */
int32_t shimmer_host_core_logandstream_set_stream_keep_alive(ShimmerLogAndStream *protocol, int32_t on);
/* ABI 39: 1 or 0 as set_stream_keep_alive left it; -1 for a null or failed handle */
int32_t shimmer_host_core_logandstream_stream_keep_alive(ShimmerLogAndStream *protocol);
/* ABI 40: on any value but 0, the first command after a Shimmer3R's handshake, whichever it is,
 * waits until the host has written nothing to the device for 2.5 s; 0 (the default) it does not.
 * The name is the first case it covered, a stream's start. macOS reads a connected device's GAP
 * Device Name by itself, shortly after the app's writes stop (within 2.06 s of the last, as
 * measured), once a link. A Shimmer3R that is busy when the read arrives often never answers it,
 * and the host's Bluetooth stack then holds every later write behind the read: what the host sends
 * never leaves it, and macOS drops the link 30 s later. Busy means streaming hard (seen at 256 Hz
 * on macOS's 30 ms connection interval, not at 51.2 Hz), the data-rate test, sending an SD file's
 * window, or just after a logging start. Idle, the unit answers every time. A host turns this on
 * for a BLE link on macOS.
 * With it on, the call that queues the first command after a Shimmer3R's handshake changes state
 * as it does (start_streaming goes to STARTING at once), and the command is written once 2.5 s have
 * passed since the host's last write. No event says so: next_deadline is then when it goes, and its
 * reply is timed from when it is written. Nothing waits once the link has had such a quiet spell,
 * whether a command waited for it or not: a command made 2.5 s or more after the handshake goes at
 * once, and so does every command after a link's first. The handshake's own commands are never
 * held, nor is a Shimmer3's. At any time, sending nothing */
int32_t shimmer_host_core_logandstream_set_first_stream_quiet(ShimmerLogAndStream *protocol, int32_t on);
/* ABI 40: 1 or 0 as set_first_stream_quiet left it; -1 for a null or failed handle */
int32_t shimmer_host_core_logandstream_first_stream_quiet(ShimmerLogAndStream *protocol);
/* ABI 32: whether a stream gets the RealTime channel (above); sends nothing */
int32_t shimmer_host_core_logandstream_set_sensor_clock_time(ShimmerLogAndStream *protocol, int32_t on);
/* ABI 32: 1 or 0 as set_sensor_clock_time left it; -1 for a null handle */
int32_t shimmer_host_core_logandstream_sensor_clock_time(ShimmerLogAndStream *protocol);
/* ABI 32: how the stream's RealTime values were placed, 6 values: the source (0 not placed yet,
   1 the host's clock, 2 estimated, 3 exact), the first sample's time (ms since 1970), its
   uncertainty (ms; 0 exact, NaN the host's), the wraps added back, the exact anchor's wrap
   margin (ms; NaN otherwise), and (ABI 37) the device's clock minus the host's from the clock
   read (ms; above 0 when the device is ahead; NaN the host's). count gets 6 (5 before ABI 37).
   Valid until the next call; NULL for a null handle. */
const double *shimmer_host_core_logandstream_timeline_values(ShimmerLogAndStream *protocol, uint32_t *count);
/* ABI 8 */
int32_t shimmer_host_core_logandstream_start_logging(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                           uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_stop_logging(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                          uint64_t wall_ms);
/* ABI 19: START_SDBT from READY, STOP_SDBT while streaming or from READY */
int32_t shimmer_host_core_logandstream_start_streaming_and_logging(ShimmerLogAndStream *protocol,
                                                         uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_stop_streaming_and_logging(ShimmerLogAndStream *protocol,
                                                        uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 9: suite 0 to 3; from ABI 19, the device's status read first */
int32_t shimmer_host_core_logandstream_start_factory_test(ShimmerLogAndStream *protocol, uint32_t suite,
                                                uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 10 */
int32_t shimmer_host_core_logandstream_read_bluetooth_module_version(ShimmerLogAndStream *protocol,
                                                           uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 48. The module's label from that text, as every host shows it: "IF820 v1.4.18.18 test_249",
   "RN4678 v1.23"; a text no rule knows as it came, on one line. NULL for an empty text (no module
   read) and a NULL string. Valid until the next call to this function. */
const char *shimmer_host_core_logandstream_bluetooth_module_label(ShimmerLogAndStream *protocol,
                                                                  const char *text);
int32_t shimmer_host_core_logandstream_toggle_led(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                        uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_update_sd_log_config(ShimmerLogAndStream *protocol,
                                                  uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 21: the last small commands (see above). mode: 0, 1 or 2 */
int32_t shimmer_host_core_logandstream_set_crc_mode(ShimmerLogAndStream *protocol, uint32_t mode,
                                          uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_update_calibration_dump(ShimmerLogAndStream *protocol,
                                                     uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 27: the inquiry and the calibration dump read again (see above) */
int32_t shimmer_host_core_logandstream_inquire(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                     uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_read_calibration_dump(ShimmerLogAndStream *protocol,
                                                   uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 26: a whole calibration dump, in calibration_dump's form (see above); 10 to 1024 bytes, its
 * first two saying how many follow them (0 bytes write nothing) */
int32_t shimmer_host_core_logandstream_write_calibration_dump(ShimmerLogAndStream *protocol,
                                                    const uint8_t *data, uint32_t len,
                                                    uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 34: the configuration read again from the unit and held in place of the copy the handshake
 * read (see above). READY only. */
int32_t shimmer_host_core_logandstream_read_configuration(ShimmerLogAndStream *protocol,
                                                uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 35: the sampling rate, sensors, GSR range and internal expansion power set on the running
 * device by their own commands (see above). `sensors_len` is 0 or 3; -1 leaves a range or the
 * power as it is; READY only. */
int32_t shimmer_host_core_logandstream_write_running_settings(ShimmerLogAndStream *protocol, double rate_hz,
                                                    const uint8_t *sensors, uint32_t sensors_len,
                                                    int32_t gsr_range, int32_t internal_exp_power,
                                                    uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_read_configuration_memory(ShimmerLogAndStream *protocol,
                                                       uint32_t offset, uint32_t length,
                                                       uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_write_configuration_memory(ShimmerLogAndStream *protocol,
                                                        uint32_t offset, const uint8_t *data,
                                                        uint32_t len, uint64_t monotonic_ms,
                                                        uint64_t wall_ms);
/* offset: host offsets 0 to 2031 */
int32_t shimmer_host_core_logandstream_read_expansion_board_memory(ShimmerLogAndStream *protocol,
                                                         uint32_t offset, uint32_t length,
                                                         uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_write_expansion_board_memory(ShimmerLogAndStream *protocol,
                                                          uint32_t offset, const uint8_t *data,
                                                          uint32_t len, uint64_t monotonic_ms,
                                                          uint64_t wall_ms);
/* ABI 24: the SR number (see above). Each value 0 to 255; an ID of 0 or 255 is refused unsent */
int32_t shimmer_host_core_logandstream_write_expansion_board(ShimmerLogAndStream *protocol,
                                                   uint32_t board_id, uint32_t revision,
                                                   uint32_t special_revision,
                                                   uint64_t monotonic_ms, uint64_t wall_ms);
/* The settings config_new_from_older_device edits, or on v0.5.4 and later the whole configuration */
int32_t shimmer_host_core_logandstream_configure(ShimmerLogAndStream *protocol, const uint8_t *data,
                                       uint32_t len, uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 14: the SD card (see above). path: UTF-8, NUL-terminated; start: 0 to 65535 */
int32_t shimmer_host_core_logandstream_sd_free_space(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                           uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_sd_list_directory(ShimmerLogAndStream *protocol, const char *path,
                                               uint32_t start, uint64_t monotonic_ms,
                                               uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_sd_file_info(ShimmerLogAndStream *protocol, const char *path,
                                          uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_sd_delete(ShimmerLogAndStream *protocol, const char *path,
                                       uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_sd_download(ShimmerLogAndStream *protocol, const char *path,
                                         uint64_t offset, uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_sd_abort(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                      uint64_t wall_ms);
/* ABI 15: the device's names (see above). Names: UTF-8, NUL-terminated */
int32_t shimmer_host_core_logandstream_read_names(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                        uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_write_names(ShimmerLogAndStream *protocol, const char *bt_classic,
                                         const char *ble, const char *usb_product,
                                         const char *usb_manufacturer, uint64_t monotonic_ms,
                                         uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_restore_stock_names(ShimmerLogAndStream *protocol,
                                                 uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_set_reboot_on_disconnect(ShimmerLogAndStream *protocol, uint32_t arm,
                                                      uint64_t monotonic_ms, uint64_t wall_ms);
/* reason: UTF-8, NULL-terminated, or NULL */
int32_t shimmer_host_core_logandstream_link_lost(ShimmerLogAndStream *protocol, const char *reason,
                                       uint64_t monotonic_ms, uint64_t wall_ms);

/* Queries */
int32_t shimmer_host_core_logandstream_state(ShimmerLogAndStream *protocol);
/* Monotonic ms, or -1: none */
int64_t shimmer_host_core_logandstream_next_deadline(ShimmerLogAndStream *protocol);
/* Hz; NaN before the handshake */
double shimmer_host_core_logandstream_sampling_rate(ShimmerLogAndStream *protocol);
/* 0 before the channel list */
uint32_t shimmer_host_core_logandstream_channel_count(ShimmerLogAndStream *protocol);
/* ABI 21: the checksum mode in force, 0, 1 or 2 (-1 for a null handle) */
int32_t shimmer_host_core_logandstream_crc_mode(ShimmerLogAndStream *protocol);
/* ABI 21: the frames whose checksum failed on this link */
uint64_t shimmer_host_core_logandstream_crc_failures(ShimmerLogAndStream *protocol);
/* ABI 28: the checksum mode the handshake turns on, mode 0, 1 or 2 (1 the default); before
 * connect, sending nothing; SHIMMER_ERROR_ARGUMENT for a mode above 2 (see set_crc_mode) */
int32_t shimmer_host_core_logandstream_set_handshake_crc_mode(ShimmerLogAndStream *protocol, uint32_t mode);
/* ABI 28: 0, 1 or 2 as set_handshake_crc_mode left it; -1 for a null handle */
int32_t shimmer_host_core_logandstream_handshake_crc_mode(ShimmerLogAndStream *protocol);
/* ABI 21: the bytes the last complete read by address read; NULL with *len 0 before one. Valid until
   the next call to this function */
const uint8_t *shimmer_host_core_logandstream_memory_read(ShimmerLogAndStream *protocol, uint32_t *len);
/* ABI 21: its command (0x8E the configuration memory, 0x69 the expansion board's) and offset, *count
   2; NULL with *count 0 before one. Valid until the next call to this function */
const double *shimmer_host_core_logandstream_memory_read_values(ShimmerLogAndStream *protocol,
                                                      uint32_t *count);
/* NULL, or -1 for the format, if i is out of range */
const char *shimmer_host_core_logandstream_channel_name(ShimmerLogAndStream *protocol, uint32_t i);
const char *shimmer_host_core_logandstream_channel_units(ShimmerLogAndStream *protocol, uint32_t i);
int32_t shimmer_host_core_logandstream_channel_format(ShimmerLogAndStream *protocol, uint32_t i);
/* ABI 6. The configuration bytes the device holds, as the handshake or the last write read them
 * back; NULL with *len 0 before they are read */
const uint8_t *shimmer_host_core_logandstream_configuration(ShimmerLogAndStream *protocol, uint32_t *len);
/* ABI 26. The bytes the protocol last read (see above); NULL with *len 0 until read. Each valid
 * until the next call to the same function */
const uint8_t *shimmer_host_core_logandstream_calibration_dump(ShimmerLogAndStream *protocol, uint32_t *len);
const uint8_t *shimmer_host_core_logandstream_inquiry_response(ShimmerLogAndStream *protocol, uint32_t *len);
const uint8_t *shimmer_host_core_logandstream_inquiry_channel_ids(ShimmerLogAndStream *protocol,
                                                        uint32_t *len);
const uint8_t *shimmer_host_core_logandstream_status_bytes(ShimmerLogAndStream *protocol, uint32_t *len);
/* ABI 26. 1 the last status was pushed, 0 it answered a GET_STATUS, -1 before a status (or for a
 * null handle) */
int32_t shimmer_host_core_logandstream_status_pushed(ShimmerLogAndStream *protocol);
/* ABI 34. The configuration bytes the firmware rewrites itself on a write, for the device's layout
 * (a Shimmer3's or a Shimmer3R's: the Bluetooth MAC address at 224, 6 bytes, and the SD
 * configuration-file flag at 230, 1 byte, bit 0 only): a read-back that differs from what was
 * written only there is no fault. The count is 0 before the handshake says which device this is;
 * range i gives its first byte's offset in the configuration, its length and the bits of each byte
 * that are the firmware's (0xFF the whole byte), -1 if i is out of range. */
uint32_t shimmer_host_core_logandstream_config_rewritten_range_count(ShimmerLogAndStream *protocol);
int32_t shimmer_host_core_logandstream_config_rewritten_range_start(ShimmerLogAndStream *protocol, uint32_t i);
int32_t shimmer_host_core_logandstream_config_rewritten_range_length(ShimmerLogAndStream *protocol, uint32_t i);
int32_t shimmer_host_core_logandstream_config_rewritten_range_mask(ShimmerLogAndStream *protocol, uint32_t i);
/* ABI 6. A SHIMMER_DEVICE_ item; -1 before the handshake has read the configuration, or for an
 * unknown item */
int32_t shimmer_host_core_logandstream_device(ShimmerLogAndStream *protocol, int32_t item);
/* ABI 10. The Bluetooth MAC address, 12 hex digits; NULL before the configuration is read or for a
 * unit not provisioned. Valid until the next call to this function */
const char *shimmer_host_core_logandstream_mac_address(ShimmerLogAndStream *protocol);
/* ABI 13. The device's calibrations, listed afresh (see above) */
uint32_t shimmer_host_core_logandstream_calibration_count(ShimmerLogAndStream *protocol);
/* Calibration i's sensor ID and range, as write_calibration takes them; -1 if out of range */
int32_t shimmer_host_core_logandstream_calibration_sensor_id(ShimmerLogAndStream *protocol, uint32_t i);
int32_t shimmer_host_core_logandstream_calibration_range(ShimmerLogAndStream *protocol, uint32_t i);
/* Its sensor ("gyro") and its range's label ("+/- 250dps"); NULL if out of range. Valid until the
   next of these two calls. */
const char *shimmer_host_core_logandstream_calibration_sensor_key(ShimmerLogAndStream *protocol, uint32_t i);
const char *shimmer_host_core_logandstream_calibration_range_label(ShimmerLogAndStream *protocol, uint32_t i);
/* Its 33 values: the calibration in force (offset 3, sensitivity 3, alignment 9 row by row), then
   the defaults, the same way; then 1 if all of the device's own is in force (else 0), where it was
   read (SHIMMER_CALIBRATION_FROM_*), and when it was calibrated, ms since the Unix epoch (0 if
   undated). NULL if out of range. Valid until the next call to this function. */
const double *shimmer_host_core_logandstream_calibration_values(ShimmerLogAndStream *protocol, uint32_t i,
                                                      uint32_t *count);
/* ABI 30: what to tell a person about the device's calibrations (above): how many warnings, found
   afresh (0 before the handshake), then each one's key and its message; NULL if out of range. The
   strings last as long as the library. */
uint32_t shimmer_host_core_logandstream_calibration_warning_count(ShimmerLogAndStream *protocol);
const char *shimmer_host_core_logandstream_calibration_warning_key(ShimmerLogAndStream *protocol, uint32_t i);
const char *shimmer_host_core_logandstream_calibration_warning(ShimmerLogAndStream *protocol, uint32_t i);
/* ABI 14. The current SD_RESULT's entries (0 for another event): each one's name (a listing's) or
   path (a file's details'), and its 4 values (see above); NULL if out of range. Valid while the
   event is current. */
uint32_t shimmer_host_core_logandstream_sd_entry_count(ShimmerLogAndStream *protocol);
const char *shimmer_host_core_logandstream_sd_entry_name(ShimmerLogAndStream *protocol, uint32_t i);
const double *shimmer_host_core_logandstream_sd_entry_values(ShimmerLogAndStream *protocol, uint32_t i,
                                                   uint32_t *count);
/* ABI 14. Where the file at card_path goes for Consensys (see above); NULL for a NULL string, and
   for a card path that would leave a host's folder. Valid until the next call to this function. */
const char *shimmer_host_core_logandstream_sd_backup_path(ShimmerLogAndStream *protocol,
                                                const char *card_path, const char *import_stamp);
/* ABI 15. A name (SHIMMER_NAME_*) of the record last read, as far as it could be read; NULL before
   one is read, or for another field. Valid until the next call to it for that field. */
const char *shimmer_host_core_logandstream_names(ShimmerLogAndStream *protocol, uint32_t field);
/* 1 if the record last read is valid, 0 if not, -1 before one is read */
int32_t shimmer_host_core_logandstream_names_valid(ShimmerLogAndStream *protocol);
/* ABI 47. The platform that wrote the record last read (SHIMMER_LOGANDSTREAM_NAME_PLATFORM_*),
   whether the record is valid or not; -1 before one is read */
int32_t shimmer_host_core_logandstream_names_platform(ShimmerLogAndStream *protocol);
/* The most characters of a name this device carries; -1 for another field */
int32_t shimmer_host_core_logandstream_name_limit(ShimmerLogAndStream *protocol, uint32_t field);
/* Why text cannot be the name; NULL if it can. The name text makes on this device. This
   hardware's stock name. NULL for another field or a NULL text; each valid until the next of these
   three calls. */
const char *shimmer_host_core_logandstream_name_problem(ShimmerLogAndStream *protocol, uint32_t field,
                                              const char *text);
const char *shimmer_host_core_logandstream_name_preview(ShimmerLogAndStream *protocol, uint32_t field,
                                              const char *text);
const char *shimmer_host_core_logandstream_stock_name(ShimmerLogAndStream *protocol, uint32_t field);

/* Output: writes first, then events */
/* The next write, or NULL: none */
const uint8_t *shimmer_host_core_logandstream_next_write(ShimmerLogAndStream *protocol, uint32_t *len);
/* Makes the next event current and returns its kind; SHIMMER_EVENT_NONE: none */
int32_t shimmer_host_core_logandstream_next_event(ShimmerLogAndStream *protocol);
/* -1: not STATE_CHANGED */
int32_t shimmer_host_core_logandstream_event_state(ShimmerLogAndStream *protocol);
/* NULL: no text */
const char *shimmer_host_core_logandstream_event_text(ShimmerLogAndStream *protocol);
/* NULL: no values */
const double *shimmer_host_core_logandstream_event_values(ShimmerLogAndStream *protocol, uint32_t *count);
/* NULL: not SAMPLE or SD_DATA */
const uint8_t *shimmer_host_core_logandstream_event_packet(ShimmerLogAndStream *protocol, uint32_t *len);

/* Editing a configuration (ABI 7) */
/* NULL before the handshake has read the configuration; independent of the protocol once made */
ShimmerLogAndStreamConfiguration *shimmer_host_core_logandstream_config_new_from_device(ShimmerLogAndStream *protocol);
/* ABI 21: a Shimmer3 before LogAndStream v0.5.4's settings, for configure; NULL before the handshake
   has read them, and on a release with configuration memory */
ShimmerLogAndStreamConfiguration *shimmer_host_core_logandstream_config_new_from_older_device(
    ShimmerLogAndStream *protocol);
/* NULL for bytes too short, or hardware or firmware the library does not support */
ShimmerLogAndStreamConfiguration *shimmer_host_core_logandstream_config_new(uint32_t hardware, uint32_t firmware_major,
                                                      uint32_t firmware_minor,
                                                      uint32_t firmware_internal, uint32_t board_id,
                                                      uint32_t board_revision,
                                                      uint32_t board_special, const uint8_t *data,
                                                      uint32_t len);
void shimmer_host_core_logandstream_config_free(ShimmerLogAndStreamConfiguration *config); /* NULL is ignored */
/* The bytes as edited, to write with write_configuration */
const uint8_t *shimmer_host_core_logandstream_config_bytes(ShimmerLogAndStreamConfiguration *config, uint32_t *len);
double shimmer_host_core_logandstream_config_sampling_rate(ShimmerLogAndStreamConfiguration *config); /* Hz */
int32_t shimmer_host_core_logandstream_config_set_sampling_rate(ShimmerLogAndStreamConfiguration *config, double rate_hz);
/* The settings this device has; NULL, -1 or 0 for an index out of range */
uint32_t shimmer_host_core_logandstream_config_setting_count(ShimmerLogAndStreamConfiguration *config);
const char *shimmer_host_core_logandstream_config_setting_key(ShimmerLogAndStreamConfiguration *config, uint32_t i);
const char *shimmer_host_core_logandstream_config_setting_label(ShimmerLogAndStreamConfiguration *config, uint32_t i);
/* 1 text, 0 a number */
int32_t shimmer_host_core_logandstream_config_setting_is_text(ShimmerLogAndStreamConfiguration *config, uint32_t i);
/* Why it is read-only; NULL if it can be set */
const char *shimmer_host_core_logandstream_config_setting_read_only(ShimmerLogAndStreamConfiguration *config, uint32_t i);
/* Its options where it is a choice: value and label */
uint32_t shimmer_host_core_logandstream_config_setting_option_count(ShimmerLogAndStreamConfiguration *config, uint32_t i);
int64_t shimmer_host_core_logandstream_config_setting_option_value(ShimmerLogAndStreamConfiguration *config, uint32_t i,
                                                         uint32_t j);
const char *shimmer_host_core_logandstream_config_setting_option_label(ShimmerLogAndStreamConfiguration *config,
                                                             uint32_t i, uint32_t j);
/* key and text: UTF-8, NUL-terminated. SHIMMER_OK, or SHIMMER_ERROR_REFUSED (config_message) */
int32_t shimmer_host_core_logandstream_config_get(ShimmerLogAndStreamConfiguration *config, const char *key, int64_t *value);
int32_t shimmer_host_core_logandstream_config_set(ShimmerLogAndStreamConfiguration *config, const char *key, int64_t value);
/* NULL: no such text setting */
const char *shimmer_host_core_logandstream_config_get_text(ShimmerLogAndStreamConfiguration *config, const char *key);
int32_t shimmer_host_core_logandstream_config_set_text(ShimmerLogAndStreamConfiguration *config, const char *key,
                                             const char *text);
/* The sensors this device can turn on */
uint32_t shimmer_host_core_logandstream_config_sensor_count(ShimmerLogAndStreamConfiguration *config);
const char *shimmer_host_core_logandstream_config_sensor_key(ShimmerLogAndStreamConfiguration *config, uint32_t i);
/* 1 on, 0 off, -1 no such sensor */
int32_t shimmer_host_core_logandstream_config_sensor_enabled(ShimmerLogAndStreamConfiguration *config, const char *key);
/* on: 1 or 0. What else the rules changed: config_note_count, config_note */
int32_t shimmer_host_core_logandstream_config_set_sensor_enabled(ShimmerLogAndStreamConfiguration *config, const char *key,
                                                       int32_t on);
uint32_t shimmer_host_core_logandstream_config_note_count(ShimmerLogAndStreamConfiguration *config);
const char *shimmer_host_core_logandstream_config_note(ShimmerLogAndStreamConfiguration *config, uint32_t i);
/* What the bytes as they stand break; config_problem reads what the last count found */
uint32_t shimmer_host_core_logandstream_config_problem_count(ShimmerLogAndStreamConfiguration *config);
const char *shimmer_host_core_logandstream_config_problem(ShimmerLogAndStreamConfiguration *config, uint32_t i);
/* Why the last change was refused; empty after one that was not */
const char *shimmer_host_core_logandstream_config_message(ShimmerLogAndStreamConfiguration *config);
/* ABI 34. Why a sensor cannot be turned on, NULL when it can: the board does not carry it (the
 * boards that do, and this one, are named), the hardware has no such part, this firmware release
 * has no command that writes it, or the library has no such sensor. A sensor that conflicts with
 * one that is on can be turned on (it turns the other off) and is not held here. Valid until the
 * next call to this function on the handle. */
const char *shimmer_host_core_logandstream_config_sensor_unavailable(ShimmerLogAndStreamConfiguration *config,
                                                           const char *key);
/* ABI 34. The ExG modes this device has, in a picker's order (ECG, EMG, test signal, respiration,
 * three unipolar inputs, custom; none without ExG): each a label and the sensor key
 * config_set_sensor_enabled takes. config_exg_mode is the mode the chips are in, -1 for none.
 * config_set_exg_mode puts them in mode i, or off for -1: the mode's preset registers and the
 * resolution's enable bits as the Java driver sets them, the other modes off with it (two are
 * never on together); its notes are config_note's. SHIMMER_ERROR_REFUSED for an index the device
 * does not have (config_message says why). */
uint32_t shimmer_host_core_logandstream_config_exg_mode_count(ShimmerLogAndStreamConfiguration *config);
const char *shimmer_host_core_logandstream_config_exg_mode_label(ShimmerLogAndStreamConfiguration *config, uint32_t i);
const char *shimmer_host_core_logandstream_config_exg_mode_sensor(ShimmerLogAndStreamConfiguration *config, uint32_t i);
int32_t shimmer_host_core_logandstream_config_exg_mode(ShimmerLogAndStreamConfiguration *config);
int32_t shimmer_host_core_logandstream_config_set_exg_mode(ShimmerLogAndStreamConfiguration *config, int32_t i);
/* ABI 47. Replaces ExG chip `chip`'s (0 or 1) ten register bytes, configuration bytes 10-19 and
 * then 20-29, with the len bytes at data, as a host sets a bank it edits by hand. Only those bytes
 * change: the mode the chips are in, the sensors and the ExG settings then read what the bank
 * holds, and the handle keeps all it knows of the device it was read from (its calibrations, the
 * button mode it was read in). A host that makes a new handle from the edit's bytes instead loses
 * both, so a button mode set to "As before" and back then carries the undock start into the log
 * triggers of a device that never held "As before". SHIMMER_ERROR_REFUSED for another chip, or for
 * anything but ten bytes (config_message says why); SHIMMER_ERROR_ARGUMENT for a null pointer. */
int32_t shimmer_host_core_logandstream_config_set_exg_registers(ShimmerLogAndStreamConfiguration *config,
                                                      uint32_t chip, const uint8_t *data, uint32_t len);
/* ABI 49. The unit's calibrations, given by the host (above). config_apply_calibration_dump
 * takes a calibration dump, the card's file or a GET_CALIB_DUMP reply: each record for a sensor and
 * range the device has replaces what the configuration held, except one for a range a calibration
 * was typed for. Docked, the card's file is the unit's calibration, so the block for a range in use
 * takes the file's record where the two differ; no other byte changes. It returns how many records
 * it took, 0 for bytes that are not this kind of device's dump (nothing changes); SHIMMER_ERROR_ARGUMENT
 * for a null pointer with a length.
 * config_set_calibration_for_range sets a sensor's calibration (its dump sensor ID) at any of its
 * ranges, as write_calibration takes the values (offset 3, sensitivity 3, alignment 9 by rows),
 * dated calib_time_ms (milliseconds since 1970, the host's clock): for the range in use the
 * sensor's block takes it, for another a later change to that range writes it. A Shimmer3
 * LSM303DLHC's mag block holds the mag range set's calibration, as the firmware files it.
 * SHIMMER_ERROR_REFUSED (config_message says why) for a sensor or range the device has no
 * calibration for, a value that is not a number or a time before 1970. config_calibration_dump
 * gives the dump to write to the card after a docked configuration write, len bytes, as the
 * configuration holds every sensor and range, with the given dump's records for any other sensor or
 * range unchanged; NULL (len 0) until a dump was given. Valid until the next call of it. */
int32_t shimmer_host_core_logandstream_config_apply_calibration_dump(ShimmerLogAndStreamConfiguration *config,
                                                           const uint8_t *data, uint32_t len);
int32_t shimmer_host_core_logandstream_config_set_calibration_for_range(
    ShimmerLogAndStreamConfiguration *config, uint32_t sensor_id, uint32_t range, const double *offset,
    const double *sensitivity, const double *alignment, int64_t calib_time_ms);
const uint8_t *shimmer_host_core_logandstream_config_calibration_dump(ShimmerLogAndStreamConfiguration *config,
                                                            uint32_t *len);
/* ABI 34. Each enabled sensor's own rate against the sampling rate: the gyroscope ("gyro"), the
 * wide-range accelerometer ("accel_wr") and the magnetometer ("mag"), in that order, as the
 * setting each reads holds it; a sensor that is off or powered down has no row. Row i gives the
 * sensor's key (valid for the life of the handle), its rate in hertz, and whether it takes a
 * sample at least as often as the stream's (1) or not (0; config_problem then says so too).
 * SHIMMER_ERROR_ARGUMENT for a null pointer or an i out of range. */
uint32_t shimmer_host_core_logandstream_config_rate_row_count(ShimmerLogAndStreamConfiguration *config);
int32_t shimmer_host_core_logandstream_config_rate_row(ShimmerLogAndStreamConfiguration *config, uint32_t i,
                                             const char **sensor, double *hz, int32_t *covers);
/* ABI 34. Why a setting is held or hidden on this configuration, NULL when it is free: the event
 * channel's (button_mode, log_triggers, ttl_input) until the device has said its firmware has the
 * channel; the audio ones (audio_mode, sound_level) on a Shimmer3, which has no microphone, and on
 * a Shimmer3R until the device has said its firmware records audio (v1.01.026 and later); and
 * "tcxo", which is no setting here, always, since the firmware clears it on every write. The text
 * is valid for the life of the handle. */
const char *shimmer_host_core_logandstream_config_setting_gate(ShimmerLogAndStreamConfiguration *config, const char *key);

/* SD data files (ABI 3) */
ShimmerLogAndStreamSdDataFile *shimmer_host_core_logandstream_sd_data_file_new(void);
void shimmer_host_core_logandstream_sd_data_file_free(ShimmerLogAndStreamSdDataFile *file); /* NULL is ignored */
/* The file's next bytes, in order */
int32_t shimmer_host_core_logandstream_sd_data_file_receive(ShimmerLogAndStreamSdDataFile *file, const uint8_t *data,
                                                  uint32_t len);
/* The end of the file */
int32_t shimmer_host_core_logandstream_sd_data_file_finish(ShimmerLogAndStreamSdDataFile *file);
/* Hz; NaN before the header */
double shimmer_host_core_logandstream_sd_data_file_sampling_rate(ShimmerLogAndStreamSdDataFile *file);
/* Records read so far, including those dropped; and those dropped */
uint32_t shimmer_host_core_logandstream_sd_data_file_records(ShimmerLogAndStreamSdDataFile *file);
uint32_t shimmer_host_core_logandstream_sd_data_file_dropped_records(ShimmerLogAndStreamSdDataFile *file);
/* 0 before the header; as for a protocol's channels */
uint32_t shimmer_host_core_logandstream_sd_data_file_channel_count(ShimmerLogAndStreamSdDataFile *file);
const char *shimmer_host_core_logandstream_sd_data_file_channel_name(ShimmerLogAndStreamSdDataFile *file, uint32_t i);
const char *shimmer_host_core_logandstream_sd_data_file_channel_units(ShimmerLogAndStreamSdDataFile *file, uint32_t i);
int32_t shimmer_host_core_logandstream_sd_data_file_channel_format(ShimmerLogAndStreamSdDataFile *file, uint32_t i);
/* As for a protocol's events: INITIALISED, SAMPLE, ERROR, DISCARDED; NONE when drained */
int32_t shimmer_host_core_logandstream_sd_data_file_next_event(ShimmerLogAndStreamSdDataFile *file);
const char *shimmer_host_core_logandstream_sd_data_file_event_text(ShimmerLogAndStreamSdDataFile *file);
const double *shimmer_host_core_logandstream_sd_data_file_event_values(ShimmerLogAndStreamSdDataFile *file,
                                                             uint32_t *count);
const uint8_t *shimmer_host_core_logandstream_sd_data_file_event_packet(ShimmerLogAndStreamSdDataFile *file,
                                                              uint32_t *len);

/* SD sessions (ABI 19) */
ShimmerLogAndStreamSdSession *shimmer_host_core_logandstream_sd_session_new(void);
void shimmer_host_core_logandstream_sd_session_free(ShimmerLogAndStreamSdSession *session); /* NULL is ignored */
/* The names in the session's folder, one per line: how many files chosen, in the order to read
   them; SHIMMER_ERROR_REFUSED (sd_session_refusal); SHIMMER_ERROR_ARGUMENT for NULL or not UTF-8 */
int32_t shimmer_host_core_logandstream_sd_session_choose_files(ShimmerLogAndStreamSdSession *session, const char *names);
/* File i of those chosen; NULL if out of range */
const char *shimmer_host_core_logandstream_sd_session_file_name(ShimmerLogAndStreamSdSession *session, uint32_t i);
/* Why the last choice was refused; empty after one that was not */
const char *shimmer_host_core_logandstream_sd_session_refusal(ShimmerLogAndStreamSdSession *session);
/* The next file, by the name it was chosen by; a file still open is finished first */
int32_t shimmer_host_core_logandstream_sd_session_start_file(ShimmerLogAndStreamSdSession *session, const char *name);
/* The open file's next bytes, in order */
int32_t shimmer_host_core_logandstream_sd_session_receive(ShimmerLogAndStreamSdSession *session, const uint8_t *data,
                                                uint32_t len);
/* The end of the open file; the end of the session (ERROR if no file held a sample) */
int32_t shimmer_host_core_logandstream_sd_session_finish_file(ShimmerLogAndStreamSdSession *session);
int32_t shimmer_host_core_logandstream_sd_session_finish(ShimmerLogAndStreamSdSession *session);
/* Hz; NaN before INITIALISED */
double shimmer_host_core_logandstream_sd_session_sampling_rate(ShimmerLogAndStreamSdSession *session);
/* The session's records read so far, including those dropped; and those dropped */
uint32_t shimmer_host_core_logandstream_sd_session_records(ShimmerLogAndStreamSdSession *session);
uint32_t shimmer_host_core_logandstream_sd_session_dropped_records(ShimmerLogAndStreamSdSession *session);
/* 0 before INITIALISED; as for a protocol's channels */
uint32_t shimmer_host_core_logandstream_sd_session_channel_count(ShimmerLogAndStreamSdSession *session);
const char *shimmer_host_core_logandstream_sd_session_channel_name(ShimmerLogAndStreamSdSession *session, uint32_t i);
const char *shimmer_host_core_logandstream_sd_session_channel_units(ShimmerLogAndStreamSdSession *session, uint32_t i);
int32_t shimmer_host_core_logandstream_sd_session_channel_format(ShimmerLogAndStreamSdSession *session, uint32_t i);
/* As for an SD data file's events: INITIALISED, SAMPLE, ERROR, DISCARDED; NONE when drained */
int32_t shimmer_host_core_logandstream_sd_session_next_event(ShimmerLogAndStreamSdSession *session);
const char *shimmer_host_core_logandstream_sd_session_event_text(ShimmerLogAndStreamSdSession *session);
const double *shimmer_host_core_logandstream_sd_session_event_values(ShimmerLogAndStreamSdSession *session,
                                                           uint32_t *count);
const uint8_t *shimmer_host_core_logandstream_sd_session_event_packet(ShimmerLogAndStreamSdSession *session,
                                                            uint32_t *len);

/* The factory test report (ABI 19) */
/* The report's text; NULL for NULL or text that is not UTF-8 */
ShimmerFactoryTestReport *shimmer_host_core_logandstream_factory_test_report_parse(const char *text);
void shimmer_host_core_factory_test_report_free(ShimmerFactoryTestReport *report); /* NULL is ignored */
/* 1 (the report) and one per test, in the order printed */
uint32_t shimmer_host_core_factory_test_report_record_count(ShimmerFactoryTestReport *report);
/* As a Verisense payload's: 0, NULL or NaN out of range; text NULL for a number, number NaN for text */
uint32_t shimmer_host_core_factory_test_report_field_count(ShimmerFactoryTestReport *report,
                                                              uint32_t record);
const char *shimmer_host_core_factory_test_report_field_key(ShimmerFactoryTestReport *report,
                                                               uint32_t record, uint32_t i);
double shimmer_host_core_factory_test_report_field_number(ShimmerFactoryTestReport *report,
                                                             uint32_t record, uint32_t i);
const char *shimmer_host_core_factory_test_report_field_text(ShimmerFactoryTestReport *report,
                                                                uint32_t record, uint32_t i);
/* The failed tests, the meant mask's bits: each its number (n for bit n - 1; -1 out of range) and
   the test it names (NULL for none, or out of range) */
uint32_t shimmer_host_core_factory_test_report_failed_count(ShimmerFactoryTestReport *report);
int32_t shimmer_host_core_factory_test_report_failed_number(ShimmerFactoryTestReport *report,
                                                               uint32_t i);
const char *shimmer_host_core_factory_test_report_failed_test(ShimmerFactoryTestReport *report,
                                                                 uint32_t i);

/* A Verisense's messages (ABI 11) */
ShimmerVerisenseMessages *shimmer_host_core_verisense_new(void);
void shimmer_host_core_verisense_free(ShimmerVerisenseMessages *messages); /* NULL is ignored */
/* A SHIMMER_VERISENSE_REQUEST_; time_ms and data as it takes them, else ignored. SHIMMER_OK,
 * SHIMMER_ERROR_REFUSED (verisense_refusal), or SHIMMER_ERROR_ARGUMENT for an unknown request */
int32_t shimmer_host_core_verisense_request(ShimmerVerisenseMessages *messages, int32_t request,
                                               int64_t time_ms, const uint8_t *data, uint32_t len);
/* ABI 53: a production configuration to write, all 56 bytes, from its fields: the ID's 12 hex
 * digits; the hardware and firmware versions (0 to 255, the internal ones to 65535); the passkey ID
 * (2 characters), the passkey (6 digits) and the advertising name's prefix (up to 32 characters),
 * each NULL or empty where it is not to be set; and whether its BLE DFU service is on at boot (0
 * or 1). verisense_request_bytes gives it. SHIMMER_OK, SHIMMER_ERROR_REFUSED (verisense_refusal),
 * or SHIMMER_ERROR_ARGUMENT for a number out of range or text that is not UTF-8 */
int32_t shimmer_host_core_verisense_build_production_config(
    ShimmerVerisenseMessages *messages, const char *verisense_id, uint32_t hardware_major,
    uint32_t hardware_minor, uint32_t hardware_internal, uint32_t firmware_major,
    uint32_t firmware_minor, uint32_t firmware_internal, const char *passkey_id,
    const char *passkey, const char *advertising_name_prefix, int32_t dfu_enabled);
/* The request last built, or the production configuration; NULL with *len 0 after a refusal */
const uint8_t *shimmer_host_core_verisense_request_bytes(ShimmerVerisenseMessages *messages,
                                                            uint32_t *len);
/* A notification, as it arrived; then drain with next_received */
int32_t shimmer_host_core_verisense_receive(ShimmerVerisenseMessages *messages, const uint8_t *data,
                                               uint32_t len);
/* Drops a message not yet finished: call it as each request is written */
int32_t shimmer_host_core_verisense_reset(ShimmerVerisenseMessages *messages);
/* Makes the next thing received current and returns its kind; SHIMMER_VERISENSE_RECEIVED_NONE: none */
int32_t shimmer_host_core_verisense_next_received(ShimmerVerisenseMessages *messages);
/* -1, NULL: not a MESSAGE */
int32_t shimmer_host_core_verisense_received_header(ShimmerVerisenseMessages *messages);
const uint8_t *shimmer_host_core_verisense_received_payload(ShimmerVerisenseMessages *messages,
                                                               uint32_t *len);
/* Bytes skipped; 0: not DROPPED */
uint32_t shimmer_host_core_verisense_received_dropped(ShimmerVerisenseMessages *messages);
/* A SHIMMER_VERISENSE_PAYLOAD_. SHIMMER_OK, SHIMMER_ERROR_REFUSED (verisense_refusal), or
 * SHIMMER_ERROR_ARGUMENT for an unknown kind */
int32_t shimmer_host_core_verisense_parse_payload(ShimmerVerisenseMessages *messages, int32_t kind,
                                                     const uint8_t *data, uint32_t len);
/* Record 0: the payload's own fields; then one per entry. 0, NULL or NaN out of range */
uint32_t shimmer_host_core_verisense_payload_record_count(ShimmerVerisenseMessages *messages);
uint32_t shimmer_host_core_verisense_payload_field_count(ShimmerVerisenseMessages *messages,
                                                            uint32_t record);
const char *shimmer_host_core_verisense_payload_field_key(ShimmerVerisenseMessages *messages,
                                                             uint32_t record, uint32_t i);
/* NaN for a text field */
double shimmer_host_core_verisense_payload_field_number(ShimmerVerisenseMessages *messages,
                                                          uint32_t record, uint32_t i);
/* NULL for a number field */
const char *shimmer_host_core_verisense_payload_field_text(ShimmerVerisenseMessages *messages,
                                                              uint32_t record, uint32_t i);
/* Why the last request or payload was refused; empty after one that was not */
const char *shimmer_host_core_verisense_refusal(ShimmerVerisenseMessages *messages);
/* 1 if a data payload passes its CRC, 0 if not */
int32_t shimmer_host_core_verisense_crc_check(const uint8_t *data, uint32_t len);

/* A Verisense's operational configuration under edit (ABI 11) */
/* The board and firmware as its production configuration gives them; NULL for bytes that are not
 * a Verisense's operational configuration */
ShimmerVerisenseConfig *shimmer_host_core_verisense_config_new(uint32_t hardware_major,
                                                                  uint32_t hardware_minor,
                                                                  uint32_t firmware_major,
                                                                  uint32_t firmware_minor,
                                                                  uint32_t firmware_internal,
                                                                  const uint8_t *data, uint32_t len);
void shimmer_host_core_verisense_config_free(ShimmerVerisenseConfig *config); /* NULL is ignored */
/* The bytes as edited, 92 or more, to write with WRITE_OPERATIONAL_CONFIG */
const uint8_t *shimmer_host_core_verisense_config_bytes(ShimmerVerisenseConfig *config,
                                                           uint32_t *len);
/* The settings this board and firmware have, every one a number; NULL or 0 out of range */
uint32_t shimmer_host_core_verisense_config_setting_count(ShimmerVerisenseConfig *config);
const char *shimmer_host_core_verisense_config_setting_key(ShimmerVerisenseConfig *config,
                                                              uint32_t i);
const char *shimmer_host_core_verisense_config_setting_label(ShimmerVerisenseConfig *config,
                                                                uint32_t i);
uint32_t shimmer_host_core_verisense_config_setting_option_count(ShimmerVerisenseConfig *config,
                                                                    uint32_t i);
int64_t shimmer_host_core_verisense_config_setting_option_value(ShimmerVerisenseConfig *config,
                                                                   uint32_t i, uint32_t j);
const char *shimmer_host_core_verisense_config_setting_option_label(ShimmerVerisenseConfig *config,
                                                                       uint32_t i, uint32_t j);
/* key: UTF-8, NUL-terminated. SHIMMER_OK, or SHIMMER_ERROR_REFUSED (verisense_config_refusal) */
int32_t shimmer_host_core_verisense_config_get(ShimmerVerisenseConfig *config, const char *key,
                                                  int64_t *value);
int32_t shimmer_host_core_verisense_config_set(ShimmerVerisenseConfig *config, const char *key,
                                                  int64_t value);
/* The sensors this board can turn on */
uint32_t shimmer_host_core_verisense_config_sensor_count(ShimmerVerisenseConfig *config);
const char *shimmer_host_core_verisense_config_sensor_key(ShimmerVerisenseConfig *config,
                                                             uint32_t i);
/* 1 on, 0 off, -1 no such sensor */
int32_t shimmer_host_core_verisense_config_sensor_enabled(ShimmerVerisenseConfig *config,
                                                             const char *key);
/* on: 1 or 0 */
int32_t shimmer_host_core_verisense_config_set_sensor_enabled(ShimmerVerisenseConfig *config,
                                                                 const char *key, int32_t on);
/* What else the last change (set or set_sensor_enabled) made */
uint32_t shimmer_host_core_verisense_config_note_count(ShimmerVerisenseConfig *config);
const char *shimmer_host_core_verisense_config_note(ShimmerVerisenseConfig *config, uint32_t i);
/* Why the last change was refused; empty after one that was not */
const char *shimmer_host_core_verisense_config_refusal(ShimmerVerisenseConfig *config);
/* A Verisense's algorithm hub (ABI 29, above) */
/* 1 if this board and firmware stream the PPG only while the algorithm hub runs, where the board
 * offers the hub; 0 if not */
int32_t shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(ShimmerVerisenseConfig *config);
/* The issues the bytes as they are have, found afresh; then each one's key and message */
uint32_t shimmer_host_core_verisense_config_issue_count(ShimmerVerisenseConfig *config);
const char *shimmer_host_core_verisense_config_issue_key(ShimmerVerisenseConfig *config,
                                                            uint32_t i);
const char *shimmer_host_core_verisense_config_issue(ShimmerVerisenseConfig *config, uint32_t i);

/* A Verisense's streamed data (ABI 12) */
/* A copy of the configuration's sensors, board and firmware; NULL for a NULL configuration */
ShimmerVerisenseStream *shimmer_host_core_verisense_stream_new(ShimmerVerisenseConfig *config);
void shimmer_host_core_verisense_stream_free(ShimmerVerisenseStream *stream); /* NULL is ignored */
/* A STREAMING message's payload. SHIMMER_OK, or SHIMMER_ERROR_REFUSED (verisense_stream_refusal) */
int32_t shimmer_host_core_verisense_stream_decode(ShimmerVerisenseStream *stream, const uint8_t *data,
                                                     uint32_t len);
/* The block decoded; NULL before any and after a refusal */
ShimmerVerisenseBlock *shimmer_host_core_verisense_stream_block(ShimmerVerisenseStream *stream);
/* Why the last payload was refused; empty after one that was not */
const char *shimmer_host_core_verisense_stream_refusal(ShimmerVerisenseStream *stream);

/* The files a Verisense logs (ABI 12) */
ShimmerVerisenseFiles *shimmer_host_core_verisense_files_new(void);
void shimmer_host_core_verisense_files_free(ShimmerVerisenseFiles *files); /* NULL is ignored */
/* A file's bytes, read alone as the next file. SHIMMER_OK */
int32_t shimmer_host_core_verisense_files_read(ShimmerVerisenseFiles *files, const uint8_t *data,
                                                  uint32_t len);
/* Every file read so far, read again together, with RTC recovery. SHIMMER_OK */
int32_t shimmer_host_core_verisense_files_recover_rtc(ShimmerVerisenseFiles *files);
uint32_t shimmer_host_core_verisense_files_count(ShimmerVerisenseFiles *files);
/* A file's payloads, each a record of fields with its blocks. 0, NULL or NaN out of range */
uint32_t shimmer_host_core_verisense_files_payload_count(ShimmerVerisenseFiles *files, uint32_t file);
uint32_t shimmer_host_core_verisense_files_payload_field_count(ShimmerVerisenseFiles *files,
                                                                  uint32_t file, uint32_t payload);
const char *shimmer_host_core_verisense_files_payload_field_key(ShimmerVerisenseFiles *files,
                                                                   uint32_t file, uint32_t payload,
                                                                   uint32_t i);
/* NaN for a text field */
double shimmer_host_core_verisense_files_payload_field_number(ShimmerVerisenseFiles *files,
                                                                uint32_t file, uint32_t payload,
                                                                uint32_t i);
/* NULL for a number field */
const char *shimmer_host_core_verisense_files_payload_field_text(ShimmerVerisenseFiles *files,
                                                                    uint32_t file, uint32_t payload,
                                                                    uint32_t i);
uint32_t shimmer_host_core_verisense_files_block_count(ShimmerVerisenseFiles *files, uint32_t file,
                                                          uint32_t payload);
ShimmerVerisenseBlock *shimmer_host_core_verisense_files_block(ShimmerVerisenseFiles *files,
                                                                  uint32_t file, uint32_t payload,
                                                                  uint32_t block);
/* A file's problems, each a record of fields, its kind first. 0, NULL or NaN out of range */
uint32_t shimmer_host_core_verisense_files_problem_count(ShimmerVerisenseFiles *files, uint32_t file);
uint32_t shimmer_host_core_verisense_files_problem_field_count(ShimmerVerisenseFiles *files,
                                                                  uint32_t file, uint32_t problem);
const char *shimmer_host_core_verisense_files_problem_field_key(ShimmerVerisenseFiles *files,
                                                                   uint32_t file, uint32_t problem,
                                                                   uint32_t i);
double shimmer_host_core_verisense_files_problem_field_number(ShimmerVerisenseFiles *files,
                                                                uint32_t file, uint32_t problem,
                                                                uint32_t i);
const char *shimmer_host_core_verisense_files_problem_field_text(ShimmerVerisenseFiles *files,
                                                                    uint32_t file, uint32_t problem,
                                                                    uint32_t i);

/* The Bluetooth module's update (ABI 16, above) */
typedef struct ShimmerIf820Update ShimmerIf820Update;

#define SHIMMER_IF820_STEP_NONE 0
#define SHIMMER_IF820_STEP_OPEN 1      /* [attempt] */
#define SHIMMER_IF820_STEP_RECONNECT 2 /* [attempt] */
#define SHIMMER_IF820_STEP_DROP 3
#define SHIMMER_IF820_STEP_WRITE 4     /* [id, 1 data or 0 control point]; step_bytes */
#define SHIMMER_IF820_STEP_PROGRESS 5  /* [sent, total] */
#define SHIMMER_IF820_STEP_STATUS 6    /* step_text */
#define SHIMMER_IF820_STEP_FINISHED 7  /* [complete, cancelled, transient, status or -1, bytes,
                                          crc32, chunk, service -1/0/1, duration ms]; step_text */

/* NULL for a NULL image with a length; first_chunk 0 for 512 */
ShimmerIf820Update *shimmer_host_core_if820_update_new(const uint8_t *image, uint32_t len,
                                                          uint32_t first_chunk);
void shimmer_host_core_if820_update_free(ShimmerIf820Update *update);
int32_t shimmer_host_core_if820_update_start(ShimmerIf820Update *update, uint64_t monotonic_ms);
/* secure: 1 for the secure service */
int32_t shimmer_host_core_if820_update_opened(ShimmerIf820Update *update, uint32_t attempt,
                                                 uint32_t secure, uint64_t monotonic_ms);
/* transient: 1 for the link's or the stack's trouble, 0 for a device without the service */
int32_t shimmer_host_core_if820_update_open_failed(ShimmerIf820Update *update, uint32_t attempt,
                                                      const char *why, uint32_t transient,
                                                      uint64_t monotonic_ms);
/* ok: 1 if the write was taken */
int32_t shimmer_host_core_if820_update_written(ShimmerIf820Update *update, uint32_t id,
                                                  uint32_t ok, uint64_t monotonic_ms);
int32_t shimmer_host_core_if820_update_status(ShimmerIf820Update *update, uint32_t status,
                                                 uint64_t monotonic_ms);
int32_t shimmer_host_core_if820_update_link_lost(ShimmerIf820Update *update,
                                                    uint64_t monotonic_ms);
int32_t shimmer_host_core_if820_update_cancel(ShimmerIf820Update *update, uint64_t monotonic_ms);
int32_t shimmer_host_core_if820_update_tick(ShimmerIf820Update *update, uint64_t monotonic_ms);
/* -1 for none */
int64_t shimmer_host_core_if820_update_next_deadline(ShimmerIf820Update *update);
/* SHIMMER_IF820_STEP_* */
int32_t shimmer_host_core_if820_update_next_step(ShimmerIf820Update *update);
const double *shimmer_host_core_if820_update_step_values(ShimmerIf820Update *update,
                                                            uint32_t *count);
const uint8_t *shimmer_host_core_if820_update_step_bytes(ShimmerIf820Update *update,
                                                            uint32_t *len);
const char *shimmer_host_core_if820_update_step_text(ShimmerIf820Update *update);
/* NULL if this device's module may be updated */
const char *shimmer_host_core_if820_unsupported(ShimmerLogAndStream *protocol);
/* ABI 47. if820_unsupported's reason as a code a host acts on: 0 if the module may be updated. */
#define SHIMMER_IF820_REASON_NONE 0
#define SHIMMER_IF820_REASON_UNKNOWN 1           /* the device's versions are not known (before the handshake) */
#define SHIMMER_IF820_REASON_NOT_SHIMMER3R 2     /* the update is for a Shimmer3R only */
#define SHIMMER_IF820_REASON_NOT_LOGANDSTREAM 3  /* a Shimmer3R on firmware other than LogAndStream */
#define SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD 4  /* a Shimmer3R on LogAndStream before v1.01.022 */
#define SHIMMER_IF820_REASON_BUILD_NOT_REPORTED 5 /* ABI 48: a test build's image, and a Shimmer3R
                                                     on LogAndStream before v1.01.027 */
/* SHIMMER_IF820_REASON_*; SHIMMER_ERROR_ARGUMENT for a null handle */
int32_t shimmer_host_core_if820_unsupported_reason(ShimmerLogAndStream *protocol);
/* ABI 47. The CRC-32 (IEEE) of len bytes, the one VERIFY carries: what a host checks a downloaded
   image against before it sends it. 0 for a null pointer, as for no bytes */
uint32_t shimmer_host_core_if820_crc32(const uint8_t *data, uint32_t len);
/* NULL for another module */
const char *shimmer_host_core_if820_module_version(ShimmerLogAndStream *protocol,
                                                      const char *banner);
/* 1 or 0 */
int32_t shimmer_host_core_if820_update_available(const char *banner, const char *latest);
/* ABI 48. As if820_unsupported_reason and if820_unsupported, for an image that is a test build
   when test_build is 1: one needs LogAndStream v1.01.027 or later
   (SHIMMER_IF820_REASON_BUILD_NOT_REPORTED), any other v1.01.022 or later */
int32_t shimmer_host_core_if820_unsupported_reason_for(ShimmerLogAndStream *protocol, int32_t test_build);
const char *shimmer_host_core_if820_unsupported_for(ShimmerLogAndStream *protocol, int32_t test_build);
/* ABI 48. The test build an IF820 runs ("test_249"); NULL for a public release or another module */
const char *shimmer_host_core_if820_module_build(ShimmerLogAndStream *protocol, const char *banner);
/* ABI 48. 1 if an image of version, build (NULL for a public release) is an update for the
   module: always for an older version, never for a newer one, and for the same version only when
   the build it runs is in replaces (comma-separated, "release" for the public one) and is not the
   image's own. 0 if not; SHIMMER_ERROR_ARGUMENT for a NULL banner or version */
int32_t shimmer_host_core_if820_update_offered(const char *banner, const char *version,
                                               const char *build, const char *replaces);
/* ABI 48. 1 once the module runs the image (a newer version, or the same version and build), 0 if
   not; SHIMMER_ERROR_ARGUMENT for a NULL banner or version */
int32_t shimmer_host_core_if820_update_installed(const char *banner, const char *version,
                                                 const char *build);

/* ABI 33: reconnecting after a lost link (above) */
typedef struct ShimmerReconnector ShimmerReconnector;
#define SHIMMER_RECONNECT_ACTION_NONE 0
#define SHIMMER_RECONNECT_ACTION_START_ATTEMPT 1   /* [attempt, 0, -1] */
#define SHIMMER_RECONNECT_ACTION_ABANDON_ATTEMPT 2 /* [attempt, SHIMMER_RECONNECT_ABANDONED_*, -1] */
#define SHIMMER_RECONNECT_ACTION_ATTEMPT_FAILED 3  /* [attempt, 1 timed out or 0, next try in ms or -1] */
#define SHIMMER_RECONNECT_ACTION_CLOSE_LATE_LINK 4 /* [attempt, 0, -1] */
#define SHIMMER_RECONNECT_ACTION_FINISHED 5        /* [0, SHIMMER_RECONNECT_OUTCOME_*, -1] */
#define SHIMMER_RECONNECT_ABANDONED_TIMEOUT 1
#define SHIMMER_RECONNECT_ABANDONED_CANCELLED 2
#define SHIMMER_RECONNECT_OUTCOME_CONNECTED 1
#define SHIMMER_RECONNECT_OUTCOME_CANCELLED 2
#define SHIMMER_RECONNECT_OUTCOME_GAVE_UP 3
#define SHIMMER_LOGANDSTREAM_STREAM_RESUME_NONE 0
#define SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING 1
#define SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING_AND_LOGGING 2

/* The default policy, the link lost at now_ms (monotonic) */
ShimmerReconnector *shimmer_host_core_reconnector_new(uint64_t now_ms);
/* The host's policy; max_attempts and max_duration_ms negative for no limit */
ShimmerReconnector *shimmer_host_core_reconnector_new_with_policy(
    uint64_t initial_delay_ms, uint64_t retry_delay_ms, double backoff_factor, uint64_t max_delay_ms,
    uint64_t attempt_timeout_ms, uint64_t settle_ms, int64_t max_attempts, int64_t max_duration_ms,
    uint64_t now_ms);
void shimmer_host_core_reconnector_free(ShimmerReconnector *reconnector);
/* -1 if nothing is due */
int64_t shimmer_host_core_reconnector_next_deadline(ShimmerReconnector *reconnector);
int32_t shimmer_host_core_reconnector_tick(ShimmerReconnector *reconnector, uint64_t now_ms);
int32_t shimmer_host_core_reconnector_attempt_succeeded(ShimmerReconnector *reconnector,
                                                           uint32_t attempt, uint64_t now_ms);
int32_t shimmer_host_core_reconnector_attempt_failed(ShimmerReconnector *reconnector,
                                                        uint32_t attempt, uint64_t now_ms);
int32_t shimmer_host_core_reconnector_cancel(ShimmerReconnector *reconnector);
/* SHIMMER_RECONNECT_ACTION_*, NONE when there are no more */
int32_t shimmer_host_core_reconnector_next_action(ShimmerReconnector *reconnector);
/* The current action's 3 values (above); count gets 3. Valid until the next next_action. */
const double *shimmer_host_core_reconnector_action_values(ShimmerReconnector *reconnector,
                                                             uint32_t *count);
/* SHIMMER_STREAM_RESUME_*: before, 0 or not; after, 1, 0, or -1 unknown (both -1: no status) */
int32_t shimmer_host_core_logandstream_plan_stream_resume(int32_t streaming_before, int32_t sd_logging_before,
                                                int32_t streaming_after, int32_t sd_logging_after);

/* ABI 50: the clock drift (above) */
typedef struct ShimmerClockDrift ShimmerClockDrift;
#define SHIMMER_CLOCK_DRIFT_READING 1     /* one more reading in the series */
#define SHIMMER_CLOCK_DRIFT_HOST_STEP 2   /* the host's clock was set: the series starts again */
#define SHIMMER_CLOCK_DRIFT_DEVICE_STEP 3 /* the device's clock stepped: counted, and kept */

/* Thresholds of 1 s (a device step) and 0.5 s (a host step) */
ShimmerClockDrift *shimmer_host_core_clock_drift_new(void);
/* The host's thresholds, in seconds */
ShimmerClockDrift *shimmer_host_core_clock_drift_new_with_thresholds(double device_step_s,
                                                                      double host_step_s);
void shimmer_host_core_clock_drift_free(ShimmerClockDrift *monitor);
/* SHIMMER_CLOCK_DRIFT_*; SHIMMER_ERROR_ARGUMENT for a NULL handle */
int32_t shimmer_host_core_clock_drift_add(ShimmerClockDrift *monitor, double host_s, double device_s,
                                          double round_trip_ms, double monotonic_ms);
/* The step the last reading showed, in seconds; 0 for none; NaN for a NULL handle */
double shimmer_host_core_clock_drift_last_step_s(ShimmerClockDrift *monitor);
/* Drops the readings, keeps the step counts: after the device's clock is written */
int32_t shimmer_host_core_clock_drift_rebaseline(ShimmerClockDrift *monitor);
/* Drops the readings and the step counts */
int32_t shimmer_host_core_clock_drift_reset(ShimmerClockDrift *monitor);
/* NaN until two readings at different times */
double shimmer_host_core_clock_drift_ppm(ShimmerClockDrift *monitor);
double shimmer_host_core_clock_drift_elapsed_minutes(ShimmerClockDrift *monitor);
uint32_t shimmer_host_core_clock_drift_device_steps(ShimmerClockDrift *monitor);
uint32_t shimmer_host_core_clock_drift_host_steps(ShimmerClockDrift *monitor);
uint32_t shimmer_host_core_clock_drift_reading_count(ShimmerClockDrift *monitor);
/* Reading index, oldest first: [host_s, device_s, round_trip_ms, monotonic_ms, offset_s]; count
   gets 5. Valid until the next clock_drift_reading. NULL, and a count of 0, past the last */
const double *shimmer_host_core_clock_drift_reading(ShimmerClockDrift *monitor, uint32_t index,
                                                    uint32_t *count);
/* Row index of the CSV: 0 the names, then a row per reading. Valid until the next call that gives
   text on this handle. NULL past the last reading */
const char *shimmer_host_core_clock_drift_csv_row(ShimmerClockDrift *monitor, uint32_t index);
/* "# name: value", the value on one line. Valid until the next call that gives text on this
   handle. NULL for a NULL name or value */
const char *shimmer_host_core_clock_drift_csv_metadata_row(ShimmerClockDrift *monitor,
                                                           const char *name, const char *value);

/* A Verisense's data block (ABI 12), a stream's or files'. 0, NULL, NaN or -1 out of range */
uint32_t shimmer_host_core_verisense_block_field_count(ShimmerVerisenseBlock *block);
const char *shimmer_host_core_verisense_block_field_key(ShimmerVerisenseBlock *block, uint32_t i);
/* NaN for a text field */
double shimmer_host_core_verisense_block_field_number(ShimmerVerisenseBlock *block, uint32_t i);
/* NULL for a number field */
const char *shimmer_host_core_verisense_block_field_text(ShimmerVerisenseBlock *block, uint32_t i);
uint32_t shimmer_host_core_verisense_block_channel_count(ShimmerVerisenseBlock *block);
const char *shimmer_host_core_verisense_block_channel_name(ShimmerVerisenseBlock *block, uint32_t i);
const char *shimmer_host_core_verisense_block_channel_units(ShimmerVerisenseBlock *block, uint32_t i);
/* 1 if the block holds the channel's raw values, 0 if not */
int32_t shimmer_host_core_verisense_block_channel_has_raw(ShimmerVerisenseBlock *block, uint32_t i);
/* One per sample; NULL with *count 0 for none */
const double *shimmer_host_core_verisense_block_times(ShimmerVerisenseBlock *block, uint32_t *count);
/* Channel by channel, *count channels times samples; NaN where a sample does not hold the channel */
const double *shimmer_host_core_verisense_block_calibrated(ShimmerVerisenseBlock *block,
                                                              uint32_t *count);
/* As calibrated; NaN too for a channel without raw values */
const double *shimmer_host_core_verisense_block_raw(ShimmerVerisenseBlock *block, uint32_t *count);

/* The dock protocol (ABI 17, above) */
typedef struct ShimmerLogAndStreamDock ShimmerLogAndStreamDock;

#define SHIMMER_EVENT_LOGANDSTREAM_EXPANSION_BOARD_MEMORY 19 /* event_values [offset], dock_event_bytes */
#define SHIMMER_EVENT_LOGANDSTREAM_DOCK_RESULT 20 /* event_values [request, outcome], event_text */

/* A DOCK_RESULT's request, its first value */
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BATTERY 0
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_REAL_TIME_CLOCK 1
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_SET_REAL_TIME_CLOCK 2
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CONFIGURATION 3
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_CONFIGURATION 4
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_EXPANSION_BOARD_MEMORY 5
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_MEMORY 6
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BLUETOOTH_MODULE_VERSION 7
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CLOCK_SET_TIME 8      /* ABI 21 */
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID 9 /* ABI 21 */
#define SHIMMER_LOGANDSTREAM_DOCK_REQUEST_ENTER_BOOTLOADER 10        /* ABI 21 */
/* Its outcome, the second */
#define SHIMMER_LOGANDSTREAM_DOCK_COMPLETE 0
#define SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND 1   /* BAD_CMD: the device does not take that component and property */
#define SHIMMER_LOGANDSTREAM_DOCK_BAD_ARGUMENT 2  /* BAD_ARG: it takes that property with another length or argument */
#define SHIMMER_LOGANDSTREAM_DOCK_BAD_CRC 3       /* BAD_CRC: it received the request damaged; asking again may work */
#define SHIMMER_LOGANDSTREAM_DOCK_UNANSWERED 4    /* no reply within 500 ms */
#define SHIMMER_LOGANDSTREAM_DOCK_DAMAGED_REPLY 5 /* the reply's own CRC failed */
#define SHIMMER_LOGANDSTREAM_DOCK_MALFORMED_REPLY 6 /* the reply does not hold what its property holds */
#define SHIMMER_LOGANDSTREAM_DOCK_UNFINISHED 7    /* the link was lost, or the protocol failed, first */

/* The expansion board memory the dock reaches, and the name record in it */
#define SHIMMER_LOGANDSTREAM_DOCK_EXPANSION_BOARD_MEMORY_SIZE 2032
#define SHIMMER_LOGANDSTREAM_NAME_RECORD_OFFSET 1936
#define SHIMMER_LOGANDSTREAM_NAME_RECORD_SIZE 80

ShimmerLogAndStreamDock *shimmer_host_core_logandstream_dock_new(void);
void shimmer_host_core_logandstream_dock_free(ShimmerLogAndStreamDock *dock); /* NULL is ignored */
/* Input */
int32_t shimmer_host_core_logandstream_dock_connect(ShimmerLogAndStreamDock *dock, uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_receive(ShimmerLogAndStreamDock *dock, const uint8_t *data, uint32_t len,
                                          uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_tick(ShimmerLogAndStreamDock *dock, uint64_t monotonic_ms, uint64_t wall_ms);
/* reason: UTF-8, NUL-terminated, or NULL */
int32_t shimmer_host_core_logandstream_dock_link_lost(ShimmerLogAndStreamDock *dock, const char *reason,
                                            uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_read_battery(ShimmerLogAndStreamDock *dock, uint64_t monotonic_ms,
                                               uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_read_real_time_clock(ShimmerLogAndStreamDock *dock, uint64_t monotonic_ms,
                                                       uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_set_real_time_clock(ShimmerLogAndStreamDock *dock, uint64_t monotonic_ms,
                                                      uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_read_configuration(ShimmerLogAndStreamDock *dock, uint64_t monotonic_ms,
                                                     uint64_t wall_ms);
/* The device's whole configuration, len bytes (see dock_configuration) */
int32_t shimmer_host_core_logandstream_dock_write_configuration(ShimmerLogAndStreamDock *dock, const uint8_t *data,
                                                      uint32_t len, uint64_t monotonic_ms,
                                                      uint64_t wall_ms);
/* ABI 31: whether a configuration write sets the device's clock first: on 0 leaves it alone, any
   other value sets it first (the default). Sends nothing. */
int32_t shimmer_host_core_logandstream_dock_set_clock_with_configuration(ShimmerLogAndStreamDock *dock, int32_t on);
/* ABI 31: 1 if a configuration write sets the clock first, 0 if not, -1 for a null handle */
int32_t shimmer_host_core_logandstream_dock_clock_with_configuration(ShimmerLogAndStreamDock *dock);
/* offset: 0 to 2031, host offsets (SHIMMER_ERROR_ARGUMENT past 65535) */
int32_t shimmer_host_core_logandstream_dock_read_expansion_board_memory(ShimmerLogAndStreamDock *dock, uint32_t offset,
                                                              uint32_t length, uint64_t monotonic_ms,
                                                              uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_write_expansion_board_memory(ShimmerLogAndStreamDock *dock, uint32_t offset,
                                                               const uint8_t *data, uint32_t len,
                                                               uint64_t monotonic_ms,
                                                               uint64_t wall_ms);
int32_t shimmer_host_core_logandstream_dock_read_bluetooth_module_version(ShimmerLogAndStreamDock *dock,
                                                                uint64_t monotonic_ms,
                                                                uint64_t wall_ms);
/* ABI 48. As logandstream_bluetooth_module_label, from the text the dock read gave */
const char *shimmer_host_core_logandstream_dock_bluetooth_module_label(ShimmerLogAndStreamDock *dock,
                                                                       const char *text);
/* suite 0 to 3 */
int32_t shimmer_host_core_logandstream_dock_start_factory_test(ShimmerLogAndStreamDock *dock, uint32_t suite,
                                                     uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 21 */
int32_t shimmer_host_core_logandstream_dock_read_clock_set_time(ShimmerLogAndStreamDock *dock, uint64_t monotonic_ms,
                                                      uint64_t wall_ms);
/* offset: 0 to 15, into the identity page */
int32_t shimmer_host_core_logandstream_dock_write_expansion_board_id(ShimmerLogAndStreamDock *dock, uint32_t offset,
                                                           const uint8_t *data, uint32_t len,
                                                           uint64_t monotonic_ms,
                                                           uint64_t wall_ms);
/* seconds: 0 to 255, 0 cancels */
int32_t shimmer_host_core_logandstream_dock_enter_bootloader(ShimmerLogAndStreamDock *dock, uint32_t seconds,
                                                   uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 24: the SR number, each value 0 to 255; its result is _WRITE_EXPANSION_BOARD_ID's */
int32_t shimmer_host_core_logandstream_dock_write_expansion_board(ShimmerLogAndStreamDock *dock, uint32_t board_id,
                                                        uint32_t revision,
                                                        uint32_t special_revision,
                                                        uint64_t monotonic_ms, uint64_t wall_ms);
/* Queries */
int32_t shimmer_host_core_logandstream_dock_state(ShimmerLogAndStreamDock *dock);
/* Monotonic ms, or -1: none */
int64_t shimmer_host_core_logandstream_dock_next_deadline(ShimmerLogAndStreamDock *dock);
/* The MAC READ MAC gave, 12 hex digits; NULL before. Valid until the next call to this function */
const char *shimmer_host_core_logandstream_dock_mac_address(ShimmerLogAndStreamDock *dock);
/* ABI 21: ms since 1970 the clock was last set to, as dock_read_clock_set_time read it; NaN before */
double shimmer_host_core_logandstream_dock_clock_set_time(ShimmerLogAndStreamDock *dock);
/* The configuration bytes as last read; NULL with *len 0 before. Valid until the next call */
const uint8_t *shimmer_host_core_logandstream_dock_configuration(ShimmerLogAndStreamDock *dock, uint32_t *len);
/* A SHIMMER_DEVICE_ item; -1 before the configuration is read, or for an unknown item */
int32_t shimmer_host_core_logandstream_dock_device(ShimmerLogAndStreamDock *dock, int32_t item);
/* The configuration as last read, to edit (ABI 7's handle); NULL before */
ShimmerLogAndStreamConfiguration *shimmer_host_core_logandstream_config_new_from_dock(ShimmerLogAndStreamDock *dock);
/* Output: writes first, then events */
const uint8_t *shimmer_host_core_logandstream_dock_next_write(ShimmerLogAndStreamDock *dock, uint32_t *len);
int32_t shimmer_host_core_logandstream_dock_next_event(ShimmerLogAndStreamDock *dock);
/* -1: not STATE_CHANGED */
int32_t shimmer_host_core_logandstream_dock_event_state(ShimmerLogAndStreamDock *dock);
/* NULL: no text */
const char *shimmer_host_core_logandstream_dock_event_text(ShimmerLogAndStreamDock *dock);
/* NULL: no values */
const double *shimmer_host_core_logandstream_dock_event_values(ShimmerLogAndStreamDock *dock, uint32_t *count);
/* NULL: not EXPANSION_BOARD_MEMORY */
const uint8_t *shimmer_host_core_logandstream_dock_event_bytes(ShimmerLogAndStreamDock *dock, uint32_t *len);
/* The names over the dock. NULL if this firmware has a name record (and before dock_connect has
   read the versions) */
const char *shimmer_host_core_logandstream_dock_names_unsupported(ShimmerLogAndStreamDock *dock);
/* A record's bytes, as EXPANSION_BOARD_MEMORY gave them: 1 valid, 0 not */
int32_t shimmer_host_core_logandstream_dock_read_names(ShimmerLogAndStreamDock *dock, const uint8_t *data, uint32_t len);
/* A name (SHIMMER_NAME_*) of the record last read; NULL before one is read, or for another field */
const char *shimmer_host_core_logandstream_dock_names(ShimmerLogAndStreamDock *dock, uint32_t field);
/* Why the record last read is not valid; NULL if it is, or before one is read */
const char *shimmer_host_core_logandstream_dock_names_problem(ShimmerLogAndStreamDock *dock);
/* ABI 47. The platform that wrote the record last read (SHIMMER_LOGANDSTREAM_NAME_PLATFORM_*);
   -1 before one is read */
int32_t shimmer_host_core_logandstream_dock_names_platform(ShimmerLogAndStreamDock *dock);
/* The 80-byte record of these names for this device, to write at SHIMMER_LOGANDSTREAM_NAME_RECORD_OFFSET; NULL
   before the device is identified, or for a name it would not take. Valid until the next call */
const uint8_t *shimmer_host_core_logandstream_dock_build_names(ShimmerLogAndStreamDock *dock, const char *bt_classic,
                                                     const char *ble, const char *usb_product,
                                                     const char *usb_manufacturer, uint32_t *len);
/* As name_limit, name_problem, name_preview and stock_name, for the docked device; the text calls'
   strings are valid until the next of these four calls */
int32_t shimmer_host_core_logandstream_dock_name_limit(ShimmerLogAndStreamDock *dock, uint32_t field);
const char *shimmer_host_core_logandstream_dock_name_problem(ShimmerLogAndStreamDock *dock, uint32_t field,
                                                   const char *text);
const char *shimmer_host_core_logandstream_dock_name_preview(ShimmerLogAndStreamDock *dock, uint32_t field,
                                                   const char *text);
const char *shimmer_host_core_logandstream_dock_stock_name(ShimmerLogAndStreamDock *dock, uint32_t field);
/* ABI 36. The docked device's calibrations, listed afresh, as calibration_count and the rest give a
   connection's; 0 before the configuration is read (see above). The sensor ID and range are -1, and
   the texts and values NULL, if out of range; the two texts are valid until the next of these two
   calls, and the values until the next call to dock_calibration_values. */
uint32_t shimmer_host_core_logandstream_dock_calibration_count(ShimmerLogAndStreamDock *dock);
int32_t shimmer_host_core_logandstream_dock_calibration_sensor_id(ShimmerLogAndStreamDock *dock, uint32_t i);
int32_t shimmer_host_core_logandstream_dock_calibration_range(ShimmerLogAndStreamDock *dock, uint32_t i);
const char *shimmer_host_core_logandstream_dock_calibration_sensor_key(ShimmerLogAndStreamDock *dock, uint32_t i);
const char *shimmer_host_core_logandstream_dock_calibration_range_label(ShimmerLogAndStreamDock *dock, uint32_t i);
const double *shimmer_host_core_logandstream_dock_calibration_values(ShimmerLogAndStreamDock *dock, uint32_t i,
                                                           uint32_t *count);
/* ABI 36. What to tell a person about them, as calibration_warning_count and the rest give a
   connection's: found afresh (0 before the configuration is read), then each one's key and its
   message; NULL if out of range. The strings last as long as the library. */
uint32_t shimmer_host_core_logandstream_dock_calibration_warning_count(ShimmerLogAndStreamDock *dock);
const char *shimmer_host_core_logandstream_dock_calibration_warning_key(ShimmerLogAndStreamDock *dock, uint32_t i);
const char *shimmer_host_core_logandstream_dock_calibration_warning(ShimmerLogAndStreamDock *dock, uint32_t i);
/* ABI 36. The configuration bytes the firmware rewrites on a write, as config_rewritten_range_count
   and the rest give a connection's; 0 before dock_connect has read the device's versions, -1 if i
   is out of range. */
uint32_t shimmer_host_core_logandstream_dock_config_rewritten_range_count(ShimmerLogAndStreamDock *dock);
int32_t shimmer_host_core_logandstream_dock_config_rewritten_range_start(ShimmerLogAndStreamDock *dock, uint32_t i);
int32_t shimmer_host_core_logandstream_dock_config_rewritten_range_length(ShimmerLogAndStreamDock *dock, uint32_t i);
int32_t shimmer_host_core_logandstream_dock_config_rewritten_range_mask(ShimmerLogAndStreamDock *dock, uint32_t i);

/* A multi-slot dock's own protocol (ABI 18, above) */
typedef struct ShimmerSmartDock ShimmerSmartDock;

#define SHIMMER_EVENT_SMARTDOCK_OCCUPANCY 21      /* event_values one per slot, 1 or 0 */
#define SHIMMER_EVENT_SMARTDOCK_ACTIVE_SLOT 22    /* event_values [slot, access]; [0, -1] for none */
#define SHIMMER_EVENT_SMARTDOCK_RESTARTED 23 /* no values */
#define SHIMMER_EVENT_SMARTDOCK_RESULT 24    /* event_values [request, outcome], event_text */

/* A SMARTDOCK_RESULT's request, its first value */
#define SHIMMER_SMARTDOCK_REQUEST_READ_OCCUPANCY 0
#define SHIMMER_SMARTDOCK_REQUEST_READ_ACTIVE_SLOT 1
#define SHIMMER_SMARTDOCK_REQUEST_SELECT_SLOT 2
#define SHIMMER_SMARTDOCK_REQUEST_DISCONNECT_ALL_SLOTS 3
/* Its outcome, the second */
#define SHIMMER_SMARTDOCK_COMPLETE 0
#define SHIMMER_SMARTDOCK_REFUSED 1         /* the base answered E */
#define SHIMMER_SMARTDOCK_UNANSWERED 2      /* no answer within 1000 ms, 10000 ms for a slot change */
#define SHIMMER_SMARTDOCK_MALFORMED_REPLY 3 /* the answer does not hold what it holds */
#define SHIMMER_SMARTDOCK_OTHER_SLOT 4      /* a slot change answered with another slot, or none */
#define SHIMMER_SMARTDOCK_UNFINISHED 5      /* the link was lost, or the protocol failed, first */

/* How a slot is routed: smartdock_select_slot's access, and ACTIVE_SLOT's second value */
#define SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD 0
#define SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD 1

ShimmerSmartDock *shimmer_host_core_smartdock_new(void);
void shimmer_host_core_smartdock_free(ShimmerSmartDock *base); /* NULL is ignored */
/* Input */
int32_t shimmer_host_core_smartdock_connect(ShimmerSmartDock *base, uint64_t monotonic_ms,
                                                uint64_t wall_ms);
int32_t shimmer_host_core_smartdock_receive(ShimmerSmartDock *base, const uint8_t *data,
                                                uint32_t len, uint64_t monotonic_ms,
                                                uint64_t wall_ms);
int32_t shimmer_host_core_smartdock_tick(ShimmerSmartDock *base, uint64_t monotonic_ms,
                                             uint64_t wall_ms);
/* reason: UTF-8, NUL-terminated, or NULL */
int32_t shimmer_host_core_smartdock_link_lost(ShimmerSmartDock *base, const char *reason,
                                                  uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_smartdock_read_occupancy(ShimmerSmartDock *base,
                                                       uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_smartdock_read_active_slot(ShimmerSmartDock *base,
                                                         uint64_t monotonic_ms, uint64_t wall_ms);
/* slot from 1 (SHIMMER_ERROR_ARGUMENT past 255); access SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD or
   SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD (SHIMMER_ERROR_ARGUMENT for another) */
int32_t shimmer_host_core_smartdock_select_slot(ShimmerSmartDock *base, uint32_t slot,
                                                    int32_t access, uint64_t monotonic_ms,
                                                    uint64_t wall_ms);
int32_t shimmer_host_core_smartdock_disconnect_all_slots(ShimmerSmartDock *base,
                                                             uint64_t monotonic_ms,
                                                             uint64_t wall_ms);
/* Queries */
int32_t shimmer_host_core_smartdock_state(ShimmerSmartDock *base);
/* Monotonic ms, or -1: none */
int64_t shimmer_host_core_smartdock_next_deadline(ShimmerSmartDock *base);
/* A SHIMMER_DEVICE_ item of the base's version, HARDWARE_VERSION to FIRMWARE_INTERNAL; -1 before
   SDV$ is answered, or for another item */
int32_t shimmer_host_core_smartdock_base(ShimmerSmartDock *base, int32_t item);
/* 15 or 6 once identified, else 0 */
int32_t shimmer_host_core_smartdock_slot_count(ShimmerSmartDock *base);
/* Output: writes first, then events */
const uint8_t *shimmer_host_core_smartdock_next_write(ShimmerSmartDock *base, uint32_t *len);
int32_t shimmer_host_core_smartdock_next_event(ShimmerSmartDock *base);
/* -1: not STATE_CHANGED */
int32_t shimmer_host_core_smartdock_event_state(ShimmerSmartDock *base);
/* NULL: no text */
const char *shimmer_host_core_smartdock_event_text(ShimmerSmartDock *base);
/* NULL: no values */
const double *shimmer_host_core_smartdock_event_values(ShimmerSmartDock *base,
                                                           uint32_t *count);

/* A Verisense on one link (ABI 20, above) */
typedef struct ShimmerVerisenseSession ShimmerVerisenseSession;
typedef struct ShimmerVerisenseConnectRetry ShimmerVerisenseConnectRetry;

#define SHIMMER_EVENT_VERISENSE_READY 25       /* verisense_session_production_field_*, _operational */
#define SHIMMER_EVENT_VERISENSE_RESULT 26      /* event_values [request, complete], event_text */
#define SHIMMER_EVENT_VERISENSE_STREAM 27      /* verisense_session_event_bytes */
#define SHIMMER_EVENT_VERISENSE_SYNC_DATA 28   /* event_values [index], verisense_session_event_bytes */
#define SHIMMER_EVENT_VERISENSE_SYNC_RESULT 29 /* event_values [complete, payloads], event_text */

/* A VERISENSE_RESULT's request, its first value */
#define SHIMMER_VERISENSE_SESSION_START_STREAMING 0
#define SHIMMER_VERISENSE_SESSION_STOP_STREAMING 1
#define SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG 2
/* An ERROR's cause, its value */
#define SHIMMER_VERISENSE_CAUSE_TIMEOUT 0          /* a reply did not come in its time */
#define SHIMMER_VERISENSE_CAUSE_LINK_LOST 1
#define SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY 2 /* a reply of another property */
#define SHIMMER_VERISENSE_CAUSE_REFUSED 3          /* an answer the session cannot go on from */
/* What verisense_connect_retry_failed says to do */
#define SHIMMER_VERISENSE_RETRY_GIVE_UP 0
#define SHIMMER_VERISENSE_RETRY_AGAIN 1
#define SHIMMER_VERISENSE_RETRY_CANCELLED 2
#define SHIMMER_VERISENSE_CONNECT_RETRIES 2 /* the hosts' default */

ShimmerVerisenseSession *shimmer_host_core_verisense_session_new(void);
void shimmer_host_core_verisense_session_free(ShimmerVerisenseSession *session); /* NULL is ignored */
/* Input */
int32_t shimmer_host_core_verisense_session_connect(ShimmerVerisenseSession *session,
                                                       uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_session_receive(ShimmerVerisenseSession *session,
                                                       const uint8_t *data, uint32_t len,
                                                       uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_session_tick(ShimmerVerisenseSession *session,
                                                    uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_session_link_lost(ShimmerVerisenseSession *session,
                                                         uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_session_start_streaming(ShimmerVerisenseSession *session,
                                                               uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_session_stop_streaming(ShimmerVerisenseSession *session,
                                                              uint64_t monotonic_ms);
/* An operational configuration's bytes, as verisense_config_bytes gives them */
int32_t shimmer_host_core_verisense_session_write_operational_config(
    ShimmerVerisenseSession *session, const uint8_t *data, uint32_t len, uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_session_sync(ShimmerVerisenseSession *session,
                                                    uint64_t monotonic_ms);
/* Queries */
int32_t shimmer_host_core_verisense_session_state(ShimmerVerisenseSession *session);
/* Monotonic ms, or -1: none */
int64_t shimmer_host_core_verisense_session_next_deadline(ShimmerVerisenseSession *session);
/* The production configuration's fields, as verisense_parse_payload's record 0; 0, NULL or NaN out
   of range, before the bootstrap has read it, or where it is erased. Text NULL for a number,
   number NaN for text */
uint32_t shimmer_host_core_verisense_session_production_field_count(ShimmerVerisenseSession *session);
const char *shimmer_host_core_verisense_session_production_field_key(ShimmerVerisenseSession *session,
                                                                        uint32_t i);
double shimmer_host_core_verisense_session_production_field_number(ShimmerVerisenseSession *session,
                                                                      uint32_t i);
const char *shimmer_host_core_verisense_session_production_field_text(ShimmerVerisenseSession *session,
                                                                         uint32_t i);
/* The operational configuration as last read or written; NULL with *len 0 before, or if erased */
const uint8_t *shimmer_host_core_verisense_session_operational(ShimmerVerisenseSession *session,
                                                                  uint32_t *len);
/* Output: writes first, then events */
const uint8_t *shimmer_host_core_verisense_session_next_write(ShimmerVerisenseSession *session,
                                                                 uint32_t *len);
/* 1 if the write next_write last gave is made with response, 0 without; -1 after none */
int32_t shimmer_host_core_verisense_session_write_with_response(ShimmerVerisenseSession *session);
int32_t shimmer_host_core_verisense_session_next_event(ShimmerVerisenseSession *session);
/* -1: not STATE_CHANGED */
int32_t shimmer_host_core_verisense_session_event_state(ShimmerVerisenseSession *session);
/* NULL: no text */
const char *shimmer_host_core_verisense_session_event_text(ShimmerVerisenseSession *session);
/* NULL: no values */
const double *shimmer_host_core_verisense_session_event_values(ShimmerVerisenseSession *session,
                                                                  uint32_t *count);
/* NULL: not VERISENSE_STREAM, VERISENSE_SYNC_DATA, or from ABI 23 VERISENSE_CALIBRATION or
   VERISENSE_DEBUG_REPLY */
const uint8_t *shimmer_host_core_verisense_session_event_bytes(ShimmerVerisenseSession *session,
                                                                  uint32_t *len);

/* retries after the first attempt */
ShimmerVerisenseConnectRetry *shimmer_host_core_verisense_connect_retry_new(uint32_t retries);
void shimmer_host_core_verisense_connect_retry_free(ShimmerVerisenseConnectRetry *retry); /* NULL is ignored */
int32_t shimmer_host_core_verisense_connect_retry_begin(ShimmerVerisenseConnectRetry *retry);
int32_t shimmer_host_core_verisense_connect_retry_cancel(ShimmerVerisenseConnectRetry *retry);
/* cause: SHIMMER_VERISENSE_CAUSE_*, or -1 for another failure. A SHIMMER_VERISENSE_RETRY_ */
int32_t shimmer_host_core_verisense_connect_retry_failed(ShimmerVerisenseConnectRetry *retry,
                                                            int32_t cause);
/* After AGAIN: the retry about to be made, from 1, and why; 0 and NULL otherwise */
uint32_t shimmer_host_core_verisense_connect_retry_again(ShimmerVerisenseConnectRetry *retry);
const char *shimmer_host_core_verisense_connect_retry_reason(ShimmerVerisenseConnectRetry *retry);

/* A Verisense's firmware update (ABI 20, above) */
typedef struct ShimmerVerisenseDfu ShimmerVerisenseDfu;
typedef struct ShimmerVerisenseDfuAttempts ShimmerVerisenseDfuAttempts;

#define SHIMMER_VERISENSE_DFU_STEP_NONE 0
#define SHIMMER_VERISENSE_DFU_STEP_WRITE 1    /* [id, channel]; step_bytes */
#define SHIMMER_VERISENSE_DFU_STEP_PROGRESS 2 /* [object, sent, total] */
#define SHIMMER_VERISENSE_DFU_STEP_STATUS 3   /* step_text */
#define SHIMMER_VERISENSE_DFU_STEP_LOG 4      /* step_text */
#define SHIMMER_VERISENSE_DFU_STEP_FINISHED 5 /* [complete, cancelled, transient, result or -1,
                                                 extended error or -1, firmware bytes]; step_text */
/* A WRITE's channel */
#define SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL 0
#define SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT 1 /* with response */
#define SHIMMER_VERISENSE_DFU_CHANNEL_PACKET 2        /* without response */
#define SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS 3    /* with response */
/* A PROGRESS's object */
#define SHIMMER_VERISENSE_DFU_OBJECT_INIT 0
#define SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE 1
/* verisense_dfu_new's transport */
#define SHIMMER_VERISENSE_DFU_SERIAL 0
#define SHIMMER_VERISENSE_DFU_BLE 1
#define SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS 10 /* the hosts' default */
/* verisense_dfu_attempts_new's stage */
#define SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE 0 /* drop the link and connect again before another */
#define SHIMMER_VERISENSE_DFU_STAGE_TRANSFER 1       /* connect to the bootloader again; it goes on from what it holds */
#define SHIMMER_VERISENSE_DFU_ATTEMPTS 3             /* the hosts' default, the first included */
#define SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS 2000

/* transport SHIMMER_VERISENSE_DFU_SERIAL or _BLE (write_size, packet_gap_ms: BLE only); ping_id a
   byte; object_attempts and request_timeout_ms 0 for the library's. NULL for another transport, a
   ping_id past 255, or a NULL pointer with a length */
ShimmerVerisenseDfu *shimmer_host_core_verisense_dfu_new(int32_t transport, uint32_t write_size,
                                                            uint32_t packet_gap_ms,
                                                            const uint8_t *init, uint32_t init_len,
                                                            const uint8_t *image, uint32_t image_len,
                                                            uint32_t ping_id, uint32_t object_attempts,
                                                            uint32_t request_timeout_ms);
ShimmerVerisenseDfu *shimmer_host_core_verisense_dfu_new_buttonless(void);
void shimmer_host_core_verisense_dfu_free(ShimmerVerisenseDfu *dfu); /* NULL is ignored */
int32_t shimmer_host_core_verisense_dfu_start(ShimmerVerisenseDfu *dfu, uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_dfu_received(ShimmerVerisenseDfu *dfu, const uint8_t *data,
                                                    uint32_t len, uint64_t monotonic_ms);
/* ok: 1 if the write was made */
int32_t shimmer_host_core_verisense_dfu_written(ShimmerVerisenseDfu *dfu, uint32_t id, uint32_t ok,
                                                   uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_dfu_link_lost(ShimmerVerisenseDfu *dfu, uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_dfu_cancel(ShimmerVerisenseDfu *dfu, uint64_t monotonic_ms);
int32_t shimmer_host_core_verisense_dfu_tick(ShimmerVerisenseDfu *dfu, uint64_t monotonic_ms);
/* -1 for none */
int64_t shimmer_host_core_verisense_dfu_next_deadline(ShimmerVerisenseDfu *dfu);
/* 0 before the bootloader's MTU over USB, and for the buttonless entry */
uint32_t shimmer_host_core_verisense_dfu_write_size(ShimmerVerisenseDfu *dfu);
/* SHIMMER_VERISENSE_DFU_STEP_* */
int32_t shimmer_host_core_verisense_dfu_next_step(ShimmerVerisenseDfu *dfu);
const double *shimmer_host_core_verisense_dfu_step_values(ShimmerVerisenseDfu *dfu, uint32_t *count);
const uint8_t *shimmer_host_core_verisense_dfu_step_bytes(ShimmerVerisenseDfu *dfu, uint32_t *len);
const char *shimmer_host_core_verisense_dfu_step_text(ShimmerVerisenseDfu *dfu);

/* total: the attempts, the first included, at least 1. NULL for another stage */
ShimmerVerisenseDfuAttempts *shimmer_host_core_verisense_dfu_attempts_new(int32_t stage,
                                                                             uint32_t total);
void shimmer_host_core_verisense_dfu_attempts_free(ShimmerVerisenseDfuAttempts *attempts); /* NULL is ignored */
uint32_t shimmer_host_core_verisense_dfu_attempts_total(ShimmerVerisenseDfuAttempts *attempts);
/* The attempt being made, 1 at first */
uint32_t shimmer_host_core_verisense_dfu_attempts_attempt(ShimmerVerisenseDfuAttempts *attempts);
/* FINISHED's first three values: the attempt to make next, or 0 for none */
uint32_t shimmer_host_core_verisense_dfu_attempts_failed(ShimmerVerisenseDfuAttempts *attempts,
                                                            uint32_t complete, uint32_t cancelled,
                                                            uint32_t transient);
/* NULL after failed gave none */
const char *shimmer_host_core_verisense_dfu_attempts_status(ShimmerVerisenseDfuAttempts *attempts);
/* A reply's header to WRITE_DFU_MODE over USB: 1 if it says the update goes over BLE, else 0 */
int32_t shimmer_host_core_verisense_usb_dfu_refused(int32_t header);

/* A Verisense's calibration blob (ABI 20, above) */
typedef struct ShimmerVerisenseCalibration ShimmerVerisenseCalibration;

/* The calibration sensors' IDs */
#define SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL 37
#define SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO 38
#define SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL 39
#define SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL 40
#define SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO 41
#define SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG 42

/* Holding no blob */
ShimmerVerisenseCalibration *shimmer_host_core_verisense_calibration_new(void);
void shimmer_host_core_verisense_calibration_free(ShimmerVerisenseCalibration *calibration); /* NULL is ignored */
/* SHIMMER_OK, or SHIMMER_ERROR_REFUSED (verisense_calibration_refusal), holding none */
int32_t shimmer_host_core_verisense_calibration_parse(ShimmerVerisenseCalibration *calibration,
                                                         const uint8_t *data, uint32_t len);
int32_t shimmer_host_core_verisense_calibration_seed(ShimmerVerisenseCalibration *calibration,
                                                        uint32_t hardware_major,
                                                        uint32_t hardware_minor,
                                                        uint32_t firmware_major,
                                                        uint32_t firmware_minor,
                                                        uint32_t firmware_internal);
/* Why the last parse was refused; empty after one that was not */
const char *shimmer_host_core_verisense_calibration_refusal(ShimmerVerisenseCalibration *calibration);
/* NULL with *len 0 when holding none */
const uint8_t *shimmer_host_core_verisense_calibration_bytes(ShimmerVerisenseCalibration *calibration,
                                                                uint32_t *len);
/* 7: the format version, hardware major and minor, firmware major, minor and internal, reserved */
const double *shimmer_host_core_verisense_calibration_values(ShimmerVerisenseCalibration *calibration,
                                                                uint32_t *count);
uint32_t shimmer_host_core_verisense_calibration_block_count(ShimmerVerisenseCalibration *calibration);
/* 4: the sensor ID, range, quality and time (s since 1970, 0 a default); NULL out of range */
const double *shimmer_host_core_verisense_calibration_block_values(
    ShimmerVerisenseCalibration *calibration, uint32_t i, uint32_t *count);
const uint8_t *shimmer_host_core_verisense_calibration_block_data(
    ShimmerVerisenseCalibration *calibration, uint32_t i, uint32_t *len);
/* 15: bias 3, sensitivity 3, alignment 9 by rows; NULL where the blob has none */
const double *shimmer_host_core_verisense_calibration_imu(ShimmerVerisenseCalibration *calibration,
                                                             uint32_t sensor_id, uint32_t range,
                                                             uint32_t *count);
/* 0 to 65535 */
int32_t shimmer_host_core_verisense_calibration_crc(const uint8_t *data, uint32_t len);
uint32_t shimmer_host_core_verisense_calibration_sensor_count(uint32_t hardware_major,
                                                                 uint32_t hardware_minor);
/* -1 out of range */
int32_t shimmer_host_core_verisense_calibration_sensor(uint32_t hardware_major,
                                                          uint32_t hardware_minor, uint32_t i);
/* 1 or 0 */
int32_t shimmer_host_core_verisense_calibration_firmware_has_blob(uint32_t firmware_major,
                                                                     uint32_t firmware_minor,
                                                                     uint32_t firmware_internal);
/* A copy of the blob; NULL, or a handle holding none, for the defaults */
int32_t shimmer_host_core_verisense_stream_set_calibration(ShimmerVerisenseStream *stream,
                                                              ShimmerVerisenseCalibration *calibration);
/* For the files read from now on, and read again by recover_rtc */
int32_t shimmer_host_core_verisense_files_set_calibration(ShimmerVerisenseFiles *files,
                                                             ShimmerVerisenseCalibration *calibration);

/* The Verisense factory test report (ABI 20, above): read with the factory_test_report_ calls */
ShimmerFactoryTestReport *shimmer_host_core_verisense_factory_test_report_parse(const char *text);

/* The event channel and audio recording (ABI 22, above) */
#define SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT 30  /* event_values [complete, enabled], event_text */
#define SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD 31 /* event_values [type, flags, sequence number, ticks, channel, state, dropped], event_text */
#define SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS 32 /* event_values [inputs enabled, streaming, file open, file error, TTL armed, TTL throttled, state, next sequence number, dropped this session, lost on the link], event_text */
#define SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT 33 /* event_values [1 yes, 0 no, -1 not finished], event_text */
#define SHIMMER_EVENT_LOGANDSTREAM_AUDIO_STATUS 34 /* event_values [version, mode, state, fault, seconds, silence samples, escape drains, write errors, ADF errors, ADF saturation, fingerprint chunks, chunks skipped], event_text */

/* ABI 22: each from READY or while streaming (its ACK taken from between two packets; not while a
   stream starts or stops), ending with an EVENT_STREAM_RESULT */
int32_t shimmer_host_core_logandstream_probe_event_channel(ShimmerLogAndStream *protocol,
                                                 uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 22. enabled: non-zero to opt in, 0 to opt out */
int32_t shimmer_host_core_logandstream_set_event_stream(ShimmerLogAndStream *protocol, uint32_t enabled,
                                              uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 22: an EVENT_CHANNEL_STATUS, or a DISCARDED where the device has not said it has the event
   channel */
int32_t shimmer_host_core_logandstream_read_event_channel_status(ShimmerLogAndStream *protocol,
                                                       uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 22: an AUDIO_SUPPORT */
int32_t shimmer_host_core_logandstream_probe_audio(ShimmerLogAndStream *protocol, uint64_t monotonic_ms,
                                         uint64_t wall_ms);
/* ABI 22: an AUDIO_STATUS, or a DISCARDED where the device has not said it records audio */
int32_t shimmer_host_core_logandstream_read_audio_status(ShimmerLogAndStream *protocol,
                                               uint64_t monotonic_ms, uint64_t wall_ms);
/* ABI 22: whether the firmware has the event channel and configuration byte 232, as the device
   answered: 1 yes, 0 no, -1 not known yet (and for a NULL handle) */
int32_t shimmer_host_core_logandstream_event_channel(ShimmerLogAndStream *protocol);
/* ABI 22: whether the firmware records audio and has configuration byte 233, as probe_audio found:
   1 yes, 0 no, -1 not known yet (and for a NULL handle) */
int32_t shimmer_host_core_logandstream_audio(ShimmerLogAndStream *protocol);

/* Configuration bytes 232 and 233 (ABI 22, above) */
/* ABI 22: says whether the firmware the bytes are for has the event channel (on non-zero), which
   brings byte 232's settings in or takes them out. SHIMMER_OK; ignored for bytes too short */
int32_t shimmer_host_core_logandstream_config_set_event_channel(ShimmerLogAndStreamConfiguration *config, uint32_t on);
/* ABI 22: the same for audio recording and byte 233's settings. SHIMMER_OK; ignored on a Shimmer3 */
int32_t shimmer_host_core_logandstream_config_set_audio(ShimmerLogAndStreamConfiguration *config, uint32_t on);
/* ABI 22: the connected device's firmware's own checks made on the configuration. How many bytes
   it changed, 0 for none; SHIMMER_ERROR_ARGUMENT for a NULL handle */
int32_t shimmer_host_core_logandstream_config_apply_firmware_rules(ShimmerLogAndStream *protocol,
                                                         ShimmerLogAndStreamConfiguration *config);
/* ABI 22: 1 if a value of byte 233, or of its audio_mode setting, keeps raw audio (modes 2 and 3,
   by its bits 0-1), else 0; SHIMMER_ERROR_ARGUMENT for a value that is not a byte */
int32_t shimmer_host_core_logandstream_audio_mode_records_speech(uint32_t value);

/* What the configuration's device does with bytes 232 and 233 (ABI 45, above) */
#define SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES 1 /* the board passes presses to the firmware */
#define SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT 2       /* the board has the TTL input */
#define SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING 1 /* a press starts and stops logging */
#define SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS 2          /* it takes a double press */
#define SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES 4       /* every press recorded in the event file */
#define SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING 8 /* undocking starts logging */
#define SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED 16     /* nothing can start SD logging */
#define SHIMMER_LOGANDSTREAM_BUTTON_DISABLED 32             /* the button does nothing, its LED included */
/* ABI 45: SHIMMER_LOGANDSTREAM_BOARD_* or'd: both on every board but a Shimmer3R's SR48-6-0, which
   has neither (0). SHIMMER_ERROR_ARGUMENT for a NULL handle */
int32_t shimmer_host_core_logandstream_config_board_support(ShimmerLogAndStreamConfiguration *config);
/* ABI 45: the SHIMMER_LOGANDSTREAM_BUTTON_* that hold for byte 232 as it stands, or'd, as the
   firmware works them out with byte 217 and the board (0 for none). -1 without the event channel
   (and for a NULL handle) */
int32_t shimmer_host_core_logandstream_config_button_log_mode_behaviour(ShimmerLogAndStreamConfiguration *config);
/* ABI 45: from byte 233 as written and as read back: 1 the firmware has the sound-level channel (bit 4
   came back), 0 it has not (the firmware cleared it); -1 when the byte written did not set bit 4,
   which asks nothing, and for a value that is not a byte */
int32_t shimmer_host_core_logandstream_sound_level_supported_by_readback(uint32_t written, uint32_t read_back);
/* ABI 45: what a text setting becomes when it is set empty, UTF-8: device_name "Shimmer_" and the
   last four hex digits of the MAC address the bytes hold, trial_name "DefaultTrial". NULL for no
   such text setting. Valid until the next call to it */
const char *shimmer_host_core_logandstream_config_default_text(ShimmerLogAndStreamConfiguration *config,
                                                               const char *key);
/* ABI 45: 1 if the bytes were never written (the first six 0xFF, as erased memory reads), else 0;
   SHIMMER_ERROR_ARGUMENT for a NULL handle */
int32_t shimmer_host_core_logandstream_config_blank(ShimmerLogAndStreamConfiguration *config);

/* Calibrations apart from a device (ABI 46, above) */
typedef struct ShimmerLogAndStreamCalibrationCodec ShimmerLogAndStreamCalibrationCodec;

#define SHIMMER_LOGANDSTREAM_IMU_SHIMMER3 1         /* KXRB5-2042, MPU9150 and LSM303DLHC */
#define SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU 2 /* KXTC9-2050, MPU9250 and LSM303AHTR */
#define SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R 3        /* LSM6DSV, LIS2DW12, LIS2MDL, ADXL371, LIS3MDL */
/* ABI 46: a codec holding an empty dump (no version, no records) */
ShimmerLogAndStreamCalibrationCodec *shimmer_host_core_logandstream_calibration_codec_new(void);
void shimmer_host_core_logandstream_calibration_codec_free(ShimmerLogAndStreamCalibrationCodec *codec); /* NULL is ignored */
/* A dump read, in place of the one held: SHIMMER_OK (any bytes are read) */
int32_t shimmer_host_core_logandstream_calibration_codec_parse_dump(ShimmerLogAndStreamCalibrationCodec *codec,
                                                          const uint8_t *data, uint32_t len);
/* A new dump of a device's version, holding no records, in place of the one held. Numbers past
   their fields (2 bytes each for the first three, 1 each for minor and internal) are
   SHIMMER_ERROR_ARGUMENT */
int32_t shimmer_host_core_logandstream_calibration_codec_start_dump(ShimmerLogAndStreamCalibrationCodec *codec,
                                                          uint32_t hardware_version,
                                                          uint32_t firmware_identifier,
                                                          uint32_t firmware_major, uint32_t firmware_minor,
                                                          uint32_t firmware_internal);
/* Its 6 header values: its stated length (the bytes after the first two), then the hardware
   version, firmware identifier, and firmware major, minor and internal versions. Valid until the
   next call to it */
const double *shimmer_host_core_logandstream_calibration_codec_dump_header(ShimmerLogAndStreamCalibrationCodec *codec,
                                                                 uint32_t *count);
/* Its records, in their order: each one's sensor ID and range (-1 if out of range), its time (8
   bytes) and its calibration bytes (NULL if out of range or none). Valid until the dump changes */
uint32_t shimmer_host_core_logandstream_calibration_codec_record_count(ShimmerLogAndStreamCalibrationCodec *codec);
int32_t shimmer_host_core_logandstream_calibration_codec_record_sensor_id(ShimmerLogAndStreamCalibrationCodec *codec,
                                                                uint32_t i);
int32_t shimmer_host_core_logandstream_calibration_codec_record_range(ShimmerLogAndStreamCalibrationCodec *codec,
                                                            uint32_t i);
const uint8_t *shimmer_host_core_logandstream_calibration_codec_record_time(ShimmerLogAndStreamCalibrationCodec *codec,
                                                                 uint32_t i, uint32_t *len);
const uint8_t *shimmer_host_core_logandstream_calibration_codec_record_bytes(ShimmerLogAndStreamCalibrationCodec *codec,
                                                                  uint32_t i, uint32_t *len);
/* A record added after the others: time_len must be 8, and len at most 255; anything else is
   SHIMMER_ERROR_ARGUMENT */
int32_t shimmer_host_core_logandstream_calibration_codec_add_record(ShimmerLogAndStreamCalibrationCodec *codec,
                                                          uint32_t sensor_id, uint32_t range,
                                                          const uint8_t *time, uint32_t time_len,
                                                          const uint8_t *data, uint32_t len);
/* The dump's bytes. Valid until the next call to it */
const uint8_t *shimmer_host_core_logandstream_calibration_codec_dump(ShimmerLogAndStreamCalibrationCodec *codec,
                                                           uint32_t *len);
/* A 21-byte record's 15 values (offset 3, sensitivity 3, alignment 9 by rows), its sensitivities
   divided by sensitivity_scale; NULL for a record that holds none (shorter than 21 bytes, all 0xFF
   or all zero) and for a scale that is not a positive number. Valid until the next of it and
   calibration_codec_default */
const double *shimmer_host_core_logandstream_calibration_codec_parse_record(ShimmerLogAndStreamCalibrationCodec *codec,
                                                                  const uint8_t *data, uint32_t len,
                                                                  double sensitivity_scale, uint32_t *count);
/* A 21-byte record from offset[3], sensitivity[3] and alignment[9] by rows (the doubles need not
   be aligned), its sensitivities times sensitivity_scale; NULL for a scale that is not a positive
   number. Valid until the next call to it */
const uint8_t *shimmer_host_core_logandstream_calibration_codec_record(ShimmerLogAndStreamCalibrationCodec *codec,
                                                             const double *offset, const double *sensitivity,
                                                             const double *alignment, double sensitivity_scale,
                                                             uint32_t *len);
/* A sensor's 15 default values at a range, for the range default_calibration_range gives; NULL for
   an IMU that does not have the sensor. Valid until the next of it and calibration_codec_parse_record */
const double *shimmer_host_core_logandstream_calibration_codec_default(ShimmerLogAndStreamCalibrationCodec *codec,
                                                             int32_t imu, uint32_t sensor_id, uint32_t range,
                                                             uint32_t *count);
/* ABI 46: the ranges a sensor of an IMU has defaults for, bit r for range r; 0 for none */
uint32_t shimmer_host_core_logandstream_default_calibration_ranges(int32_t imu, uint32_t sensor_id);
/* ABI 46: the range whose defaults apply at a range: that range if it has them, else the sensor's
   default range (its lowest); -1 for a sensor the IMU does not have */
int32_t shimmer_host_core_logandstream_default_calibration_range(int32_t imu, uint32_t sensor_id, uint32_t range);
/* ABI 46: what a sensor's records divide their sensitivities by: 100 for a gyro, 1 for the other
   inertial sensors; -1 for a sensor ID that is not an inertial sensor's */
int32_t shimmer_host_core_logandstream_calibration_sensitivity_scale(uint32_t sensor_id);
/* ABI 46: its calibrated units, the Java driver's ("m/(s^2)", "deg/s", "local_flux"); NULL for a
   sensor ID that is not an inertial sensor's. The text lasts as long as the library */
const char *shimmer_host_core_logandstream_calibration_unit(uint32_t sensor_id);

/* The files written beside a data file (ABI 22, above) */
typedef struct ShimmerFileRecords ShimmerFileRecords;

/* ABI 22: an event file, whole. NULL only for a NULL pointer with a length; a file that does not
   read gives a handle whose file_records_refusal says why. Free it with file_records_free */
ShimmerFileRecords *shimmer_host_core_logandstream_event_file_parse(const uint8_t *data, uint32_t len);
/* ABI 22: an audio WAV's header, from the file's first 512 bytes or more. file_length: the whole
   file's length in bytes, or 0 where it is not known */
ShimmerFileRecords *shimmer_host_core_logandstream_audio_wav_header_parse(const uint8_t *data, uint32_t len,
                                                                uint64_t file_length);
/* ABI 22: an audio fingerprint file, whole */
ShimmerFileRecords *shimmer_host_core_logandstream_audio_fingerprint_file_parse(const uint8_t *data,
                                                                      uint32_t len);
void shimmer_host_core_file_records_free(ShimmerFileRecords *records); /* NULL is ignored */
/* ABI 22: why the file does not read; NULL for one that does */
const char *shimmer_host_core_file_records_refusal(ShimmerFileRecords *records);
/* ABI 22: 1 (the header) and one per record read; 0 for a file that does not read */
uint32_t shimmer_host_core_file_records_record_count(ShimmerFileRecords *records);
/* ABI 22. As a factory test report's: 0, NULL or NaN out of range; text NULL for a number, number
   NaN for text */
uint32_t shimmer_host_core_file_records_field_count(ShimmerFileRecords *records,
                                                       uint32_t record);
const char *shimmer_host_core_file_records_field_key(ShimmerFileRecords *records,
                                                        uint32_t record, uint32_t i);
double shimmer_host_core_file_records_field_number(ShimmerFileRecords *records, uint32_t record,
                                                      uint32_t i);
const char *shimmer_host_core_file_records_field_text(ShimmerFileRecords *records,
                                                         uint32_t record, uint32_t i);

/* ABI 22: sd_companion_path's extension for none: a folder, or a kind whose files have none */
#define SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION (-1)

/* ABI 22: how many kinds of file the firmware writes beside a data file (2) */
uint32_t shimmer_host_core_logandstream_sd_companion_kind_count(void);
/* ABI 22: a kind's name, the root of its tree on the card ("events", "audio"); NULL out of range.
   It lasts as long as the library */
const char *shimmer_host_core_logandstream_sd_companion_kind_name(uint32_t kind);
/* ABI 22: how many extensions a kind's files have, one file each: 0 for the event file, which has
   the data file's own name, and out of range */
uint32_t shimmer_host_core_logandstream_sd_companion_extension_count(uint32_t kind);
/* ABI 22: a kind's extension, with its dot (".WAV"); NULL out of range. It lasts as long as the
   library */
const char *shimmer_host_core_logandstream_sd_companion_extension(uint32_t kind, uint32_t i);
/* ABI 22: a data path's companion of a kind. extension: an index into the kind's extensions for a
   file's companion file, or SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION. NULL when data_path is not under
   data/, for a kind or an extension out of range, and for a NULL string. Valid until the next
   call to this function */
const char *shimmer_host_core_logandstream_sd_companion_path(ShimmerLogAndStream *protocol,
                                                   const char *data_path, uint32_t kind,
                                                   int32_t extension);
/* ABI 22: the data path a companion path belongs with; NULL when path is under no kind's root,
   and for a NULL string. Valid until the next call to this function */
const char *shimmer_host_core_logandstream_sd_data_path_for_companion(ShimmerLogAndStream *protocol,
                                                            const char *path);
/* ABI 22: an SD header's byte 225, configuration byte 232 as the firmware acted on it for the
   file, raw (0xFF from firmware before the field); -1 until the header is read */
int32_t shimmer_host_core_logandstream_sd_data_file_button_log_mode(ShimmerLogAndStreamSdDataFile *file);
/* ABI 22: a Shimmer3R SD header's byte 226, configuration byte 233 likewise; -1 until the header
   is read, and for a Shimmer3 */
int32_t shimmer_host_core_logandstream_sd_data_file_audio_mode(ShimmerLogAndStreamSdDataFile *file);
/* ABI 30: what to tell a person about the file header's calibrations, as calibration_warning_count
   and the rest for a connection; 0 until the header is read */
uint32_t shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(ShimmerLogAndStreamSdDataFile *file);
const char *shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(ShimmerLogAndStreamSdDataFile *file,
                                                                      uint32_t i);
const char *shimmer_host_core_logandstream_sd_data_file_calibration_warning(ShimmerLogAndStreamSdDataFile *file, uint32_t i);
/* ABI 22: the same of the session's last file whose header was accepted */
int32_t shimmer_host_core_logandstream_sd_session_button_log_mode(ShimmerLogAndStreamSdSession *session);
int32_t shimmer_host_core_logandstream_sd_session_audio_mode(ShimmerLogAndStreamSdSession *session);

/* A Verisense session's operations (ABI 23, above) */
#define SHIMMER_EVENT_VERISENSE_CALIBRATION 35 /* event_values [blocks, or -1], verisense_session_event_bytes */
#define SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED 36 /* event_values [failure, support 1, 0 or -1] */
#define SHIMMER_EVENT_VERISENSE_DEBUG_REPLY 37 /* event_values [command], verisense_session_event_bytes */
#define SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS 38 /* event_values: the bank indexes that fail */
#define SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT 39 /* event_text: the report's next part */
#define SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT 40 /* event_values [outcome], event_text: the report */
#define SHIMMER_EVENT_VERISENSE_OPERATION_RESULT 41 /* event_values [operation, complete, command, test or -1], event_text */

/* A VERISENSE_OPERATION_RESULT's operation, its first value */
#define SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION 0
#define SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION 1
#define SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST 2
#define SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST 3
#define SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND 4 /* its third value the command */
#define SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT 5
#define SHIMMER_VERISENSE_OPERATION_WRITE_PRODUCTION_CONFIG 6 /* ABI 53, as those below */
#define SHIMMER_VERISENSE_OPERATION_HARDWARE_TEST 7 /* complete if it passed; its third value the test */
#define SHIMMER_VERISENSE_OPERATION_ENTER_DFU_MODE 8
#define SHIMMER_VERISENSE_OPERATION_THROUGHPUT_TEST 9
#define SHIMMER_VERISENSE_OPERATION_UPLOAD_HUB_FIRMWARE 10
/* Why the PPG LED test did not pass, a VERISENSE_PPG_LED_TEST_FAILED's first value */
#define SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS 0     /* refused on a board with a MAX86xxx */
#define SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED 1 /* refused on a board without one: not a fault */
#define SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE 2   /* no reply in 3 s: no verdict */
#define SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN 3       /* refused on a board not known, or the link lost */
/* The debug commands, each the firmware's debug mode */
#define SHIMMER_VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE 0x02 /* refused by the firmware */
#define SHIMMER_VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH 0x04    /* refused by the firmware */
#define SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1 0x05 /* refused by the firmware */
#define SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2 0x06 /* refused by the firmware */
#define SHIMMER_VERISENSE_DEBUG_ERASE_OPERATIONAL_CONFIG 0x07 /* ABI 53 */
#define SHIMMER_VERISENSE_DEBUG_ERASE_PRODUCTION_CONFIG 0x08  /* ABI 53: the unit's ID, name and passkey */
#define SHIMMER_VERISENSE_DEBUG_CLEAR_PENDING_EVENTS 0x09     /* ABI 53 */
#define SHIMMER_VERISENSE_DEBUG_ERASE_LOGGED_DATA 0x0A        /* ABI 53: all of it, for good; waited for 60 s */
#define SHIMMER_VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE 0x0C   /* erases the logged data; answered */
#define SHIMMER_VERISENSE_DEBUG_LED_TEST 0x0D                 /* arg0: the status LED, 0xFF all off */
#define SHIMMER_VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS 0x0F /* answered; waited for 5 minutes */
#define SHIMMER_VERISENSE_DEBUG_POWER_PROFILER 0x11           /* run once the link closes */
#define SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET 0x13             /* made when the link next closes */
#define SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST 0x14 /* arg0: loops; arg1: stage interval, ms */
#define SHIMMER_VERISENSE_DEBUG_DELETE_ALL_BONDS 0x15         /* every bonded host must pair again */
#define SHIMMER_VERISENSE_DEBUG_RETIRE_FLASH_BLOCK 0x19 /* ABI 53: arg0: a bank; its block erased, and never used again */
#define SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST 4 /* the most bank indexes the check's reply holds */
#define SHIMMER_VERISENSE_REPORT_QUIET_MS 120000   /* the factory test report's quiet period by default */
#define SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS 1000 /* and the shortest it takes */

/* ABI 23: each from READY, ending with one VERISENSE_OPERATION_RESULT */
int32_t shimmer_host_core_verisense_session_read_calibration(ShimmerVerisenseSession *session,
                                                                uint64_t monotonic_ms);
/* ABI 23: a blob's bytes, as verisense_calibration_bytes or a VERISENSE_CALIBRATION gives them */
int32_t shimmer_host_core_verisense_session_write_calibration(ShimmerVerisenseSession *session,
                                                                 const uint8_t *data, uint32_t len,
                                                                 uint64_t monotonic_ms);
/* ABI 23. start: non-zero to light the LEDs, 0 to turn them off */
int32_t shimmer_host_core_verisense_session_max86xxx_led_test(ShimmerVerisenseSession *session,
                                                                 uint32_t start,
                                                                 uint64_t monotonic_ms);
/* ABI 23. command: a SHIMMER_VERISENSE_DEBUG_*; arg0 and arg1 as it says (0 to 255 for the LED,
   0 to 65535 each for the power-consumption test and a bank), else ignored. SHIMMER_ERROR_ARGUMENT for
   another code or an argument out of range */
int32_t shimmer_host_core_verisense_session_debug_command(ShimmerVerisenseSession *session,
                                                             uint32_t command, uint32_t arg0,
                                                             uint32_t arg1, uint64_t monotonic_ms);
/* ABI 23. The board's hardware major and minor (0 to 255) and internal version (0 to 65535), the
   suite (0 to 3; another, up to 255, ends with the result unsent), and the quiet period.
   SHIMMER_ERROR_ARGUMENT for a number out of range */
int32_t shimmer_host_core_verisense_session_run_factory_test_report(
    ShimmerVerisenseSession *session, uint32_t hardware_major, uint32_t hardware_minor,
    uint32_t hardware_internal, uint32_t suite, uint64_t quiet_ms, uint64_t monotonic_ms);

/* A Verisense session's operations for production and service (ABI 53, above) */
#define SHIMMER_EVENT_VERISENSE_THROUGHPUT 63 /* event_values [bytes, chunks, elapsed ms, bytes a second] */
#define SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_PROGRESS 64 /* event_values [page, pages] */
#define SHIMMER_EVENT_VERISENSE_HUB_FIRMWARE_VERSION 65  /* event_text: what the hub now runs */
/* The link a session runs over */
#define SHIMMER_VERISENSE_LINK_BLE 0
#define SHIMMER_VERISENSE_LINK_USB 1
/* The single hardware tests, each the firmware's own number */
#define SHIMMER_VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_1 0x01
#define SHIMMER_VERISENSE_HARDWARE_TEST_SHORT_TERM_FLASH_2 0x02
#define SHIMMER_VERISENSE_HARDWARE_TEST_LONG_TERM_FLASH 0x03 /* erases a block of the logged data */
#define SHIMMER_VERISENSE_HARDWARE_TEST_EEPROM 0x04
#define SHIMMER_VERISENSE_HARDWARE_TEST_ACCEL1 0x05 /* the LIS2DW12 */
#define SHIMMER_VERISENSE_HARDWARE_TEST_BATTERY_VOLTAGE 0x06
#define SHIMMER_VERISENSE_HARDWARE_TEST_USB_POWER 0x07   /* fails on a unit not plugged in */
#define SHIMMER_VERISENSE_HARDWARE_TEST_GYRO_ACCEL2 0x08 /* the LSM6DS3 */
#define SHIMMER_VERISENSE_HARDWARE_TEST_PPG 0x09         /* the MAX86xxx */
#define SHIMMER_VERISENSE_HARDWARE_TEST_BIOZ 0x0B        /* the MAX30002 */
#define SHIMMER_VERISENSE_HARDWARE_TEST_ALL 0xFF /* each in turn, to the first that fails; erases as LONG_TERM_FLASH */
#define SHIMMER_VERISENSE_THROUGHPUT_MAX_DURATION_MS 60000

/* ABI 53: nothing done where no factory test report is under way */
int32_t shimmer_host_core_verisense_session_stop_factory_test_report(
    ShimmerVerisenseSession *session, uint64_t monotonic_ms);
/* ABI 53: 11 to 56 bytes, as verisense_build_production_config builds one */
int32_t shimmer_host_core_verisense_session_write_production_config(
    ShimmerVerisenseSession *session, const uint8_t *data, uint32_t len, uint64_t monotonic_ms);
/* ABI 53. test: a SHIMMER_VERISENSE_HARDWARE_TEST_*; the board's hardware version as
   verisense_session_run_factory_test_report takes it. SHIMMER_ERROR_ARGUMENT for another test (the
   firmware answers one it has no code for as passed) or a number out of range */
int32_t shimmer_host_core_verisense_session_run_hardware_test(
    ShimmerVerisenseSession *session, uint32_t test, uint32_t hardware_major,
    uint32_t hardware_minor, uint32_t hardware_internal, uint64_t monotonic_ms);
/* ABI 53. link: a SHIMMER_VERISENSE_LINK_*, SHIMMER_ERROR_ARGUMENT for another */
int32_t shimmer_host_core_verisense_session_enter_dfu_mode(ShimmerVerisenseSession *session,
                                                           uint32_t link, uint64_t monotonic_ms);
/* ABI 53. duration_ms: 1 to 60000; 0 or a longer one ends with the result unsent, and one over
   65535 is SHIMMER_ERROR_ARGUMENT */
int32_t shimmer_host_core_verisense_session_run_throughput_test(ShimmerVerisenseSession *session,
                                                                uint32_t duration_ms,
                                                                uint64_t monotonic_ms);
/* ABI 53. data: a .msbl file; link: a SHIMMER_VERISENSE_LINK_*, SHIMMER_ERROR_ARGUMENT for another.
   The hub's application is erased at the start (above) */
int32_t shimmer_host_core_verisense_session_upload_hub_firmware(ShimmerVerisenseSession *session,
                                                                const uint8_t *data, uint32_t len,
                                                                uint32_t link,
                                                                uint64_t monotonic_ms);

/* A Verisense session's queries (ABI 51, above) */
#define SHIMMER_EVENT_VERISENSE_QUERY_RESULT 62 /* event_values [query, complete, answered], event_text, verisense_session_event_bytes */
#define SHIMMER_VERISENSE_QUERY_STATUS 0  /* the battery as measured once this connection */
#define SHIMMER_VERISENSE_QUERY_STATUS2 1 /* the battery measured afresh */
#define SHIMMER_VERISENSE_QUERY_TIME 2
#define SHIMMER_VERISENSE_QUERY_SET_TIME 3 /* time_ms; ACKed, no payload */
#define SHIMMER_VERISENSE_QUERY_BLE_LINK_PARAMETERS 4   /* firmware v1.04.023 on */
#define SHIMMER_VERISENSE_QUERY_BLE_LINK_OPTIMISATION 5 /* firmware v1.04.023 on */
#define SHIMMER_VERISENSE_QUERY_PENDING_EVENTS 6 /* ABI 53, as those below */
#define SHIMMER_VERISENSE_QUERY_EVENT_LOG 7      /* reading it empties it on the device */
#define SHIMMER_VERISENSE_QUERY_RECORD_BUFFER_DETAILS 8
#define SHIMMER_VERISENSE_QUERY_RWC_SCHEDULE 9
#define SHIMMER_VERISENSE_QUERY_FLASH_LOOKUP_TABLE 10 /* up to 50 KB, waited for 30 s */
#define SHIMMER_VERISENSE_QUERY_PRODUCTION_CONFIG 11  /* read again, the session's own then this one */
#define SHIMMER_VERISENSE_QUERY_OPERATIONAL_CONFIG 12 /* as the production one; its bytes the payload */

/* ABI 51. From READY, ending with one VERISENSE_QUERY_RESULT. query: a SHIMMER_VERISENSE_QUERY_*;
   time_ms: what SET_TIME sets, milliseconds since 1970, else ignored. SHIMMER_ERROR_ARGUMENT for
   another code */
int32_t shimmer_host_core_verisense_session_query(ShimmerVerisenseSession *session, uint32_t query,
                                                  int64_t time_ms, uint64_t monotonic_ms);

/* The button mode in two parts (ABI 23, above) */
#define SHIMMER_LOGANDSTREAM_BUTTON_MODE_LEGACY 0          /* as before: Start Logging On Button Press decides */
#define SHIMMER_LOGANDSTREAM_BUTTON_MODE_DISABLED 1
#define SHIMMER_LOGANDSTREAM_BUTTON_MODE_SINGLE_PRESS 2    /* a press starts and stops logging */
#define SHIMMER_LOGANDSTREAM_BUTTON_MODE_DOUBLE_PRESS 3    /* a double press starts and stops logging */
#define SHIMMER_LOGANDSTREAM_BUTTON_MODE_DOUBLE_RECORDED 4 /* a double press, and every press recorded */
#define SHIMMER_LOGANDSTREAM_BUTTON_MODE_RECORDED 5        /* every press recorded, logging untouched */
/* What a press does to logging */
#define SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_AS_BEFORE 0   /* Start Logging On Button Press decides (mode 0) */
#define SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_NONE 1        /* modes 1 and 5 */
#define SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_SINGLE_PRESS 2 /* mode 2 */
#define SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DOUBLE_PRESS 3 /* modes 3 and 4 */

/* ABI 23: 1 or 0, as the firmware reads the value (corrected first); SHIMMER_ERROR_ARGUMENT for a
   value that is not a byte */
int32_t shimmer_host_core_logandstream_button_mode_records_presses(uint32_t raw);
/* ABI 23: a SHIMMER_BUTTON_LOGGING_*; SHIMMER_ERROR_ARGUMENT for a value that is not a byte */
int32_t shimmer_host_core_logandstream_button_mode_logging(uint32_t raw);
/* ABI 23: a SHIMMER_BUTTON_MODE_*; SHIMMER_ERROR_REFUSED where the firmware has no mode for the
   two together, SHIMMER_ERROR_ARGUMENT for a logging that is not a SHIMMER_BUTTON_LOGGING_* */
int32_t shimmer_host_core_logandstream_join_button_mode(uint32_t records_presses, int32_t logging);
/* ABI 23: 1 or 0; SHIMMER_ERROR_ARGUMENT for a logging that is not a SHIMMER_BUTTON_LOGGING_* */
int32_t shimmer_host_core_logandstream_can_record_presses_with(int32_t logging);
/* ABI 23: the byte, corrected, with press recording on. user_button_enable: byte 217 bit 5,
   non-zero for on. SHIMMER_ERROR_ARGUMENT for a value that is not a byte */
int32_t shimmer_host_core_logandstream_with_press_recording(uint32_t raw, uint32_t user_button_enable);
/* ABI 23: the choices of what a press does, as before first: each one's SHIMMER_BUTTON_LOGGING_*
   (-1 out of range) and label (NULL out of range; it lasts as long as the library) */
uint32_t shimmer_host_core_logandstream_button_logging_option_count(void);
int32_t shimmer_host_core_logandstream_button_logging_option_value(uint32_t i);
const char *shimmer_host_core_logandstream_button_logging_option_label(uint32_t i);

/* ABI 24: the boards a host offers when it programs the SR number (above). hardware: 10 a
   Shimmer3R, any other value the Shimmer3's list. Each board's SR number (-1 out of range), name
   ("ECG/EMG/Resp") and label ("ECG/EMG/Resp (SR47)"), NULL out of range; the texts last as long as
   the library */
uint32_t shimmer_host_core_logandstream_sr_board_count(uint32_t hardware);
int32_t shimmer_host_core_logandstream_sr_board_id(uint32_t hardware, uint32_t i);
const char *shimmer_host_core_logandstream_sr_board_name(uint32_t hardware, uint32_t i);
const char *shimmer_host_core_logandstream_sr_board_label(uint32_t hardware, uint32_t i);

/* A Verisense host's utilities (ABI 23, above) */
#define SHIMMER_VERISENSE_BINARY_FILES_FOLDER "BinaryFiles"
#define SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER "CalibrationParameters"
#define SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER "SensorCalibration"

/* ABI 23. Each that takes a messages handle gives text valid until its next such call: NULL where
   it has none, for a NULL handle or string, and for a number out of its field's range;
   verisense_refusal says why where the library refused, and is empty otherwise */
/* The six-digit PIN from a unit's ID (trimmed, a leading "Verisense-" dropped); refused unless at
   least 8 hex digits are left */
const char *shimmer_host_core_verisense_pairing_pin(ShimmerVerisenseMessages *messages,
                                                       const char *unique_id);
/* "123456" for passkey ID "01"; NULL for any other. It lasts as long as the library */
const char *shimmer_host_core_verisense_default_passkey(const char *passkey_id);
/* part: 0 the prefix, 1 the passkey ID, 2 the ID. NULL for a name that is not one (fewer than
   three parts, or one empty) */
const char *shimmer_host_core_verisense_advertised_name_part(ShimmerVerisenseMessages *messages,
                                                                const char *name, uint32_t part);
/* NULL where a part, trimmed, is empty */
const char *shimmer_host_core_verisense_build_advertised_name(ShimmerVerisenseMessages *messages,
                                                                 const char *prefix,
                                                                 const char *passkey_id,
                                                                 const char *unique_id);
/* The last four hex digits of the name's last part, upper case; NULL where it has fewer */
const char *shimmer_host_core_verisense_mac_id_from_name(ShimmerVerisenseMessages *messages,
                                                            const char *name);
/* The last four hex digits anywhere in an ID or a name, upper case; empty where it has fewer */
const char *shimmer_host_core_verisense_device_file_tag(ShimmerVerisenseMessages *messages,
                                                           const char *id_or_name);
/* yyMMdd_HHmmss_00000.bin. first_payload_index: 0 to 65535 */
const char *shimmer_host_core_verisense_binary_file_name(ShimmerVerisenseMessages *messages,
                                                            int64_t upload_time_ms,
                                                            uint32_t first_payload_index);
/* yyMMdd_HHmmss_XXXX.calib. calibration_crc: 0 to 65535 (verisense_calibration_crc) */
const char *shimmer_host_core_verisense_calibration_file_name(ShimmerVerisenseMessages *messages,
                                                                 int64_t read_time_ms,
                                                                 uint32_t calibration_crc);
/* yyMMdd_HHmmss_<source>_00000.csv; refused for a source empty once trimmed */
const char *shimmer_host_core_verisense_parsed_csv_file_name(ShimmerVerisenseMessages *messages,
                                                                int64_t start_time_ms,
                                                                const char *data_source,
                                                                uint32_t first_payload_index);
/* i: 0 the trial's folder, 1 the participant's, 2 the sensor's, each trimmed; refused where any is
   empty, "." or "..", or holds a slash or a backslash */
const char *shimmer_host_core_verisense_sensor_folder(ShimmerVerisenseMessages *messages,
                                                         const char *trial_id,
                                                         const char *participant_id,
                                                         const char *sensor_unique_id, uint32_t i);
/* The name with " (n)" before its extension; refused for n under 2 */
const char *shimmer_host_core_verisense_duplicate_file_name(ShimmerVerisenseMessages *messages,
                                                               const char *file_name,
                                                               uint32_t duplicate_index);
/* The first of file_name and its duplicates from " (2)" up that is none of existing: the names
   already there, each UTF-8 and ended by a NUL, one after another, len bytes in all (NULL for
   none). NULL where they are not UTF-8 or the last is not ended */
const char *shimmer_host_core_verisense_next_available_file_name(
    ShimmerVerisenseMessages *messages, const char *file_name, const uint8_t *existing,
    uint32_t len);
/* What a charger status value (0 to 7) means on the charger of the board of this hardware version
   and internal version: "Not read yet" for 7, "Unknown" for a value its chip does not give or a
   board whose chip is not known. NULL for a number out of range. It lasts as long as the library */
const char *shimmer_host_core_verisense_charger_status_text(uint32_t hardware_major,
                                                               uint32_t hardware_minor,
                                                               uint32_t hardware_internal,
                                                               uint32_t status_value);
/* major.minor.internal, each unpadded ("2.1.3") */
const char *shimmer_host_core_verisense_firmware_version_text(ShimmerVerisenseMessages *messages,
                                                                 uint32_t major, uint32_t minor,
                                                                 uint32_t internal);

/* The recorded sensor (ABI 25, above) */
typedef struct ShimmerRecordedSensor ShimmerRecordedSensor;

/* recorded_answers */
#define SHIMMER_RECORDED_LOGANDSTREAM 1
#define SHIMMER_RECORDED_DOCK 2
#define SHIMMER_RECORDED_SMARTDOCK 3
#define SHIMMER_RECORDED_VERISENSE 4

/* recorded_next_action */
#define SHIMMER_RECORDED_ACTION_NONE 0
#define SHIMMER_RECORDED_ACTION_SEND 1
#define SHIMMER_RECORDED_ACTION_CANCEL 2
#define SHIMMER_RECORDED_ACTION_LOST 3
#define SHIMMER_RECORDED_ACTION_DROP_AFTER 4
#define SHIMMER_RECORDED_ACTION_UPDATE_OPENED 5
#define SHIMMER_RECORDED_ACTION_UPDATE_WRITTEN 6
#define SHIMMER_RECORDED_ACTION_UPDATE_STATUS 7

/* recorded_set_option */
#define SHIMMER_RECORDED_MIN_REPLY_MS 1          /* the least time before a reply; 2 by default */
#define SHIMMER_RECORDED_UPDATE_STALL_ABOVE 2    /* a data write longer is never written; 0 none */
#define SHIMMER_RECORDED_UPDATE_BYTE_DELAY_MS 3  /* each data byte takes this long to write */
#define SHIMMER_RECORDED_UPDATE_LATE_RESTART 4   /* 1: the old version for one more link */
#define SHIMMER_RECORDED_UPDATE_REFUSE_VERIFY 5  /* 1: every VERIFY refused */

ShimmerRecordedSensor *shimmer_host_core_recorded_new(void);
void shimmer_host_core_recorded_free(ShimmerRecordedSensor *sensor); /* NULL is ignored */
/* text: a trace, UTF-8, NUL-terminated. SHIMMER_ERROR_ARGUMENT for text that is not a trace, or
   a Verisense's among a Shimmer's */
int32_t shimmer_host_core_recorded_add_trace(ShimmerRecordedSensor *sensor, const char *text);
/* SHIMMER_RECORDED_LOGANDSTREAM to _VERISENSE; 0 before a trace */
int32_t shimmer_host_core_recorded_answers(ShimmerRecordedSensor *sensor);
/* option: SHIMMER_RECORDED_MIN_REPLY_MS to _UPDATE_REFUSE_VERIFY (SHIMMER_ERROR_ARGUMENT for
   another) */
int32_t shimmer_host_core_recorded_set_option(ShimmerRecordedSensor *sensor, int32_t option,
                                                 uint64_t value);
/* text: UTF-8, NUL-terminated. What GET_BT_VERSION_STR answers once an update is verified and the
   module has restarted */
int32_t shimmer_host_core_recorded_set_version_after_update(ShimmerRecordedSensor *sensor,
                                                               const char *text);
/* The link */
int32_t shimmer_host_core_recorded_open(ShimmerRecordedSensor *sensor, uint64_t monotonic_ms);
/* 1 while a link is open, else 0 */
int32_t shimmer_host_core_recorded_is_open(ShimmerRecordedSensor *sensor);
/* SHIMMER_ERROR_REFUSED if no link is open */
int32_t shimmer_host_core_recorded_write(ShimmerRecordedSensor *sensor, const uint8_t *data,
                                            uint32_t len, uint64_t monotonic_ms);
int32_t shimmer_host_core_recorded_sent(ShimmerRecordedSensor *sensor, uint32_t id);
int32_t shimmer_host_core_recorded_close(ShimmerRecordedSensor *sensor);
/* reason: UTF-8, NUL-terminated, or NULL for "the link dropped" */
int32_t shimmer_host_core_recorded_drop(ShimmerRecordedSensor *sensor, const char *reason);
/* The test hooks. hold: the hold's id, from 1; 0 for an empty prefix */
uint32_t shimmer_host_core_recorded_hold(ShimmerRecordedSensor *sensor, const uint8_t *prefix,
                                            uint32_t len);
uint32_t shimmer_host_core_recorded_held(ShimmerRecordedSensor *sensor, uint32_t hold);
int32_t shimmer_host_core_recorded_release(ShimmerRecordedSensor *sensor, uint32_t hold,
                                              uint64_t monotonic_ms);
int32_t shimmer_host_core_recorded_fail_next(ShimmerRecordedSensor *sensor,
                                                const uint8_t *prefix, uint32_t prefix_len,
                                                const uint8_t *reply, uint32_t reply_len);
int32_t shimmer_host_core_recorded_push(ShimmerRecordedSensor *sensor, const uint8_t *data,
                                           uint32_t len, uint64_t monotonic_ms);
/* The module update channel. to_data: 1 the data characteristic, 0 the control point */
int32_t shimmer_host_core_recorded_update_open(ShimmerRecordedSensor *sensor,
                                                  uint64_t monotonic_ms);
int32_t shimmer_host_core_recorded_update_reconnect(ShimmerRecordedSensor *sensor,
                                                       uint64_t monotonic_ms);
int32_t shimmer_host_core_recorded_update_write(ShimmerRecordedSensor *sensor, int32_t to_data,
                                                   const uint8_t *data, uint32_t len,
                                                   uint64_t monotonic_ms);
int32_t shimmer_host_core_recorded_update_close(ShimmerRecordedSensor *sensor);
/* Output: SHIMMER_RECORDED_ACTION_*, NONE when there is none */
int32_t shimmer_host_core_recorded_next_action(ShimmerRecordedSensor *sensor);
/* A SEND's id; 0 for another action */
uint32_t shimmer_host_core_recorded_action_id(ShimmerRecordedSensor *sensor);
/* ms after the call that produced it: a SEND's, DROP_AFTER's or UPDATE_ action's; 0 for another */
uint64_t shimmer_host_core_recorded_action_after_ms(ShimmerRecordedSensor *sensor);
/* A SEND's bytes; NULL with a length of 0 for another action */
const uint8_t *shimmer_host_core_recorded_action_bytes(ShimmerRecordedSensor *sensor,
                                                          uint32_t *len);
/* A LOST's or DROP_AFTER's reason; empty for another action */
const char *shimmer_host_core_recorded_action_text(ShimmerRecordedSensor *sensor);
/* An UPDATE_STATUS's status: 0 done, 3 a VERIFY refused; -1 for another action */
int32_t shimmer_host_core_recorded_action_status(ShimmerRecordedSensor *sensor);

/* The NeuroLynQ Span (ABI 41, above) */
typedef struct ShimmerNeuroLynqSpan ShimmerNeuroLynqSpan;

#define SHIMMER_EVENT_NEUROLYNQ_SPAN_SETTINGS 43  /* event_values [channel, group, address, window_ticks] */
#define SHIMMER_EVENT_NEUROLYNQ_SPECTRUM 44       /* event_values 86 dBm, NaN: not measured */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_DATA 45      /* event_values the frame's, [gsr_range, gsr_adc,
                                                     heart_rate] */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STATUS 46    /* the frame's, [status, battery_adc, charger, used_kib] */
#define SHIMMER_EVENT_NEUROLYNQ_RADIO_FRAME 47    /* [destination, source, am, rssi_raw, rssi_dbm,
                                                     monotonic_ms, wall_ms]; neurolynq_span_event_bytes */
#define SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET 48 /* no values */
#define SHIMMER_EVENT_NEUROLYNQ_SPAN_RESULT 49    /* event_values [request, outcome], event_text */

/* A NEUROLYNQ_SPAN_RESULT's request, its first value */
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_READ_SETTINGS 0
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_WRITE_SETTINGS 1
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_SPECTRUM_SCAN 2
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_SEND 3
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_REQUEST_DATA 4
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_REQUEST_STATUS 5
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_START_RECORDING 6
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_STOP_RECORDING 7
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_STOP_ALL 8
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_TEST_COMMAND 9
#define SHIMMER_NEUROLYNQ_SPAN_REQUEST_SYNC 10
/* Its outcome, the second; 0 to 7 as a DOCK_RESULT's */
#define SHIMMER_NEUROLYNQ_SPAN_COMPLETE 0
#define SHIMMER_NEUROLYNQ_SPAN_BAD_COMMAND 1     /* BAD_CMD to the last try */
#define SHIMMER_NEUROLYNQ_SPAN_BAD_ARGUMENT 2    /* BAD_ARG to the last try */
#define SHIMMER_NEUROLYNQ_SPAN_BAD_CRC 3         /* BAD_CRC to the last try */
#define SHIMMER_NEUROLYNQ_SPAN_UNANSWERED 4      /* no reply to the last try, or no answer from the
                                                    node, in 2000 ms */
#define SHIMMER_NEUROLYNQ_SPAN_DAMAGED_REPLY 5   /* not used: a damaged frame ends no request */
#define SHIMMER_NEUROLYNQ_SPAN_MALFORMED_REPLY 6 /* a reply that does not hold what its property holds */
#define SHIMMER_NEUROLYNQ_SPAN_UNFINISHED 7      /* the link was lost, or the protocol failed, first */
#define SHIMMER_NEUROLYNQ_SPAN_NOT_SENT 8        /* called before READY, or with an argument not taken */
#define SHIMMER_NEUROLYNQ_SPAN_NOT_APPLIED 9     /* a settings write acknowledged, read back otherwise */

/* neurolynq_span_settings's items */
#define SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL 0
#define SHIMMER_NEUROLYNQ_SPAN_SETTING_GROUP 1
#define SHIMMER_NEUROLYNQ_SPAN_SETTING_ADDRESS 2
#define SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS 3

ShimmerNeuroLynqSpan *shimmer_host_core_neurolynq_span_new(void);
void shimmer_host_core_neurolynq_span_free(ShimmerNeuroLynqSpan *span); /* NULL is ignored */
/* Input */
int32_t shimmer_host_core_neurolynq_span_connect(ShimmerNeuroLynqSpan *span, uint64_t monotonic_ms,
                                                 uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_receive(ShimmerNeuroLynqSpan *span, const uint8_t *data,
                                                 uint32_t len, uint64_t monotonic_ms,
                                                 uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_tick(ShimmerNeuroLynqSpan *span, uint64_t monotonic_ms,
                                              uint64_t wall_ms);
/* reason: UTF-8, NUL-terminated, or NULL */
int32_t shimmer_host_core_neurolynq_span_link_lost(ShimmerNeuroLynqSpan *span, const char *reason,
                                                   uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_read_settings(ShimmerNeuroLynqSpan *span,
                                                       uint64_t monotonic_ms, uint64_t wall_ms);
/* channel up to 255, the others up to 65535 (SHIMMER_ERROR_ARGUMENT past them) */
int32_t shimmer_host_core_neurolynq_span_write_settings(ShimmerNeuroLynqSpan *span,
                                                        uint32_t channel, uint32_t group,
                                                        uint32_t address, uint32_t window_ticks,
                                                        uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_spectrum_scan(ShimmerNeuroLynqSpan *span,
                                                       uint64_t monotonic_ms, uint64_t wall_ms);
/* destination: a node's address, or 0xFFFF every node (SHIMMER_ERROR_ARGUMENT past 0xFFFF) */
int32_t shimmer_host_core_neurolynq_span_send(ShimmerNeuroLynqSpan *span, uint32_t destination,
                                              const uint8_t *payload, uint32_t len,
                                              uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_request_data(ShimmerNeuroLynqSpan *span,
                                                      uint32_t destination, uint64_t monotonic_ms,
                                                      uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_request_status(ShimmerNeuroLynqSpan *span,
                                                        uint32_t destination, uint64_t monotonic_ms,
                                                        uint64_t wall_ms);
/* session 1 to 65535 (0 ends NOT_SENT; SHIMMER_ERROR_ARGUMENT past 65535) */
int32_t shimmer_host_core_neurolynq_span_start_recording(ShimmerNeuroLynqSpan *span,
                                                         uint32_t destination, uint32_t session,
                                                         uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_stop_recording(ShimmerNeuroLynqSpan *span,
                                                        uint32_t destination, uint64_t monotonic_ms,
                                                        uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_stop_all(ShimmerNeuroLynqSpan *span, uint32_t destination,
                                                  uint64_t monotonic_ms, uint64_t wall_ms);
/* sub 1 to 5, another ends NOT_SENT; led follows SET_LED (5) only; either past 255 is
   SHIMMER_ERROR_ARGUMENT */
int32_t shimmer_host_core_neurolynq_span_test_command(ShimmerNeuroLynqSpan *span,
                                                      uint32_t destination, uint32_t sub,
                                                      uint32_t led, uint64_t monotonic_ms,
                                                      uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_span_sync(ShimmerNeuroLynqSpan *span, uint32_t destination,
                                              uint64_t monotonic_ms, uint64_t wall_ms);
/* The window the nodes hold, in ticks, and the highest node address, for a broadcast's sweep;
   131 and 50 by default. A slot is an address's low byte, so one past 255 waits for all 255
   slots. Sends nothing. */
int32_t shimmer_host_core_neurolynq_span_set_sweep(ShimmerNeuroLynqSpan *span,
                                                   uint32_t window_ticks, uint32_t highest_address);
/* Queries */
int32_t shimmer_host_core_neurolynq_span_state(ShimmerNeuroLynqSpan *span);
/* Monotonic ms, or -1: none */
int64_t shimmer_host_core_neurolynq_span_next_deadline(ShimmerNeuroLynqSpan *span);
/* A SHIMMER_DEVICE_ item of the Span's version, HARDWARE_VERSION to FIRMWARE_INTERNAL; -1 until a
   Span has answered READ VER (another device's answer is not kept), or for another item */
int32_t shimmer_host_core_neurolynq_span_version(ShimmerNeuroLynqSpan *span, int32_t item);
/* A SHIMMER_NEUROLYNQ_SPAN_SETTING_ item as last read; -1 before, or for another item */
int32_t shimmer_host_core_neurolynq_span_settings(ShimmerNeuroLynqSpan *span, int32_t item);
/* Output: writes first, then events */
const uint8_t *shimmer_host_core_neurolynq_span_next_write(ShimmerNeuroLynqSpan *span,
                                                           uint32_t *len);
int32_t shimmer_host_core_neurolynq_span_next_event(ShimmerNeuroLynqSpan *span);
/* -1: not STATE_CHANGED */
int32_t shimmer_host_core_neurolynq_span_event_state(ShimmerNeuroLynqSpan *span);
/* NULL: no text */
const char *shimmer_host_core_neurolynq_span_event_text(ShimmerNeuroLynqSpan *span);
/* NULL: no values */
const double *shimmer_host_core_neurolynq_span_event_values(ShimmerNeuroLynqSpan *span,
                                                            uint32_t *count);
/* NEUROLYNQ_NODE_DATA's, NEUROLYNQ_NODE_STATUS's or NEUROLYNQ_RADIO_FRAME's radio payload after its
   AM id; NULL for other events, and for a frame with nothing after its AM id (an empty payload) */
const uint8_t *shimmer_host_core_neurolynq_span_event_bytes(ShimmerNeuroLynqSpan *span,
                                                            uint32_t *len);

/* A NeuroLynQ node over its own link (ABI 42, above) */
typedef struct ShimmerNeuroLynqNode ShimmerNeuroLynqNode;

#define SHIMMER_EVENT_NEUROLYNQ_NODE_INFOMEM 50        /* event_values [offset]; neurolynq_node_event_bytes */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_RADIO_SETTINGS 51 /* [channel, group, address, window_ticks, stored] */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_RESULT 52         /* event_values [request, outcome], event_text */
/* A Verisense node's storage */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_INFO 53 /* event_values the
                                                        SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_
                                                        items */
/* [total, index, handle, state, flags, db_session, folder, file_count, total_bytes];
   event_text "<trial folder>/<session folder>" */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_SESSION 54
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILES 55   /* [handle, file, size, file, size, ...] */
/* [handle, file, offset, complete, crc_mismatch, duplicates, past_gap, bad_frames, end,
   bytes_sent, file_size, crc32, status], end 1 if the END came and its four values -1 if not;
   neurolynq_node_event_bytes the bytes kept */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_WINDOW 56
/* [handle, file, file_bytes, file_size, bytes, total], the last two the download's */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PROGRESS 57
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PLAN 58     /* [files, bytes]; event_text "<stamp>/<mac>" */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_DATA 59     /* [handle, file];
                                                            neurolynq_node_event_bytes the file */
/* [index, handle, file, size]; event_text its path below the Backup root;
   neurolynq_node_event_bytes */
#define SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILE 60

/* neurolynq_node_kind */
#define SHIMMER_NEUROLYNQ_NODE_KIND_SHIMMER_GQ 1
#define SHIMMER_NEUROLYNQ_NODE_KIND_VERISENSE 2
/* A NEUROLYNQ_NODE_RESULT's request, its first value */
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_BATTERY 0
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_REAL_TIME_CLOCK 1
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_SET_REAL_TIME_CLOCK 2
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_CLOCK_SET_TIME 3
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_INFOMEM 4
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_WRITE_INFOMEM 5
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_RADIO_SETTINGS 6
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_LIVE_RADIO_SETTINGS 7
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_WRITE_RADIO_SETTINGS 8
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_SET_LED 9
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_ENTER_BOOTLOADER 10
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_INFO 11
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_SESSION 12
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_FILES 13
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_LIST_STORAGE 14
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_WINDOW 15
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_FILE 16
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_DOWNLOAD_STORAGE 17
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_ERASE_STORAGE 18
#define SHIMMER_NEUROLYNQ_NODE_REQUEST_FORMAT_STORAGE 19
/* Its outcome, the second; 0 to 8 as a NEUROLYNQ_SPAN_RESULT's */
#define SHIMMER_NEUROLYNQ_NODE_COMPLETE 0
#define SHIMMER_NEUROLYNQ_NODE_BAD_COMMAND 1
#define SHIMMER_NEUROLYNQ_NODE_BAD_ARGUMENT 2
#define SHIMMER_NEUROLYNQ_NODE_BAD_CRC 3
#define SHIMMER_NEUROLYNQ_NODE_UNANSWERED 4      /* no reply in 500 ms */
#define SHIMMER_NEUROLYNQ_NODE_DAMAGED_REPLY 5   /* a frame whose CRC failed came while the reply
                                                    was awaited */
#define SHIMMER_NEUROLYNQ_NODE_MALFORMED_REPLY 6
#define SHIMMER_NEUROLYNQ_NODE_UNFINISHED 7
#define SHIMMER_NEUROLYNQ_NODE_NOT_SENT 8
#define SHIMMER_NEUROLYNQ_NODE_NOT_STORED 9      /* a write acknowledged, read back otherwise; a format
                                                    not READY */
#define SHIMMER_NEUROLYNQ_NODE_REFUSED 10        /* a download that may not run, or a file not to publish */
#define SHIMMER_NEUROLYNQ_NODE_READ_FAILED 11    /* a file that could not be read whole */
/* neurolynq_node_erase_storage's scopes and neurolynq_node_format_storage's modes */
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_ONE 0
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_UP_TO 1
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_ALL 2
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_FORMAT_QUICK 0
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_FORMAT_FULL 1
/* NEUROLYNQ_NODE_STORAGE_INFO's values, in order */
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_LAYOUT_VERSION 0
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_STATE 1
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_FLAGS 2
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_PART 3
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_PAGE_BYTES 4
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_PAGES_PER_BLOCK 5
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_BLOCKS 6
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_BAD_BLOCKS 7
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_CAPACITY_KIB 8
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_USED_KIB 9
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_SESSIONS 10
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_MAX_SESSIONS 11
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_GENERATION 12
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_FORMAT_PERCENT 13
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_READ_FRAME_MAX 14
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_READ_MAX 15
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_DROPPED_RECORDS 16
#define SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_NAND_ERRORS 17
/* neurolynq_node_set_led's states: bit 1 the host holds the LED, bit 0 its state */
#define SHIMMER_NEUROLYNQ_NODE_LED_RELEASE 0
#define SHIMMER_NEUROLYNQ_NODE_LED_HOLD_OFF 2
#define SHIMMER_NEUROLYNQ_NODE_LED_HOLD_ON 3
/* neurolynq_node_board's items */
#define SHIMMER_NEUROLYNQ_NODE_BOARD_ID 0
#define SHIMMER_NEUROLYNQ_NODE_BOARD_REVISION 1
#define SHIMMER_NEUROLYNQ_NODE_BOARD_SPECIAL_REVISION 2

ShimmerNeuroLynqNode *shimmer_host_core_neurolynq_node_new(void);
void shimmer_host_core_neurolynq_node_free(ShimmerNeuroLynqNode *node); /* NULL is ignored */
/* Input */
int32_t shimmer_host_core_neurolynq_node_connect(ShimmerNeuroLynqNode *node, uint64_t monotonic_ms,
                                                 uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_receive(ShimmerNeuroLynqNode *node, const uint8_t *data,
                                                 uint32_t len, uint64_t monotonic_ms,
                                                 uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_tick(ShimmerNeuroLynqNode *node, uint64_t monotonic_ms,
                                              uint64_t wall_ms);
/* reason: UTF-8, NUL-terminated, or NULL */
int32_t shimmer_host_core_neurolynq_node_link_lost(ShimmerNeuroLynqNode *node, const char *reason,
                                                   uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_battery(ShimmerNeuroLynqNode *node,
                                                      uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_real_time_clock(ShimmerNeuroLynqNode *node,
                                                              uint64_t monotonic_ms,
                                                              uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_set_real_time_clock(ShimmerNeuroLynqNode *node,
                                                             uint64_t monotonic_ms,
                                                             uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_clock_set_time(ShimmerNeuroLynqNode *node,
                                                             uint64_t monotonic_ms,
                                                             uint64_t wall_ms);
/* offset and len up to 65535 (SHIMMER_ERROR_ARGUMENT past them); past 512 bytes ends NOT_SENT */
int32_t shimmer_host_core_neurolynq_node_read_infomem(ShimmerNeuroLynqNode *node, uint32_t offset,
                                                      uint32_t len, uint64_t monotonic_ms,
                                                      uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_write_infomem(ShimmerNeuroLynqNode *node, uint32_t offset,
                                                       const uint8_t *data, uint32_t len,
                                                       uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_radio_settings(ShimmerNeuroLynqNode *node,
                                                             uint64_t monotonic_ms,
                                                             uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_live_radio_settings(ShimmerNeuroLynqNode *node,
                                                                  uint64_t monotonic_ms,
                                                                  uint64_t wall_ms);
/* channel up to 255, the others up to 65535 (SHIMMER_ERROR_ARGUMENT past them) */
int32_t shimmer_host_core_neurolynq_node_write_radio_settings(ShimmerNeuroLynqNode *node,
                                                              uint32_t channel, uint32_t group,
                                                              uint32_t address,
                                                              uint32_t window_ticks,
                                                              uint64_t monotonic_ms,
                                                              uint64_t wall_ms);
/* state a SHIMMER_NEUROLYNQ_NODE_LED_ (another up to 255 ends NOT_SENT; past 255
   SHIMMER_ERROR_ARGUMENT) */
int32_t shimmer_host_core_neurolynq_node_set_led(ShimmerNeuroLynqNode *node, uint32_t state,
                                                 uint64_t monotonic_ms, uint64_t wall_ms);
/* seconds 0 to 255 (SHIMMER_ERROR_ARGUMENT past 255) */
int32_t shimmer_host_core_neurolynq_node_enter_bootloader(ShimmerNeuroLynqNode *node,
                                                          uint32_t seconds, uint64_t monotonic_ms,
                                                          uint64_t wall_ms);
/* A Verisense node's storage. An index, handle or file past 65535, or a scope or mode past 255, is
   SHIMMER_ERROR_ARGUMENT; one up to 255 that is not a SHIMMER_NEUROLYNQ_NODE_STORAGE_ value ends
   NOT_SENT */
int32_t shimmer_host_core_neurolynq_node_read_storage_info(ShimmerNeuroLynqNode *node,
                                                           uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_storage_session(ShimmerNeuroLynqNode *node,
                                                              uint32_t index, uint64_t monotonic_ms,
                                                              uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_storage_files(ShimmerNeuroLynqNode *node,
                                                            uint32_t handle, uint64_t monotonic_ms,
                                                            uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_list_storage(ShimmerNeuroLynqNode *node,
                                                      uint64_t monotonic_ms, uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_storage_window(ShimmerNeuroLynqNode *node,
                                                             uint32_t handle, uint32_t file,
                                                             uint32_t offset, uint32_t length,
                                                             uint64_t monotonic_ms,
                                                             uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_read_storage_file(ShimmerNeuroLynqNode *node,
                                                           uint32_t handle, uint32_t file,
                                                           uint32_t size, uint64_t monotonic_ms,
                                                           uint64_t wall_ms);
/* stamp: yyyy-MM-dd_HH.mm.ss, UTF-8, NUL-terminated; NULL is SHIMMER_ERROR_ARGUMENT */
int32_t shimmer_host_core_neurolynq_node_download_storage(ShimmerNeuroLynqNode *node,
                                                          const char *stamp, uint64_t monotonic_ms,
                                                          uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_erase_storage(ShimmerNeuroLynqNode *node, uint32_t scope,
                                                       uint32_t handle, uint64_t monotonic_ms,
                                                       uint64_t wall_ms);
int32_t shimmer_host_core_neurolynq_node_format_storage(ShimmerNeuroLynqNode *node, uint32_t mode,
                                                        uint64_t monotonic_ms, uint64_t wall_ms);
/* Queries */
int32_t shimmer_host_core_neurolynq_node_state(ShimmerNeuroLynqNode *node);
/* Monotonic ms, or -1: none */
int64_t shimmer_host_core_neurolynq_node_next_deadline(ShimmerNeuroLynqNode *node);
/* A SHIMMER_NEUROLYNQ_NODE_KIND_; -1 until READ VER named a node */
int32_t shimmer_host_core_neurolynq_node_kind(ShimmerNeuroLynqNode *node);
/* A SHIMMER_DEVICE_ item of the node's version, HARDWARE_VERSION to FIRMWARE_INTERNAL; -1 until a
   node has answered READ VER, or for another item */
int32_t shimmer_host_core_neurolynq_node_version(ShimmerNeuroLynqNode *node, int32_t item);
/* Twelve hex digits in capitals, valid until the next call on the handle; NULL before READ MAC */
const char *shimmer_host_core_neurolynq_node_mac(ShimmerNeuroLynqNode *node);
/* A SHIMMER_NEUROLYNQ_NODE_BOARD_ item; -1 before READ CARD_ID, or for another item */
int32_t shimmer_host_core_neurolynq_node_board(ShimmerNeuroLynqNode *node, int32_t item);
/* A SHIMMER_NEUROLYNQ_SPAN_SETTING_ item of the settings InfoMem holds, as last read; -1 before */
int32_t shimmer_host_core_neurolynq_node_stored_settings(ShimmerNeuroLynqNode *node, int32_t item);
/* ms since 1970 (0: not set since the node started); -1 before
   neurolynq_node_read_clock_set_time */
int64_t shimmer_host_core_neurolynq_node_clock_set_time(ShimmerNeuroLynqNode *node);
/* Output: writes first, then events */
const uint8_t *shimmer_host_core_neurolynq_node_next_write(ShimmerNeuroLynqNode *node,
                                                           uint32_t *len);
int32_t shimmer_host_core_neurolynq_node_next_event(ShimmerNeuroLynqNode *node);
/* -1: not STATE_CHANGED */
int32_t shimmer_host_core_neurolynq_node_event_state(ShimmerNeuroLynqNode *node);
/* NULL: no text */
const char *shimmer_host_core_neurolynq_node_event_text(ShimmerNeuroLynqNode *node);
/* NULL: no values */
const double *shimmer_host_core_neurolynq_node_event_values(ShimmerNeuroLynqNode *node,
                                                            uint32_t *count);
/* NEUROLYNQ_NODE_INFOMEM's, NEUROLYNQ_NODE_STORAGE_WINDOW's, NEUROLYNQ_NODE_STORAGE_DATA's and
   NEUROLYNQ_NODE_STORAGE_FILE's bytes; NULL for none, and for other events */
const uint8_t *shimmer_host_core_neurolynq_node_event_bytes(ShimmerNeuroLynqNode *node,
                                                            uint32_t *len);

/* A NeuroLynQ node's files (ABI 42, above) */
typedef struct ShimmerNeuroLynqGqFile ShimmerNeuroLynqGqFile;
typedef struct ShimmerNeuroLynqNodeBackupPlan ShimmerNeuroLynqNodeBackupPlan;

/* neurolynq_gq_file_records's columns; a PPG channel is SHIMMER_NEUROLYNQ_GQ_RECORD_PPG plus its
   place among the file's ppg_channels */
#define SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP 0
#define SHIMMER_NEUROLYNQ_GQ_RECORD_GSR 1
#define SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE 2 /* 255: none; NaN on an SR61 */
#define SHIMMER_NEUROLYNQ_GQ_RECORD_PPG 3

/* A GQ-format file, whole. record_bytes: 0 to take a node's from its header. mac: the device's, any
   case, or NULL or "" for none. NULL only for a NULL pointer with a length, or a mac that is not
   UTF-8; a file that cannot be checked gives a handle whose neurolynq_gq_file_refusal says why.
   Free it with neurolynq_gq_file_free */
ShimmerNeuroLynqGqFile *shimmer_host_core_neurolynq_gq_file_check(const uint8_t *data, uint32_t len,
                                                                  uint32_t record_bytes,
                                                                  const char *mac);
void shimmer_host_core_neurolynq_gq_file_free(ShimmerNeuroLynqGqFile *file); /* NULL is ignored */
/* Why it could not be checked; NULL for a file that was, whatever its problems */
const char *shimmer_host_core_neurolynq_gq_file_refusal(ShimmerNeuroLynqGqFile *file);
/* The header's and the check's fields, as a file's records' are: 0, NULL or NaN out of range;
   text NULL for a number, number NaN for text */
uint32_t shimmer_host_core_neurolynq_gq_file_field_count(ShimmerNeuroLynqGqFile *file);
const char *shimmer_host_core_neurolynq_gq_file_field_key(ShimmerNeuroLynqGqFile *file, uint32_t i);
double shimmer_host_core_neurolynq_gq_file_field_number(ShimmerNeuroLynqGqFile *file, uint32_t i);
const char *shimmer_host_core_neurolynq_gq_file_field_text(ShimmerNeuroLynqGqFile *file,
                                                           uint32_t i);
/* Why it should not be imported: 0 for a good file */
uint32_t shimmer_host_core_neurolynq_gq_file_problem_count(ShimmerNeuroLynqGqFile *file);
const char *shimmer_host_core_neurolynq_gq_file_problem(ShimmerNeuroLynqGqFile *file, uint32_t i);
/* A node's records decoded; 0 for another file, a GQ's included, or one with no layout */
uint32_t shimmer_host_core_neurolynq_gq_file_record_count(ShimmerNeuroLynqGqFile *file);
/* A SHIMMER_NEUROLYNQ_GQ_RECORD_ column of every record, valid until the next
   neurolynq_gq_file_records; NULL and *count 0 for a column the file does not have, or no
   records */
const double *shimmer_host_core_neurolynq_gq_file_records(ShimmerNeuroLynqGqFile *file,
                                                          int32_t column, uint32_t *count);

ShimmerNeuroLynqNodeBackupPlan *shimmer_host_core_neurolynq_node_backup_plan_new(void);
void shimmer_host_core_neurolynq_node_backup_plan_free(ShimmerNeuroLynqNodeBackupPlan *plan); /* NULL is ignored */
/* A session as SESSION gave it; the files added next are its. Handle and db_session up to 65535,
   names UTF-8, NUL-terminated (SHIMMER_ERROR_ARGUMENT otherwise). Discards a plan made before */
int32_t shimmer_host_core_neurolynq_node_backup_plan_add_session(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                                 uint32_t handle,
                                                                 uint32_t db_session,
                                                                 const char *trial_folder,
                                                                 const char *session_folder);
/* A file of the last session added, as FILES gave it; file up to 65535. SHIMMER_ERROR_ARGUMENT
   before any session. Discards a plan made before */
int32_t shimmer_host_core_neurolynq_node_backup_plan_add_file(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                              uint32_t file, uint32_t size);
/* Plans every file added, for the device's MAC (any case, any separators) and the import stamp,
   yyyy-MM-dd_HH.mm.ss in local time. SHIMMER_OK, or SHIMMER_ERROR_REFUSED with
   neurolynq_node_backup_plan_refusal saying why */
int32_t shimmer_host_core_neurolynq_node_backup_plan_make(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                          const char *mac, const char *stamp);
/* Why the last make refused; NULL after one that planned */
const char *shimmer_host_core_neurolynq_node_backup_plan_refusal(ShimmerNeuroLynqNodeBackupPlan *plan);
/* The plan's: NULL, 0 or -1 before one is made, or for no such file */
const char *shimmer_host_core_neurolynq_node_backup_plan_mac(ShimmerNeuroLynqNodeBackupPlan *plan);
const char *shimmer_host_core_neurolynq_node_backup_plan_stamp(ShimmerNeuroLynqNodeBackupPlan *plan);
uint64_t shimmer_host_core_neurolynq_node_backup_plan_bytes(ShimmerNeuroLynqNodeBackupPlan *plan);
uint32_t shimmer_host_core_neurolynq_node_backup_plan_file_count(ShimmerNeuroLynqNodeBackupPlan *plan);
/* Below the Backup root: stamp/mac/data/<trial folder>/<session folder>/NNN */
const char *shimmer_host_core_neurolynq_node_backup_plan_file_path(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                                   uint32_t i);
/* Its session, in the order sessions were added (from 0) */
int32_t shimmer_host_core_neurolynq_node_backup_plan_file_session(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                                  uint32_t i);
/* Its session's handle and its number, which READ takes */
int32_t shimmer_host_core_neurolynq_node_backup_plan_file_handle(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                                 uint32_t i);
int32_t shimmer_host_core_neurolynq_node_backup_plan_file_number(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                                 uint32_t i);
int64_t shimmer_host_core_neurolynq_node_backup_plan_file_size(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                               uint32_t i);
/* File i, downloaded whole, checked before it is staged: NULL if it may be published, otherwise
   why not ("<path from data/>: <problem>; ..."), valid until the next verify. Also a text before
   a plan is made, or for no such file. NULL is that answer alone: a NULL or failed handle, a NULL
   pointer with a length, or a device_mac that is NULL or not UTF-8 is a text beginning
   "not checked: " that lasts as long as the library */
const char *shimmer_host_core_neurolynq_node_backup_plan_verify(ShimmerNeuroLynqNodeBackupPlan *plan,
                                                                uint32_t i, const uint8_t *data,
                                                                uint32_t len,
                                                                const char *device_mac);
/* Why a node's storage cannot be downloaded in INFO's state and flags; NULL in READY, and in
   UNFORMATTED without the orphaned flag. A state or flags past 255 is refused ("not checked: ...").
   Lasts as long as the library */
const char *shimmer_host_core_neurolynq_node_storage_refusal(uint32_t state, uint32_t flags);

/* A NeuroLynQ trial's plan (ABI 42, above) */
typedef struct ShimmerNeuroLynqSlotFit ShimmerNeuroLynqSlotFit;
typedef struct ShimmerNeuroLynqSpectrumSurvey ShimmerNeuroLynqSpectrumSurvey;
typedef struct ShimmerNeuroLynqTrialPlan ShimmerNeuroLynqTrialPlan;

#define SHIMMER_NEUROLYNQ_CHANNELS_ALL 0x07FFF800   /* bits 11 to 26: every channel */
#define SHIMMER_NEUROLYNQ_CHANNEL_METRIC_OCCUPIED 0 /* the loudest of the centre and 1 MHz either side */
#define SHIMMER_NEUROLYNQ_CHANNEL_METRIC_CENTRE 1   /* the centre alone */

/* neurolynq_channel_value's items */
#define SHIMMER_NEUROLYNQ_CHANNEL_FREQUENCY_MHZ 0
#define SHIMMER_NEUROLYNQ_CHANNEL_SCAN_INDEX 1        /* the centre's point, 5 to 80 */
#define SHIMMER_NEUROLYNQ_CHANNEL_RSSI_DBM 2          /* the centre's reading */
#define SHIMMER_NEUROLYNQ_CHANNEL_RSSI_RAW 3          /* the same before the -45 dBm offset */
#define SHIMMER_NEUROLYNQ_CHANNEL_OCCUPIED_DBM 4      /* the rating */
#define SHIMMER_NEUROLYNQ_CHANNEL_NEIGHBOURHOOD_DBM 5 /* to 9: the points 2 MHz below the centre to 2 above */

#define SHIMMER_NEUROLYNQ_SURVEY_SAMPLES_TO_GET 200 /* complete after more than this many sweeps */
#define SHIMMER_NEUROLYNQ_SURVEY_PERCENTILE 99

/* neurolynq_trial_plan_set's options */
#define SHIMMER_NEUROLYNQ_TRIAL_WINDOW_TICKS 0 /* 131 by default */
#define SHIMMER_NEUROLYNQ_TRIAL_SAMPLING_HZ 1  /* 5 by default */
#define SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES 2    /* -1, none, by default */
/* neurolynq_trial_plan_value's items */
#define SHIMMER_NEUROLYNQ_TRIAL_MAX_NODES_PER_SPAN 0
#define SHIMMER_NEUROLYNQ_TRIAL_PLAN_WINDOW_MS 1
#define SHIMMER_NEUROLYNQ_TRIAL_SWEEP_DURATION_MS 2  /* the slowest Span's: (highest slot + 1) x window */
#define SHIMMER_NEUROLYNQ_TRIAL_SPAN_COUNT 3
#define SHIMMER_NEUROLYNQ_TRIAL_NODE_COUNT 4
#define SHIMMER_NEUROLYNQ_TRIAL_PAIRED_COUNT 5
/* neurolynq_trial_plan_span's items */
#define SHIMMER_NEUROLYNQ_TRIAL_SPAN_CHANNEL 0 /* 11 for a Span given none */
#define SHIMMER_NEUROLYNQ_TRIAL_SPAN_PLACED 1  /* 1 if it got a channel */
/* neurolynq_trial_plan_node's items */
#define SHIMMER_NEUROLYNQ_TRIAL_NODE_SPAN 0
#define SHIMMER_NEUROLYNQ_TRIAL_NODE_CHANNEL 1
#define SHIMMER_NEUROLYNQ_TRIAL_NODE_RADIO_ADDRESS 2
#define SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_INDEX 3
#define SHIMMER_NEUROLYNQ_TRIAL_NODE_SLOT_OFFSET_MS 4
#define SHIMMER_NEUROLYNQ_TRIAL_NODE_UNPAIRED_REASON 5
/* Why a node was not placed */
#define SHIMMER_NEUROLYNQ_UNPAIRED_NO_SPAN 0     /* no Span in the trial */
#define SHIMMER_NEUROLYNQ_UNPAIRED_TRIAL_LIMIT 1 /* the trial limit passed */
#define SHIMMER_NEUROLYNQ_UNPAIRED_SPANS_FULL 2  /* every Span holds as many as it can poll */
#define SHIMMER_NEUROLYNQ_UNPAIRED_NO_RADIO_ID 3 /* no address free in 1 to 99 on the channel */

/* Slots. -1: no slot (a low byte of 0), or an address over 0xFFFF */
int32_t shimmer_host_core_neurolynq_slot_index(uint32_t address);
/* 1 if they share a slot or either has none, 0 if not; -1: an address over 0xFFFF */
int32_t shimmer_host_core_neurolynq_addresses_collide(uint32_t a, uint32_t b);
/* NaN past 65535 ticks */
double shimmer_host_core_neurolynq_window_ms(uint32_t ticks);
/* Truncated; 65535 at most, 0 for a negative or NaN window */
uint32_t shimmer_host_core_neurolynq_window_ticks(double window_ms);
/* NaN: no slot, or an address over 0xFFFF */
double shimmer_host_core_neurolynq_slot_offset_ms(uint32_t address, double window_ms);
/* addresses: two bytes each, big-endian; NaN for an odd length */
double shimmer_host_core_neurolynq_sweep_duration_ms(const uint8_t *addresses, uint32_t len,
                                                     double window_ms);
uint32_t shimmer_host_core_neurolynq_max_nodes_per_span(double sampling_hz, double window_ms);
ShimmerNeuroLynqSlotFit *shimmer_host_core_neurolynq_slot_fit_new(void);
void shimmer_host_core_neurolynq_slot_fit_free(ShimmerNeuroLynqSlotFit *fit); /* NULL is ignored */
/* SHIMMER_ERROR_ARGUMENT: an address over 0xFFFF */
int32_t shimmer_host_core_neurolynq_slot_fit_add(ShimmerNeuroLynqSlotFit *fit, uint32_t address,
                                                 double offset_ms);
/* [window_ms, intercept_ms, slots, residual_ms]; NULL until two slots have replied */
const double *shimmer_host_core_neurolynq_slot_fit_values(ShimmerNeuroLynqSlotFit *fit,
                                                          uint32_t *count);

/* Channels. spectrum: 86 doubles. NaN: no reading, a channel outside 11 to 26, another item */
double shimmer_host_core_neurolynq_channel_value(const double *spectrum, uint32_t channel,
                                                 int32_t item);
/* The channel at place (from 0) quietest first; -1 past the end or for another metric */
int32_t shimmer_host_core_neurolynq_channel_ranked(const double *spectrum, uint32_t allowed,
                                                   int32_t metric, uint32_t place);
/* 1 if any channel is rated, 0 if none; -1 for another metric */
int32_t shimmer_host_core_neurolynq_channel_rated(const double *spectrum, int32_t metric);
/* The channel span (from 0) gets; -1 once they run out, when none is rated, for another metric */
int32_t shimmer_host_core_neurolynq_channel_assigned(const double *spectrum, uint32_t allowed,
                                                     int32_t metric, uint32_t span);

/* The survey */
/* NULL for a percentile not above 0 and at most 100, NaN included */
ShimmerNeuroLynqSpectrumSurvey *shimmer_host_core_neurolynq_spectrum_survey_new(uint32_t samples_to_get,
                                                                                double percentile);
void shimmer_host_core_neurolynq_spectrum_survey_free(ShimmerNeuroLynqSpectrumSurvey *survey); /* NULL is ignored */
/* spectrum: a NEUROLYNQ_SPECTRUM event's 86 values */
int32_t shimmer_host_core_neurolynq_spectrum_survey_add(ShimmerNeuroLynqSpectrumSurvey *survey,
                                                        const double *spectrum);
uint32_t shimmer_host_core_neurolynq_spectrum_survey_sweeps(ShimmerNeuroLynqSpectrumSurvey *survey);
/* 1 after more than samples_to_get sweeps, else 0 */
int32_t shimmer_host_core_neurolynq_spectrum_survey_complete(ShimmerNeuroLynqSpectrumSurvey *survey);
/* 0 to 1 */
double shimmer_host_core_neurolynq_spectrum_survey_progress(ShimmerNeuroLynqSpectrumSurvey *survey);
/* 86 dBm, NaN: read in fewer than half the sweeps; NULL before the first sweep */
const double *shimmer_host_core_neurolynq_spectrum_survey_reduce(ShimmerNeuroLynqSpectrumSurvey *survey,
                                                                 uint32_t *count);

/* Pairing */
ShimmerNeuroLynqTrialPlan *shimmer_host_core_neurolynq_trial_plan_new(void);
void shimmer_host_core_neurolynq_trial_plan_free(ShimmerNeuroLynqTrialPlan *plan); /* NULL is ignored */
/* WINDOW_TICKS a whole 1 to 65535, SAMPLING_HZ above 0, MAX_NODES a whole 0 or more or -1 for
   none; another value or option is SHIMMER_ERROR_ARGUMENT */
int32_t shimmer_host_core_neurolynq_trial_plan_set(ShimmerNeuroLynqTrialPlan *plan, int32_t option,
                                                   double value);
/* SHIMMER_ERROR_ARGUMENT: a channel over 255, an address over 0xFFFF */
int32_t shimmer_host_core_neurolynq_trial_plan_add_id_in_use(ShimmerNeuroLynqTrialPlan *plan,
                                                             uint32_t channel, uint32_t id);
/* channels: each Span's, one byte each, in order. SHIMMER_ERROR_ARGUMENT: more than 65535
   nodes */
int32_t shimmer_host_core_neurolynq_trial_plan_pair(ShimmerNeuroLynqTrialPlan *plan,
                                                    const uint8_t *channels, uint32_t len,
                                                    uint32_t nodes);
/* SHIMMER_ERROR_ARGUMENT: another metric, or more than 65535 Spans or nodes */
int32_t shimmer_host_core_neurolynq_trial_plan_plan(ShimmerNeuroLynqTrialPlan *plan,
                                                    const double *spectrum, uint32_t allowed,
                                                    int32_t metric, uint32_t spans, uint32_t nodes);
/* A SHIMMER_NEUROLYNQ_TRIAL_ item of the last plan; NaN before one, or for another item */
double shimmer_host_core_neurolynq_trial_plan_value(ShimmerNeuroLynqTrialPlan *plan, int32_t item);
/* A SHIMMER_NEUROLYNQ_TRIAL_SPAN_ item of a Span (from 0); -1 for a Span or item not there */
int32_t shimmer_host_core_neurolynq_trial_plan_span(ShimmerNeuroLynqTrialPlan *plan, uint32_t span,
                                                    int32_t item);
/* A SHIMMER_NEUROLYNQ_TRIAL_NODE_ item of a node (from 0, as given); NaN for an item the node has
   not (UNPAIRED_REASON of one placed, the others of one not), or a node not there */
double shimmer_host_core_neurolynq_trial_plan_node(ShimmerNeuroLynqTrialPlan *plan, uint32_t node,
                                                   int32_t item);
/* Why a node was not placed; NULL for one placed */
const char *shimmer_host_core_neurolynq_trial_plan_node_text(ShimmerNeuroLynqTrialPlan *plan,
                                                             uint32_t node);

/* A serial port's probe (ABI 42, above) */
typedef struct ShimmerNeuroLynqPortProbe ShimmerNeuroLynqPortProbe;

/* neurolynq_usb_port_kind's */
#define SHIMMER_NEUROLYNQ_USB_PORT_UNKNOWN 0
#define SHIMMER_NEUROLYNQ_USB_PORT_SHIMMER_BRIDGE 1 /* FTDI 0403:6010 or 0403:6011 */
#define SHIMMER_NEUROLYNQ_USB_PORT_VERISENSE_DFU 2  /* 1915:521F: sent nothing */
#define SHIMMER_NEUROLYNQ_USB_PORT_NORDIC 3         /* another on 1915: may speak the Verisense protocol */
/* neurolynq_port_probe_role's */
#define SHIMMER_NEUROLYNQ_PROBE_SPAN 0
#define SHIMMER_NEUROLYNQ_PROBE_GQ 1
#define SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NEUROLYNQ 2
#define SHIMMER_NEUROLYNQ_PROBE_UNKNOWN 3             /* a $ reply that names none of those */
#define SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NATIVE 4    /* a stock Verisense, not a NeuroLynQ build */
#define SHIMMER_NEUROLYNQ_PROBE_VERISENSE_DFU 5
#define SHIMMER_NEUROLYNQ_PROBE_SILENT 6
#define SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS 600        /* each step's wait by default */
/* neurolynq_port_probe_step_text's items */
#define SHIMMER_NEUROLYNQ_PROBE_STEP_SENT 0     /* hex, empty when nothing was sent */
#define SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED 1 /* hex, empty when nothing came */
#define SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE 2

/* vendor, product: 0 for one not known */
int32_t shimmer_host_core_neurolynq_usb_port_kind(uint32_t vendor, uint32_t product);
/* usb_vendor, usb_product 0 for one not known; timeout_ms 0: SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS,
   and READ STATUS waits that long at least; native_first 1, 0, or -1 by the IDs (on Nordic's vendor
   ID, always first) */
ShimmerNeuroLynqPortProbe *shimmer_host_core_neurolynq_port_probe_new(uint32_t usb_vendor,
                                                                      uint32_t usb_product,
                                                                      uint32_t timeout_ms,
                                                                      int32_t native_first);
void shimmer_host_core_neurolynq_port_probe_free(ShimmerNeuroLynqPortProbe *probe); /* NULL is ignored */
int32_t shimmer_host_core_neurolynq_port_probe_start(ShimmerNeuroLynqPortProbe *probe,
                                                     uint64_t monotonic_ms);
int32_t shimmer_host_core_neurolynq_port_probe_receive(ShimmerNeuroLynqPortProbe *probe,
                                                       const uint8_t *data, uint32_t len,
                                                       uint64_t monotonic_ms);
int32_t shimmer_host_core_neurolynq_port_probe_tick(ShimmerNeuroLynqPortProbe *probe,
                                                    uint64_t monotonic_ms);
/* Monotonic ms, or -1: none */
int64_t shimmer_host_core_neurolynq_port_probe_next_deadline(ShimmerNeuroLynqPortProbe *probe);
const uint8_t *shimmer_host_core_neurolynq_port_probe_next_write(ShimmerNeuroLynqPortProbe *probe,
                                                                 uint32_t *len);
/* A SHIMMER_NEUROLYNQ_PROBE_ role; -1 until decided */
int32_t shimmer_host_core_neurolynq_port_probe_role(ShimmerNeuroLynqPortProbe *probe);
/* A SHIMMER_DEVICE_ item of the READ VER reply, whatever it named; -1: none read */
int32_t shimmer_host_core_neurolynq_port_probe_version(ShimmerNeuroLynqPortProbe *probe,
                                                       int32_t item);
uint32_t shimmer_host_core_neurolynq_port_probe_step_count(ShimmerNeuroLynqPortProbe *probe);
/* NULL for a step or item not there */
const char *shimmer_host_core_neurolynq_port_probe_step_text(ShimmerNeuroLynqPortProbe *probe,
                                                             uint32_t step, int32_t item);

#ifdef __cplusplus
}
#endif

#endif /* SHIMMER_HOST_CORE_H */
