//! A Verisense's data: a stream's payloads, the files it logs, a data block.

use crate::ffi::*;

// --- A Verisense's data (ABI 12) -------------------------------------------------------------------
//
// The sensors' data blocks, decoded into samples (`verisense::data_block`). A stream handle decodes
// the payload of each STREAMING message in turn, with an operational configuration's sensors and
// what one block carries to the next (`DataState`). A files handle reads the binary files a
// Verisense logs (`verisense::data_file`): each alone as it is read, or all together as one
// device's, for RTC recovery. Each block decoded is a block handle that its stream or files own: its
// fields (`fields::data_block`, `fields::logged_block`), and its samples as columns
// (`fields::Columns`), which a host takes in bulk, a buffer at a time. A file's payloads and
// problems are records of named fields (`fields::logged_payload`, `fields::problem`).

/// A data block as a host reads it, owned by the stream or the files it came from: its fields, its
/// channels (name, units, whether it has raw values, NUL-terminated), and its samples' times and
/// values, channel by channel.
pub struct ShimmerVerisenseBlock {
    fields: CRecord,
    channels: Vec<(CString, CString, bool)>,
    times: Vec<f64>,
    calibrated: Vec<f64>,
    raw: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseBlock {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerVerisenseBlock {
    fn new(fields: &Record, block: &DataBlock) -> ShimmerVerisenseBlock {
        let columns = Columns::of(block);
        ShimmerVerisenseBlock {
            fields: c_record(fields),
            channels: columns
                .channels
                .iter()
                .map(|c| (c_string(c.name), c_string(c.units), c.raw))
                .collect(),
            times: columns.times,
            calibrated: columns.calibrated,
            raw: columns.raw,
            poisoned: false,
        }
    }
}

/// A block owned by a stream or files, for the host to read with the `verisense_block_` calls.
fn block_handle(block: &mut ShimmerVerisenseBlock) -> *mut ShimmerVerisenseBlock {
    block
}

/// One Verisense stream's decoding: the operational configuration it was made with, what each
/// block carries to the next, the block last decoded, and why the last payload was refused.
pub struct ShimmerVerisenseStream {
    config: OperationalConfig,
    pub(crate) state: DataState,
    block: Option<ShimmerVerisenseBlock>,
    refusal: CString,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseStream {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// Files read: each file's bytes, kept for RTC recovery, and what each was read into. A block
/// stays where it is until the files are read again: each payload's blocks are never added to.
pub struct ShimmerVerisenseFiles {
    bytes: Vec<Vec<u8>>,
    files: Vec<FileRead>,
    /// The device's blob, from `verisense_files_set_calibration` (ABI 20).
    pub(crate) calibration: Option<CalibrationBlob>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseFiles {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A file read, as a host reads it: its payloads, and the problems.
struct FileRead {
    payloads: Vec<PayloadRead>,
    problems: Vec<CRecord>,
}

/// A file's payload: its fields, and its blocks.
struct PayloadRead {
    fields: CRecord,
    blocks: Vec<ShimmerVerisenseBlock>,
}

impl FileRead {
    fn of(file: &DataFile) -> FileRead {
        FileRead {
            payloads: file
                .payloads
                .iter()
                .map(|p| PayloadRead {
                    fields: c_record(&fields::logged_payload(p)),
                    blocks: p
                        .blocks
                        .iter()
                        .map(|b| ShimmerVerisenseBlock::new(&fields::logged_block(b), &b.block))
                        .collect(),
                })
                .collect(),
            problems: file
                .problems
                .iter()
                .map(|p| c_record(&fields::problem(p)))
                .collect(),
        }
    }
}

impl ShimmerVerisenseFiles {
    fn payload(&self, file: u32, payload: u32) -> Option<&PayloadRead> {
        self.files
            .get(file as usize)
            .and_then(|f| f.payloads.get(payload as usize))
    }

    fn problem(&self, file: u32, problem: u32) -> Option<&CRecord> {
        self.files
            .get(file as usize)
            .and_then(|f| f.problems.get(problem as usize))
    }
}

/// A doubles buffer for the host, `count` of them; null with `count` 0 for none.
pub(crate) fn doubles(values: &[f64], count: &mut u32) -> *const f64 {
    if values.is_empty() {
        return ptr::null();
    }
    *count = values.len() as u32;
    values.as_ptr()
}

// --- A stream's data payloads ----------------------------------------------------------------------

/// A stream's decoding, with the sensors and settings of an operational configuration (a copy: an
/// edit afterwards does not reach it), its board and firmware among them; null for a null or
/// unusable configuration. One per stream: what each block carries to the next (the minutes the
/// ticks have wrapped, the battery's charge, each sensor's last block) starts afresh with each.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_new(
    config: *mut ShimmerVerisenseConfig,
) -> *mut ShimmerVerisenseStream {
    with(config, ptr::null_mut(), |c| {
        Box::into_raw(Box::new(ShimmerVerisenseStream {
            config: c.config.clone(),
            state: DataState::new(),
            block: None,
            refusal: CString::default(),
            poisoned: false,
        }))
    })
}

/// # Safety
/// `s` must come from `shimmer_host_core_verisense_stream_new` and not be used afterwards, nor
/// its blocks. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_stream_free(
    s: *mut ShimmerVerisenseStream,
) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// Decodes a STREAMING message's payload (`verisense_received_payload`, its CRC already passed)
/// into the stream's next block (`verisense_stream_block`), as `decode_stream_payload` does: timed
/// on the microcontroller's clock, the minutes counted from the stream's first block. Refused, with
/// why in `verisense_stream_refusal`, where the core refuses it: a payload too short for a block, a
/// sensor ID with no decoder, a sensor the configuration has off, a rate that is off, samples that
/// are not whole; then there is no block. SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_stream_decode(
    s: *mut ShimmerVerisenseStream,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if s.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(s, SHIMMER_ERROR_INTERNAL, |s| {
        match decode_stream_payload(&s.config, data, &mut s.state) {
            Ok(block) => {
                s.block = Some(ShimmerVerisenseBlock::new(
                    &fields::data_block(&block),
                    &block,
                ));
                s.refusal = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                s.block = None;
                s.refusal = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// The block the last payload was decoded into, to read with the `verisense_block_` calls; null
/// before any, or if the last was refused. Valid until the next `verisense_stream_decode`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_block(
    s: *mut ShimmerVerisenseStream,
) -> *mut ShimmerVerisenseBlock {
    with(s, ptr::null_mut(), |s| {
        s.block.as_mut().map_or(ptr::null_mut(), block_handle)
    })
}

/// Why the last payload was refused (SHIMMER_ERROR_REFUSED); empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_stream_refusal(
    s: *mut ShimmerVerisenseStream,
) -> *const c_char {
    with(s, ptr::null(), |s| s.refusal.as_ptr())
}

// --- The files a Verisense logs --------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_new() -> *mut ShimmerVerisenseFiles {
    Box::into_raw(Box::new(ShimmerVerisenseFiles {
        bytes: Vec::new(),
        files: Vec::new(),
        calibration: None,
        poisoned: false,
    }))
}

/// # Safety
/// `f` must come from `shimmer_host_core_verisense_files_new` and not be used afterwards, nor
/// its blocks. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_files_free(f: *mut ShimmerVerisenseFiles) {
    if !f.is_null() {
        drop(Box::from_raw(f));
    }
}

/// Reads a file's bytes (a synced `.bin`, whole), alone, as `read_data_file` does: it is then file
/// `verisense_files_count` - 1. A file is always read: what cannot be read is in its problems.
/// SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_files_read(
    f: *mut ShimmerVerisenseFiles,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if f.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(f, SHIMMER_ERROR_INTERNAL, |f| {
        let file = read_data_file_calibrated(data, f.calibration.as_ref());
        f.files.push(FileRead::of(&file));
        f.bytes.push(data.to_vec());
        SHIMMER_OK
    })
}

/// Reads every file read so far again, together, as one device's files in order, with ASM_PC's
/// RTC recovery (`recover_rtc`): the payloads a device stored before its clock was set take their
/// real-world time from a later payload of the same boot, and those that cannot are each a
/// CLOCK_NOT_RECOVERED problem. A file read after this is read alone, until this is called again.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_recover_rtc(
    f: *mut ShimmerVerisenseFiles,
) -> i32 {
    if f.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(f, SHIMMER_ERROR_INTERNAL, |f| {
        let files: Vec<&[u8]> = f.bytes.iter().map(Vec::as_slice).collect();
        f.files = recover_rtc_calibrated(&files, f.calibration.as_ref())
            .iter()
            .map(FileRead::of)
            .collect();
        SHIMMER_OK
    })
}

/// How many files have been read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_count(f: *mut ShimmerVerisenseFiles) -> u32 {
    with(f, 0, |f| f.files.len() as u32)
}

/// How many payloads file `file` was read into; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
) -> u32 {
    with(f, 0, |f| {
        f.files
            .get(file as usize)
            .map_or(0, |f| f.payloads.len() as u32)
    })
}

/// How many fields payload `payload` of file `file` has (`fields::logged_payload`); 0 if out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
) -> u32 {
    with(f, 0, |f| {
        f.payload(file, payload)
            .map_or(0, |p| p.fields.len() as u32)
    })
}

/// Field `i` of a payload: its name (e.g. "start_time_ms"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_key(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| {
        field_key(f.payload(file, payload).map(|p| &p.fields), i)
    })
}

/// Field `i` of a payload, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_number(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    i: u32,
) -> f64 {
    with(f, f64::NAN, |f| {
        field_number(f.payload(file, payload).map(|p| &p.fields), i)
    })
}

/// Field `i` of a payload, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_payload_field_text(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| {
        field_text(f.payload(file, payload).map(|p| &p.fields), i)
    })
}

/// How many blocks of a payload were decoded; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_block_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
) -> u32 {
    with(f, 0, |f| {
        f.payload(file, payload)
            .map_or(0, |p| p.blocks.len() as u32)
    })
}

/// Block `block` of a payload, to read with the `verisense_block_` calls; null if out of range.
/// Valid until the next `verisense_files_read` or `verisense_files_recover_rtc`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_block(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    payload: u32,
    block: u32,
) -> *mut ShimmerVerisenseBlock {
    with(f, ptr::null_mut(), |f| {
        f.files
            .get_mut(file as usize)
            .and_then(|f| f.payloads.get_mut(payload as usize))
            .and_then(|p| p.blocks.get_mut(block as usize))
            .map_or(ptr::null_mut(), block_handle)
    })
}

/// How many problems file `file` has (`fields::problem`); 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
) -> u32 {
    with(f, 0, |f| {
        f.files
            .get(file as usize)
            .map_or(0, |f| f.problems.len() as u32)
    })
}

/// How many fields problem `problem` of file `file` has; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_count(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
) -> u32 {
    with(f, 0, |f| {
        f.problem(file, problem).map_or(0, |p| p.len() as u32)
    })
}

/// Field `i` of a problem: its name (e.g. "kind"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_key(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| field_key(f.problem(file, problem), i))
}

/// Field `i` of a problem, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_number(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
    i: u32,
) -> f64 {
    with(f, f64::NAN, |f| field_number(f.problem(file, problem), i))
}

/// Field `i` of a problem, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_files_problem_field_text(
    f: *mut ShimmerVerisenseFiles,
    file: u32,
    problem: u32,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| field_text(f.problem(file, problem), i))
}

// --- A data block ------------------------------------------------------------------------------------

/// How many fields the block has: a streamed block's `fields::data_block`, a file's
/// `fields::logged_block`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_count(
    b: *mut ShimmerVerisenseBlock,
) -> u32 {
    with(b, 0, |b| b.fields.len() as u32)
}

/// Field `i` of the block: its name (e.g. "end_time_ms"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_key(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| field_key(Some(&b.fields), i))
}

/// Field `i` of the block, a number: its value; NaN for a text field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_number(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> f64 {
    with(b, f64::NAN, |b| field_number(Some(&b.fields), i))
}

/// Field `i` of the block, text, UTF-8; null for a number field, or out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_field_text(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| field_text(Some(&b.fields), i))
}

/// How many channels the block's samples hold, in the order they first hold them.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_count(
    b: *mut ShimmerVerisenseBlock,
) -> u32 {
    with(b, 0, |b| b.channels.len() as u32)
}

/// Channel `i`'s name, the Java driver's (e.g. "Accel1_X"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_name(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| {
        b.channels
            .get(i as usize)
            .map_or(ptr::null(), |(name, _, _)| name.as_ptr())
    })
}

/// Channel `i`'s calibrated units, the Java driver's (e.g. "m/(s^2)"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_units(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> *const c_char {
    with(b, ptr::null(), |b| {
        b.channels
            .get(i as usize)
            .map_or(ptr::null(), |(_, units, _)| units.as_ptr())
    })
}

/// 1 if the block holds channel `i`'s raw values, 0 for a channel the driver computes (the
/// battery's charge, the illuminance); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_block_channel_has_raw(
    b: *mut ShimmerVerisenseBlock,
    i: u32,
) -> i32 {
    with(b, -1, |b| {
        b.channels
            .get(i as usize)
            .map_or(-1, |(_, _, raw)| i32::from(*raw))
    })
}

/// Every sample's time in milliseconds, `count` of them, one per sample in order: on the
/// microcontroller's clock for a streamed block, on the real-world clock for a file's. Null with
/// `count` 0 for a block of no samples.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_block_times(
    b: *mut ShimmerVerisenseBlock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| doubles(&b.times, count))
}

/// Every channel's calibrated values, channel by channel, `count` of them (channels times
/// samples): channel `c`'s value of sample `s` at `c * samples + s`. NaN where the sample does not
/// hold the channel (an LSM6DSV block's accel samples hold no gyro). Null with `count` 0 for none.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_block_calibrated(
    b: *mut ShimmerVerisenseBlock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| doubles(&b.calibrated, count))
}

/// Every channel's raw values, as the block holds them, laid out as `verisense_block_calibrated`;
/// NaN too for a channel without raw values.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_block_raw(
    b: *mut ShimmerVerisenseBlock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(b, ptr::null(), |b| doubles(&b.raw, count))
}
