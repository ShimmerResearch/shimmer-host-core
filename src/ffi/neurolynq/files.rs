//! A NeuroLynQ node's files' C ABI (ABI 42): what a binding needs of them without a node at hand. A
//! GQ-format file checked from its bytes (`neurolynq::gq_file`), behind a handle read once as a
//! file's records are (`neurolynq_gq_file_*`), with a node's records in columns; the plan of a
//! node's download into NeuroLynQ's Backup tree, built from what the node listed, and each file
//! checked against it before it is published (`neurolynq_node_backup_plan_*`, `neurolynq::backup`);
//! and why a node's storage cannot be downloaded in the state INFO gives
//! (`neurolynq_node_storage_refusal`). The storage component's bytes reach a binding through a
//! node's session, not here.

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::{Mutex, OnceLock};

use crate::ffi::{
    bytes, c_record, c_string, field_key, field_number, field_text, host_str, with, CRecord,
    Handle, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL, SHIMMER_ERROR_REFUSED, SHIMMER_OK,
};
use crate::neurolynq::backup::{
    plan_node_backup, storage_state_refusal, ListedSession, NodeBackupPlan,
};
use crate::neurolynq::gq_file::{check_gq_file, node_records, GqFileCheck, NodeRecord};
use crate::neurolynq::storage::{StorageFileEntry, StorageSession, SESSION_STATE_CLOSED};
use crate::verisense::fields::{Record, Value};

/// `neurolynq_gq_file_records`'s columns: each record's 24-bit timestamp.
pub const SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP: i32 = 0;
/// The GSR word: bits 0-11 the ADC code, bits 14-15 the range.
pub const SHIMMER_NEUROLYNQ_GQ_RECORD_GSR: i32 = 1;
/// The heart rate in beats per minute, 255 for none; NaN on an SR61, which logs none.
pub const SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE: i32 = 2;
/// The first PPG channel the file logs; the next is one more, as many as its `ppg_channels`
/// field, in green, IR, red order.
pub const SHIMMER_NEUROLYNQ_GQ_RECORD_PPG: i32 = 3;

// --- A GQ-format file ----------------------------------------------------------------------------

/// One file, checked: its header's and the check's fields, its problems and a node's records; or
/// why it could not be checked.
pub struct ShimmerNeuroLynqGqFile {
    fields: CRecord,
    problems: Vec<CString>,
    records: Vec<NodeRecord>,
    refusal: Option<CString>,
    column: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqGqFile {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// The header's and the check's fields, in the order the header declares them; a value not known
/// (no layout, no record) left out.
fn check_fields(c: &GqFileCheck) -> Record {
    let h = &c.header;
    let n = |v: f64| Value::Number(v);
    let mut r: Record = vec![
        ("period_ticks", n(f64::from(h.period_ticks))),
        ("rate_hz", n(h.rate_hz)),
        ("sensors", n(f64::from(h.sensors))),
        ("gsr_range", n(f64::from(h.gsr_range))),
        ("ppg_mask", n(f64::from(h.ppg_mask))),
        ("trial_config0", n(f64::from(h.trial_config0))),
        ("time_sync", n(f64::from(u8::from(h.time_sync)))),
        ("mac", Value::Text(h.mac.clone())),
        ("hardware_id", n(f64::from(h.hardware_id))),
        ("trial_id", n(f64::from(h.trial_id))),
        ("units", n(f64::from(h.units))),
        ("firmware_id", n(f64::from(h.firmware_id))),
        ("firmware_major", n(f64::from(h.firmware_version.major))),
        ("firmware_minor", n(f64::from(h.firmware_version.minor))),
        (
            "firmware_internal",
            n(f64::from(h.firmware_version.internal)),
        ),
        ("derived_channels", n(f64::from(h.derived_channels))),
        ("rtc_difference_ticks", n(h.rtc_difference_ticks as f64)),
        ("config_time", n(f64::from(h.config_time))),
        ("daughter_card_id", n(f64::from(h.daughter_card.id))),
        (
            "daughter_card_revision",
            n(f64::from(h.daughter_card.revision)),
        ),
        (
            "daughter_card_special",
            n(f64::from(h.daughter_card.special)),
        ),
        ("session_number", n(f64::from(h.session_number))),
        ("initial_timestamp", n(h.initial_timestamp as f64)),
        ("is_node_file", n(f64::from(u8::from(h.is_node_file())))),
        ("ppg_channels", n(h.ppg_channels() as f64)),
    ];
    if let Some(l) = c.layout {
        r.push(("record_bytes", n(l.record_bytes as f64)));
        r.push(("sync_bytes", n(l.sync_bytes as f64)));
        r.push(("records_per_block", n(l.records_per_block as f64)));
        r.push(("block_bytes", n(l.block_bytes as f64)));
    }
    r.push(("blocks", n(c.blocks as f64)));
    r.push(("records", n(c.records as f64)));
    r.push(("synced_blocks", n(c.synced_blocks as f64)));
    r.push(("wraps", n(c.wraps as f64)));
    for (key, value) in [
        ("first_timestamp", c.first_timestamp),
        ("last_timestamp", c.last_timestamp),
        ("min_spacing_ticks", c.min_spacing_ticks),
        ("max_spacing_ticks", c.max_spacing_ticks),
    ] {
        if let Some(v) = value {
            r.push((key, n(f64::from(v))));
        }
    }
    r
}

/// Checks a GQ-format file, whole, from its bytes (`check_gq_file`): its header against itself and
/// against `mac`, the MAC the device answered over `$` in any case (null or empty for none), its
/// length against its blocks, and every record's timestamp against the one before; and, for a
/// node's file, decodes its records. `record_bytes` is the record size for a file whose header does
/// not give it (a ShimmerGQ's: 13 with GSR, ECG and heart rate); 0 takes a node's from its header. A
/// file that cannot be checked (shorter than its header, or a record size no block can hold) gives
/// a handle with no fields, whose refusal says why. Null only for a null pointer with a length, or
/// a `mac` that is not UTF-8. Free it with `neurolynq_gq_file_free`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0); `mac` must be null or
/// a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_gq_file_check(
    data: *const u8,
    len: u32,
    record_bytes: u32,
    mac: *const c_char,
) -> *mut ShimmerNeuroLynqGqFile {
    let Some(file) = bytes(data, len) else {
        return ptr::null_mut();
    };
    let mac = if mac.is_null() {
        None
    } else {
        match host_str(mac) {
            Some("") => None,
            Some(m) => Some(m),
            None => return ptr::null_mut(),
        }
    };
    let record_bytes = (record_bytes > 0).then_some(record_bytes as usize);
    catch_unwind(AssertUnwindSafe(|| {
        let mut out = ShimmerNeuroLynqGqFile {
            fields: Vec::new(),
            problems: Vec::new(),
            records: Vec::new(),
            refusal: None,
            column: Vec::new(),
            poisoned: false,
        };
        match check_gq_file(file, record_bytes, mac) {
            Ok(check) => {
                out.fields = c_record(&check_fields(&check));
                out.problems = check.problems.iter().map(|p| c_string(p)).collect();
                out.records = node_records(file, &check).unwrap_or_default();
            }
            Err(why) => out.refusal = Some(c_string(&why)),
        }
        Box::into_raw(Box::new(out))
    }))
    .unwrap_or(ptr::null_mut())
}

/// # Safety `file` must come from `shimmer_host_core_neurolynq_gq_file_check` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_gq_file_free(
    file: *mut ShimmerNeuroLynqGqFile,
) {
    if !file.is_null() {
        drop(Box::from_raw(file));
    }
}

/// Why the file could not be checked; null for one that was (whatever its problems), and for a
/// null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_refusal(
    file: *mut ShimmerNeuroLynqGqFile,
) -> *const c_char {
    with(file, ptr::null(), |f| {
        f.refusal.as_ref().map_or(ptr::null(), |why| why.as_ptr())
    })
}

/// How many fields the header and the check have; 0 for a file that could not be checked.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_field_count(
    file: *mut ShimmerNeuroLynqGqFile,
) -> u32 {
    with(file, 0, |f| f.fields.len() as u32)
}

/// Field `i`'s key; null for no such field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_field_key(
    file: *mut ShimmerNeuroLynqGqFile,
    i: u32,
) -> *const c_char {
    with(file, ptr::null(), |f| field_key(Some(&f.fields), i))
}

/// Field `i`'s number; NaN for the text field (`mac`) or no such field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_field_number(
    file: *mut ShimmerNeuroLynqGqFile,
    i: u32,
) -> f64 {
    with(file, f64::NAN, |f| field_number(Some(&f.fields), i))
}

/// Field `i`'s text; null for a number field or no such field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_field_text(
    file: *mut ShimmerNeuroLynqGqFile,
    i: u32,
) -> *const c_char {
    with(file, ptr::null(), |f| field_text(Some(&f.fields), i))
}

/// How many reasons the file should not be imported; 0 for a good one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_problem_count(
    file: *mut ShimmerNeuroLynqGqFile,
) -> u32 {
    with(file, 0, |f| f.problems.len() as u32)
}

/// Reason `i`; null for no such reason.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_problem(
    file: *mut ShimmerNeuroLynqGqFile,
    i: u32,
) -> *const c_char {
    with(file, ptr::null(), |f| {
        f.problems
            .get(i as usize)
            .map_or(ptr::null(), |p| p.as_ptr())
    })
}

/// How many records of a node's file were decoded (`node_records`): every whole block's. 0 for a
/// file that is not a node's (a ShimmerGQ's own included) or has no layout.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_gq_file_record_count(
    file: *mut ShimmerNeuroLynqGqFile,
) -> u32 {
    with(file, 0, |f| f.records.len() as u32)
}

/// One column of every record decoded, `SHIMMER_NEUROLYNQ_GQ_RECORD_*`, `*count` set to how many:
/// valid until the next call of this function on the handle. Null, `*count` 0, for a column the
/// file does not have (a PPG channel past its `ppg_channels`) or no records.
///
/// # Safety
/// `count` must be null or point at a writable `uint32_t`.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_gq_file_records(
    file: *mut ShimmerNeuroLynqGqFile,
    column: i32,
    count: *mut u32,
) -> *const f64 {
    let out = with(file, None, |f| {
        let channels = f.records.first().map_or(0, |r| r.ppg.len());
        let values: Option<Vec<f64>> = match column {
            _ if f.records.is_empty() => None,
            SHIMMER_NEUROLYNQ_GQ_RECORD_TIMESTAMP => {
                Some(f.records.iter().map(|r| f64::from(r.timestamp)).collect())
            }
            SHIMMER_NEUROLYNQ_GQ_RECORD_GSR => {
                Some(f.records.iter().map(|r| f64::from(r.gsr)).collect())
            }
            SHIMMER_NEUROLYNQ_GQ_RECORD_HEART_RATE => Some(
                f.records
                    .iter()
                    .map(|r| r.heart_rate.map_or(f64::NAN, f64::from))
                    .collect(),
            ),
            c if c >= SHIMMER_NEUROLYNQ_GQ_RECORD_PPG
                && ((c - SHIMMER_NEUROLYNQ_GQ_RECORD_PPG) as usize) < channels =>
            {
                let i = (c - SHIMMER_NEUROLYNQ_GQ_RECORD_PPG) as usize;
                Some(f.records.iter().map(|r| f64::from(r.ppg[i])).collect())
            }
            _ => None,
        };
        let values = values?;
        f.column = values;
        Some((f.column.as_ptr(), f.column.len() as u32))
    });
    let (p, n) = out.unwrap_or((ptr::null(), 0));
    if let Some(count) = count.as_mut() {
        *count = n;
    }
    p
}

// --- A node's download, planned ------------------------------------------------------------------

/// What a node listed, added session by session and file by file, then planned; and the strings
/// returned from it, each kept until the next call that replaces it or the handle is freed.
pub struct ShimmerNeuroLynqNodeBackupPlan {
    listed: Vec<ListedSession>,
    plan: Option<NodeBackupPlan>,
    refusal: Option<CString>,
    paths: Vec<CString>,
    mac: CString,
    stamp: CString,
    verdict: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqNodeBackupPlan {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// An empty listing, to add the node's sessions and files to and then plan. Free it with
/// `neurolynq_node_backup_plan_free`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_new(
) -> *mut ShimmerNeuroLynqNodeBackupPlan {
    Box::into_raw(Box::new(ShimmerNeuroLynqNodeBackupPlan {
        listed: Vec::new(),
        plan: None,
        refusal: None,
        paths: Vec::new(),
        mac: CString::default(),
        stamp: CString::default(),
        verdict: None,
        poisoned: false,
    }))
}

/// # Safety `plan` must come from `shimmer_host_core_neurolynq_node_backup_plan_new` and not be
/// used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_free(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
) {
    if !plan.is_null() {
        drop(Box::from_raw(plan));
    }
}

/// Adds a session as SESSION gave it: its handle, its session number (`dbSession`, which each
/// file's header must carry), and its two folder names. The files `add_file` adds next are its.
/// Discards a plan made before. SHIMMER_ERROR_ARGUMENT for a handle or session number over 0xFFFF
/// or a name that is null or not UTF-8.
///
/// # Safety
/// `trial_folder` and `session_folder` must be null or NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_add_session(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    handle: u32,
    db_session: u32,
    trial_folder: *const c_char,
    session_folder: *const c_char,
) -> i32 {
    let (Ok(handle), Ok(db_session), Some(trial), Some(folder)) = (
        u16::try_from(handle),
        u16::try_from(db_session),
        host_str(trial_folder),
        host_str(session_folder),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if plan.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(plan, SHIMMER_ERROR_INTERNAL, |p| {
        let index = p.listed.len() as u16;
        p.listed.push(ListedSession {
            session: StorageSession {
                total: 0,
                index,
                handle,
                state: SESSION_STATE_CLOSED,
                flags: 0,
                db_session,
                folder: 0,
                file_count: 0,
                total_bytes: 0,
                trial_folder: trial.to_string(),
                session_folder: folder.to_string(),
            },
            files: Vec::new(),
        });
        p.plan = None;
        SHIMMER_OK
    })
}

/// Adds a file to the last session added, as FILES gave it: its number and size. Discards a plan
/// made before. SHIMMER_ERROR_ARGUMENT for a number over 0xFFFF, or before any session.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_add_file(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    file: u32,
    size: u32,
) -> i32 {
    let Ok(file) = u16::try_from(file) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if plan.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(plan, SHIMMER_ERROR_INTERNAL, |p| {
        match p.listed.last_mut() {
            Some(l) => {
                l.files.push(StorageFileEntry { file, size });
                p.plan = None;
                SHIMMER_OK
            }
            None => SHIMMER_ERROR_ARGUMENT,
        }
    })
}

/// Plans where each file added goes below the Backup root (`plan_node_backup`), for the device whose
/// MAC is `mac` (as `$ MAC` answered it, in any case, with any separators) and the import stamp
/// `stamp` (the host's local time, `yyyy-MM-dd_HH.mm.ss`). SHIMMER_OK, or SHIMMER_ERROR_REFUSED with
/// why for `neurolynq_node_backup_plan_refusal`: a MAC that is not six bytes of hex, or a folder
/// name the node should never have sent. SHIMMER_ERROR_ARGUMENT for a null or non-UTF-8 string.
///
/// # Safety
/// `mac` and `stamp` must be null or NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_make(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    mac: *const c_char,
    stamp: *const c_char,
) -> i32 {
    let (Some(mac), Some(stamp)) = (host_str(mac), host_str(stamp)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if plan.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(plan, SHIMMER_ERROR_INTERNAL, |p| {
        p.paths.clear();
        match plan_node_backup(mac, &p.listed, stamp) {
            Ok(made) => {
                p.refusal = None;
                p.paths = made.files.iter().map(|f| c_string(&f.path())).collect();
                p.mac = c_string(&made.mac);
                p.stamp = c_string(&made.stamp);
                p.plan = Some(made);
                SHIMMER_OK
            }
            Err(why) => {
                p.refusal = Some(c_string(&why.to_string()));
                p.plan = None;
                SHIMMER_ERROR_REFUSED
            }
        }
    })
}

/// Why the last `neurolynq_node_backup_plan_make` refused; null after one that planned.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_refusal(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
) -> *const c_char {
    with(plan, ptr::null(), |p| {
        p.refusal.as_ref().map_or(ptr::null(), |why| why.as_ptr())
    })
}

/// The plan's MAC folder, twelve lower-case hex digits; null before a plan is made.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_mac(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
) -> *const c_char {
    with(plan, ptr::null(), |p| {
        p.plan.as_ref().map_or(ptr::null(), |_| p.mac.as_ptr())
    })
}

/// The plan's import stamp; null before a plan is made.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_stamp(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
) -> *const c_char {
    with(plan, ptr::null(), |p| {
        p.plan.as_ref().map_or(ptr::null(), |_| p.stamp.as_ptr())
    })
}

/// The bytes of every file planned, all told; 0 before a plan is made.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_bytes(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
) -> u64 {
    with(plan, 0, |p| p.plan.as_ref().map_or(0, |made| made.bytes))
}

/// How many files the plan writes; 0 before a plan is made.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_file_count(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
) -> u32 {
    with(plan, 0, |p| {
        p.plan.as_ref().map_or(0, |made| made.files.len() as u32)
    })
}

/// File `i`'s path below the Backup root, its segments joined by `/`: the stamp, the MAC, `data`,
/// the trial folder, the session folder and `NNN`. Null for no such file.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_file_path(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    i: u32,
) -> *const c_char {
    with(plan, ptr::null(), |p| {
        p.paths.get(i as usize).map_or(ptr::null(), |s| s.as_ptr())
    })
}

/// File `i`'s session, as the order its session was added in (from 0); -1 for no such file.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_file_session(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    i: u32,
) -> i32 {
    with(plan, -1, |p| {
        p.plan
            .as_ref()
            .and_then(|made| made.files.get(i as usize))
            .map_or(-1, |f| f.session as i32)
    })
}

/// File `i`'s session's handle, which READ takes; -1 for no such file.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_file_handle(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    i: u32,
) -> i32 {
    with(plan, -1, |p| {
        p.plan
            .as_ref()
            .and_then(|made| made.files.get(i as usize))
            .map_or(-1, |f| i32::from(f.handle))
    })
}

/// File `i`'s number in its session, which READ takes; -1 for no such file.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_file_number(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    i: u32,
) -> i32 {
    with(plan, -1, |p| {
        p.plan
            .as_ref()
            .and_then(|made| made.files.get(i as usize))
            .map_or(-1, |f| i32::from(f.file))
    })
}

/// File `i`'s size, as FILES gave it; -1 for no such file.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_file_size(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    i: u32,
) -> i64 {
    with(plan, -1, |p| {
        p.plan
            .as_ref()
            .and_then(|made| made.files.get(i as usize))
            .map_or(-1, |f| i64::from(f.size))
    })
}

/// Checks file `i` of the plan, downloaded whole, before it is staged for publishing
/// (`NodeBackupPlan::verify`): its own header and blocks, the device it came off (`device_mac`, as
/// `$ MAC` answered it), and the trial and session it was listed under. Null for a file that may be
/// published; otherwise why not, its path from `data/` on and every problem, valid until the next
/// call of this function on the handle. Also a text for no such file, and before a plan is made.
/// A file that could not be checked is never one that may be published: a null or failed handle,
/// a null pointer with a length, or a `device_mac` that is null or not UTF-8 is a text beginning
/// "not checked: ", which lasts as long as the library.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0); `device_mac` must be
/// null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_backup_plan_verify(
    plan: *mut ShimmerNeuroLynqNodeBackupPlan,
    i: u32,
    data: *const u8,
    len: u32,
    device_mac: *const c_char,
) -> *const c_char {
    let Some(file) = bytes(data, len) else {
        return c"not checked: a null pointer with a length".as_ptr();
    };
    let Some(device_mac) = host_str(device_mac) else {
        return c"not checked: the device's MAC is null or not UTF-8".as_ptr();
    };
    with(
        plan,
        c"not checked: a null or failed handle".as_ptr(),
        |p| {
            let verdict = match &p.plan {
                None => Some("no plan has been made".to_string()),
                Some(made) => made
                    .verify(i as usize, file, device_mac)
                    .err()
                    .map(|why| why.to_string()),
            };
            p.verdict = verdict.map(|v| c_string(&v));
            p.verdict.as_ref().map_or(ptr::null(), |v| v.as_ptr())
        },
    )
}

// --- The state a download runs in ----------------------------------------------------------------

/// Why a node's storage cannot be downloaded in the state and flags its INFO gives
/// (`storage_state_refusal`): null in READY, and in UNFORMATTED (nothing to fetch) unless the
/// orphaned flag is set; otherwise the text, which lasts as long as the library. A state or flags
/// over 0xFF, which no INFO gives, is refused too, with a text beginning "not checked: ".
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_storage_refusal(
    state: u32,
    flags: u32,
) -> *const c_char {
    let (Ok(state), Ok(flags)) = (u8::try_from(state), u8::try_from(flags)) else {
        return c"not checked: a state or flags over 0xFF is not one a node's INFO gives".as_ptr();
    };
    let Some(why) = storage_state_refusal(state, flags) else {
        return ptr::null();
    };
    static MADE: OnceLock<Mutex<HashMap<String, &'static CStr>>> = OnceLock::new();
    let text = why.to_string();
    let mut made = MADE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    made.entry(text)
        .or_insert_with_key(|t| Box::leak(c_string(t).into_boxed_c_str()))
        .as_ptr()
}
