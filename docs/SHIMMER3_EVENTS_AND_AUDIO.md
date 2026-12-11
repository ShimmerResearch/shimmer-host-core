# Shimmer3 and Shimmer3R: event markers, audio and the sound level

Three features the firmware gained after the Java driver, so the firmware's documents are the
reference for each one:

- the event channel: the user button's and the TTL input's records;
- a Shimmer3R's audio recording;
- a Shimmer3R's sound-level channel.

Each has a configuration byte (232 for the event channel, 233 for audio and the sound level). The
event channel and audio each have a probe that asks the device whether it has the feature, and
files written beside each SD data file.

The firmware's documents in log-and-stream-common are the
[event channel](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_EVENT_CHANNEL.md), [audio](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3R_AUDIO.md), the
[configuration memory](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md) (§8.3 and §8.5) and the
[Bluetooth protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md) (§5.3 and §7.15). The code is
`src/event_channel.rs` and `src/audio.rs`.

## The event channel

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

## Audio recording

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

## The sound level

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
