//! SD data files and SD sessions: the files the firmware logs, read.

use crate::ffi::*;

// --- SD data files ----------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_new(
) -> *mut ShimmerLogAndStreamSdDataFile {
    Box::into_raw(Box::new(ShimmerLogAndStreamSdDataFile {
        file: SdDataFile::new(),
        events: Events::default(),
        poisoned: false,
        calibration_warnings: Vec::new(),
    }))
}

/// # Safety
/// `f` must come from `shimmer_host_core_logandstream_sd_data_file_new` and not be used afterwards. Null
/// is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_data_file_free(
    f: *mut ShimmerLogAndStreamSdDataFile,
) {
    if !f.is_null() {
        drop(Box::from_raw(f));
    }
}

/// The file's next bytes, in order, in chunks of any size.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_data_file_receive(
    f: *mut ShimmerLogAndStreamSdDataFile,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    file_input(f, |f| f.receive(bytes))
}

/// The end of the file: reports what was left over.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_finish(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> i32 {
    file_input(f, |f| f.finish())
}

/// The sampling rate in Hz, from the header; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_sampling_rate(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> f64 {
    with(f, f64::NAN, |f| f.file.model().sampling_rate)
}

/// Records read so far, including those dropped.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_records(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> u32 {
    with(f, 0, |f| f.file.records() as u32)
}

/// Records dropped because the firmware never stamped them.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_dropped_records(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> u32 {
    with(f, 0, |f| f.file.dropped_records() as u32)
}

/// How many values each sample has; 0 until the header has been read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_channel_count(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> u32 {
    with(f, 0, |f| f.file.channels().len() as u32)
}

/// Channel `i`'s name; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_channel_name(
    f: *mut ShimmerLogAndStreamSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.channel_name(i))
}

/// Channel `i`'s units; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_channel_units(
    f: *mut ShimmerLogAndStreamSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_channel_format(
    f: *mut ShimmerLogAndStreamSdDataFile,
    i: u32,
) -> i32 {
    with(f, -1, |f| format_code(f.file.channels(), i))
}

/// Makes the next event current and returns its kind: INITIALISED, SAMPLE, ERROR or DISCARDED;
/// `SHIMMER_EVENT_NONE` if there is none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_next_event(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> i32 {
    with(f, SHIMMER_EVENT_NONE, |f| f.events.next())
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_data_file_event_text(
    f: *mut ShimmerLogAndStreamSdDataFile,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.text())
}

/// The current SAMPLE event's values, one per channel, `count` of them; null for other events.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_data_file_event_values(
    f: *mut ShimmerLogAndStreamSdDataFile,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(f, ptr::null(), |f| f.events.values(count))
}

/// The current SAMPLE event's record, as the file holds it, `len` bytes; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_data_file_event_packet(
    f: *mut ShimmerLogAndStreamSdDataFile,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(f, ptr::null(), |f| f.events.packet(len))
}

// --- SD sessions (ABI 19) ----------------------------------------------------------------------
//
// A logging session's files, `000`, `001`, ..., read one after another as one recording
// (`sd_session`): the host chooses them from the names in the session's directory
// (`sd_session_choose_files`), then passes each file's bytes in, in that order, after its
// `sd_session_start_file`, and drains the events as from an SD data file's reader, INITIALISED once
// for the session. Which directory to read, and what to do about a file refused, are the host's.

/// One SD session's reader, the events it has produced but the host has not yet drained, the files
/// last chosen, and why the last choice was refused.
pub struct ShimmerLogAndStreamSdSession {
    pub(crate) session: SdSession,
    events: Events,
    files: Vec<CString>,
    refusal: CString,
    poisoned: bool,
}

impl Handle for ShimmerLogAndStreamSdSession {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// For an SD session's input calls: queues the events, and reports what happened.
fn session_input(
    p: *mut ShimmerLogAndStreamSdSession,
    f: impl FnOnce(&mut SdSession) -> Vec<Event>,
) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let events = f(&mut p.session);
        p.events.extend(events, p.session.channels());
        SHIMMER_OK
    })
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_new(
) -> *mut ShimmerLogAndStreamSdSession {
    Box::into_raw(Box::new(ShimmerLogAndStreamSdSession {
        session: SdSession::new(),
        events: Events::default(),
        files: Vec::new(),
        refusal: CString::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `s` must come from `shimmer_host_core_logandstream_sd_session_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_session_free(
    s: *mut ShimmerLogAndStreamSdSession,
) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// Chooses the session's data files from the names in its directory, `names` one per line (an LF
/// between each two; no file name holds one), in the order to read them, which is by number (`999`
/// before `1000`). A name with a dot is not a data file and is left out; every other name must be
/// a file's number, and no number may be given twice. How many were chosen, each then
/// `sd_session_file_name`; or SHIMMER_ERROR_REFUSED, saying why in `sd_session_refusal`, for a
/// name that is neither, a number given twice, or no data file at all (an empty `names` among
/// them). SHIMMER_ERROR_ARGUMENT for a null string or one that is not UTF-8.
///
/// # Safety
/// `names` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_session_choose_files(
    s: *mut ShimmerLogAndStreamSdSession,
    names: *const c_char,
) -> i32 {
    let Some(names) = host_str(names) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        let listed: Vec<&str> = if names.is_empty() {
            Vec::new()
        } else {
            names.split('\n').collect()
        };
        match sd_session::session_files(&listed) {
            Ok(files) => {
                s.files = files.iter().map(|f| c_string(f)).collect();
                s.refusal = CString::default();
                s.files.len() as i32
            }
            Err(why) => {
                s.files.clear();
                s.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// The `i`th file the last `sd_session_choose_files` chose; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_file_name(
    s: *mut ShimmerLogAndStreamSdSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| {
        s.files.get(i as usize).map_or(ptr::null(), |f| f.as_ptr())
    })
}

/// Why the last `sd_session_choose_files` was refused; empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_refusal(
    s: *mut ShimmerLogAndStreamSdSession,
) -> *const c_char {
    with(s, ptr::null(), |s| s.refusal.as_ptr())
}

/// Starts the session's next file, `name` the name it was chosen by, which what the events say
/// about the file then names. A file still open is finished first, and its last events queued.
/// SHIMMER_ERROR_ARGUMENT for a null string or one that is not UTF-8.
///
/// # Safety
/// `name` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_session_start_file(
    s: *mut ShimmerLogAndStreamSdSession,
    name: *const c_char,
) -> i32 {
    let Some(name) = host_str(name) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    session_input(s, |s| s.start_file(name))
}

/// The open file's next bytes, in order, in chunks of any size; ignored before a file is started,
/// and for a file refused.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_session_receive(
    s: *mut ShimmerLogAndStreamSdSession,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    session_input(s, |s| s.receive(bytes))
}

/// The end of the open file: reports what was left over. A file holding only its header, or
/// nothing, adds nothing.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_finish_file(
    s: *mut ShimmerLogAndStreamSdSession,
) -> i32 {
    session_input(s, |s| s.finish_file())
}

/// The end of the session: finishes the open file, then an ERROR if no file held a sample.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_finish(
    s: *mut ShimmerLogAndStreamSdSession,
) -> i32 {
    session_input(s, |s| s.finish())
}

/// The sampling rate in Hz, from the headers; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_sampling_rate(
    s: *mut ShimmerLogAndStreamSdSession,
) -> f64 {
    with(s, f64::NAN, |s| s.session.model().sampling_rate)
}

/// Records read in the session's files so far, including those dropped.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_records(
    s: *mut ShimmerLogAndStreamSdSession,
) -> u32 {
    with(s, 0, |s| s.session.records() as u32)
}

/// Records dropped because the firmware never stamped them, in all the session's files.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_dropped_records(
    s: *mut ShimmerLogAndStreamSdSession,
) -> u32 {
    with(s, 0, |s| s.session.dropped_records() as u32)
}

/// How many values each sample has, the same in every file; 0 until INITIALISED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_channel_count(
    s: *mut ShimmerLogAndStreamSdSession,
) -> u32 {
    with(s, 0, |s| s.session.channels().len() as u32)
}

/// Channel `i`'s name; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_channel_name(
    s: *mut ShimmerLogAndStreamSdSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| s.events.channel_name(i))
}

/// Channel `i`'s units; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_channel_units(
    s: *mut ShimmerLogAndStreamSdSession,
    i: u32,
) -> *const c_char {
    with(s, ptr::null(), |s| s.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_channel_format(
    s: *mut ShimmerLogAndStreamSdSession,
    i: u32,
) -> i32 {
    with(s, -1, |s| format_code(s.session.channels(), i))
}

/// Makes the next event current and returns its kind: INITIALISED, SAMPLE, ERROR or DISCARDED;
/// `SHIMMER_EVENT_NONE` if there is none. An ERROR or DISCARDED about one file names it.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_next_event(
    s: *mut ShimmerLogAndStreamSdSession,
) -> i32 {
    with(s, SHIMMER_EVENT_NONE, |s| s.events.next())
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_session_event_text(
    s: *mut ShimmerLogAndStreamSdSession,
) -> *const c_char {
    with(s, ptr::null(), |s| s.events.text())
}

/// The current SAMPLE event's values, one per channel, `count` of them; null for other events.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_session_event_values(
    s: *mut ShimmerLogAndStreamSdSession,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(s, ptr::null(), |s| s.events.values(count))
}

/// The current SAMPLE event's record, as the file holds it, `len` bytes; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_session_event_packet(
    s: *mut ShimmerLogAndStreamSdSession,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(s, ptr::null(), |s| s.events.packet(len))
}
