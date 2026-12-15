//! A NeuroLynQ node's C ABI (ABI 42): `neurolynq::node::NodeProtocol` behind a handle of its own,
//! fed and drained as the Span's is (`neurolynq_node_*`). Its events share the protocol's kinds
//! where they are the same thing (STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST, BATTERY,
//! REAL_TIME_CLOCK) and the Span's power-on notice (NEUROLYNQ_POWER_ON_RESET), with the same values
//! and
//! text, and add three: InfoMem read (NEUROLYNQ_NODE_INFOMEM), radio settings stored or live
//! (NEUROLYNQ_NODE_RADIO_SETTINGS), and how each request ended (NEUROLYNQ_NODE_RESULT), whose
//! request and outcome are `NodeRequest`'s and `NodeOutcome`'s fixed codes. A Verisense node's
//! storage adds eight more (NEUROLYNQ_NODE_STORAGE_INFO to NEUROLYNQ_NODE_STORAGE_FILE), for its
//! listing, its reads and a download.

use std::collections::VecDeque;
use std::ffi::{c_char, CStr, CString};
use std::ptr;

use crate::common::time::Time;
use crate::ffi::{
    bytes, c_string, host_str, state_code, with, Handle, SHIMMER_DEVICE_FIRMWARE_IDENTIFIER,
    SHIMMER_DEVICE_FIRMWARE_INTERNAL, SHIMMER_DEVICE_FIRMWARE_MAJOR, SHIMMER_DEVICE_FIRMWARE_MINOR,
    SHIMMER_DEVICE_HARDWARE_VERSION, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL,
    SHIMMER_EVENT_BATTERY, SHIMMER_EVENT_DISCARDED, SHIMMER_EVENT_ERROR, SHIMMER_EVENT_INITIALISED,
    SHIMMER_EVENT_LINK_LOST, SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET, SHIMMER_EVENT_NONE,
    SHIMMER_EVENT_REAL_TIME_CLOCK, SHIMMER_EVENT_STATE_CHANGED,
    SHIMMER_NEUROLYNQ_SPAN_SETTING_ADDRESS, SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL,
    SHIMMER_NEUROLYNQ_SPAN_SETTING_GROUP, SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS, SHIMMER_OK,
};
use crate::neurolynq::node::{
    NodeEvent, NodeKind, NodeOutcome, NodeOutput, NodeProtocol, NodeRequest,
};
use crate::neurolynq::radio::RadioSettings;
use crate::neurolynq::storage::{StorageInfo, StorageSession};

/// InfoMem `read_infomem` read: event_values `[offset]`, neurolynq_node_event_bytes the bytes.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_INFOMEM: i32 = 50;
/// Radio settings: event_values `[channel, group, address, window_ticks, stored]`, stored 1 for
/// InfoMem's, 0 for the radio's own.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_RADIO_SETTINGS: i32 = 51;
/// How a request ended: event_values `[request, outcome]`, event_text.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_RESULT: i32 = 52;
/// A Verisense node's storage INFO: event_values the `SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_*` items,
/// 18 of them, in that order.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_INFO: i32 = 53;
/// A session of the node's directory: event_values `[total, index, handle, state, flags,
/// db_session, folder, file_count, total_bytes]`; event_text `<trial folder>/<session folder>`.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_SESSION: i32 = 54;
/// A session's files: event_values `[handle, file, size, file, size, ...]`.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILES: i32 = 55;
/// One READ window: event_values `[handle, file, offset, complete, crc_mismatch, duplicates,
/// past_gap, bad_frames, end, bytes_sent, file_size, crc32, status]`, `end` 1 if the END came and
/// its four values -1 if not; neurolynq_node_event_bytes the bytes that came in order.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_WINDOW: i32 = 56;
/// After each window of a file read whole: event_values `[handle, file, file_bytes, file_size,
/// bytes, total]`, the last two the download's (the file's, read on its own).
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PROGRESS: i32 = 57;
/// A download's plan: event_values `[files, bytes]`; event_text `<stamp>/<mac folder>`.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PLAN: i32 = 58;
/// A file read whole on its own: event_values `[handle, file]`; neurolynq_node_event_bytes the
///   file.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_DATA: i32 = 59;
/// A download's file, read whole and checked: event_values `[index, handle, file, size]`;
/// event_text its path in the Backup tree; neurolynq_node_event_bytes the file.
pub const SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILE: i32 = 60;

pub const SHIMMER_NEUROLYNQ_NODE_KIND_SHIMMER_GQ: i32 = NodeKind::ShimmerGq as i32;
pub const SHIMMER_NEUROLYNQ_NODE_KIND_VERISENSE: i32 = NodeKind::VerisenseNode as i32;

pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_BATTERY: i32 = NodeRequest::ReadBattery as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_REAL_TIME_CLOCK: i32 =
    NodeRequest::ReadRealTimeClock as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_SET_REAL_TIME_CLOCK: i32 =
    NodeRequest::SetRealTimeClock as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_CLOCK_SET_TIME: i32 =
    NodeRequest::ReadClockSetTime as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_INFOMEM: i32 = NodeRequest::ReadInfoMem as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_WRITE_INFOMEM: i32 = NodeRequest::WriteInfoMem as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_RADIO_SETTINGS: i32 =
    NodeRequest::ReadRadioSettings as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_LIVE_RADIO_SETTINGS: i32 =
    NodeRequest::ReadLiveRadioSettings as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_WRITE_RADIO_SETTINGS: i32 =
    NodeRequest::WriteRadioSettings as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_SET_LED: i32 = NodeRequest::SetLed as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_ENTER_BOOTLOADER: i32 =
    NodeRequest::EnterBootloader as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_INFO: i32 =
    NodeRequest::ReadStorageInfo as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_SESSION: i32 =
    NodeRequest::ReadStorageSession as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_FILES: i32 =
    NodeRequest::ReadStorageFiles as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_LIST_STORAGE: i32 = NodeRequest::ListStorage as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_WINDOW: i32 =
    NodeRequest::ReadStorageWindow as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_READ_STORAGE_FILE: i32 =
    NodeRequest::ReadStorageFile as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_DOWNLOAD_STORAGE: i32 =
    NodeRequest::DownloadStorage as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_ERASE_STORAGE: i32 = NodeRequest::EraseStorage as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REQUEST_FORMAT_STORAGE: i32 = NodeRequest::FormatStorage as i32;

pub const SHIMMER_NEUROLYNQ_NODE_COMPLETE: i32 = NodeOutcome::Complete as i32;
pub const SHIMMER_NEUROLYNQ_NODE_BAD_COMMAND: i32 = NodeOutcome::BadCommand as i32;
pub const SHIMMER_NEUROLYNQ_NODE_BAD_ARGUMENT: i32 = NodeOutcome::BadArgument as i32;
pub const SHIMMER_NEUROLYNQ_NODE_BAD_CRC: i32 = NodeOutcome::BadCrc as i32;
pub const SHIMMER_NEUROLYNQ_NODE_UNANSWERED: i32 = NodeOutcome::Unanswered as i32;
pub const SHIMMER_NEUROLYNQ_NODE_DAMAGED_REPLY: i32 = NodeOutcome::DamagedReply as i32;
pub const SHIMMER_NEUROLYNQ_NODE_MALFORMED_REPLY: i32 = NodeOutcome::MalformedReply as i32;
pub const SHIMMER_NEUROLYNQ_NODE_UNFINISHED: i32 = NodeOutcome::Unfinished as i32;
pub const SHIMMER_NEUROLYNQ_NODE_NOT_SENT: i32 = NodeOutcome::NotSent as i32;
pub const SHIMMER_NEUROLYNQ_NODE_NOT_STORED: i32 = NodeOutcome::NotStored as i32;
pub const SHIMMER_NEUROLYNQ_NODE_REFUSED: i32 = NodeOutcome::Refused as i32;
pub const SHIMMER_NEUROLYNQ_NODE_READ_FAILED: i32 = NodeOutcome::ReadFailed as i32;

/// neurolynq_node_erase_storage's scopes, and neurolynq_node_format_storage's modes.
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_ONE: i32 =
    crate::neurolynq::storage::ERASE_ONE as i32;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_UP_TO: i32 =
    crate::neurolynq::storage::ERASE_UP_TO as i32;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_ALL: i32 =
    crate::neurolynq::storage::ERASE_ALL as i32;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_FORMAT_QUICK: i32 =
    crate::neurolynq::storage::FORMAT_QUICK as i32;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_FORMAT_FULL: i32 =
    crate::neurolynq::storage::FORMAT_FULL as i32;

/// NEUROLYNQ_NODE_STORAGE_INFO's values, in order.
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_LAYOUT_VERSION: i32 = 0;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_STATE: i32 = 1;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_FLAGS: i32 = 2;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_PART: i32 = 3;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_PAGE_BYTES: i32 = 4;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_PAGES_PER_BLOCK: i32 = 5;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_BLOCKS: i32 = 6;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_BAD_BLOCKS: i32 = 7;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_CAPACITY_KIB: i32 = 8;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_USED_KIB: i32 = 9;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_SESSIONS: i32 = 10;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_MAX_SESSIONS: i32 = 11;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_GENERATION: i32 = 12;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_FORMAT_PERCENT: i32 = 13;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_READ_FRAME_MAX: i32 = 14;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_READ_MAX: i32 = 15;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_DROPPED_RECORDS: i32 = 16;
pub const SHIMMER_NEUROLYNQ_NODE_STORAGE_INFO_NAND_ERRORS: i32 = 17;

/// neurolynq_node_set_led's states: bit 1 the host holds the LED, bit 0 its state.
pub const SHIMMER_NEUROLYNQ_NODE_LED_RELEASE: i32 = crate::neurolynq::node::LED_RELEASE as i32;
pub const SHIMMER_NEUROLYNQ_NODE_LED_HOLD_OFF: i32 = crate::neurolynq::node::LED_HOLD_OFF as i32;
pub const SHIMMER_NEUROLYNQ_NODE_LED_HOLD_ON: i32 = crate::neurolynq::node::LED_HOLD_ON as i32;

/// neurolynq_node_board's items: the identity page's first three bytes.
pub const SHIMMER_NEUROLYNQ_NODE_BOARD_ID: i32 = 0;
pub const SHIMMER_NEUROLYNQ_NODE_BOARD_REVISION: i32 = 1;
pub const SHIMMER_NEUROLYNQ_NODE_BOARD_SPECIAL_REVISION: i32 = 2;

/// One node's port, and what it has produced but the host has not yet drained.
pub struct ShimmerNeuroLynqNode {
    node: NodeProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    events: VecDeque<NodeEvent>,
    current: Option<NodeEvent>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_mac: CString,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqNode {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

fn settings_values(s: &RadioSettings, stored: bool) -> Vec<f64> {
    vec![
        f64::from(s.channel),
        f64::from(s.group),
        f64::from(s.address),
        f64::from(s.window_ticks),
        if stored { 1.0 } else { 0.0 },
    ]
}

/// NEUROLYNQ_NODE_STORAGE_INFO's values.
fn storage_info_values(i: &StorageInfo) -> Vec<f64> {
    vec![
        f64::from(i.layout_version),
        f64::from(i.state),
        f64::from(i.flags),
        f64::from(i.part),
        f64::from(i.page_bytes),
        f64::from(i.pages_per_block),
        f64::from(i.blocks),
        f64::from(i.bad_blocks),
        f64::from(i.capacity_kib),
        f64::from(i.used_kib),
        f64::from(i.sessions),
        f64::from(i.max_sessions),
        f64::from(i.generation),
        f64::from(i.format_percent),
        f64::from(i.read_frame_max),
        f64::from(i.read_max),
        f64::from(i.dropped_records),
        f64::from(i.nand_errors),
    ]
}

/// NEUROLYNQ_NODE_STORAGE_SESSION's values.
fn storage_session_values(s: &StorageSession) -> Vec<f64> {
    vec![
        f64::from(s.total),
        f64::from(s.index),
        f64::from(s.handle),
        f64::from(s.state),
        f64::from(s.flags),
        f64::from(s.db_session),
        f64::from(s.folder),
        f64::from(s.file_count),
        f64::from(s.total_bytes),
    ]
}

impl ShimmerNeuroLynqNode {
    fn queue(&mut self, out: NodeOutput) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
    }

    /// Makes the next event current; its kind.
    fn next_event(&mut self) -> i32 {
        self.current = self.events.pop_front();
        self.current_text = match &self.current {
            Some(
                NodeEvent::Initialised(t)
                | NodeEvent::Error(t)
                | NodeEvent::Discarded(t)
                | NodeEvent::LinkLost(t)
                | NodeEvent::RequestResult { text: t, .. },
            ) => Some(c_string(t)),
            Some(NodeEvent::Battery(b)) => Some(c_string(&b.summary())),
            Some(NodeEvent::StorageSession(s)) => Some(c_string(&format!(
                "{}/{}",
                s.trial_folder, s.session_folder
            ))),
            Some(NodeEvent::StoragePlan { stamp, mac, .. }) => {
                Some(c_string(&format!("{}/{}", stamp, mac)))
            }
            Some(NodeEvent::StorageFile { path, .. }) => Some(c_string(path)),
            _ => None,
        };
        self.current_values = match &self.current {
            Some(NodeEvent::Battery(b)) => b.values().to_vec(),
            Some(NodeEvent::RealTimeClock(ms)) => vec![*ms as f64],
            Some(NodeEvent::InfoMem { offset, .. }) => vec![f64::from(*offset)],
            Some(NodeEvent::RadioSettings { settings, stored }) => {
                settings_values(settings, *stored)
            }
            Some(NodeEvent::RequestResult {
                request, outcome, ..
            }) => vec![*request as i32 as f64, *outcome as i32 as f64],
            Some(NodeEvent::StorageInfo(i)) => storage_info_values(i),
            Some(NodeEvent::StorageSession(s)) => storage_session_values(s),
            Some(NodeEvent::StorageFiles { handle, files }) => {
                let mut v = vec![f64::from(*handle)];
                for f in files {
                    v.push(f64::from(f.file));
                    v.push(f64::from(f.size));
                }
                v
            }
            Some(NodeEvent::StorageWindow {
                handle,
                file,
                offset,
                end,
                complete,
                crc_mismatch,
                duplicates,
                past_gap,
                bad_frames,
                ..
            }) => {
                let flag = |b: bool| if b { 1.0 } else { 0.0 };
                let mut v = vec![
                    f64::from(*handle),
                    f64::from(*file),
                    f64::from(*offset),
                    flag(*complete),
                    flag(*crc_mismatch),
                    f64::from(*duplicates),
                    f64::from(*past_gap),
                    f64::from(*bad_frames),
                ];
                match end {
                    Some(e) => v.extend([
                        1.0,
                        f64::from(e.bytes_sent),
                        f64::from(e.file_size),
                        f64::from(e.crc32),
                        f64::from(e.status),
                    ]),
                    None => v.extend([0.0, -1.0, -1.0, -1.0, -1.0]),
                }
                v
            }
            Some(NodeEvent::StorageProgress {
                handle,
                file,
                file_bytes,
                file_size,
                bytes,
                total,
            }) => vec![
                f64::from(*handle),
                f64::from(*file),
                f64::from(*file_bytes),
                f64::from(*file_size),
                *bytes as f64,
                *total as f64,
            ],
            Some(NodeEvent::StoragePlan { files, bytes, .. }) => {
                vec![*files as f64, *bytes as f64]
            }
            Some(NodeEvent::StorageData { handle, file, .. }) => {
                vec![f64::from(*handle), f64::from(*file)]
            }
            Some(NodeEvent::StorageFile {
                index,
                handle,
                file,
                data,
                ..
            }) => vec![
                *index as f64,
                f64::from(*handle),
                f64::from(*file),
                data.len() as f64,
            ],
            _ => Vec::new(),
        };
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(NodeEvent::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(NodeEvent::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(NodeEvent::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(NodeEvent::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(NodeEvent::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(NodeEvent::Battery(_)) => SHIMMER_EVENT_BATTERY,
            Some(NodeEvent::RealTimeClock(_)) => SHIMMER_EVENT_REAL_TIME_CLOCK,
            Some(NodeEvent::InfoMem { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_INFOMEM,
            Some(NodeEvent::RadioSettings { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_RADIO_SETTINGS,
            Some(NodeEvent::PowerOnReset) => SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET,
            Some(NodeEvent::RequestResult { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_RESULT,
            Some(NodeEvent::StorageInfo(_)) => SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_INFO,
            Some(NodeEvent::StorageSession(_)) => SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_SESSION,
            Some(NodeEvent::StorageFiles { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILES,
            Some(NodeEvent::StorageWindow { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_WINDOW,
            Some(NodeEvent::StorageProgress { .. }) => {
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PROGRESS
            }
            Some(NodeEvent::StoragePlan { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PLAN,
            Some(NodeEvent::StorageData { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_DATA,
            Some(NodeEvent::StorageFile { .. }) => SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILE,
        }
    }
}

/// For the node's input calls: queues the output, and reports what happened.
fn node_input(
    n: *mut ShimmerNeuroLynqNode,
    f: impl FnOnce(&mut NodeProtocol) -> NodeOutput,
) -> i32 {
    if n.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(n, SHIMMER_ERROR_INTERNAL, |n| {
        let out = f(&mut n.node);
        n.queue(out);
        SHIMMER_OK
    })
}

/// A call with an argument from the host that must fit `T`: SHIMMER_ERROR_ARGUMENT if it does not.
fn node_input_with<T: TryFrom<u32>>(
    n: *mut ShimmerNeuroLynqNode,
    value: u32,
    f: impl FnOnce(&mut NodeProtocol, T) -> NodeOutput,
) -> i32 {
    match T::try_from(value) {
        Ok(v) => node_input(n, |p| f(p, v)),
        Err(_) => SHIMMER_ERROR_ARGUMENT,
    }
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_new() -> *mut ShimmerNeuroLynqNode {
    Box::into_raw(Box::new(ShimmerNeuroLynqNode {
        node: NodeProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        events: VecDeque::new(),
        current: None,
        current_text: None,
        current_values: Vec::new(),
        current_mac: CString::default(),
        poisoned: false,
    }))
}

/// # Safety `n` must come from `shimmer_host_core_neurolynq_node_new` and not be used afterwards.
/// Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_free(n: *mut ShimmerNeuroLynqNode) {
    if !n.is_null() {
        drop(Box::from_raw(n));
    }
}

/// Call once the port is open: READ VER, which must name a node, then MAC, CARD_ID and the stored
/// radio settings; then NEUROLYNQ_NODE_RADIO_SETTINGS (stored), INITIALISED and READY, or an ERROR
/// and FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_connect(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the node, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_receive(
    n: *mut ShimmerNeuroLynqNode,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| p.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_neurolynq_node_next_deadline` is due: a reply not come.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_tick(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.tick(Time::new(monotonic_ms, wall_ms)))
}

/// The port went away; `reason` is UTF-8 (null for none). Every request not yet ended ends
/// UNFINISHED (or NOT_SENT, if it was not to be sent), and the handle stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_link_lost(
    n: *mut ShimmerNeuroLynqNode,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    node_input(n, |p| {
        p.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ BAT VALUE: a BATTERY, then a NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_battery(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.read_battery(Time::new(monotonic_ms, wall_ms)))
}

/// READ CURR_LOCAL_TIME: a REAL_TIME_CLOCK, then a NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_real_time_clock(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE RTC_CFG_TIME, stamped with `wall_ms` of the call that sends it: a NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_set_real_time_clock(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.set_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// READ RTC_CFG_TIME: a NEUROLYNQ_NODE_RESULT; neurolynq_node_clock_set_time from then on.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_clock_set_time(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_clock_set_time(Time::new(monotonic_ms, wall_ms))
    })
}

/// InfoMem from `offset`, `len` bytes, in requests of up to 128: a NEUROLYNQ_NODE_INFOMEM, then a
/// NEUROLYNQ_NODE_RESULT. A range of no bytes or past 512 ends NOT_SENT; either value past 65535 is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_infomem(
    n: *mut ShimmerNeuroLynqNode,
    offset: u32,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(offset), Ok(len)) = (u16::try_from(offset), u16::try_from(len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.read_infomem(offset, len, Time::new(monotonic_ms, wall_ms))
    })
}

/// `len` bytes into InfoMem at `offset`, in requests of up to 128, each ACKed: a
/// NEUROLYNQ_NODE_RESULT. The node keeps its own MAC (224 to 229). A range of no bytes or past 512
/// ends NOT_SENT; an offset past 65535 is SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_write_infomem(
    n: *mut ShimmerNeuroLynqNode,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let Ok(offset) = u16::try_from(offset) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.write_infomem(offset, data, Time::new(monotonic_ms, wall_ms))
    })
}

/// The settings InfoMem holds (0x0100): a NEUROLYNQ_NODE_RADIO_SETTINGS (stored), then a
///   NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_radio_settings(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_radio_settings(Time::new(monotonic_ms, wall_ms))
    })
}

/// The radio's own settings (READ RADIO_802154 SETTINGS): a NEUROLYNQ_NODE_RADIO_SETTINGS (live),
/// then a NEUROLYNQ_NODE_RESULT. A ShimmerGQ's are zero until its radio first starts, and stale
/// after a write.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_live_radio_settings(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| {
        p.read_live_radio_settings(Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE RADIO_802154 SETTINGS, then InfoMem read back: a NEUROLYNQ_NODE_RADIO_SETTINGS (stored) of
/// what was read back, then a NEUROLYNQ_NODE_RESULT, NOT_STORED if it differs. A channel outside 11
/// to 26, and address 0 or 0xFFFF, end NOT_SENT; a value that does not fit its field (a channel
/// over 255, the others over 65535) is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_write_radio_settings(
    n: *mut ShimmerNeuroLynqNode,
    channel: u32,
    group: u32,
    address: u32,
    window_ticks: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(channel), Ok(group), Ok(address), Ok(window_ticks)) = (
        u8::try_from(channel),
        u16::try_from(group),
        u16::try_from(address),
        u16::try_from(window_ticks),
    ) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let settings = RadioSettings {
        channel,
        group,
        address,
        window_ticks,
    };
    node_input(n, |p| {
        p.write_radio_settings(settings, Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE TOGGLE_LED0 with SHIMMER_NEUROLYNQ_NODE_LED_ `state`, then read back: a
/// NEUROLYNQ_NODE_RESULT, NOT_STORED if it differs. Another state up to 255 ends NOT_SENT; past 255
/// is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_set_led(
    n: *mut ShimmerNeuroLynqNode,
    state: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input_with(n, state, |p, s: u8| {
        p.set_led(s, Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE ENTER_BOOTLOADER after `seconds` (0: at once): a NEUROLYNQ_NODE_RESULT; the node then
/// restarts, and the link goes with it. NOT_SENT to a ShimmerGQ; past 255 is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_enter_bootloader(
    n: *mut ShimmerNeuroLynqNode,
    seconds: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input_with(n, seconds, |p, s: u8| {
        p.enter_bootloader(s, Time::new(monotonic_ms, wall_ms))
    })
}

/// A Verisense node's storage INFO: a NEUROLYNQ_NODE_STORAGE_INFO, then a NEUROLYNQ_NODE_RESULT.
///   NOT_SENT to a
/// ShimmerGQ, as is every storage call: a GQ's sessions are on its SD card.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_storage_info(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.read_storage_info(Time::new(monotonic_ms, wall_ms)))
}

/// Session `index`, oldest first: a NEUROLYNQ_NODE_STORAGE_SESSION, then a NEUROLYNQ_NODE_RESULT.
/// Past 65535 is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_storage_session(
    n: *mut ShimmerNeuroLynqNode,
    index: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input_with(n, index, |p, i: u16| {
        p.read_storage_session(i, Time::new(monotonic_ms, wall_ms))
    })
}

/// Session `handle`'s files, 40 a request: a NEUROLYNQ_NODE_STORAGE_FILES, then a
///   NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_storage_files(
    n: *mut ShimmerNeuroLynqNode,
    handle: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input_with(n, handle, |p, h: u16| {
        p.read_storage_files(h, Time::new(monotonic_ms, wall_ms))
    })
}

/// INFO, then each session and its files: a NEUROLYNQ_NODE_STORAGE_INFO, a
/// NEUROLYNQ_NODE_STORAGE_SESSION and a NEUROLYNQ_NODE_STORAGE_FILES for each session, then a
/// NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_list_storage(
    n: *mut ShimmerNeuroLynqNode,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input(n, |p| p.list_storage(Time::new(monotonic_ms, wall_ms)))
}

/// One READ: `length` bytes of the session's file from `offset`, as far as they come in order: a
/// NEUROLYNQ_NODE_STORAGE_WINDOW, then a NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_storage_window(
    n: *mut ShimmerNeuroLynqNode,
    handle: u32,
    file: u32,
    offset: u32,
    length: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(handle), Ok(file)) = (u16::try_from(handle), u16::try_from(file)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.read_storage_window(
            handle,
            file,
            offset,
            length,
            Time::new(monotonic_ms, wall_ms),
        )
    })
}

/// The session's file of `size` bytes, whole: a NEUROLYNQ_NODE_STORAGE_PROGRESS after each window,
/// then a NEUROLYNQ_NODE_STORAGE_DATA and a NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_read_storage_file(
    n: *mut ShimmerNeuroLynqNode,
    handle: u32,
    file: u32,
    size: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(handle), Ok(file)) = (u16::try_from(handle), u16::try_from(file)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.read_storage_file(handle, file, size, Time::new(monotonic_ms, wall_ms))
    })
}

/// Every session, read whole, checked and laid out in the Backup tree under `stamp`
/// (`yyyy-MM-dd_HH.mm.ss`, the host's local time): the listing's events, a
/// NEUROLYNQ_NODE_STORAGE_PLAN, then for each file NEUROLYNQ_NODE_STORAGE_PROGRESS events and its
/// NEUROLYNQ_NODE_STORAGE_FILE, then a NEUROLYNQ_NODE_RESULT. Publish the files on COMPLETE only.
///
/// # Safety
/// `stamp` must be a NUL-terminated UTF-8 string; null is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_download_storage(
    n: *mut ShimmerNeuroLynqNode,
    stamp: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(stamp) = host_str(stamp) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.download_storage(stamp, Time::new(monotonic_ms, wall_ms))
    })
}

/// Removes sessions from the node's directory (`SHIMMER_NEUROLYNQ_NODE_STORAGE_ERASE_*`): a
/// NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_erase_storage(
    n: *mut ShimmerNeuroLynqNode,
    scope: u32,
    handle: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(scope), Ok(handle)) = (u8::try_from(scope), u16::try_from(handle)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    node_input(n, |p| {
        p.erase_storage(scope, handle, Time::new(monotonic_ms, wall_ms))
    })
}

/// Formats the store (`SHIMMER_NEUROLYNQ_NODE_STORAGE_FORMAT_*`), then polls INFO every 250 ms
/// until it is
/// done, a NEUROLYNQ_NODE_STORAGE_INFO each time: a NEUROLYNQ_NODE_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_format_storage(
    n: *mut ShimmerNeuroLynqNode,
    mode: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    node_input_with(n, mode, |p, m: u8| {
        p.format_storage(m, Time::new(monotonic_ms, wall_ms))
    })
}

/// The state, as `shimmer_host_core_logandstream_state` gives a protocol's; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_state(n: *mut ShimmerNeuroLynqNode) -> i32 {
    if n.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(n, SHIMMER_ERROR_INTERNAL, |n| state_code(n.node.state()))
}

/// When to call `neurolynq_node_tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_next_deadline(
    n: *mut ShimmerNeuroLynqNode,
) -> i64 {
    with(n, -1, |n| n.node.next_deadline().map_or(-1, |t| t as i64))
}

/// SHIMMER_NEUROLYNQ_NODE_KIND_SHIMMER_GQ or _VERISENSE once READ VER named a node; -1 before, and
/// for another device.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_kind(n: *mut ShimmerNeuroLynqNode) -> i32 {
    with(n, -1, |n| n.node.kind().map_or(-1, |k| k as i32))
}

/// The node's version, as READ VER gave it: SHIMMER_DEVICE_HARDWARE_VERSION to
/// _FIRMWARE_INTERNAL; -1 until a node has answered READ VER (another device's answer is not
/// kept), or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_version(
    n: *mut ShimmerNeuroLynqNode,
    item: i32,
) -> i32 {
    with(n, -1, |n| match n.node.version() {
        None => -1,
        Some(v) => match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => i32::from(v.hardware),
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => i32::from(v.firmware_id),
            SHIMMER_DEVICE_FIRMWARE_MAJOR => i32::from(v.major),
            SHIMMER_DEVICE_FIRMWARE_MINOR => i32::from(v.minor),
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => i32::from(v.internal),
            _ => -1,
        },
    })
}

/// The node's MAC, twelve hex digits in capitals; null before READ MAC answered. Valid until the
/// next call on this handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_mac(
    n: *mut ShimmerNeuroLynqNode,
) -> *const c_char {
    with(n, ptr::null(), |n| match n.node.mac() {
        None => ptr::null(),
        Some(mac) => {
            n.current_mac = c_string(mac);
            n.current_mac.as_ptr()
        }
    })
}

/// A SHIMMER_NEUROLYNQ_NODE_BOARD_ item of its identity page; -1 before READ CARD_ID answered, or
/// for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_board(
    n: *mut ShimmerNeuroLynqNode,
    item: i32,
) -> i32 {
    with(n, -1, |n| match (n.node.board(), usize::try_from(item)) {
        (Some(board), Ok(i)) if i < board.len() => i32::from(board[i]),
        _ => -1,
    })
}

/// A SHIMMER_NEUROLYNQ_SPAN_SETTING_ item of the radio settings InfoMem holds, as last read; -1
/// before, or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_stored_settings(
    n: *mut ShimmerNeuroLynqNode,
    item: i32,
) -> i32 {
    with(n, -1, |n| match n.node.stored_settings() {
        None => -1,
        Some(v) => match item {
            SHIMMER_NEUROLYNQ_SPAN_SETTING_CHANNEL => i32::from(v.channel),
            SHIMMER_NEUROLYNQ_SPAN_SETTING_GROUP => i32::from(v.group),
            SHIMMER_NEUROLYNQ_SPAN_SETTING_ADDRESS => i32::from(v.address),
            SHIMMER_NEUROLYNQ_SPAN_SETTING_WINDOW_TICKS => i32::from(v.window_ticks),
            _ => -1,
        },
    })
}

/// When the node's clock was set, in ms since 1970, as `neurolynq_node_read_clock_set_time` last
/// read it
/// (0: not set since the node started); -1 before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_clock_set_time(
    n: *mut ShimmerNeuroLynqNode,
) -> i64 {
    with(n, -1, |n| n.node.clock_set_time().unwrap_or(-1))
}

/// The next write to send to the node, as one write, or null if there is none.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_next_write(
    n: *mut ShimmerNeuroLynqNode,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(n, ptr::null(), |n| match n.writes.pop_front() {
        Some(w) => {
            n.current_write = w;
            *len = n.current_write.len() as u32;
            n.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_next_event(n: *mut ShimmerNeuroLynqNode) -> i32 {
    with(n, SHIMMER_EVENT_NONE, |n| n.next_event())
}

/// The current STATE_CHANGED event's new state; -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_event_state(
    n: *mut ShimmerNeuroLynqNode,
) -> i32 {
    with(n, -1, |n| match &n.current {
        Some(NodeEvent::StateChanged(state)) => state_code(*state),
        _ => -1,
    })
}

/// The current event's text: INITIALISED's summary, ERROR's and DISCARDED's message, LINK_LOST's
/// reason, BATTERY's summary and NEUROLYNQ_NODE_RESULT's text. Null for others.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_node_event_text(
    n: *mut ShimmerNeuroLynqNode,
) -> *const c_char {
    with(n, ptr::null(), |n| {
        n.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them (each event kind says which). Null for events
/// without.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_event_values(
    n: *mut ShimmerNeuroLynqNode,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(n, ptr::null(), |n| {
        if n.current_values.is_empty() {
            return ptr::null();
        }
        *count = n.current_values.len() as u32;
        n.current_values.as_ptr()
    })
}

/// The current NEUROLYNQ_NODE_INFOMEM's bytes, `len` of them; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_node_event_bytes(
    n: *mut ShimmerNeuroLynqNode,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(n, ptr::null(), |n| match &n.current {
        Some(
            NodeEvent::InfoMem { bytes, .. }
            | NodeEvent::StorageWindow { data: bytes, .. }
            | NodeEvent::StorageData { data: bytes, .. }
            | NodeEvent::StorageFile { data: bytes, .. },
        ) if !bytes.is_empty() => {
            *len = bytes.len() as u32;
            bytes.as_ptr()
        }
        _ => ptr::null(),
    })
}
