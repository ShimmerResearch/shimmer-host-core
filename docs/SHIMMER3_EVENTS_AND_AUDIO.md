# Shimmer3 and Shimmer3R: event markers, audio and the sound level

Three features the firmware gained after the Java driver:

- **the event channel**: the user button's and the TTL input's records;
- **audio recording** on a Shimmer3R;
- **the sound level**, a Shimmer3R channel.

The Java driver has none of them, so the firmware's documents and source in log-and-stream-common
are the reference for each. Each has a configuration byte: 232 for the event channel, 233 for audio
and the sound level. The event channel and audio each have a probe, which asks the device whether it
has the feature, and files written beside each SD data file. The code is `src/logandstream/event_channel.rs` and
`src/logandstream/audio.rs`.

## The event channel

The event channel records each edge of the user button and the TTL input, with its own time from the
real-time clock (RTC). LogAndStream firmware with it writes the records to an event file beside each
SD data file, and sends them to a Bluetooth host that opts in. Configuration byte 232 sets what the
button does, what else may start SD logging, and whether the TTL input is recorded.

The firmware's documents are
[the event channel](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_EVENT_CHANNEL.md),
the [Bluetooth protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md)
§7.15 and the
[configuration memory](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md)
§8.3.

### Configuration byte 232

The library reads all 256 values by the firmware's rules (`Configuration/shimmer_button_log_mode.c`).
0xFF, which older firmware leaves, reads as "as before".

- **The settings** `button_mode`, `log_triggers` and `ttl_input` are on a `Configuration` whose
  firmware has the byte (`Configuration::event_channel`). The byte stays as stored, 0xFF included,
  until one of them is set.
- **Out of "as before",** `button_mode` keeps what undock did, as `with_press_recording` does.
  Unless the host has set `log_triggers`, they become "host command or undock" where Start Logging
  On Button Press was off, and "host command only" where it was on. This holds for a device read
  in "as before", and for the change that leaves it: a mode set to "as before" and back before a
  write keeps the triggers the device holds, a later change of mode leaves them, and triggers the
  byte already holds in "as before" are kept. `log_triggers` is held
  (`setting_gate`), and not listed among the settings, while the mode is "as before", since the
  firmware does not read them then; it is still read and set by name.
- **`apply_button_log_mode_rules`** makes the firmware's own checks on the byte before a write, so
  that what is written is what the device holds. It corrects the byte, clears single touch, and
  holds Start Logging On Button Press at the mode's nearest equivalent. On SR48-6-0 it allows no
  press recording and no TTL input.

The button mode holds two settings a host can show apart: whether presses are recorded, and what a
press does to logging (as before, nothing, a single press or a double press).

- `split_button_mode` and `join_button_mode` convert between the mode and its two settings.
- `can_record_presses_with` gives the pairs the firmware has a mode for: recording goes with no
  press or a double press only.
- `with_press_recording` turns recording on in a byte, moving a single press to a double press and
  "as before" to what Start Logging On Button Press made of it. `without_press_recording` takes it
  out.

C ABI 23 gives every binding the first four (`button_mode_records_presses`, `button_mode_logging`,
`join_button_mode`, `can_record_presses_with`, `with_press_recording`), and `BUTTON_LOGGING_OPTIONS`
as choices a host can list (`button_logging_option_*`). `without_press_recording` stays in the
library, since splitting a byte and joining it with recording off gives the same byte.

### The records

- **The event file** (`EventFile`): a 64-byte `SEVT` header, then 16-byte records, read at the
  lengths its own header gives.
- **The frame** over Bluetooth: `[0x8A][0xBB][length][record][CRC-16]`. It has no ACK, and its own
  CRC whatever the link's checksum mode.
- **The status** ([below](#records-over-bluetooth)), and **an SD header's byte 225**
  (`sd_button_log_mode`).

The event file is the first companion file: one written beside a data file, at its path under a root
of its own (`events/` for `data/`). `sd_transfer::COMPANION_KINDS` lists the kinds, and
`companion_path` and `data_path_for_companion` pair them by path, so a further kind is one more
entry, as it is in the firmware's tables.

### Records over Bluetooth

The first releases with the event channel are LogAndStream_Shimmer3R v1.01.026 and
LogAndStream_Shimmer3 v1.01.010. The builds before a release report the version of the release
before them, so a host asks the device. From READY:

- **`probe_event_channel`** asks with an opt-out, which changes nothing. Firmware with the event
  channel ACKs it, and firmware without NACKs it. `event_channel` holds the answer.
- **`set_event_stream`** opts the link in or out, and ends with its own event.
- **`read_event_channel_status`** reads the status, and ends with its own event.

The probe and the opt-in are SET_FEATURE calls, and neither goes to firmware older than SET_FEATURE
itself: LogAndStream v1.00.017 on a Shimmer3, v1.00.052 on a Shimmer3R. That firmware would run its
bytes as commands and ACK them.

Once the link opts in, each record comes as an `Event::EventRecord`, its frame taken once its CRC
checks out. A record is found wherever it comes: on an idle link, in front of or behind a reply,
cut across notifications, between data packets, or among an SD download's frames. Frames are not looked for
during the data-rate test or the factory test, so a host opts out first. A link that has not opted
in is read just as it would be without the event channel.

**While streaming**, the probe and the opt-in work too. SET_FEATURE is sent at once, and its ACK (or
the NACK of firmware without the event channel) is taken from between two packets in every checksum
mode. Every packet of the running stream is kept. Frames are looked for from the moment SET_FEATURE
is sent, including the inputs' state that the firmware sends straight after the ACK. Unanswered after
2 s, the call ends not complete and the stream carries on.

### The event channel in the C ABI

C ABI 22 gives every binding:

- **The calls** `probe_event_channel`, `set_event_stream` and `read_event_channel_status`, and the
  query `event_channel` (1, 0, or -1 until the device has been asked).
- **Three events**, each with values and a text:
  - EVENT_STREAM_RESULT: complete, enabled.
  - EVENT_RECORD: the record's type, flags, sequence number, ticks, channel, state and dropped
    count. Its text says what the record says.
  - EVENT_CHANNEL_STATUS: the status's ten figures. Its text is the summary.
- **The configuration**: a connected device's configuration handle has byte 232's settings exactly
  where the device has said it has the event channel. `config_set_event_channel` says so for bytes
  read some other way. `config_apply_firmware_rules` makes the firmware's checks on a configuration
  for the connected device, and returns how many bytes it changed. It is
  `Configuration::apply_firmware_rules`: the TCXO rule always, byte 232's where the device has the
  event channel, byte 233's where it records audio.
- **What the device does with it** (C ABI 45), so that a host need not work it out:
  `config_board_support` gives the board's inputs as `SHIMMER_LOGANDSTREAM_BOARD_*` flags (records
  presses, the TTL input; a Shimmer3R's SR48-6-0 has neither, `Configuration::board_support`).
  `config_button_log_mode_behaviour` gives what byte 232 does as the firmware reads it with byte
  217 and the board, as `SHIMMER_LOGANDSTREAM_BUTTON_*` flags (a press toggles logging, a double
  press, presses recorded, an undock start, logging disabled, the button disabled), or -1 where the
  configuration has no event channel (`Configuration::button_log_mode_behaviour`, over
  `event_channel::describe`).
- **Files**: `event_file_parse` reads an event file into records of named fields
  (`file_records_*`): its header, then each record with what it says. `sd_companion_*` and
  `sd_data_path_for_companion` list the kinds of companion file and pair their paths.
  `sd_data_file_button_log_mode` and `sd_session_button_log_mode` give an SD header's byte 225.

*Added in C ABI 22 (DEV-971), in every binding, the button mode in two parts in C ABI 23, and the
board's inputs and byte 232's behaviour in C ABI 45.
Tests: `tests/logandstream/event_channel.rs` (70 tests) holds byte 232 to the firmware's rules for
every value. It decodes the documents' worked event file and frame byte for byte, CRC included, and
drives the protocol against a device scripted after the recorded Shimmer3R. Traces: 14 conformance
traces (`event_channel_*`), and a file records trace of event files (`file_records_event_files`). A
fifteenth, `events_and_audio_view`, holds what the Capture apps do in their event markers and audio
view, for their recorded sensor to answer. It covers the handshake on v1.01.026, both probes,
bytes 232 and 233 edited and written, the opt-in and three records, both statuses, and the opt-out.
`tests/ffi/abi.rs`, the WebAssembly interpreter and every binding replay them through the C ABI. The button mode in two
parts has its own trace (`button_mode_parts`, C ABI 23). Nothing has been run against a device.*

## Audio recording

A Shimmer3R whose firmware has audio recording records from its microphone while it logs to SD.
Beside each data file it writes a WAV of the raw 16 kHz audio and a file of its fingerprint (landmark
hashes, which store no audio). Configuration byte 233 says which it keeps.

The firmware's documents are
[audio](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3R_AUDIO.md),
the [configuration memory](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_CONFIGURATION_INFOMEM.md)
§8.5 and the
[Bluetooth protocol](https://github.com/ShimmerResearch/log-and-stream-common/blob/main/docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md)
§5.3.

### Configuration byte 233

The library reads all 256 values by the firmware's rule (`Configuration/shimmer_audio_mode.c`). The
mode, in bits 0-1, is one of:

| Mode | What is kept |
|---|---|
| 0 | Nothing: off |
| 1 | The fingerprint |
| 2 | The fingerprint and raw audio |
| 3 | Raw audio |

The byte reads as off when bit 7 is set (as in 0xFF, which older firmware leaves), when it holds a
reserved gain preset, or when its mode is not built.

- **`audio_mode`** is the setting, on a Shimmer3R `Configuration` whose firmware has the byte
  (`Configuration::audio`).
- **`apply_audio_mode_rules`** makes the firmware's check before a write.
- **Modes 2 and 3 record speech.** `audio::mode_records_speech` says which, and a host asks the
  user before setting them.

### The audio status

- **Status byte 1**: bits 1 and 2 are audio recording and audio fault, beside USB in bit 0
  (`DeviceStatus::audio_recording`, `audio_fault`). From C ABI 22 they are the STATUS event's tenth
  and eleventh values, -1 where the firmware sends one status byte.
- **GET_AUDIO_STATUS**: `0xBC` → `0xBD` and 32 bytes (`AudioStatus`).

### Asking whether a device records audio

LogAndStream_Shimmer3R v1.01.026 is the first release that records audio. The builds before it that
do report the release they were cut from, v1.01.025. So `probe_audio`, from READY:

- sends nothing to firmware its version rules out (`audio::may_record_audio`) or rules in (v1.01.026
  or later, `audio::records_audio`);
- on v1.01.025, sends GET_AUDIO_STATUS. A reply within a second says yes. Silence says no, and does
  not fail the protocol.

0xBC was never a command before DEV-99 and takes no arguments, so firmware without audio drops it,
with nothing after it to run as a command. `audio` holds the answer, and `read_audio_status` reads
the status once it is yes.

### The audio files

- **`AudioWavHeader`** reads the WAV's `shim` chunk: the data file's initial timestamp to pair on,
  the first and last sample clocks, whether the file closed, and the session's fault and counters.
  For a file cut short, it gives the sample count from the file's length.
- **`sample_ticks`** places a sample on the Shimmer clock between the first and last sample clocks.
- **`AudioFingerprintFile`** reads the `SAFP` header, then each chunk and its landmark records,
  each with audfprint's hash. A last chunk cut short is flagged.

`audio` is the second of `sd_transfer::COMPANION_KINDS`, with `.WAV` and `.AFP`. An SD header's byte
226 is `sd_audio_mode`.

### Audio in the C ABI

C ABI 22 gives every binding:

- **The calls** `probe_audio` and `read_audio_status`, and the query `audio` (1, 0, or -1 until the
  device has been asked).
- **Two events**, each with values and a text:
  - AUDIO_SUPPORT: 1 yes, 0 no, -1 not finished.
  - AUDIO_STATUS: the status's twelve fields in their order. Its text is the summary.
- **The STATUS event's** eleven values, audio recording and audio fault last.
- **The configuration**: a connected device's configuration handle has byte 233's settings
  (`audio_mode`, `sound_level`) exactly where the device has said it records audio.
  `config_set_audio` says so for bytes read some other way. `audio_mode_records_speech` tells a host
  which values to ask the user about, and `config_apply_firmware_rules` corrects the byte before a
  write.
- **Files**: `audio_wav_header_parse` reads a WAV's header from its first 512 bytes and the file's
  length, so a host need not pass a large file in. `audio_fingerprint_file_parse` reads a
  fingerprint file. Each gives records of named fields (`file_records_*`): for a fingerprint file,
  its header, then each chunk and each landmark in the file's order, a landmark with its hash and
  its time. `sd_companion_*` gives the `audio/` paths, and `sd_data_file_audio_mode` and
  `sd_session_audio_mode` an SD header's byte 226.

*Added in C ABI 22 (DEV-99), in every binding. The STATUS event's values grew then from nine to
eleven, which changed the status lines of 158 existing traces and nothing else in them. Tests:
`tests/logandstream/audio.rs` (37 tests) holds byte 233 to the firmware's rule for every value, and
reads files packed as the firmware packs them with its host test's values. It drives the probe and
the status against a device scripted after the recorded Shimmer3R, one that answers and one that
does not. Traces: 9 conformance traces (`audio_*`, a tenth from `tests/logandstream/sound_level.rs`)
and two file records traces (`file_records_audio_wav_headers`,
`file_records_audio_fingerprint_files`). `tests/ffi/abi.rs`, the WebAssembly interpreter and every
binding replay them through the C ABI. Nothing has been run against a device.*

## The sound level

The sound level is a Shimmer3R channel, ID 0x38: the A-weighted level, LAeq, over the most recent
completed 128 ms block of microphone audio. It comes as a signed 16-bit little-endian count of
0.01 dB(A) SPL. Unlike the audio files it is in the data, streamed and logged, so every binding gets
it as a column with no change to the C ABI. LogAndStream_Shimmer3R v1.01.026 is the first release
with the channel. The code is `src/logandstream/audio.rs` and the device model, from the firmware's
specification, as the Java driver has none of it.

- **The column**, `Sound_Level`, is calibrated in dB(A) (`audio::sound_level_db_a`) and raw, after
  GSR's columns. It is **nominal**: the firmware adds the fitted microphone's datasheet sensitivity,
  and no unit has been checked against a calibrated sound level meter.
- **No level**: `0x8000` says there is none (capture settling, for about its first 256 ms, stopped
  or failed). It calibrates to NaN, never -327.68 dB. The column stays, so every sample keeps its
  width.
- **Timing**: a value describes the block that ended 0-128 ms before its packet's timestamp, and the
  firmware's main loop can add up to about 0.2 s more while an SD card is slow. Neither is corrected.
- **Layout**: two bytes on a Shimmer3R, none on a Shimmer3, which has no microphone and never lists
  it. The firmware puts it just before GSR, the ADCs and the battery, so the battery stays last. The
  inquiry's channel list, or a Shimmer3R SD header's, places it like any channel.

### Turning it on

Byte 233's bit 4 turns it on, whatever the mode in bits 0-1, which still governs only what goes to
the SD card.

- `audio::correct` keeps bit 4 and clears bits 5-6. Bit 7 or a reserved gain preset still makes the
  whole byte 0.
- `sound_level` reads the bit and `with_sound_level` sets it. The setting `sound_level` sits beside
  `audio_mode`, and reaches a host with it ([C ABI 22](#audio-in-the-c-abi)).
- `mode_records_speech` reads a whole byte by its bits 0-1.

Firmware without the channel clears the bit when it corrects the byte. So a host learns whether a
unit has it by writing the bit and reading the configuration back
(`sound_level_supported_by_readback`). That works only on firmware that has byte 233, as older
firmware stores the byte as written. C ABI 45 gives every binding the rule as
`logandstream_sound_level_supported_by_readback(written, read_back)`: 1 or 0, and -1 where the byte
written did not set bit 4, which asks nothing.

*Added with DEV-1413. Tests: `tests/logandstream/sound_level.rs` (6 tests) decodes the channel from
an inquiry's channel list and from an SD data file, no level included, and
`tests/logandstream/audio.rs` holds bit 4 to the rule. `tests/logandstream/sound_level.rs` also
replays 200 packets a Shimmer3R streamed on the channel's firmware build
(`tests/data/shimmer3r_sound_level_stream.bin`) against the levels the firmware's own test rig
decoded from them, a run that is the conformance trace `audio_sound_level_stream`.*
