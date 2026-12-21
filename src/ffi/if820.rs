//! The C ABI of a Shimmer3R's Bluetooth module update over BLE.

use crate::ffi::*;

// --- The Bluetooth module's update (ABI 16) ---------------------------------------------------------

/// `if820_unsupported_reason`'s codes (ABI 47): `if820::Unsupported`, and 0 for a module that may
/// be updated.
pub const SHIMMER_IF820_REASON_NONE: i32 = 0;
pub const SHIMMER_IF820_REASON_UNKNOWN: i32 = 1;
pub const SHIMMER_IF820_REASON_NOT_SHIMMER3R: i32 = 2;
pub const SHIMMER_IF820_REASON_NOT_LOGANDSTREAM: i32 = 3;
pub const SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD: i32 = 4;
/// ABI 48: an image of a test build, and a Shimmer3R on LogAndStream before v1.01.027, which
/// would not name the build its module runs (`if820_unsupported_reason_for`).
pub const SHIMMER_IF820_REASON_BUILD_NOT_REPORTED: i32 = 5;

pub const SHIMMER_IF820_STEP_NONE: i32 = 0;
/// Find the update service, its two characteristics, and subscribe: values `[attempt]`.
pub const SHIMMER_IF820_STEP_OPEN: i32 = 1;
/// Connect to the same device again, then as OPEN: values `[attempt]`.
pub const SHIMMER_IF820_STEP_RECONNECT: i32 = 2;
/// Drop the link.
pub const SHIMMER_IF820_STEP_DROP: i32 = 3;
/// Write with response: values `[id, 1 to the data characteristic or 0 to the control point]`, and
/// the bytes.
pub const SHIMMER_IF820_STEP_WRITE: i32 = 4;
/// Bytes the module has taken: values `[sent, total]`.
pub const SHIMMER_IF820_STEP_PROGRESS: i32 = 5;
/// What the update is doing: its text.
pub const SHIMMER_IF820_STEP_STATUS: i32 = 6;
/// The end: values `[complete, cancelled, transient, status or -1, bytes, crc32, chunk, service
/// (-1 none, 0 plain, 1 secure), duration ms]`, and the message.
pub const SHIMMER_IF820_STEP_FINISHED: i32 = 7;

/// One update of a Shimmer3R's Bluetooth module, and the steps it has produced but the host has
/// not yet drained.
pub struct ShimmerIf820Update {
    /// The update, or why there is none (an empty image).
    update: Result<If820Update, UpdateResult>,
    started: bool,
    steps: VecDeque<UpdateStep>,
    current_text: CString,
    current_values: Vec<f64>,
    current_bytes: Vec<u8>,
    poisoned: bool,
}

impl Handle for ShimmerIf820Update {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// An update with the image's `len` bytes, starting at `first_chunk` bytes a write (0: 512; 20 at
/// the least); null for a null image with a length. An empty image makes an update whose start
/// ends it, saying so.
///
/// # Safety
/// `image` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_new(
    image: *const u8,
    len: u32,
    first_chunk: u32,
) -> *mut ShimmerIf820Update {
    let Some(image) = bytes(image, len) else {
        return ptr::null_mut();
    };
    let chunk = (first_chunk > 0).then_some(first_chunk as usize);
    let update = If820Update::new(image, chunk).map_err(|why| UpdateResult {
        complete: false,
        cancelled: false,
        transient: false,
        status: None,
        message: why,
        bytes: image.len(),
        crc32: crate::if820::crc32(image),
        chunk: 0,
        service: None,
        duration_ms: 0,
    });
    Box::into_raw(Box::new(ShimmerIf820Update {
        update,
        started: false,
        steps: VecDeque::new(),
        current_text: CString::default(),
        current_values: Vec::new(),
        current_bytes: Vec::new(),
        poisoned: false,
    }))
}

/// # Safety
/// `u` must come from `shimmer_host_core_if820_update_new` and not be used afterwards. Null is
/// ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_free(u: *mut ShimmerIf820Update) {
    if !u.is_null() {
        drop(Box::from_raw(u));
    }
}

/// For the update's input calls: queues the steps.
fn update_input(
    u: *mut ShimmerIf820Update,
    f: impl FnOnce(&mut If820Update) -> Vec<UpdateStep>,
) -> i32 {
    if u.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(u, SHIMMER_ERROR_INTERNAL, |u| {
        if let Ok(update) = u.update.as_mut() {
            let steps = f(update);
            u.steps.extend(steps);
        }
        SHIMMER_OK
    })
}

/// Opens the service. An update of an empty image ends here.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_start(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    if u.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(u, SHIMMER_ERROR_INTERNAL, |u| {
        let first = !std::mem::replace(&mut u.started, true);
        match u.update.as_mut() {
            Ok(update) => {
                let steps = update.start(monotonic_ms);
                u.steps.extend(steps);
            }
            Err(result) if first => {
                let result = result.clone();
                u.steps.push_back(UpdateStep::Finished(result));
            }
            Err(_) => {}
        }
        SHIMMER_OK
    })
}

/// The channel is open for this attempt: on the plain service, or (`secure` 1) the secure one.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_opened(
    u: *mut ShimmerIf820Update,
    attempt: u32,
    secure: u32,
    monotonic_ms: u64,
) -> i32 {
    let service = if secure != 0 { Service::Secure } else { Service::Plain };
    update_input(u, |up| up.opened(attempt, service, monotonic_ms))
}

/// This attempt could not open the channel, saying why: `transient` 1 for the link's or the
/// stack's trouble, 0 for a device with no update service.
///
/// # Safety
/// `why` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_open_failed(
    u: *mut ShimmerIf820Update,
    attempt: u32,
    why: *const c_char,
    transient: u32,
    monotonic_ms: u64,
) -> i32 {
    let why = host_str(why).unwrap_or("");
    update_input(u, |up| up.open_failed(attempt, why, transient != 0, monotonic_ms))
}

/// The write `id` ended: taken (`ok` 1) or failed.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_written(
    u: *mut ShimmerIf820Update,
    id: u32,
    ok: u32,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.written(id, ok != 0, monotonic_ms))
}

/// A status the control point notified (its one byte).
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_status(
    u: *mut ShimmerIf820Update,
    status: u32,
    monotonic_ms: u64,
) -> i32 {
    if status > 0xFF {
        return SHIMMER_ERROR_ARGUMENT;
    }
    update_input(u, |up| up.status(status as u8, monotonic_ms))
}

/// The link went, not at the update's asking.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_link_lost(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.link_lost(monotonic_ms))
}

/// Stops it before VERIFY; after VERIFY it runs to its end.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_cancel(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.cancel(monotonic_ms))
}

/// The time has come (`shimmer_host_core_if820_update_next_deadline`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_tick(
    u: *mut ShimmerIf820Update,
    monotonic_ms: u64,
) -> i32 {
    update_input(u, |up| up.due(monotonic_ms))
}

/// When to tick, on the monotonic clock; -1 for no deadline.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_next_deadline(u: *mut ShimmerIf820Update) -> i64 {
    with(u, -1, |u| {
        u.update
            .as_ref()
            .ok()
            .and_then(If820Update::deadline)
            .map_or(-1, |d| d as i64)
    })
}

/// Makes the next step current and returns its kind (`SHIMMER_IF820_STEP_*`); NONE if there is
/// none.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_next_step(u: *mut ShimmerIf820Update) -> i32 {
    with(u, SHIMMER_IF820_STEP_NONE, |u| {
        u.current_text = CString::default();
        u.current_values.clear();
        u.current_bytes.clear();
        let Some(step) = u.steps.pop_front() else {
            return SHIMMER_IF820_STEP_NONE;
        };
        match step {
            UpdateStep::Open { attempt } => {
                u.current_values = vec![f64::from(attempt)];
                SHIMMER_IF820_STEP_OPEN
            }
            UpdateStep::Reconnect { attempt } => {
                u.current_values = vec![f64::from(attempt)];
                SHIMMER_IF820_STEP_RECONNECT
            }
            UpdateStep::Drop => SHIMMER_IF820_STEP_DROP,
            UpdateStep::Write { id, to, bytes } => {
                let data = to == crate::if820::Characteristic::Data;
                u.current_values = vec![f64::from(id), if data { 1.0 } else { 0.0 }];
                u.current_bytes = bytes;
                SHIMMER_IF820_STEP_WRITE
            }
            UpdateStep::Progress { sent, total } => {
                u.current_values = vec![sent as f64, total as f64];
                SHIMMER_IF820_STEP_PROGRESS
            }
            UpdateStep::Status(text) => {
                u.current_text = c_string(&text);
                SHIMMER_IF820_STEP_STATUS
            }
            UpdateStep::Finished(r) => {
                let flag = |b: bool| if b { 1.0 } else { 0.0 };
                u.current_values = vec![
                    flag(r.complete),
                    flag(r.cancelled),
                    flag(r.transient),
                    r.status.map_or(-1.0, f64::from),
                    r.bytes as f64,
                    f64::from(r.crc32),
                    r.chunk as f64,
                    match r.service {
                        None => -1.0,
                        Some(Service::Plain) => 0.0,
                        Some(Service::Secure) => 1.0,
                    },
                    r.duration_ms as f64,
                ];
                u.current_text = c_string(&r.message);
                SHIMMER_IF820_STEP_FINISHED
            }
        }
    })
}

/// The current step's values, `count` of them (see each step's kind); null for none.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_step_values(
    u: *mut ShimmerIf820Update,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(u, ptr::null(), |u| {
        if u.current_values.is_empty() {
            return ptr::null();
        }
        *count = u.current_values.len() as u32;
        u.current_values.as_ptr()
    })
}

/// The current WRITE's bytes, `len` of them; null for other steps.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_step_bytes(
    u: *mut ShimmerIf820Update,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(u, ptr::null(), |u| {
        if u.current_bytes.is_empty() {
            return ptr::null();
        }
        *len = u.current_bytes.len() as u32;
        u.current_bytes.as_ptr()
    })
}

/// The current STATUS's text or FINISHED's message, UTF-8; null for other steps.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_update_step_text(
    u: *mut ShimmerIf820Update,
) -> *const c_char {
    with(u, ptr::null(), |u| {
        if u.current_text.as_bytes().is_empty() {
            ptr::null()
        } else {
            u.current_text.as_ptr()
        }
    })
}

/// Why this device's Bluetooth module may not be updated; null if it may (a Shimmer3R on
/// LogAndStream v1.01.022 or later). Before the handshake, the device is not known. Valid until the
/// next of these update calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_unsupported(
    p: *mut ShimmerLogAndStream,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        let model = p.protocol.model();
        let known = known_hardware(&p.protocol).is_some();
        let why = crate::if820::unsupported(
            known.then_some(model.hardware_version),
            known.then_some(model.firmware_identifier),
            known.then_some(model.firmware_version),
        );
        match why {
            Some(why) => {
                p.current_if820_text = c_string(&why);
                p.current_if820_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// ABI 47. Why this device's Bluetooth module may not be updated, as a code a host acts on
/// (`SHIMMER_IF820_REASON_*`): 0 if it may; 1 where the device's hardware and firmware versions
/// are not known (before the handshake); 2 for a device that is not a Shimmer3R; 3 for a Shimmer3R
/// on firmware other than LogAndStream; 4 for one on LogAndStream before v1.01.022.
/// `if820_unsupported` is the same reason in words. `SHIMMER_ERROR_ARGUMENT` for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_unsupported_reason(p: *mut ShimmerLogAndStream) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let model = p.protocol.model();
        let known = known_hardware(&p.protocol).is_some();
        crate::if820::unsupported_reason(
            known.then_some(model.hardware_version),
            known.then_some(model.firmware_identifier),
            known.then_some(model.firmware_version),
        )
        .map_or(0, |why| why as i32)
    })
}

/// ABI 47. The CRC-32 (IEEE, reflected, polynomial 0xEDB88320) of `len` bytes at `data`: the one
/// the module update's VERIFY carries, which a host checks a downloaded image against before it
/// sends it. 0 for a null pointer, as for no bytes.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_crc32(data: *const u8, len: u32) -> u32 {
    match bytes(data, len) {
        Some(data) => catch_unwind(|| crate::if820::crc32(data)).unwrap_or(0),
        None => 0,
    }
}

/// An IF820's version from its banner (`read_bluetooth_module_version`'s text): "1.4.18.18"; null
/// for another module, or a null string. Valid until the next of these update calls.
///
/// # Safety
/// `banner` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_module_version(
    p: *mut ShimmerLogAndStream,
    banner: *const c_char,
) -> *const c_char {
    let Some(banner) = host_str(banner) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        match crate::if820::module_version(banner) {
            Some(v) => {
                p.current_if820_text = c_string(&v);
                p.current_if820_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// 1 if an image of version `latest` is an update for the module whose banner this is (an IF820 on
/// an older version), 0 if not; `SHIMMER_ERROR_ARGUMENT` for a null string.
///
/// # Safety
/// `banner` and `latest` must be null or NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_available(
    banner: *const c_char,
    latest: *const c_char,
) -> i32 {
    match (host_str(banner), host_str(latest)) {
        (Some(b), Some(l)) => i32::from(crate::if820::update_available(b, l)),
        _ => SHIMMER_ERROR_ARGUMENT,
    }
}

/// ABI 48. Why this device's module may not take an image, as if820_unsupported_reason, for an
/// image that is a test build when `test_build` is 1: one needs LogAndStream v1.01.027 or later
/// (SHIMMER_IF820_REASON_BUILD_NOT_REPORTED), any other v1.01.022 or later.
/// `SHIMMER_ERROR_ARGUMENT` for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_unsupported_reason_for(
    p: *mut ShimmerLogAndStream,
    test_build: i32,
) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let model = p.protocol.model();
        let known = known_hardware(&p.protocol).is_some();
        crate::if820::unsupported_reason_for(
            known.then_some(model.hardware_version),
            known.then_some(model.firmware_identifier),
            known.then_some(model.firmware_version),
            test_build != 0,
        )
        .map_or(0, |why| why as i32)
    })
}

/// ABI 48. if820_unsupported_reason_for in words; null if the module may take the image. Valid
/// until the next of these update calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_if820_unsupported_for(
    p: *mut ShimmerLogAndStream,
    test_build: i32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        let model = p.protocol.model();
        let known = known_hardware(&p.protocol).is_some();
        let why = crate::if820::unsupported_for(
            known.then_some(model.hardware_version),
            known.then_some(model.firmware_identifier),
            known.then_some(model.firmware_version),
            test_build != 0,
        );
        match why {
            Some(why) => {
                p.current_if820_text = c_string(&why);
                p.current_if820_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// ABI 48. The Infineon test build an IF820 runs, from its banner (read_bluetooth_module_version's
/// text, `…, build=test_249`): "test_249". Null for a public release, for another module and for
/// a null string. Valid until the next of these update calls.
///
/// # Safety
/// `banner` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_module_build(
    p: *mut ShimmerLogAndStream,
    banner: *const c_char,
) -> *const c_char {
    let Some(banner) = host_str(banner) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| match crate::if820::module_build(banner) {
        Some(build) => {
            p.current_if820_text = c_string(&build);
            p.current_if820_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// ABI 48. 1 if an image is an update for the module whose banner this is, 0 if not
/// (`if820::update_offered`). The image is EZ-Serial `version`; `build` is its test build's name,
/// null for a public release; `replaces` lists the builds of the image's own version it replaces,
/// separated by commas, "release" for the public one, null or empty for none. An older version is
/// always offered it, a newer one never. `SHIMMER_ERROR_ARGUMENT` for a null banner or version.
///
/// # Safety
/// Each string must be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_offered(
    banner: *const c_char,
    version: *const c_char,
    build: *const c_char,
    replaces: *const c_char,
) -> i32 {
    let (Some(banner), Some(version)) = (host_str(banner), host_str(version)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let build = host_str(build).filter(|b| !b.is_empty());
    let replaces: Vec<&str> = host_str(replaces)
        .map(|r| r.split(',').map(str::trim).filter(|r| !r.is_empty()).collect())
        .unwrap_or_default();
    catch_unwind(|| i32::from(crate::if820::update_offered(banner, version, build, &replaces)))
        .unwrap_or(SHIMMER_ERROR_INTERNAL)
}

/// ABI 48. 1 if the module whose banner this is now runs an image of `version` and `build` (null
/// for a public release), 0 if not (`if820::update_installed`): what a host waits for once an
/// update has run. A newer version counts; the same version only with the same build.
/// `SHIMMER_ERROR_ARGUMENT` for a null banner or version.
///
/// # Safety
/// Each string must be null or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_if820_update_installed(
    banner: *const c_char,
    version: *const c_char,
    build: *const c_char,
) -> i32 {
    let (Some(banner), Some(version)) = (host_str(banner), host_str(version)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let build = host_str(build).filter(|b| !b.is_empty());
    catch_unwind(|| i32::from(crate::if820::update_installed(banner, version, build)))
        .unwrap_or(SHIMMER_ERROR_INTERNAL)
}
