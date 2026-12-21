//! The dock protocol, one per serial port that speaks it.

use crate::ffi::*;

// --- The dock protocol (ABI 17) ------------------------------------------------------------------
//
// A Shimmer3R over its USB-C port, or a Shimmer3 in its dock, through the dock's own protocol
// (`dock`): a handle of its own, fed and drained as a protocol is. Its events share the protocol's
// kinds where they are the same thing (STATE_CHANGED, INITIALISED, ERROR, DISCARDED, LINK_LOST,
// BATTERY, REAL_TIME_CLOCK, FACTORY_TEST_RESULT), with the same values and text, and add two: the
// expansion board memory a read gave, and how each request ended (DOCK_RESULT), whose request and
// outcome are `DockRequest`'s and `DockOutcome`'s fixed codes.

/// The bytes `dock_read_expansion_board_memory` read: values `[offset]`, and the bytes.
pub const SHIMMER_EVENT_LOGANDSTREAM_EXPANSION_BOARD_MEMORY: i32 = 19;
/// How a dock request ended: values `[request, outcome]`, and the text.
pub const SHIMMER_EVENT_LOGANDSTREAM_DOCK_RESULT: i32 = 20;
/// What `dock_read_calibration_flags` or `dock_read_calibration_dump` read (ABI 48): values
/// `[flags, change count]`, and the calibration image in RAM (no bytes for the flags).
pub const SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP: i32 = 61;

pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BATTERY: i32 = DockRequest::ReadBattery as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_REAL_TIME_CLOCK: i32 =
    DockRequest::ReadRealTimeClock as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_SET_REAL_TIME_CLOCK: i32 =
    DockRequest::SetRealTimeClock as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CONFIGURATION: i32 =
    DockRequest::ReadConfiguration as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_CONFIGURATION: i32 =
    DockRequest::WriteConfiguration as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_EXPANSION_BOARD_MEMORY: i32 =
    DockRequest::ReadExpansionBoardMemory as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_MEMORY: i32 =
    DockRequest::WriteExpansionBoardMemory as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BLUETOOTH_MODULE_VERSION: i32 =
    DockRequest::ReadBluetoothModuleVersion as i32;
/// ABI 21.
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CLOCK_SET_TIME: i32 =
    DockRequest::ReadClockSetTime as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID: i32 =
    DockRequest::WriteExpansionBoardId as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_ENTER_BOOTLOADER: i32 =
    DockRequest::EnterBootloader as i32;
/// ABI 48.
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_FLAGS: i32 =
    DockRequest::ReadCalibrationFlags as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CALIBRATION_DUMP: i32 =
    DockRequest::ReadCalibrationDump as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_REQUEST_CLEAR_CALIBRATION_FLAG: i32 =
    DockRequest::ClearCalibrationFlag as i32;

pub const SHIMMER_LOGANDSTREAM_DOCK_COMPLETE: i32 = DockOutcome::Complete as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND: i32 = DockOutcome::BadCommand as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_BAD_ARGUMENT: i32 = DockOutcome::BadArgument as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_BAD_CRC: i32 = DockOutcome::BadCrc as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_UNANSWERED: i32 = DockOutcome::Unanswered as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_DAMAGED_REPLY: i32 = DockOutcome::DamagedReply as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_MALFORMED_REPLY: i32 = DockOutcome::MalformedReply as i32;
pub const SHIMMER_LOGANDSTREAM_DOCK_UNFINISHED: i32 = DockOutcome::Unfinished as i32;
/// ABI 48.
pub const SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ: i32 =
    DockOutcome::ChangedDuringRead as i32;
/// The calibration flags' bit 0 (ABI 48): undocking writes the image in RAM over the card's file.
pub const SHIMMER_LOGANDSTREAM_DOCK_CALIBRATION_RAM_NEWER: i32 =
    crate::logandstream::dock::CALIBRATION_RAM_NEWER as i32;

/// One port's dock protocol, what it has produced but the host has not yet drained, and the
/// name record last read through it.
pub struct ShimmerLogAndStreamDock {
    dock: DockProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    events: VecDeque<DockEvent>,
    current: Option<DockEvent>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_configuration: Vec<u8>,
    current_mac_address: CString,
    /// The record `dock_read_names` read, its names, why it is not valid, and the record
    /// `dock_build_names` built.
    names: Option<NameRecord>,
    current_names: [CString; 4],
    current_names_problem: CString,
    current_record: Vec<u8>,
    /// The text last asked of a name, or why this firmware has no record.
    current_name_text: CString,
    /// The calibrations as dock_calibration_count last listed them, the warnings as
    /// dock_calibration_warning_count last found them, and the text and values last asked of a
    /// calibration (ABI 36).
    calibrations: Vec<CalibrationView>,
    calibration_warnings: Vec<CalibrationWarning>,
    current_calibration_text: CString,
    current_calibration_values: Vec<f64>,
    poisoned: bool,
}

impl Handle for ShimmerLogAndStreamDock {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerLogAndStreamDock {
    fn queue(&mut self, out: DockOutput) {
        self.writes.extend(out.writes);
        self.events.extend(out.events);
    }

    /// The device's hardware once `connect` has read its versions.
    fn known_hardware(&self) -> Option<u8> {
        let hw = self.dock.model().hardware_version;
        (hw == crate::logandstream::model::SHIMMER_3
            || hw == crate::logandstream::model::SHIMMER_3R)
            .then_some(hw)
    }

    /// Makes the next event current; its kind.
    fn next_event(&mut self) -> i32 {
        self.current = self.events.pop_front();
        self.current_text = match &self.current {
            Some(
                DockEvent::Initialised(t)
                | DockEvent::Error(t)
                | DockEvent::Discarded(t)
                | DockEvent::LinkLost(t)
                | DockEvent::RequestResult { text: t, .. },
            ) => Some(c_string(t)),
            Some(DockEvent::Battery(b)) => Some(c_string(&b.summary())),
            Some(DockEvent::FactoryTestResult(r)) => Some(c_string(&r.text)),
            _ => None,
        };
        self.current_values = match &self.current {
            Some(DockEvent::Battery(b)) => b.values().to_vec(),
            Some(DockEvent::RealTimeClock(ms)) => vec![*ms as f64],
            Some(DockEvent::ExpansionBoardMemory { offset, .. }) => vec![f64::from(*offset)],
            Some(DockEvent::CalibrationDump { flags, count, .. }) => {
                vec![f64::from(*flags), f64::from(*count)]
            }
            Some(DockEvent::RequestResult {
                request, outcome, ..
            }) => vec![*request as i32 as f64, *outcome as i32 as f64],
            Some(DockEvent::FactoryTestResult(r)) => r.values().to_vec(),
            _ => Vec::new(),
        };
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(DockEvent::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(DockEvent::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(DockEvent::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(DockEvent::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(DockEvent::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(DockEvent::Battery(_)) => SHIMMER_EVENT_BATTERY,
            Some(DockEvent::RealTimeClock(_)) => SHIMMER_EVENT_REAL_TIME_CLOCK,
            Some(DockEvent::ExpansionBoardMemory { .. }) => {
                SHIMMER_EVENT_LOGANDSTREAM_EXPANSION_BOARD_MEMORY
            }
            Some(DockEvent::CalibrationDump { .. }) => SHIMMER_EVENT_LOGANDSTREAM_CALIBRATION_DUMP,
            Some(DockEvent::RequestResult { .. }) => SHIMMER_EVENT_LOGANDSTREAM_DOCK_RESULT,
            Some(DockEvent::FactoryTestResult(_)) => SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_RESULT,
        }
    }
}

/// For the dock's input calls: queues the output, and reports what happened.
fn dock_input(
    d: *mut ShimmerLogAndStreamDock,
    f: impl FnOnce(&mut DockProtocol) -> DockOutput,
) -> i32 {
    if d.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(d, SHIMMER_ERROR_INTERNAL, |d| {
        let out = f(&mut d.dock);
        d.queue(out);
        SHIMMER_OK
    })
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_new() -> *mut ShimmerLogAndStreamDock {
    Box::into_raw(Box::new(ShimmerLogAndStreamDock {
        dock: DockProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        events: VecDeque::new(),
        current: None,
        current_text: None,
        current_values: Vec::new(),
        current_configuration: Vec::new(),
        current_mac_address: CString::default(),
        names: None,
        current_names: Default::default(),
        current_names_problem: CString::default(),
        current_record: Vec::new(),
        current_name_text: CString::default(),
        calibrations: Vec::new(),
        calibration_warnings: Vec::new(),
        current_calibration_text: CString::default(),
        current_calibration_values: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `d` must come from `shimmer_host_core_logandstream_dock_new` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_free(d: *mut ShimmerLogAndStreamDock) {
    if !d.is_null() {
        drop(Box::from_raw(d));
    }
}

/// Call once the port is open: identifies the device (its MAC, asked twice if need be, its
/// versions and its expansion board) and reads its configuration; INITIALISED and READY, or an
/// ERROR and FAILED.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_connect(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| d.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the port, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_receive(
    d: *mut ShimmerLogAndStreamDock,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| d.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_host_core_logandstream_dock_next_deadline` is due.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_tick(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| d.tick(Time::new(monotonic_ms, wall_ms)))
}

/// The port went away; `reason` is UTF-8 (null for none). Every request not yet ended ends
/// UNFINISHED, and the handle stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_link_lost(
    d: *mut ShimmerLogAndStreamDock,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    dock_input(d, |d| {
        d.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ BAT VALUE: a BATTERY, then a DOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_battery(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| d.read_battery(Time::new(monotonic_ms, wall_ms)))
}

/// READ CURR_LOCAL_TIME: a REAL_TIME_CLOCK, then a DOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_real_time_clock(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE RTC_CFG_TIME, the wall clock when it is sent: a DOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_set_real_time_clock(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.set_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the configuration again: a DOCK_RESULT, the bytes then `dock_configuration`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_configuration(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_configuration(Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes the device's whole configuration as the host built it: the changed chunks, then read
/// back; a DOCK_RESULT. Bytes of another length than the device's fail the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_write_configuration(
    d: *mut ShimmerLogAndStreamDock,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.write_configuration(bytes, Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 31: whether a configuration write sets the device's clock to the wall clock first, as
/// Consensys does (BasicDock.CallableWriteConfig): `on` 0 leaves the clock alone, any other value
/// sets it first (the default), and if the device does not acknowledge the clock no chunk is sent.
/// A write takes the setting as it is when it is called. Sends nothing
/// (`DockProtocol::set_clock_with_configuration`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_set_clock_with_configuration(
    d: *mut ShimmerLogAndStreamDock,
    on: i32,
) -> i32 {
    dock_input(d, |d| {
        d.set_clock_with_configuration(on != 0);
        DockOutput::default()
    })
}

/// ABI 31: 1 if a configuration write sets the device's clock first, 0 if not, -1 for a null
/// handle (`DockProtocol::clock_with_configuration`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_clock_with_configuration(
    d: *mut ShimmerLogAndStreamDock,
) -> i32 {
    with(d, -1, |d| i32::from(d.dock.clock_with_configuration()))
}

/// Reads `length` bytes of the expansion board's memory from host `offset`: an
/// EXPANSION_BOARD_MEMORY, then a DOCK_RESULT. A range outside offsets 0 to 2031, or of no bytes,
/// fails the protocol; an offset that is not 16 bits is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_expansion_board_memory(
    d: *mut ShimmerLogAndStreamDock,
    offset: u32,
    length: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(offset) = u16::try_from(offset) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        let now = Time::new(monotonic_ms, wall_ms);
        d.read_expansion_board_memory(offset, length as usize, now)
    })
}

/// Writes `len` bytes to the expansion board's memory at host `offset`: a DOCK_RESULT. As the
/// read, for the range and the offset.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_write_expansion_board_memory(
    d: *mut ShimmerLogAndStreamDock,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(offset), Some(bytes)) = (u16::try_from(offset), bytes(data, len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        let now = Time::new(monotonic_ms, wall_ms);
        d.write_expansion_board_memory(offset, bytes, now)
    })
}

/// READ RADIO_BLUETOOTH BT_FW_VER: a DOCK_RESULT, complete with the module's text.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_bluetooth_module_version(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_bluetooth_module_version(Time::new(monotonic_ms, wall_ms))
    })
}

/// Runs the factory self-test's suite: FACTORY_TESTING, then a FACTORY_TEST_RESULT with the
/// report, as over Bluetooth. A suite that is not a byte is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_start_factory_test(
    d: *mut ShimmerLogAndStreamDock,
    suite: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(suite) = u8::try_from(suite) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.start_factory_test(suite, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ RTC_CFG_TIME, the time the device's clock was last set to (ABI 21): a DOCK_RESULT, its
/// text the time; then `dock_clock_set_time`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_clock_set_time(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_clock_set_time(Time::new(monotonic_ms, wall_ms))
    })
}

/// The time the device's clock was last set to, in milliseconds since 1970, as
/// `dock_read_clock_set_time` last read it; NaN before (ABI 21).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_clock_set_time(
    d: *mut ShimmerLogAndStreamDock,
) -> f64 {
    with(d, f64::NAN, |d| {
        d.dock.clock_set_time().map_or(f64::NAN, |ms| ms as f64)
    })
}

/// Writes `len` bytes into the expansion board's identity page at `offset` (WRITE CARD_ID), then
/// reads the page back and takes the board it names into the device (ABI 21): a DOCK_RESULT, its
/// text the board. A range outside the page's 16 bytes, or of no bytes, fails the protocol and is
/// not sent; an offset that is not a byte is SHIMMER_ERROR_ARGUMENT.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_write_expansion_board_id(
    d: *mut ShimmerLogAndStreamDock,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Ok(offset), Some(bytes)) = (u8::try_from(offset), bytes(data, len)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        let now = Time::new(monotonic_ms, wall_ms);
        d.write_expansion_board_id(offset, bytes, now)
    })
}

/// Has a Shimmer3R reboot into its bootloader `seconds` from now (WRITE ENTER_BOOTLOADER), or
/// cancels a reboot armed before with 0 (ABI 21): a DOCK_RESULT. A Shimmer3, and a Shimmer3R
/// before LogAndStream v1.00.027, are not sent it: the DOCK_RESULT is SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND at
/// once, saying why. Seconds that are not a byte are SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_enter_bootloader(
    d: *mut ShimmerLogAndStreamDock,
    seconds: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(seconds) = u8::try_from(seconds) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.enter_bootloader(seconds, Time::new(monotonic_ms, wall_ms))
    })
}

/// Programs the board's identity, its SR number (ABI 24), as Consensys's factory build does over
/// the dock: the whole 16-byte identity page at offset 0, `[board_id, revision, special_revision,
/// 0xFF × 13]`, written and read back as dock_write_expansion_board_id writes and reads it. Its
/// DOCK_RESULT is SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID's: SHIMMER_LOGANDSTREAM_DOCK_MALFORMED_REPLY if
/// the page read back is not the one written, and SHIMMER_LOGANDSTREAM_DOCK_BAD_ARGUMENT at once, nothing sent,
/// for an ID of 0 or 255. A value that is not a byte is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_write_expansion_board(
    d: *mut ShimmerLogAndStreamDock,
    board_id: u32,
    revision: u32,
    special_revision: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(board) = board_bytes(board_id, revision, special_revision) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dock_input(d, |d| {
        d.write_expansion_board(board, Time::new(monotonic_ms, wall_ms))
    })
}

/// READ CALIB_DUMP with length 0 (ABI 48): a CALIBRATION_DUMP with the flags and the change
/// count, then a DOCK_RESULT saying what the flag means. Firmware without the property: a
/// DOCK_RESULT with SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND, not supported.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_calibration_flags(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_calibration_flags(Time::new(monotonic_ms, wall_ms))
    })
}

/// The calibration image in RAM, whole, in pages of 128, read again from the start if its change
/// count moves (ABI 48): a CALIBRATION_DUMP with the flags, the count and the image, then a
/// DOCK_RESULT; SHIMMER_LOGANDSTREAM_DOCK_CHANGED_DURING_READ after three reads that each changed.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_read_calibration_dump(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.read_calibration_dump(Time::new(monotonic_ms, wall_ms))
    })
}

/// WRITE CALIB_DUMP 0 (ABI 48): clears the calibration flag, so that at undock the unit loads the
/// card's calibration file. A DOCK_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_clear_calibration_flag(
    d: *mut ShimmerLogAndStreamDock,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    dock_input(d, |d| {
        d.clear_calibration_flag(Time::new(monotonic_ms, wall_ms))
    })
}

/// The state, as `shimmer_host_core_logandstream_state` gives a protocol's; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_state(
    d: *mut ShimmerLogAndStreamDock,
) -> i32 {
    if d.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(d, SHIMMER_ERROR_INTERNAL, |d| state_code(d.dock.state()))
}

/// When to call `dock_tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_next_deadline(
    d: *mut ShimmerLogAndStreamDock,
) -> i64 {
    with(d, -1, |d| d.dock.next_deadline().map_or(-1, |t| t as i64))
}

/// The MAC the device answered READ MAC with: 12 upper-case hex digits in the order sent. Null
/// until then. Valid until the next call to this function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_mac_address(
    d: *mut ShimmerLogAndStreamDock,
) -> *const c_char {
    with(d, ptr::null(), |d| match d.dock.mac_address() {
        Some(mac) => {
            d.current_mac_address = c_string(mac);
            d.current_mac_address.as_ptr()
        }
        None => ptr::null(),
    })
}

/// The configuration bytes the device holds, as last read; null with `*len` 0 before. Valid until
/// the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_configuration(
    d: *mut ShimmerLogAndStreamDock,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(d, ptr::null(), |d| {
        let config = &d.dock.model().config;
        if config.is_empty() {
            return ptr::null();
        }
        d.current_configuration = config.clone();
        *len = d.current_configuration.len() as u32;
        d.current_configuration.as_ptr()
    })
}

/// A `SHIMMER_DEVICE_` item, as `shimmer_host_core_logandstream_device` gives a protocol's: -1 before the
/// configuration is read, or for an unknown item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_device(
    d: *mut ShimmerLogAndStreamDock,
    item: i32,
) -> i32 {
    with(d, -1, |d| {
        let m = d.dock.model();
        if m.config.is_empty() {
            return -1;
        }
        let (major, minor, internal) = m.firmware_version;
        match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => m.hardware_version as i32,
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => m.firmware_identifier as i32,
            SHIMMER_DEVICE_FIRMWARE_MAJOR => major as i32,
            SHIMMER_DEVICE_FIRMWARE_MINOR => minor as i32,
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => internal as i32,
            SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID => m.expansion_board[0] as i32,
            SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION => m.expansion_board[1] as i32,
            SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL => m.expansion_board[2] as i32,
            _ => -1,
        }
    })
}

/// The configuration the docked device holds, as last read, to edit, as
/// `config_new_from_device` gives a protocol's; null before it is read. Free it with
/// `shimmer_host_core_logandstream_config_free`.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_new_from_dock(
    d: *mut ShimmerLogAndStreamDock,
) -> *mut ShimmerLogAndStreamConfiguration {
    with(d, ptr::null_mut(), |d| {
        Configuration::of(d.dock.model())
            .map_or(ptr::null_mut(), ShimmerLogAndStreamConfiguration::new)
    })
}

// --- The docked device's calibrations, their warnings, the bytes its firmware rewrites (ABI 36) --

/// How many calibrations the docked device has, as `calibration_count` gives a connection's: one
/// for every inertial sensor and range, by sensor ID then range; the configuration's blocks (for
/// the ranges in use) over each sensor's defaults, since the dock reads no calibration dump. A
/// dock never inquires, so this waits on the configuration instead of the channels: 0 before
/// `dock_connect` (or `dock_read_configuration`) has read it. It lists them afresh; the other
/// dock_calibration_ functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_count(
    d: *mut ShimmerLogAndStreamDock,
) -> u32 {
    with(d, 0, |d| {
        d.calibrations = if d.dock.model().config.is_empty() {
            Vec::new()
        } else {
            d.dock.model().calibration_views()
        };
        d.calibrations.len() as u32
    })
}

/// Calibration `i`'s sensor ID, as `calibration_sensor_id` gives a connection's; -1 if out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_sensor_id(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| {
        d.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.sensor_id))
    })
}

/// Calibration `i`'s range, as `calibration_range` gives a connection's; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_range(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| {
        d.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.range))
    })
}

/// Calibration `i`'s sensor, as `calibration_sensor_key` names it; null if out of range. Valid
/// until the next dock_calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_sensor_key(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| match d.calibrations.get(i as usize) {
        Some(c) => {
            d.current_calibration_text = c_string(c.sensor_key);
            d.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s range, as `calibration_range_label` labels it; null if out of range. Valid
/// until the next dock_calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_range_label(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| match d.calibrations.get(i as usize) {
        Some(c) => {
            d.current_calibration_text = c_string(&c.range_label);
            d.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s 33 values, as `calibration_values` gives a connection's. Null if out of
/// range. Valid until the next call to this function.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_calibration_values(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(d, ptr::null(), |d| match d.calibrations.get(i as usize) {
        Some(c) => {
            d.current_calibration_values = calibration_values(c);
            *count = d.current_calibration_values.len() as u32;
            d.current_calibration_values.as_ptr()
        }
        None => ptr::null(),
    })
}

/// How many warnings the docked device's calibrations call for, as `calibration_warning_count`
/// gives a connection's: found afresh by this call from the configuration's blocks, so 0 before
/// the configuration is read. The other dock_calibration_warning_ functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_warning_count(
    d: *mut ShimmerLogAndStreamDock,
) -> u32 {
    with(d, 0, |d| {
        d.calibration_warnings = d.dock.model().calibration_warnings();
        d.calibration_warnings.len() as u32
    })
}

/// Warning `i`'s key, as dock_calibration_warning_count last found them; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_warning_key(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        warning_text(&d.calibration_warnings, i, CalibrationWarning::key)
    })
}

/// Warning `i`'s message, what to tell a person; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_calibration_warning(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        warning_text(&d.calibration_warnings, i, CalibrationWarning::message)
    })
}

/// How many runs of configuration bytes the docked device's firmware rewrites itself on a write,
/// as `config_rewritten_range_count` gives a connection's. 0 before `dock_connect` has read the
/// device's versions.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_config_rewritten_range_count(
    d: *mut ShimmerLogAndStreamDock,
) -> u32 {
    with(d, 0, |d| {
        d.dock.model().config_rewritten_bytes().len() as u32
    })
}

/// Run `i`'s first byte's offset in the configuration; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_config_rewritten_range_start(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| dock_rewritten_range(d, i, |r| r.start as i32))
}

/// Run `i`'s length in bytes; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_config_rewritten_range_length(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| dock_rewritten_range(d, i, |r| r.length as i32))
}

/// Run `i`'s bits of each byte that are the firmware's (0xFF the whole byte); -1 if `i` is out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_config_rewritten_range_mask(
    d: *mut ShimmerLogAndStreamDock,
    i: u32,
) -> i32 {
    with(d, -1, |d| dock_rewritten_range(d, i, |r| i32::from(r.mask)))
}

fn dock_rewritten_range(
    d: &ShimmerLogAndStreamDock,
    i: u32,
    f: impl FnOnce(&crate::logandstream::model::RewrittenBytes) -> i32,
) -> i32 {
    d.dock
        .model()
        .config_rewritten_bytes()
        .get(i as usize)
        .map_or(-1, f)
}

/// The next write to send to the port, as one write, or null if there is none.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_next_write(
    d: *mut ShimmerLogAndStreamDock,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(d, ptr::null(), |d| match d.writes.pop_front() {
        Some(w) => {
            d.current_write = w;
            *len = d.current_write.len() as u32;
            d.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or NONE.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_next_event(
    d: *mut ShimmerLogAndStreamDock,
) -> i32 {
    with(d, SHIMMER_EVENT_NONE, |d| d.next_event())
}

/// The current STATE_CHANGED event's new state; -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_event_state(
    d: *mut ShimmerLogAndStreamDock,
) -> i32 {
    with(d, -1, |d| match &d.current {
        Some(DockEvent::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text: INITIALISED's summary, ERROR's and DISCARDED's message, LINK_LOST's
/// reason, BATTERY's summary, DOCK_RESULT's text and FACTORY_TEST_RESULT's report. Null for others.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_event_text(
    d: *mut ShimmerLogAndStreamDock,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        d.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// The current event's values, `count` of them: BATTERY's three, REAL_TIME_CLOCK's one and
/// FACTORY_TEST_RESULT's five, as a protocol's; EXPANSION_BOARD_MEMORY's offset; DOCK_RESULT's
/// request and outcome; CALIBRATION_DUMP's flags and change count (ABI 48). Null for events
/// without.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_event_values(
    d: *mut ShimmerLogAndStreamDock,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(d, ptr::null(), |d| {
        if d.current_values.is_empty() {
            return ptr::null();
        }
        *count = d.current_values.len() as u32;
        d.current_values.as_ptr()
    })
}

/// The current EXPANSION_BOARD_MEMORY's bytes, or CALIBRATION_DUMP's image (ABI 48; none for the
/// flags alone), `len` of them; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_event_bytes(
    d: *mut ShimmerLogAndStreamDock,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(d, ptr::null(), |d| match &d.current {
        Some(
            DockEvent::ExpansionBoardMemory { bytes, .. }
            | DockEvent::CalibrationDump { bytes, .. },
        ) => {
            *len = bytes.len() as u32;
            bytes.as_ptr()
        }
        _ => ptr::null(),
    })
}

// --- The device's names over the dock (ABI 17) -------------------------------------------------
//
// The name record (`names`) is in the expansion board's memory, which the dock reads and writes
// whole: the host reads its 80 bytes at host offset 1936 (`dock_read_expansion_board_memory`) and
// gives them to `dock_read_names`, or builds a record (`dock_build_names`) and writes it there.
// The rest is as over Bluetooth: each name's limit, problem, preview and stock name on this device.

/// Why this device's firmware has no name record (as `read_names` refuses over Bluetooth); null
/// if it has one, and before the device is identified. Valid until the next of these name calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_names_unsupported(
    d: *mut ShimmerLogAndStreamDock,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        if d.known_hardware().is_none() {
            return ptr::null();
        }
        let m = d.dock.model();
        let why = names::unsupported(
            m.hardware_version,
            m.firmware_version,
            &m.firmware_version_text(),
        );
        match why {
            Some(why) => {
                d.current_name_text = c_string(&why);
                d.current_name_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// Reads a name record, the bytes an EXPANSION_BOARD_MEMORY gave: 1 if the firmware takes it, 0
/// if not (it uses its stock names then); SHIMMER_ERROR_ARGUMENT for a null pointer with a length.
/// Its names are then `dock_names`, and why it is not valid `dock_names_problem`.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_read_names(
    d: *mut ShimmerLogAndStreamDock,
    data: *const u8,
    len: u32,
) -> i32 {
    let Some(record) = bytes(data, len).filter(|_| !d.is_null()) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    with(d, SHIMMER_ERROR_INTERNAL, |d| {
        let record = names::parse_record(record);
        let valid = i32::from(record.valid);
        d.names = Some(record);
        valid
    })
}

/// A name of the record `dock_read_names` last read (SHIMMER_NAME_*), as far as it could be read;
/// null before one is read, or for another field. Valid until the next call to it for that field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_names(
    d: *mut ShimmerLogAndStreamDock,
    field: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        let (Some(record), Some(f)) = (d.names.as_ref(), NameField::from_index(field)) else {
            return ptr::null();
        };
        d.current_names[f as usize] = c_string(record.names.get(f));
        d.current_names[f as usize].as_ptr()
    })
}

/// Why the record `dock_read_names` last read is not valid; null if it is, or before one is read.
/// Valid until the next call to this function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_names_problem(
    d: *mut ShimmerLogAndStreamDock,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        match d.names.as_ref().and_then(|r| r.problem.as_deref()) {
            Some(why) => {
                d.current_names_problem = c_string(why);
                d.current_names_problem.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// ABI 47. The platform that wrote the record `dock_read_names` last read
/// (`SHIMMER_LOGANDSTREAM_NAME_PLATFORM_*`), as `names_platform` gives it over Bluetooth; -1 before one is read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_names_platform(
    d: *mut ShimmerLogAndStreamDock,
) -> i32 {
    with(d, -1, |d| d.names.as_ref().map_or(-1, |r| i32::from(r.platform)))
}

/// The 80-byte record of these four names, stamped with this device's platform, to write at host
/// offset 1936 (`dock_write_expansion_board_memory`); null with `*len` 0 before the device is
/// identified, for a null string, or for a name this device would not take (`dock_name_problem`
/// says why). Valid until the next call to this function.
///
/// # Safety
/// The names must be null or NUL-terminated strings, and `len` a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_build_names(
    d: *mut ShimmerLogAndStreamDock,
    bt_classic: *const c_char,
    ble: *const c_char,
    usb_product: *const c_char,
    usb_manufacturer: *const c_char,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    let (Some(c), Some(b), Some(u), Some(m)) = (
        host_str(bt_classic),
        host_str(ble),
        host_str(usb_product),
        host_str(usb_manufacturer),
    ) else {
        return ptr::null();
    };
    let names = Names {
        bt_classic: c.into(),
        ble: b.into(),
        usb_product: u.into(),
        usb_manufacturer: m.into(),
    };
    with(d, ptr::null(), |d| {
        let Some(hardware) = d.known_hardware() else {
            return ptr::null();
        };
        let taken = NameField::ALL
            .iter()
            .all(|&f| names::name_problem(f, names.get(f), Some(hardware)).is_none());
        match names::build_record(&names, names::platform_of(hardware)) {
            Ok(record) if taken => {
                d.current_record = record;
                *len = d.current_record.len() as u32;
                d.current_record.as_ptr()
            }
            _ => ptr::null(),
        }
    })
}

/// The most characters of a name this device carries, as `name_limit`; -1 for another field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_name_limit(
    d: *mut ShimmerLogAndStreamDock,
    field: u32,
) -> i32 {
    with(d, -1, |d| {
        let hardware = d.known_hardware();
        NameField::from_index(field).map_or(-1, |f| names::name_limit(f, hardware) as i32)
    })
}

/// Why `text` cannot be the name `field` on this device, as `name_problem`; null if it can, or
/// for a null string or another field. Valid until the next of these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_name_problem(
    d: *mut ShimmerLogAndStreamDock,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(d, ptr::null(), |d| {
        match names::name_problem(f, text, d.known_hardware()) {
            Some(why) => {
                d.current_name_text = c_string(&why);
                d.current_name_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// The name `text` makes on this device, as `name_preview`, with the MAC the device answered
/// READ MAC with (XXXX before); null for a null string or another field. Valid until the next of
/// these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_dock_name_preview(
    d: *mut ShimmerLogAndStreamDock,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(d, ptr::null(), |d| {
        let hardware = d.known_hardware();
        let name = names::advertised_name(f, text, d.dock.mac_address(), hardware);
        d.current_name_text = c_string(&name);
        d.current_name_text.as_ptr()
    })
}

/// This hardware's stock name `field` (a Shimmer3's before the device is identified), as
/// `stock_name`; null for another field. Valid until the next of these name calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_dock_stock_name(
    d: *mut ShimmerLogAndStreamDock,
    field: u32,
) -> *const c_char {
    with(d, ptr::null(), |d| match NameField::from_index(field) {
        Some(f) => {
            let stock = names::stock_names(d.dock.model().hardware_version);
            d.current_name_text = c_string(stock.get(f));
            d.current_name_text.as_ptr()
        }
        None => ptr::null(),
    })
}
