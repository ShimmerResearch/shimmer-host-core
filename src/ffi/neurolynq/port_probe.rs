//! What is at the other end of a serial port, in the C ABI (ABI 42): `neurolynq::probe::PortProbe`
//! behind a handle of its own, fed and drained as a protocol is (`neurolynq_port_probe_*`), and
//! what a port's USB IDs say about it (`neurolynq_usb_port_kind`).

use std::collections::VecDeque;
use std::ffi::{c_char, CString};
use std::ptr;

use crate::ffi::{
    bytes, c_string, with, Handle, SHIMMER_DEVICE_FIRMWARE_IDENTIFIER,
    SHIMMER_DEVICE_FIRMWARE_INTERNAL, SHIMMER_DEVICE_FIRMWARE_MAJOR, SHIMMER_DEVICE_FIRMWARE_MINOR,
    SHIMMER_DEVICE_HARDWARE_VERSION, SHIMMER_ERROR_ARGUMENT, SHIMMER_ERROR_INTERNAL, SHIMMER_OK,
};
use crate::neurolynq::probe::{
    hex_text, PortProbe, ProbeOptions, ProbeRole, UsbHint, UsbPortKind, PROBE_TIMEOUT_MS,
};

pub const SHIMMER_NEUROLYNQ_USB_PORT_UNKNOWN: i32 = UsbPortKind::Unknown as i32;
pub const SHIMMER_NEUROLYNQ_USB_PORT_SHIMMER_BRIDGE: i32 = UsbPortKind::ShimmerBridge as i32;
pub const SHIMMER_NEUROLYNQ_USB_PORT_VERISENSE_DFU: i32 = UsbPortKind::VerisenseDfu as i32;
pub const SHIMMER_NEUROLYNQ_USB_PORT_NORDIC: i32 = UsbPortKind::Nordic as i32;

pub const SHIMMER_NEUROLYNQ_PROBE_SPAN: i32 = ProbeRole::Span as i32;
pub const SHIMMER_NEUROLYNQ_PROBE_GQ: i32 = ProbeRole::Gq as i32;
pub const SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NEUROLYNQ: i32 = ProbeRole::VerisenseNeuroLynq as i32;
pub const SHIMMER_NEUROLYNQ_PROBE_UNKNOWN: i32 = ProbeRole::Unknown as i32;
pub const SHIMMER_NEUROLYNQ_PROBE_VERISENSE_NATIVE: i32 = ProbeRole::VerisenseNative as i32;
pub const SHIMMER_NEUROLYNQ_PROBE_VERISENSE_DFU: i32 = ProbeRole::VerisenseDfu as i32;
pub const SHIMMER_NEUROLYNQ_PROBE_SILENT: i32 = ProbeRole::Silent as i32;

/// Each step's wait, by default: `neurolynq_port_probe_new`'s timeout_ms of 0.
pub const SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS: u32 = PROBE_TIMEOUT_MS as u32;

/// `neurolynq_port_probe_step_text`'s items.
pub const SHIMMER_NEUROLYNQ_PROBE_STEP_SENT: i32 = 0;
pub const SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED: i32 = 1;
pub const SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE: i32 = 2;

/// A port's USB IDs as the host has them; 0, or a value over 0xFFFF, for one it has not.
fn hint(vendor: u32, product: u32) -> UsbHint {
    let id = |v: u32| u16::try_from(v).ok().filter(|&v| v != 0);
    UsbHint {
        vendor: id(vendor),
        product: id(product),
    }
}

/// What a port's USB IDs say about it: a SHIMMER_NEUROLYNQ_USB_PORT_. 0 for an ID the host does not
///   have.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_usb_port_kind(vendor: u32, product: u32) -> i32 {
    hint(vendor, product).kind() as i32
}

/// A probe of one port.
pub struct ShimmerNeuroLynqPortProbe {
    probe: PortProbe,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    text: Option<CString>,
    poisoned: bool,
}

impl Handle for ShimmerNeuroLynqPortProbe {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// For the probe's input calls: queues the writes, and reports what happened.
fn probe_input(
    p: *mut ShimmerNeuroLynqPortProbe,
    f: impl FnOnce(&mut PortProbe) -> Vec<Vec<u8>>,
) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let writes = f(&mut p.probe);
        p.writes.extend(writes);
        SHIMMER_OK
    })
}

/// A probe of a port with these USB IDs (0 for one the host does not have), waiting `timeout_ms`
/// for each answer (0: SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS), and SHIMMER_NEUROLYNQ_PROBE_TIMEOUT_MS
/// at least for READ STATUS. native_first 1 sends READ STATUS before `$`, 0 does not, -1 (or
/// another) leaves it to
/// the IDs: first unless the port is an FTDI bridge. On Nordic's vendor ID it goes first whatever
/// native_first says, and with the product ID 0 `$` is never sent.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_new(
    usb_vendor: u32,
    usb_product: u32,
    timeout_ms: u32,
    native_first: i32,
) -> *mut ShimmerNeuroLynqPortProbe {
    let options = ProbeOptions {
        usb: hint(usb_vendor, usb_product),
        timeout_ms: if timeout_ms == 0 {
            PROBE_TIMEOUT_MS
        } else {
            u64::from(timeout_ms)
        },
        native_first: match native_first {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        },
    };
    Box::into_raw(Box::new(ShimmerNeuroLynqPortProbe {
        probe: PortProbe::new(options),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        text: None,
        poisoned: false,
    }))
}

/// # Safety `p` must come from `shimmer_host_core_neurolynq_port_probe_new` and not be used
/// afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_port_probe_free(
    p: *mut ShimmerNeuroLynqPortProbe,
) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

/// Call once the port is open: the first frame to write, or none for a bootloader, whose role is
/// then known at once.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_start(
    p: *mut ShimmerNeuroLynqPortProbe,
    monotonic_ms: u64,
) -> i32 {
    probe_input(p, |p| p.start(monotonic_ms))
}

/// Bytes read from the port, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_port_probe_receive(
    p: *mut ShimmerNeuroLynqPortProbe,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    probe_input(p, |p| p.receive(bytes, monotonic_ms))
}

/// Call at `neurolynq_port_probe_next_deadline`: a step's answer has not come.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_tick(
    p: *mut ShimmerNeuroLynqPortProbe,
    monotonic_ms: u64,
) -> i32 {
    probe_input(p, |p| p.tick(monotonic_ms))
}

/// When to call `neurolynq_port_probe_tick`, monotonic ms; -1 before start and once there is a
/// role.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_next_deadline(
    p: *mut ShimmerNeuroLynqPortProbe,
) -> i64 {
    with(p, -1, |p| {
        p.probe
            .next_deadline()
            .map_or(-1, |d| i64::try_from(d).unwrap_or(i64::MAX))
    })
}

/// The next frame to write to the port, or null; valid until the next call on the handle.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_neurolynq_port_probe_next_write(
    p: *mut ShimmerNeuroLynqPortProbe,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(p, ptr::null(), |p| match p.writes.pop_front() {
        Some(w) => {
            p.current_write = w;
            *len = p.current_write.len() as u32;
            p.current_write.as_ptr()
        }
        None => ptr::null(),
    })
}

/// What the port is, a SHIMMER_NEUROLYNQ_PROBE_; -1 until the probe has decided.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_role(
    p: *mut ShimmerNeuroLynqPortProbe,
) -> i32 {
    with(p, -1, |p| p.probe.role().map_or(-1, |r| r as i32))
}

/// A SHIMMER_DEVICE_ item, HARDWARE_VERSION to FIRMWARE_INTERNAL, of the READ VER reply, whatever
/// it named; -1 when none was read, or for another item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_version(
    p: *mut ShimmerNeuroLynqPortProbe,
    item: i32,
) -> i32 {
    with(p, -1, |p| {
        let Some(v) = p.probe.version() else {
            return -1;
        };
        match item {
            SHIMMER_DEVICE_HARDWARE_VERSION => i32::from(v.hardware),
            SHIMMER_DEVICE_FIRMWARE_IDENTIFIER => i32::from(v.firmware_id),
            SHIMMER_DEVICE_FIRMWARE_MAJOR => i32::from(v.major),
            SHIMMER_DEVICE_FIRMWARE_MINOR => i32::from(v.minor),
            SHIMMER_DEVICE_FIRMWARE_INTERNAL => i32::from(v.internal),
            _ => -1,
        }
    })
}

/// How many steps the probe has taken.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_step_count(
    p: *mut ShimmerNeuroLynqPortProbe,
) -> u32 {
    with(p, 0, |p| p.probe.steps().len() as u32)
}

/// A SHIMMER_NEUROLYNQ_PROBE_STEP_ item of a step, from 0: SENT and RECEIVED as hex (`24 03 02`),
/// empty when nothing was sent or nothing came; NOTE what the step established. Null for a step or
/// an item not there. Valid until the next call on the handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_neurolynq_port_probe_step_text(
    p: *mut ShimmerNeuroLynqPortProbe,
    step: u32,
    item: i32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        let Some(s) = p.probe.steps().get(step as usize) else {
            return ptr::null();
        };
        let text = match item {
            SHIMMER_NEUROLYNQ_PROBE_STEP_SENT => hex_text(&s.sent),
            SHIMMER_NEUROLYNQ_PROBE_STEP_RECEIVED => hex_text(&s.received),
            SHIMMER_NEUROLYNQ_PROBE_STEP_NOTE => s.note.clone(),
            _ => return ptr::null(),
        };
        p.text = Some(c_string(&text));
        p.text.as_ref().map_or(ptr::null(), |t| t.as_ptr())
    })
}
