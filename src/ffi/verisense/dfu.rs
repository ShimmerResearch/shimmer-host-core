//! A Verisense's firmware update.

use crate::ffi::*;

// --- A Verisense's firmware update (ABI 20) --------------------------------------------------------
//
// `verisense::dfu`: Nordic's Secure DFU against the Verisense bootloader, over USB or BLE
// (`SecureDfu`), and the buttonless entry into the bootloader over BLE (`ButtonlessEntry`), each a
// DFU handle fed what the link reports and drained of its steps, as the IF820 update is. Only an
// application-only package is sent: one with a SoftDevice or a bootloader in it finishes at its
// start. The attempts a host makes (`DfuAttempts`) are a handle of their own.

pub const SHIMMER_VERISENSE_DFU_STEP_NONE: i32 = 0;
/// Make this write, then report it with `verisense_dfu_written`: values `[id, channel]`, and the
/// bytes.
pub const SHIMMER_VERISENSE_DFU_STEP_WRITE: i32 = 1;
/// Bytes of an object written: values `[object, sent, total]`.
pub const SHIMMER_VERISENSE_DFU_STEP_PROGRESS: i32 = 2;
/// What a person watching is told: the text.
pub const SHIMMER_VERISENSE_DFU_STEP_STATUS: i32 = 3;
/// Protocol detail, not for the person watching: the text.
pub const SHIMMER_VERISENSE_DFU_STEP_LOG: i32 = 4;
/// The end: values `[complete, cancelled, transient, result or -1, extended error or -1, firmware
/// bytes executed]`, and the message.
pub const SHIMMER_VERISENSE_DFU_STEP_FINISHED: i32 = 5;

/// Where a WRITE goes, its second value.
pub const SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT: i32 = 1;
pub const SHIMMER_VERISENSE_DFU_CHANNEL_PACKET: i32 = 2;
pub const SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS: i32 = 3;

/// What a PROGRESS counts, its first value.
pub const SHIMMER_VERISENSE_DFU_OBJECT_INIT: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE: i32 = 1;

/// The link `verisense_dfu_new` runs over.
pub const SHIMMER_VERISENSE_DFU_SERIAL: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_BLE: i32 = 1;
/// The gap a BLE host leaves between an object's packet writes by default (`dfu::BLE_PACKET_GAP_MS`).
pub const SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS: i32 = dfu::BLE_PACKET_GAP_MS as i32;

/// What a run of attempts is at, for `verisense_dfu_attempts_new`.
pub const SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE: i32 = 0;
pub const SHIMMER_VERISENSE_DFU_STAGE_TRANSFER: i32 = 1;
/// The attempts a host makes by default, the first included (`dfu::CONNECT_ATTEMPTS`), and how long
/// between them (`dfu::RETRY_DELAY_MS`).
pub const SHIMMER_VERISENSE_DFU_ATTEMPTS: i32 = dfu::CONNECT_ATTEMPTS as i32;
pub const SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS: i32 = dfu::RETRY_DELAY_MS as i32;

/// The machine a DFU handle runs.
enum DfuMachine {
    Secure(SecureDfu),
    Buttonless(ButtonlessEntry),
}

/// One DFU attempt, or one buttonless entry, and the steps it has produced but the host has not
/// yet drained.
pub struct ShimmerVerisenseDfu {
    machine: DfuMachine,
    steps: VecDeque<DfuStep>,
    current_text: Option<CString>,
    current_values: Vec<f64>,
    current_bytes: Vec<u8>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseDfu {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

fn dfu_handle(machine: DfuMachine) -> *mut ShimmerVerisenseDfu {
    Box::into_raw(Box::new(ShimmerVerisenseDfu {
        machine,
        steps: VecDeque::new(),
        current_text: None,
        current_values: Vec::new(),
        current_bytes: Vec::new(),
        poisoned: false,
    }))
}

/// One attempt at sending a package's init packet (`init_len` bytes) and image (`image_len`) to a
/// Verisense bootloader, over `transport` (`SHIMMER_VERISENSE_DFU_SERIAL`, the v3 bootloader's USB
/// port; or `_BLE`, `write_size` bytes a packet write, the ATT MTU less 3, `packet_gap_ms` apart).
/// `ping_id` is the PING's id over USB, a byte. `object_attempts` is how often an object is sent
/// before its CRC's failing ends the attempt, and `request_timeout_ms` how long a request may go
/// unanswered; 0 for each takes the library's (3, and 15000 ms). Null for another transport, a
/// `ping_id` past 255, or a null pointer with a length.
///
/// # Safety
/// `init` must point at `init_len` readable bytes and `image` at `image_len` (each may be null if
/// its length is 0).
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_new(
    transport: i32,
    write_size: u32,
    packet_gap_ms: u32,
    init: *const u8,
    init_len: u32,
    image: *const u8,
    image_len: u32,
    ping_id: u32,
    object_attempts: u32,
    request_timeout_ms: u32,
) -> *mut ShimmerVerisenseDfu {
    let transport = match transport {
        SHIMMER_VERISENSE_DFU_SERIAL => Transport::Serial,
        SHIMMER_VERISENSE_DFU_BLE => Transport::Ble {
            write_size: write_size as usize,
            packet_gap_ms: u64::from(packet_gap_ms),
        },
        _ => return ptr::null_mut(),
    };
    let (Some(init), Some(image), Ok(ping_id)) = (
        bytes(init, init_len),
        bytes(image, image_len),
        u8::try_from(ping_id),
    ) else {
        return ptr::null_mut();
    };
    let mut dfu = SecureDfu::new(transport, init, image, ping_id);
    if object_attempts > 0 {
        dfu = dfu.with_object_attempts(object_attempts);
    }
    if request_timeout_ms > 0 {
        dfu = dfu.with_request_timeout(u64::from(request_timeout_ms));
    }
    dfu_handle(DfuMachine::Secure(dfu))
}

/// The buttonless entry into the bootloader over BLE, in a DFU handle: started once the buttonless
/// characteristic is found and its indications are on, fed its indications (`verisense_dfu_received`)
/// and its writes' reports; cancel does nothing.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_new_buttonless() -> *mut ShimmerVerisenseDfu {
    dfu_handle(DfuMachine::Buttonless(ButtonlessEntry::new()))
}

/// # Safety
/// `d` must come from `shimmer_host_core_verisense_dfu_new` or `_new_buttonless` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_free(d: *mut ShimmerVerisenseDfu) {
    if !d.is_null() {
        drop(Box::from_raw(d));
    }
}

/// For the DFU's input calls: queues the steps.
fn dfu_input(
    d: *mut ShimmerVerisenseDfu,
    secure: impl FnOnce(&mut SecureDfu) -> Vec<DfuStep>,
    buttonless: impl FnOnce(&mut ButtonlessEntry) -> Vec<DfuStep>,
) -> i32 {
    if d.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(d, SHIMMER_ERROR_INTERNAL, |d| {
        let steps = match &mut d.machine {
            DfuMachine::Secure(dfu) => secure(dfu),
            DfuMachine::Buttonless(entry) => buttonless(entry),
        };
        d.steps.extend(steps);
        SHIMMER_OK
    })
}

/// The link is open (the port, or the control point or buttonless characteristic with its
/// notifications on): the attempt starts. A package that is not application-only finishes here.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_start(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(d, |x| x.start(monotonic_ms), |x| x.start(monotonic_ms))
}

/// Bytes from the link: over USB, the port's bytes in any pieces; over BLE, one notification or
/// indication.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_received(
    d: *mut ShimmerVerisenseDfu,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(data) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    dfu_input(
        d,
        |x| x.received(data, monotonic_ms),
        |x| x.received(data, monotonic_ms),
    )
}

/// The WRITE `id` was made (`ok` 1), or failed (0).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_written(
    d: *mut ShimmerVerisenseDfu,
    id: u32,
    ok: u32,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(
        d,
        |x| x.written(id, ok != 0, monotonic_ms),
        |x| x.written(id, ok != 0, monotonic_ms),
    )
}

/// The link went, not at the update's asking.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_link_lost(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(
        d,
        |x| x.link_lost(monotonic_ms),
        |x| x.link_lost(monotonic_ms),
    )
}

/// Stops the attempt; the bootloader keeps what it has executed. Nothing for a buttonless entry.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_cancel(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(d, |x| x.cancel(monotonic_ms), |_| Vec::new())
}

/// The time has come (`verisense_dfu_next_deadline`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_tick(
    d: *mut ShimmerVerisenseDfu,
    monotonic_ms: u64,
) -> i32 {
    dfu_input(d, |x| x.tick(monotonic_ms), |x| x.tick(monotonic_ms))
}

/// When to tick, on the monotonic clock; -1 for no deadline.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_next_deadline(
    d: *mut ShimmerVerisenseDfu,
) -> i64 {
    with(d, -1, |d| {
        let deadline = match &d.machine {
            DfuMachine::Secure(dfu) => dfu.next_deadline(),
            DfuMachine::Buttonless(entry) => entry.next_deadline(),
        };
        deadline.map_or(-1, |t| t as i64)
    })
}

/// The most bytes in one write of an object's data: over BLE the transport's; over USB, once the
/// bootloader has given its MTU, what a WRITE frame of it holds. 0 before, and for a buttonless
/// entry.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_write_size(
    d: *mut ShimmerVerisenseDfu,
) -> u32 {
    with(d, 0, |d| match &d.machine {
        DfuMachine::Secure(dfu) => dfu.write_size() as u32,
        DfuMachine::Buttonless(_) => 0,
    })
}

/// Makes the next step current and returns its kind (`SHIMMER_VERISENSE_DFU_STEP_*`); NONE if there
/// is none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_next_step(d: *mut ShimmerVerisenseDfu) -> i32 {
    with(d, SHIMMER_VERISENSE_DFU_STEP_NONE, |d| {
        d.current_text = None;
        d.current_values.clear();
        d.current_bytes.clear();
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        match d.steps.pop_front() {
            None => SHIMMER_VERISENSE_DFU_STEP_NONE,
            Some(DfuStep::Write { id, channel, bytes }) => {
                let channel = match channel {
                    DfuChannel::Serial => SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL,
                    DfuChannel::ControlPoint => SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT,
                    DfuChannel::Packet => SHIMMER_VERISENSE_DFU_CHANNEL_PACKET,
                    DfuChannel::Buttonless => SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS,
                };
                d.current_values = vec![f64::from(id), f64::from(channel)];
                d.current_bytes = bytes;
                SHIMMER_VERISENSE_DFU_STEP_WRITE
            }
            Some(DfuStep::Progress {
                object,
                sent,
                total,
            }) => {
                let object = match object {
                    DfuObject::Init => SHIMMER_VERISENSE_DFU_OBJECT_INIT,
                    DfuObject::Firmware => SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE,
                };
                d.current_values = vec![f64::from(object), sent as f64, total as f64];
                SHIMMER_VERISENSE_DFU_STEP_PROGRESS
            }
            Some(DfuStep::Status(text)) => {
                d.current_text = Some(c_string(&text));
                SHIMMER_VERISENSE_DFU_STEP_STATUS
            }
            Some(DfuStep::Log(text)) => {
                d.current_text = Some(c_string(&text));
                SHIMMER_VERISENSE_DFU_STEP_LOG
            }
            Some(DfuStep::Finished(o)) => {
                d.current_values = vec![
                    flag(o.complete),
                    flag(o.cancelled),
                    flag(o.transient),
                    o.result.map_or(-1.0, f64::from),
                    o.extended_error.map_or(-1.0, f64::from),
                    o.firmware_bytes as f64,
                ];
                d.current_text = Some(c_string(&o.message));
                SHIMMER_VERISENSE_DFU_STEP_FINISHED
            }
        }
    })
}

/// The current step's values, `count` of them (see each kind); null for none.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_step_values(
    d: *mut ShimmerVerisenseDfu,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(d, ptr::null(), |d| doubles(&d.current_values, count))
}

/// The current WRITE's bytes, `len` of them; null for other steps.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_step_bytes(
    d: *mut ShimmerVerisenseDfu,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(d, ptr::null(), |d| {
        if d.current_bytes.is_empty() {
            return ptr::null();
        }
        *len = d.current_bytes.len() as u32;
        d.current_bytes.as_ptr()
    })
}

/// The current STATUS's or LOG's text, or FINISHED's message, UTF-8; null for other steps.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_step_text(
    d: *mut ShimmerVerisenseDfu,
) -> *const c_char {
    with(d, ptr::null(), |d| {
        d.current_text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// A run of attempts (`DfuAttempts`), and the status of the last retry it gave.
pub struct ShimmerVerisenseDfuAttempts {
    attempts: DfuAttempts,
    status: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerVerisenseDfuAttempts {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// `total` attempts at a stage (`SHIMMER_VERISENSE_DFU_STAGE_*`), the first included, at least 1
/// (`SHIMMER_VERISENSE_DFU_ATTEMPTS`, 3, is the hosts' default); null for another stage.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_new(
    stage: i32,
    total: u32,
) -> *mut ShimmerVerisenseDfuAttempts {
    let stage = match stage {
        SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE => Stage::EnterDfuMode,
        SHIMMER_VERISENSE_DFU_STAGE_TRANSFER => Stage::Transfer,
        _ => return ptr::null_mut(),
    };
    Box::into_raw(Box::new(ShimmerVerisenseDfuAttempts {
        attempts: DfuAttempts::new(stage, total),
        status: None,
        poisoned: false,
    }))
}

/// # Safety
/// `a` must come from `shimmer_host_core_verisense_dfu_attempts_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_verisense_dfu_attempts_free(
    a: *mut ShimmerVerisenseDfuAttempts,
) {
    if !a.is_null() {
        drop(Box::from_raw(a));
    }
}

/// The attempts in all, the first included; 0 for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_total(
    a: *mut ShimmerVerisenseDfuAttempts,
) -> u32 {
    with(a, 0, |a| a.attempts.total())
}

/// The attempt being made: 1 at first.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_attempt(
    a: *mut ShimmerVerisenseDfuAttempts,
) -> u32 {
    with(a, 0, |a| a.attempts.attempt())
}

/// The attempt just made ended so (FINISHED's first three values): the attempt to make next, after
/// `SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS` and saying `verisense_dfu_attempts_status`; 0 for none (it
/// was complete, cancelled, not worth another, or the last).
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_failed(
    a: *mut ShimmerVerisenseDfuAttempts,
    complete: u32,
    cancelled: u32,
    transient: u32,
) -> u32 {
    with(a, 0, |a| {
        let outcome = Outcome {
            complete: complete != 0,
            cancelled: cancelled != 0,
            transient: transient != 0,
            message: String::new(),
            result: None,
            extended_error: None,
            firmware_bytes: 0,
        };
        let retry = a.attempts.failed(&outcome);
        a.status = retry.as_ref().map(|r| c_string(&r.status));
        retry.map_or(0, |r| r.attempt)
    })
}

/// What a person watching is told of the retry `verisense_dfu_attempts_failed` last gave
/// ("Reconnecting to bootloader (attempt 2 of 3)..."); null after it gave none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_dfu_attempts_status(
    a: *mut ShimmerVerisenseDfuAttempts,
) -> *const c_char {
    with(a, ptr::null(), |a| {
        a.status.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}

/// 1 if this reply to WRITE_DFU_MODE over USB (its header, as `verisense_received_header` gives
/// it) means the unit cannot take its update there: a NACK of DFU_MODE, as a unit on bootloader v2
/// sends; its update goes over BLE. 0 for any other reply; SHIMMER_ERROR_ARGUMENT for a header past
/// 255.
#[no_mangle]
pub extern "C" fn shimmer_host_core_verisense_usb_dfu_refused(header: i32) -> i32 {
    let Ok(header) = u8::try_from(header) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let reply = message::Message {
        header,
        payload: Vec::new(),
    };
    i32::from(dfu::usb_dfu_refused(&reply))
}
