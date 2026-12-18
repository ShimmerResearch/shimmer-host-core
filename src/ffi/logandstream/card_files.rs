//! The event channel and audio recording, configuration bytes 232 and 233, and the files written beside a data file.

use crate::ffi::*;

// --- The event channel and audio recording (ABI 22) ----------------------------------------------
//
// The button's and the TTL input's records, which firmware with the event channel sends to a host
// that opts in and writes to an event file beside each SD data file (`event_channel`); and a
// Shimmer3R's audio recording, its recorder's status over the link and the WAV and fingerprint
// files it writes beside each data file (`audio`). Whether a device's firmware has either is asked
// of the device, since its version does not always say; configuration bytes 232 and 233 hold their
// settings, which a configuration offers only where the device has said yes.

/// ABI 22: how `probe_event_channel` or `set_event_stream` ended; each ends with exactly one.
/// `event_values`, two: complete (1 if the device acknowledged it, else 0) and enabled (1 for an
/// opt-in, 0 for an opt-out and for the probe). `event_text` says what happened, or why not.
pub const SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT: i32 = 30;
/// ABI 22: one of the event channel's records, once the link has opted in. `event_values`, seven,
/// as `EventRecord::values`: the type, the flags, the sequence number, the ticks, the channel, the
/// state and the dropped count. `event_text` says what the record is ("Button pressed").
pub const SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD: i32 = 31;
/// ABI 22: the event channel's status, from `read_event_channel_status`. `event_values`, ten, as
/// `EventChannelStatus::values`: the inputs enabled, streaming, file open, file error, TTL armed,
/// TTL throttled, the inputs' state, the next sequence number, the edges dropped this session and
/// the records lost on the link. `event_text` is its summary.
pub const SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS: i32 = 32;
/// ABI 22: how `probe_audio` ended; it ends with exactly one. `event_values`, one: 1 if the
/// firmware records audio, 0 if not, -1 if the probe could not finish. `event_text` says what
/// happened.
pub const SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT: i32 = 33;
/// ABI 22: the audio recorder's status, from `read_audio_status`. `event_values`, twelve, as
/// `AudioStatus::values`: the version, the mode, the state, the fault, the seconds recorded, the
/// silence samples, the escape drains, the write errors, the ADF errors, those that were
/// saturation, the fingerprint chunks and those skipped. `event_text` is its summary.
pub const SHIMMER_EVENT_LOGANDSTREAM_AUDIO_STATUS: i32 = 34;

/// `sd_companion_path`'s `extension` for none: a folder's companion folder, or the file of a kind
/// whose files have no extension.
pub const SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION: i32 = -1;

/// Asks the device whether its firmware has the event channel, from READY (probe_event_channel):
/// an opt-out, which changes nothing. An EVENT_STREAM_RESULT; `event_channel` then holds the
/// answer. Firmware older than SET_FEATURE is not asked, and has none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_probe_event_channel(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.probe_event_channel(Time::new(monotonic_ms, wall_ms))
    })
}

/// Opts this link in to the event channel's records (`enabled` non-zero) or out, from READY
/// (set_event_stream): an EVENT_STREAM_RESULT, and once in, an EVENT_RECORD for each record, the
/// inputs' state at the opt-in first, in any state but the data-rate test and the factory test.
/// It lasts for this link only.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_event_stream(
    p: *mut ShimmerLogAndStream,
    enabled: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_event_stream(enabled != 0, Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the event channel's status, from READY (read_event_channel_status): an
/// EVENT_CHANNEL_STATUS. Sent only once the device has said it has the event channel; otherwise a
/// DISCARDED says so, and nothing is sent.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_event_channel_status(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_event_channel_status(Time::new(monotonic_ms, wall_ms))
    })
}

/// Asks the device whether its firmware records audio, from READY (probe_audio): an
/// AUDIO_SUPPORT; `audio` then holds the answer. Only a Shimmer3R on LogAndStream v1.01.025 is
/// sent anything (GET_AUDIO_STATUS, silence for a second meaning no, and not failing the
/// protocol): the version answers for every other.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_probe_audio(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.probe_audio(Time::new(monotonic_ms, wall_ms)))
}

/// Reads the audio recorder's status, from READY (read_audio_status): an AUDIO_STATUS. Sent only
/// once the device has said it records audio; otherwise a DISCARDED says so, and nothing is sent.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_audio_status(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_audio_status(Time::new(monotonic_ms, wall_ms)))
}

/// Whether the firmware has the event channel and configuration byte 232, as the device answered
/// `probe_event_channel` or `set_event_stream`: 1 yes, 0 no, -1 not known yet (and for a null
/// handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_event_channel(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| p.protocol.event_channel().map_or(-1, i32::from))
}

/// Whether the firmware records audio and has configuration byte 233, as `probe_audio` found: 1
/// yes, 0 no, -1 not known yet (and for a null handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_audio(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| p.protocol.audio().map_or(-1, i32::from))
}

// --- Configuration bytes 232 and 233 (ABI 22) ----------------------------------------------------
//
// A connected device's configuration (`config_new_from_device`) has byte 232's settings
// (`button_mode`, `log_triggers`, `ttl_input`) exactly where the device has said it has the event
// channel, and byte 233's (`audio_mode`, `sound_level`) exactly where it has said it records
// audio, as they stood when the handle was made: probe first. Bytes read some other way
// (`config_new`, `config_new_from_dock`) have neither until the host says so here.

/// Says whether the firmware the configuration's bytes are for has the event channel (`on`
/// non-zero), which brings byte 232's settings in or takes them out: list the settings again
/// afterwards. Ignored for bytes too short to hold byte 232.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_set_event_channel(
    c: *mut ShimmerLogAndStreamConfiguration,
    on: u32,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.config.set_event_channel(on != 0);
        SHIMMER_OK
    })
}

/// Says whether the firmware the configuration's bytes are for records audio (`on` non-zero),
/// which brings byte 233's settings in or takes them out: list the settings again afterwards.
/// Ignored on a Shimmer3, which has no microphone, and for bytes too short to hold byte 233.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_set_audio(
    c: *mut ShimmerLogAndStreamConfiguration,
    on: u32,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.config.set_audio(on != 0);
        SHIMMER_OK
    })
}

/// Makes on a configuration the checks the connected device's firmware will make when it takes
/// it, so that what is written is what reads back (`Configuration::apply_firmware_rules`): the
/// TCXO setting cleared, always; byte 232's rules, for the connected device's board, where it has
/// said it has the event channel; byte 233's rule where it has said it records audio. Call it
/// before `write_configuration`. How many bytes it changed, 0 for none; SHIMMER_ERROR_ARGUMENT for
/// a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_apply_firmware_rules(
    p: *mut ShimmerLogAndStream,
    c: *mut ShimmerLogAndStreamConfiguration,
) -> i32 {
    if p.is_null() || c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let device = p.protocol.model();
        with(c, SHIMMER_ERROR_INTERNAL, |c| {
            c.config.apply_firmware_rules(device).len() as i32
        })
    })
}

/// Whether a value of configuration byte 233, or of its `audio_mode` setting, keeps raw audio,
/// which records speech: 1 for modes 2 and 3, which a host asks the user to confirm before it
/// writes, else 0. A whole byte is read by its bits 0-1. SHIMMER_ERROR_ARGUMENT for a value that
/// is not a byte.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_audio_mode_records_speech(value: u32) -> i32 {
    match u8::try_from(value) {
        Ok(value) => i32::from(audio::mode_records_speech(value)),
        Err(_) => SHIMMER_ERROR_ARGUMENT,
    }
}

// --- What the configuration's device does with bytes 232 and 233 (ABI 45) ------------------------

/// ABI 45, `config_board_support`: the board passes the button's presses to the firmware, which can
/// record them.
pub const SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES: i32 = 1;
/// ABI 45, `config_board_support`: the board has the TTL input.
pub const SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT: i32 = 2;

/// ABI 45, `config_button_log_mode_behaviour`: a press starts and stops logging.
pub const SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING: i32 = 1;
/// ABI 45: it takes a double press.
pub const SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS: i32 = 2;
/// ABI 45: every press is recorded in the event file.
pub const SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES: i32 = 4;
/// ABI 45: undocking starts logging.
pub const SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING: i32 = 8;
/// ABI 45: nothing can start SD logging.
pub const SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED: i32 = 16;
/// ABI 45: the button does nothing, its LED included.
pub const SHIMMER_LOGANDSTREAM_BUTTON_DISABLED: i32 = 32;

/// What the configuration's device's board supports of the event channel's inputs, as the firmware
/// decides it: SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES and SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT,
/// or'd. A Shimmer3R with an SR48-6-0 board has neither (0); every other board has both.
/// SHIMMER_ERROR_ARGUMENT for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_board_support(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let board = c.config.board_support();
        let mut flags = 0;
        if board.records_button_edges {
            flags |= SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES;
        }
        if board.ttl_input {
            flags |= SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT;
        }
        flags
    })
}

/// What configuration byte 232 does on the configuration's device as the bytes stand, worked out
/// as the firmware works it out, with Start Logging On Button Press (byte 217) and the board: the
/// SHIMMER_LOGANDSTREAM_BUTTON_* flags that hold, or'd (0 for none). -1 where the configuration has
/// no event channel, whose firmware does not read the byte (and for a null handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_button_log_mode_behaviour(
    c: *mut ShimmerLogAndStreamConfiguration,
) -> i32 {
    with(c, -1, |c| match c.config.button_log_mode_behaviour() {
        Some(b) => {
            let mut flags = 0;
            for (holds, flag) in [
                (
                    b.press_toggles_logging,
                    SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING,
                ),
                (b.double_press, SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS),
                (
                    b.records_presses,
                    SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES,
                ),
                (
                    b.undock_starts_logging,
                    SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING,
                ),
                (
                    b.logging_disabled,
                    SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED,
                ),
                (b.button_disabled, SHIMMER_LOGANDSTREAM_BUTTON_DISABLED),
            ] {
                if holds {
                    flags |= flag;
                }
            }
            flags
        }
        None => -1,
    })
}

/// Whether the firmware has the sound-level channel, from configuration byte 233 as a host wrote it
/// and as the device read it back: 1 when bit 4 came back (the firmware has the channel), 0 when the
/// firmware cleared it (it has not). -1 when the byte written did not set bit 4, which asks
/// nothing, and for a value that is not a byte. Ask only where the configuration has audio: firmware
/// from before audio recording stores the byte as written.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sound_level_supported_by_readback(
    written: u32,
    read_back: u32,
) -> i32 {
    match (u8::try_from(written), u8::try_from(read_back)) {
        (Ok(written), Ok(read_back)) => {
            match audio::sound_level_supported_by_readback(written, read_back) {
                Some(has) => i32::from(has),
                None => -1,
            }
        }
        _ => -1,
    }
}

// --- The files written beside a data file (ABI 22) -----------------------------------------------
//
// An event file, an audio WAV's header or an audio fingerprint file, read once from its bytes
// into records of named fields, as a factory test report is: record 0 the header's
// (`EventFile::fields`, `AudioWavHeader::fields`, `AudioFingerprintFile::fields`), then one per
// record of the file, in its order. A file that does not read gives a handle with no records,
// whose refusal says why.

/// One file, read: its records' fields (key, number, text), or why it does not read.
pub struct ShimmerFileRecords {
    records: Vec<CRecord>,
    refusal: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerFileRecords {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A handle of what `read` read, or of why it did not; null if it panicked.
fn file_records(read: impl FnOnce() -> Result<Vec<Record>, String>) -> *mut ShimmerFileRecords {
    catch_unwind(AssertUnwindSafe(|| {
        let (records, refusal) = match read() {
            Ok(records) => (records.iter().map(c_record).collect(), None),
            Err(why) => (Vec::new(), Some(c_string(&why))),
        };
        Box::into_raw(Box::new(ShimmerFileRecords {
            records,
            refusal,
            poisoned: false,
        }))
    }))
    .unwrap_or(ptr::null_mut())
}

/// Reads an event file, the companion of a data file under `events/`, whole (`EventFile::parse`).
/// Record 0 is its header, then one record per event record. Null only for a null pointer with a
/// length. Free it with `file_records_free`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_event_file_parse(
    data: *const u8,
    len: u32,
) -> *mut ShimmerFileRecords {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    file_records(|| EventFile::parse(bytes).map(|f| f.fields()))
}

/// Reads an audio WAV's header, from the file's first 512 bytes or more of it. `file_length` is
/// the whole file's length in bytes, from which a file cut short has its sample count; 0 where it
/// is not known, and then the count is from `len` where more than the header was given
/// (`AudioWavHeader::parse`, `parse_of_length`). One record. Null only for a null pointer with a
/// length. Free it with `file_records_free`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_audio_wav_header_parse(
    data: *const u8,
    len: u32,
    file_length: u64,
) -> *mut ShimmerFileRecords {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    file_records(|| {
        let header = if file_length == 0 {
            AudioWavHeader::parse(bytes)
        } else {
            AudioWavHeader::parse_of_length(bytes, file_length)
        };
        header.map(|h| vec![h.fields()])
    })
}

/// Reads an audio fingerprint file, whole (`AudioFingerprintFile::parse`). Record 0 is its
/// header; then, in the file's order, a record per chunk (`kind` CHUNK) and per landmark of it
/// (`kind` LANDMARK). Null only for a null pointer with a length. Free it with
/// `file_records_free`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_audio_fingerprint_file_parse(
    data: *const u8,
    len: u32,
) -> *mut ShimmerFileRecords {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    file_records(|| AudioFingerprintFile::parse(bytes).map(|f| f.fields()))
}

/// # Safety
/// `r` must come from `shimmer_host_core_logandstream_event_file_parse`, `_audio_wav_header_parse` or
/// `_audio_fingerprint_file_parse` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_file_records_free(r: *mut ShimmerFileRecords) {
    if !r.is_null() {
        drop(Box::from_raw(r));
    }
}

/// Why the file does not read; null for one that does (and for a null handle).
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_refusal(
    r: *mut ShimmerFileRecords,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        r.refusal.as_ref().map_or(ptr::null(), |why| why.as_ptr())
    })
}

/// How many records the file has: its header's and one for each record read; 0 for a file that
/// does not read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_record_count(
    r: *mut ShimmerFileRecords,
) -> u32 {
    with(r, 0, |r| r.records.len() as u32)
}

/// How many fields record `record` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_count(
    r: *mut ShimmerFileRecords,
    record: u32,
) -> u32 {
    with(r, 0, |r| {
        r.records.get(record as usize).map_or(0, |f| f.len() as u32)
    })
}

/// Field `i` of record `record`: its name (e.g. "file_open_ticks", "describe"), the same in every
/// release and binding; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_key(
    r: *mut ShimmerFileRecords,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_key(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_number(
    r: *mut ShimmerFileRecords,
    record: u32,
    i: u32,
) -> f64 {
    with(r, f64::NAN, |r| {
        field_number(r.records.get(record as usize), i)
    })
}

/// Field `i` of record `record`, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_file_records_field_text(
    r: *mut ShimmerFileRecords,
    record: u32,
    i: u32,
) -> *const c_char {
    with(r, ptr::null(), |r| {
        field_text(r.records.get(record as usize), i)
    })
}

// --- The files' paths on the card, and an SD header's two bytes (ABI 22) -------------------------
//
// Each kind of file written beside a data file has a root of its own on the card
// (`sd_transfer::COMPANION_KINDS`): `events` for the event file, which has the data file's name,
// and `audio` for the WAV and the fingerprint file, which add an extension to it.

/// Each kind's root and extensions, NUL-terminated, made once.
fn companion_names() -> &'static [(CString, Vec<CString>)] {
    static NAMES: OnceLock<Vec<(CString, Vec<CString>)>> = OnceLock::new();
    NAMES.get_or_init(|| {
        COMPANION_KINDS
            .iter()
            .map(|k| {
                let extensions = k.extensions.iter().map(|e| c_string(e)).collect();
                (c_string(k.root), extensions)
            })
            .collect()
    })
}

/// How many kinds of file the firmware writes beside a data file.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_companion_kind_count() -> u32 {
    COMPANION_KINDS.len() as u32
}

/// Kind `kind`'s name, the root of its tree on the card ("events", "audio"), where `data` is the
/// data files'; null if out of range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_companion_kind_name(
    kind: u32,
) -> *const c_char {
    companion_names()
        .get(kind as usize)
        .map_or(ptr::null(), |(root, _)| root.as_ptr())
}

/// How many extensions kind `kind`'s files have, one file for each beside a data file: 0 for a
/// kind whose one file has the data file's own name (the event file), and if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_companion_extension_count(kind: u32) -> u32 {
    COMPANION_KINDS
        .get(kind as usize)
        .map_or(0, |k| k.extensions.len() as u32)
}

/// Extension `i` of kind `kind`, with its dot, as the firmware writes it (".WAV"); null if out
/// of range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_companion_extension(
    kind: u32,
    i: u32,
) -> *const c_char {
    companion_names()
        .get(kind as usize)
        .and_then(|(_, extensions)| extensions.get(i as usize))
        .map_or(ptr::null(), |e| e.as_ptr())
}

/// The path of kind `kind`'s companion to a data path (`sd_transfer::companion_path`): a folder's
/// companion folder (`data/T_1/S-000` is `events/T_1/S-000`), or a data file's companion file,
/// with the kind's extension `extension` where its files have one (`data/T_1/S-000/001` is
/// `audio/T_1/S-000/001.WAV`); SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION (-1) for a folder, and for a
/// kind without extensions. Null when `data_path` is not under `data/`, for a kind or an
/// extension out of range, and for a null string. Valid until the next call to this function.
///
/// # Safety
/// `data_path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_companion_path(
    p: *mut ShimmerLogAndStream,
    data_path: *const c_char,
    kind: u32,
    extension: i32,
) -> *const c_char {
    let Some(data_path) = host_str(data_path) else {
        return ptr::null();
    };
    with(p, None, |p| {
        let kind = COMPANION_KINDS.get(kind as usize)?;
        let extension = match extension {
            SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION => "",
            i => *kind.extensions.get(usize::try_from(i).ok()?)?,
        };
        let path = sd_transfer::companion_path(data_path, kind, extension)?;
        p.current_companion_path = c_string(&path);
        Some(p.current_companion_path.as_ptr())
    })
    .unwrap_or(ptr::null())
}

/// The data path a companion path belongs with, the inverse of `sd_companion_path`
/// (`sd_transfer::data_path_for_companion`): `audio/T_1/S-000/001.AFP` is `data/T_1/S-000/001`.
/// Null when `path` is under no kind's root, and for a null string. Valid until the next call to
/// this function.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_data_path_for_companion(
    p: *mut ShimmerLogAndStream,
    path: *const c_char,
) -> *const c_char {
    let Some(path) = host_str(path) else {
        return ptr::null();
    };
    with(p, None, |p| {
        let data = sd_transfer::data_path_for_companion(path, COMPANION_KINDS)?;
        p.current_data_path = c_string(&data);
        Some(p.current_data_path.as_ptr())
    })
    .unwrap_or(ptr::null())
}

/// An SD header's byte 225, configuration byte 232 as the firmware acted on it for this file,
/// raw (firmware before the field leaves 0xFF); -1 until the header is read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_button_log_mode(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> i32 {
    with(f, -1, |f| {
        f.file.model().sd_button_log_mode().map_or(-1, i32::from)
    })
}

/// A Shimmer3R SD header's byte 226, configuration byte 233 as the firmware acted on it for this
/// file, raw (firmware before the field leaves 0xFF); -1 until the header is read, and for a
/// Shimmer3, whose header has none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_audio_mode(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> i32 {
    with(f, -1, |f| {
        f.file.model().sd_audio_mode().map_or(-1, i32::from)
    })
}

/// `calibration_warning_count`, of an SD data file: the warnings its header's calibrations call for
/// (ABI 30). 0 until the header is read. Found afresh; the other sd_data_file_calibration_warning_
/// functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> u32 {
    with(f, 0, |f| {
        f.calibration_warnings = f.file.model().calibration_warnings();
        f.calibration_warnings.len() as u32
    })
}

/// `calibration_warning_key`, of an SD data file; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(
    f: *mut ShimmerLogAndStreamSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| {
        warning_text(&f.calibration_warnings, i, CalibrationWarning::key)
    })
}

/// `calibration_warning`, of an SD data file: warning `i`'s message; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_calibration_warning(
    f: *mut ShimmerLogAndStreamSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| {
        warning_text(&f.calibration_warnings, i, CalibrationWarning::message)
    })
}

/// `sd_data_file_button_log_mode`, of the session's last file whose header was accepted; -1
/// before one is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_button_log_mode(
    s: *mut ShimmerLogAndStreamSdSession,
) -> i32 {
    with(s, -1, |s| {
        s.session.model().sd_button_log_mode().map_or(-1, i32::from)
    })
}

/// `sd_data_file_audio_mode`, of the session's last file whose header was accepted; -1 before
/// one is, and for a Shimmer3.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_audio_mode(
    s: *mut ShimmerLogAndStreamSdSession,
) -> i32 {
    with(s, -1, |s| {
        s.session.model().sd_audio_mode().map_or(-1, i32::from)
    })
}

// --- The button mode in two parts (ABI 23) -------------------------------------------------------
//
// Configuration byte 232's button mode (bits 0-2) as the two settings it holds: whether every
// press is recorded, and what a press does to logging (`event_channel::split_button_mode` and its
// kin). A host can offer press recording as an enable of its own, beside the sensors, and what a
// press does as a setting, and join them into the mode it writes with `config_set`'s
// `button_mode`.

/// ABI 23: what a press does to logging (`ButtonLogging`), in the order `BUTTON_LOGGING_OPTIONS`
/// offers them. As before: Start Logging On Button Press (byte 217 bit 5) decides (mode 0).
pub const SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_AS_BEFORE: i32 = 0;
/// A press never starts or stops logging (modes 1 and 5).
pub const SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_NONE: i32 = 1;
/// A press starts and stops logging (mode 2).
pub const SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_SINGLE_PRESS: i32 = 2;
/// A double press starts and stops logging (modes 3 and 4).
pub const SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DOUBLE_PRESS: i32 = 3;

fn button_logging_code(logging: ButtonLogging) -> i32 {
    match logging {
        ButtonLogging::AsBefore => SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_AS_BEFORE,
        ButtonLogging::None => SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_NONE,
        ButtonLogging::SinglePress => SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_SINGLE_PRESS,
        ButtonLogging::DoublePress => SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DOUBLE_PRESS,
    }
}

fn button_logging(code: i32) -> Option<ButtonLogging> {
    Some(match code {
        SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_AS_BEFORE => ButtonLogging::AsBefore,
        SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_NONE => ButtonLogging::None,
        SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_SINGLE_PRESS => ButtonLogging::SinglePress,
        SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DOUBLE_PRESS => ButtonLogging::DoublePress,
        _ => return None,
    })
}

/// Whether a value of byte 232 (or of its `button_mode` setting) records every press and
/// release, as the firmware reads the byte, corrected first: 1 or 0; SHIMMER_ERROR_ARGUMENT for a
/// value that is not a byte. With `button_mode_logging`, `split_button_mode`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_button_mode_records_presses(raw: u32) -> i32 {
    u8::try_from(raw).map_or(SHIMMER_ERROR_ARGUMENT, |raw| {
        i32::from(event_channel::split_button_mode(raw).records_presses)
    })
}

/// What a press does to logging with a value of byte 232, a `SHIMMER_BUTTON_LOGGING_*`: a
/// reserved mode, or a byte with bit 7 set, is as before. SHIMMER_ERROR_ARGUMENT for a value that
/// is not a byte.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_button_mode_logging(raw: u32) -> i32 {
    u8::try_from(raw).map_or(SHIMMER_ERROR_ARGUMENT, |raw| {
        button_logging_code(event_channel::split_button_mode(raw).logging)
    })
}

/// The button mode (bits 0-2, 0 to 5) for the two settings (`join_button_mode`): presses recorded
/// (`records_presses` non-zero) or not, and `logging`, a `SHIMMER_BUTTON_LOGGING_*`.
/// SHIMMER_ERROR_REFUSED where the firmware has no mode for them together
/// (`can_record_presses_with`); SHIMMER_ERROR_ARGUMENT for a `logging` that is not one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_join_button_mode(
    records_presses: u32,
    logging: i32,
) -> i32 {
    let Some(logging) = button_logging(logging) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let parts = ButtonModeParts {
        records_presses: records_presses != 0,
        logging,
    };
    event_channel::join_button_mode(parts).map_or(SHIMMER_ERROR_REFUSED, i32::from)
}

/// Whether presses can be recorded while the button does `logging`, a `SHIMMER_BUTTON_LOGGING_*`:
/// 1 for none and for a double press, else 0 (`can_record_presses_with`); SHIMMER_ERROR_ARGUMENT
/// for a `logging` that is not one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_can_record_presses_with(logging: i32) -> i32 {
    button_logging(logging).map_or(SHIMMER_ERROR_ARGUMENT, |logging| {
        i32::from(event_channel::can_record_presses_with(logging))
    })
}

/// A value of byte 232, corrected, with press recording turned on (`with_press_recording`): what a
/// press does to logging moved to the nearest choice that goes with recording, an as-before byte
/// by `user_button_enable` (byte 217 bit 5, non-zero for on). The byte; SHIMMER_ERROR_ARGUMENT for
/// a value that is not a byte.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_with_press_recording(
    raw: u32,
    user_button_enable: u32,
) -> i32 {
    u8::try_from(raw).map_or(SHIMMER_ERROR_ARGUMENT, |raw| {
        i32::from(event_channel::with_press_recording(
            raw,
            user_button_enable != 0,
        ))
    })
}

/// What a press does to logging, with labels, NUL-terminated, made once.
fn button_logging_labels() -> &'static [CString] {
    static LABELS: OnceLock<Vec<CString>> = OnceLock::new();
    LABELS.get_or_init(|| {
        BUTTON_LOGGING_OPTIONS
            .iter()
            .map(|(_, label)| c_string(label))
            .collect()
    })
}

/// How many choices of what a press does to logging a setting offers (`BUTTON_LOGGING_OPTIONS`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_button_logging_option_count() -> u32 {
    BUTTON_LOGGING_OPTIONS.len() as u32
}

/// Choice `i`'s `SHIMMER_BUTTON_LOGGING_*`, as before first; -1 out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_button_logging_option_value(i: u32) -> i32 {
    BUTTON_LOGGING_OPTIONS
        .get(i as usize)
        .map_or(-1, |(logging, _)| button_logging_code(*logging))
}

/// Choice `i`'s label; null out of range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_button_logging_option_label(
    i: u32,
) -> *const c_char {
    button_logging_labels()
        .get(i as usize)
        .map_or(ptr::null(), |label| label.as_ptr())
}
