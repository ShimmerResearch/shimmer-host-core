//! The C ABI: the one interface every language binds (Java, Python, C#, Swift, JavaScript through
//! WebAssembly). `include/shimmer_logandstream.h` declares it and is the reference for binding
//! authors; keep the two in step, and raise `ABI_VERSION` on any change a binding would notice.
//!
//! Three kinds of handle: a protocol, one per Bluetooth link; an SD data file reader, one per
//! file; and a configuration under edit, whose bytes a protocol then writes. The host feeds each with the input calls, and after each call drains what it produced:
//! for a protocol every write (`shimmer_logandstream_next_write`), then for both every event
//! (`next_event` and the `event_` accessors). Nothing calls back into the host, and nothing here
//! blocks or keeps time. A handle is not thread-safe: one thread at a time.
//!
//! Lengths, counts and indices are u32 (uint32_t), the same width on every platform.
//!
//! Pointers returned to the host stay valid until the next call that replaces them (the next
//! `next_write` for a write, the next `next_event` for an event's text, values and packet) or
//! until the handle is freed. A panic inside the core never crosses into the host: the call
//! returns `SHIMMER_ERROR_INTERNAL` (or null), and the handle refuses all further calls.

use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use crate::configure::Configuration;
use crate::model::{Channel, Format};
use crate::protocol::{Event, LogAndStreamProtocol, Output, State, Time};
use crate::sd_data_file::SdDataFile;

/// Raised whenever the interface changes in a way a binding would notice. 2: the data-rate test.
/// 3: SD data files. 4: configuration writes (set_sampling_rate, CONFIGURING, CONFIGURATION_RESULT),
/// after which the channels may change. 5: the battery and the device's status (read_battery,
/// read_status, BATTERY, STATUS). 6: configuration bytes from the host (write_configuration), and
/// what a host needs to build them (configuration, device). 7: configuration editing (a
/// configuration handle), the ExG registers and calibrations written, and the device's clock read
/// and set (REAL_TIME_CLOCK). 8: SD logging started and stopped (start_logging, stop_logging,
/// LOGGING_RESULT). 9: the factory test (start_factory_test, FACTORY_TESTING,
/// FACTORY_TEST_RESULT). 10: the Bluetooth module's version read, the red LED toggled and the SD
/// configuration file rewritten (read_bluetooth_module_version, toggle_led, update_sd_log_config,
/// COMMAND_RESULT), and the MAC address (mac_address).
pub const ABI_VERSION: u32 = 10;

pub const SHIMMER_OK: i32 = 0;
/// A null handle or pointer.
pub const SHIMMER_ERROR_ARGUMENT: i32 = -1;
/// A bug in the core: this handle can no longer be used.
pub const SHIMMER_ERROR_INTERNAL: i32 = -2;
/// A configuration change refused: no such setting or sensor, a read-only setting, a value it
/// does not take. `shimmer_logandstream_config_message` says why.
pub const SHIMMER_ERROR_REFUSED: i32 = -3;

pub const SHIMMER_EVENT_NONE: i32 = 0;
pub const SHIMMER_EVENT_STATE_CHANGED: i32 = 1;
pub const SHIMMER_EVENT_INITIALISED: i32 = 2;
pub const SHIMMER_EVENT_SAMPLE: i32 = 3;
pub const SHIMMER_EVENT_ERROR: i32 = 4;
pub const SHIMMER_EVENT_DISCARDED: i32 = 5;
pub const SHIMMER_EVENT_LINK_LOST: i32 = 6;
pub const SHIMMER_EVENT_DATA_RATE_PROGRESS: i32 = 7;
pub const SHIMMER_EVENT_DATA_RATE_RESULT: i32 = 8;
pub const SHIMMER_EVENT_CONFIGURATION_RESULT: i32 = 9;
pub const SHIMMER_EVENT_BATTERY: i32 = 10;
pub const SHIMMER_EVENT_STATUS: i32 = 11;
pub const SHIMMER_EVENT_REAL_TIME_CLOCK: i32 = 12;
pub const SHIMMER_EVENT_LOGGING_RESULT: i32 = 13;
pub const SHIMMER_EVENT_FACTORY_TEST_RESULT: i32 = 14;
pub const SHIMMER_EVENT_COMMAND_RESULT: i32 = 15;

/// What `shimmer_logandstream_device` returns.
pub const SHIMMER_DEVICE_HARDWARE_VERSION: i32 = 1;
pub const SHIMMER_DEVICE_FIRMWARE_IDENTIFIER: i32 = 2;
pub const SHIMMER_DEVICE_FIRMWARE_MAJOR: i32 = 3;
pub const SHIMMER_DEVICE_FIRMWARE_MINOR: i32 = 4;
pub const SHIMMER_DEVICE_FIRMWARE_INTERNAL: i32 = 5;
pub const SHIMMER_DEVICE_EXPANSION_BOARD_ID: i32 = 6;
pub const SHIMMER_DEVICE_EXPANSION_BOARD_REVISION: i32 = 7;
pub const SHIMMER_DEVICE_EXPANSION_BOARD_SPECIAL: i32 = 8;

/// The events a handle has produced but the host has not yet drained, the one made current, and
/// the channels' names and units, NUL-terminated.
#[derive(Default)]
struct Events {
    queue: VecDeque<Event>,
    current: Option<Event>,
    current_text: Option<CString>,
    /// A data-rate event's figures, as `DataRate::values`.
    current_rate: [f64; 7],
    /// A configuration result's: 1 if complete, else 0; the sampling rate afterwards.
    current_config: [f64; 2],
    /// A battery event's, as `BatteryStatus::values`.
    current_battery: [f64; 3],
    /// A status event's, as `DeviceStatus::values`.
    current_status: [f64; 9],
    /// A clock event's: milliseconds since 1970.
    current_clock: [f64; 1],
    /// A logging result's: 1 if complete, else 0; 1 for a start, 0 for a stop.
    current_logging: [f64; 2],
    /// A factory test's result, as `FactoryTestReport::values`.
    current_factory_test: [f64; 5],
    /// A command result's: 1 if complete, else 0; the command's opcode.
    current_command: [f64; 2],
    channel_strings: Vec<(CString, CString)>,
}

impl Events {
    fn extend(&mut self, events: Vec<Event>, channels: &[Channel]) {
        // A configuration write can change the channels without changing how many there are.
        let initialised = events.iter().any(|e| matches!(e, Event::Initialised(_)));
        self.queue.extend(events);
        if initialised || self.channel_strings.len() != channels.len() {
            self.channel_strings = channels
                .iter()
                .map(|c| (c_string(c.name), c_string(c.units)))
                .collect();
        }
    }

    /// Makes the next event current; its kind.
    fn next(&mut self) -> i32 {
        self.current = self.queue.pop_front();
        self.current_text = match &self.current {
            Some(
                Event::Initialised(t)
                | Event::Error(t)
                | Event::Discarded(t)
                | Event::LinkLost(t)
                | Event::DataRateResult { message: t, .. }
                | Event::ConfigurationResult { message: t, .. }
                | Event::LoggingResult { message: t, .. }
                | Event::CommandResult { text: t, .. },
            ) => Some(c_string(t)),
            Some(Event::Battery(b)) => Some(c_string(&b.summary())),
            Some(Event::Status(s)) => Some(c_string(&s.summary())),
            Some(Event::FactoryTestResult(r)) => Some(c_string(&r.text)),
            _ => None,
        };
        match &self.current {
            Some(Event::DataRateProgress(rate)) => self.current_rate = rate.values(false),
            Some(Event::DataRateResult { rate, complete, .. }) => {
                self.current_rate = rate.values(*complete)
            }
            Some(Event::ConfigurationResult {
                complete,
                sampling_rate,
                ..
            }) => self.current_config = [u8::from(*complete) as f64, *sampling_rate],
            Some(Event::Battery(b)) => self.current_battery = b.values(),
            Some(Event::Status(s)) => self.current_status = s.values(),
            Some(Event::RealTimeClock(ms)) => self.current_clock = [*ms as f64],
            Some(Event::LoggingResult {
                start, complete, ..
            }) => self.current_logging = [u8::from(*complete) as f64, u8::from(*start) as f64],
            Some(Event::FactoryTestResult(r)) => self.current_factory_test = r.values(),
            Some(Event::CommandResult {
                command, complete, ..
            }) => self.current_command = [u8::from(*complete) as f64, f64::from(*command)],
            _ => {}
        }
        match &self.current {
            None => SHIMMER_EVENT_NONE,
            Some(Event::StateChanged(_)) => SHIMMER_EVENT_STATE_CHANGED,
            Some(Event::Initialised(_)) => SHIMMER_EVENT_INITIALISED,
            Some(Event::Sample(_)) => SHIMMER_EVENT_SAMPLE,
            Some(Event::Error(_)) => SHIMMER_EVENT_ERROR,
            Some(Event::Discarded(_)) => SHIMMER_EVENT_DISCARDED,
            Some(Event::LinkLost(_)) => SHIMMER_EVENT_LINK_LOST,
            Some(Event::DataRateProgress(_)) => SHIMMER_EVENT_DATA_RATE_PROGRESS,
            Some(Event::DataRateResult { .. }) => SHIMMER_EVENT_DATA_RATE_RESULT,
            Some(Event::ConfigurationResult { .. }) => SHIMMER_EVENT_CONFIGURATION_RESULT,
            Some(Event::Battery(_)) => SHIMMER_EVENT_BATTERY,
            Some(Event::Status(_)) => SHIMMER_EVENT_STATUS,
            Some(Event::RealTimeClock(_)) => SHIMMER_EVENT_REAL_TIME_CLOCK,
            Some(Event::LoggingResult { .. }) => SHIMMER_EVENT_LOGGING_RESULT,
            Some(Event::FactoryTestResult(_)) => SHIMMER_EVENT_FACTORY_TEST_RESULT,
            Some(Event::CommandResult { .. }) => SHIMMER_EVENT_COMMAND_RESULT,
        }
    }

    fn text(&self) -> *const c_char {
        self.current_text
            .as_ref()
            .map_or(ptr::null(), |t| t.as_ptr())
    }

    fn values(&self, count: &mut u32) -> *const f64 {
        match &self.current {
            Some(Event::Sample(s)) => {
                *count = s.values.len() as u32;
                s.values.as_ptr()
            }
            Some(Event::DataRateProgress(_) | Event::DataRateResult { .. }) => {
                *count = self.current_rate.len() as u32;
                self.current_rate.as_ptr()
            }
            Some(Event::ConfigurationResult { .. }) => {
                *count = self.current_config.len() as u32;
                self.current_config.as_ptr()
            }
            Some(Event::Battery(_)) => {
                *count = self.current_battery.len() as u32;
                self.current_battery.as_ptr()
            }
            Some(Event::Status(_)) => {
                *count = self.current_status.len() as u32;
                self.current_status.as_ptr()
            }
            Some(Event::RealTimeClock(_)) => {
                *count = self.current_clock.len() as u32;
                self.current_clock.as_ptr()
            }
            Some(Event::LoggingResult { .. }) => {
                *count = self.current_logging.len() as u32;
                self.current_logging.as_ptr()
            }
            Some(Event::FactoryTestResult(_)) => {
                *count = self.current_factory_test.len() as u32;
                self.current_factory_test.as_ptr()
            }
            Some(Event::CommandResult { .. }) => {
                *count = self.current_command.len() as u32;
                self.current_command.as_ptr()
            }
            _ => ptr::null(),
        }
    }

    fn packet(&self, len: &mut u32) -> *const u8 {
        match &self.current {
            Some(Event::Sample(s)) => {
                *len = s.packet.len() as u32;
                s.packet.as_ptr()
            }
            _ => ptr::null(),
        }
    }

    fn channel_name(&self, i: u32) -> *const c_char {
        self.channel_strings
            .get(i as usize)
            .map_or(ptr::null(), |(name, _)| name.as_ptr())
    }

    fn channel_units(&self, i: u32) -> *const c_char {
        self.channel_strings
            .get(i as usize)
            .map_or(ptr::null(), |(_, units)| units.as_ptr())
    }
}

fn format_code(channels: &[Channel], i: u32) -> i32 {
    match channels.get(i as usize).map(|c| c.format) {
        Some(Format::Calibrated) => 0,
        Some(Format::Raw) => 1,
        None => -1,
    }
}

/// One link's protocol, and what it has produced but the host has not yet drained.
pub struct ShimmerLogAndStream {
    protocol: LogAndStreamProtocol,
    writes: VecDeque<Vec<u8>>,
    current_write: Vec<u8>,
    current_configuration: Vec<u8>,
    current_mac_address: CString,
    events: Events,
    poisoned: bool,
}

/// One SD data file's reader, and the events it has produced but the host has not yet drained.
pub struct ShimmerSdDataFile {
    file: SdDataFile,
    events: Events,
    poisoned: bool,
}

/// What `with` needs of a handle.
trait Handle {
    fn poisoned(&mut self) -> &mut bool;
}

impl Handle for ShimmerLogAndStream {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl Handle for ShimmerSdDataFile {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

/// A configuration under edit, and the strings it has returned: the settings' and sensors' fixed
/// names and labels, each kept while the handle lives; why the last change was refused; the notes
/// the last sensor change made; the problems last asked for; the last text read.
pub struct ShimmerConfiguration {
    config: Configuration,
    names: HashMap<&'static str, CString>,
    message: CString,
    notes: Vec<CString>,
    problems: Vec<CString>,
    text: CString,
    poisoned: bool,
}

impl Handle for ShimmerConfiguration {
    fn poisoned(&mut self) -> &mut bool {
        &mut self.poisoned
    }
}

impl ShimmerConfiguration {
    fn new(config: Configuration) -> *mut ShimmerConfiguration {
        Box::into_raw(Box::new(ShimmerConfiguration {
            config,
            names: HashMap::new(),
            message: CString::default(),
            notes: Vec::new(),
            problems: Vec::new(),
            text: CString::default(),
            poisoned: false,
        }))
    }

    fn name(&mut self, name: &'static str) -> *const c_char {
        self.names
            .entry(name)
            .or_insert_with(|| c_string(name))
            .as_ptr()
    }

    /// A change's outcome: SHIMMER_OK, or SHIMMER_ERROR_REFUSED with why kept for `message`.
    fn outcome(&mut self, result: Result<(), String>) -> i32 {
        match result {
            Ok(()) => {
                self.message = CString::default();
                SHIMMER_OK
            }
            Err(why) => {
                self.message = c_string(&why);
                SHIMMER_ERROR_REFUSED
            }
        }
    }
}

/// A UTF-8, NUL-terminated string from the host; None for a null pointer or invalid UTF-8.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
unsafe fn host_str<'a>(text: *const c_char) -> Option<&'a str> {
    if text.is_null() {
        return None;
    }
    CStr::from_ptr(text).to_str().ok()
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', " ")).expect("no NUL left")
}

fn state_code(state: State) -> i32 {
    match state {
        State::Disconnected => 0,
        State::Connecting => 1,
        State::Ready => 2,
        State::Starting => 3,
        State::Streaming => 4,
        State::Stopping => 5,
        State::Failed => 6,
        State::Testing => 7,
        State::Configuring => 8,
        State::FactoryTesting => 9,
    }
}

impl ShimmerLogAndStream {
    fn queue(&mut self, out: Output) {
        self.writes.extend(out.writes);
        self.events.extend(out.events, self.protocol.channels());
    }
}

/// Runs `f` on a handle that is usable, turning a panic into `on_error` and poisoning it.
fn with<H: Handle, R>(p: *mut H, on_error: R, f: impl FnOnce(&mut H) -> R) -> R {
    // SAFETY: the host passes a pointer from the handle's `_new` that it has not freed, and
    // calls on one thread at a time, as the header requires.
    let Some(p) = (unsafe { p.as_mut() }) else {
        return on_error;
    };
    if *p.poisoned() {
        return on_error;
    }
    match catch_unwind(AssertUnwindSafe(|| f(p))) {
        Ok(r) => r,
        Err(_) => {
            *p.poisoned() = true;
            on_error
        }
    }
}

/// For the input calls: queues the output, and reports what happened.
fn input(p: *mut ShimmerLogAndStream, f: impl FnOnce(&mut LogAndStreamProtocol) -> Output) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let out = f(&mut p.protocol);
        p.queue(out);
        SHIMMER_OK
    })
}

/// For an SD data file's input calls: queues the events, and reports what happened.
fn file_input(p: *mut ShimmerSdDataFile, f: impl FnOnce(&mut SdDataFile) -> Vec<Event>) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        let events = f(&mut p.file);
        p.events.extend(events, p.file.channels());
        SHIMMER_OK
    })
}

/// `len` bytes at `data`, or None for a null pointer with a length.
///
/// # Safety
/// `data` must point at `len` readable bytes, or be null.
unsafe fn bytes<'a>(data: *const u8, len: u32) -> Option<&'a [u8]> {
    if len == 0 {
        Some(&[])
    } else if data.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(data, len as usize))
    }
}

// --- The library ------------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_logandstream_abi_version() -> u32 {
    ABI_VERSION
}

/// The core's version, e.g. "0.1.0".
#[no_mangle]
pub extern "C" fn shimmer_logandstream_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

/// A buffer of `len` bytes in the library's memory, for hosts that must place input there
/// (WebAssembly). Free it with `shimmer_logandstream_buffer_free` and the same length.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_buffer_alloc(len: u32) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity((len as usize).max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must come from one `shimmer_logandstream_buffer_alloc` call, freed once.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_buffer_free(ptr: *mut u8, len: u32) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, (len as usize).max(1)));
    }
}

// --- A protocol's life ------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_logandstream_new() -> *mut ShimmerLogAndStream {
    Box::into_raw(Box::new(ShimmerLogAndStream {
        protocol: LogAndStreamProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        current_configuration: Vec::new(),
        current_mac_address: CString::default(),
        events: Events::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `p` must come from `shimmer_logandstream_new` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_free(p: *mut ShimmerLogAndStream) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

// --- Input: each takes the time on both clocks (see Time) --------------------------------------

/// Call once the link is open.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_connect(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.connect(Time::new(monotonic_ms, wall_ms)))
}

/// Bytes received from the device, in the order they arrived.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_receive(
    p: *mut ShimmerLogAndStream,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.receive(bytes, Time::new(monotonic_ms, wall_ms)))
}

/// Call when `shimmer_logandstream_next_deadline` is due (it does no harm to call it more often).
#[no_mangle]
pub extern "C" fn shimmer_logandstream_tick(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.tick(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_logandstream_start_streaming(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.start_streaming(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_logandstream_stop_streaming(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.stop_streaming(Time::new(monotonic_ms, wall_ms)))
}

/// Runs the firmware's data-rate test for `duration_ms`, from READY: DATA_RATE_PROGRESS events
/// while it runs, then one DATA_RATE_RESULT, and READY again.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_start_data_rate_test(
    p: *mut ShimmerLogAndStream,
    duration_ms: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.start_data_rate_test(duration_ms as u64, Time::new(monotonic_ms, wall_ms))
    })
}

/// Sets the sampling rate (Hz), from READY: CONFIGURING while the configuration is written, read
/// back and taken in, then INITIALISED (the channels may have changed), one CONFIGURATION_RESULT,
/// and READY again.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_set_sampling_rate(
    p: *mut ShimmerLogAndStream,
    rate_hz: f64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_sampling_rate(rate_hz, Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes configuration bytes the host built, from READY: the device's whole configuration
/// (`shimmer_logandstream_configuration`) with the host's changes in it. Written, read back and
/// reported as `set_sampling_rate`; bytes of another length fail the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_write_configuration(
    p: *mut ShimmerLogAndStream,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_configuration(bytes, Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes the ExG chips' registers, from READY: `len` must be 20, chip 1's ten then chip 2's
/// (configuration bytes 10-29, e.g. from an edited configuration). Each chip that differs from the
/// device's is sent (SET_EXG_REGS), then the configuration is read back and reported as
/// `write_configuration`; another length fails the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_write_exg_registers(
    p: *mut ShimmerLogAndStream,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(registers) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_exg_registers(registers, Time::new(monotonic_ms, wall_ms))
    })
}

/// Writes one sensor's calibration at one range, from READY: its offset (3 values), sensitivity
/// (3) and alignment (9, by rows), as the Java driver's calibration for that sensor ID and range.
/// The device's whole calibration dump, with that one set, is written, read back and reported as
/// `write_configuration`; a calibration the device has no place for, or a value that is not a
/// number, ends with a CONFIGURATION_RESULT that is not complete, and nothing is written.
///
/// # Safety
/// `offset` and `sensitivity` must each point at 3 readable doubles, `alignment` at 9; they need
/// not be aligned (a WebAssembly host's buffer from `buffer_alloc` may not be).
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_write_calibration(
    p: *mut ShimmerLogAndStream,
    sensor_id: u32,
    range: u32,
    offset: *const f64,
    sensitivity: *const f64,
    alignment: *const f64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    if offset.is_null() || sensitivity.is_null() || alignment.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    let (Ok(sensor_id), Ok(range)) = (u16::try_from(sensor_id), u8::try_from(range)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let offset: [f64; 3] = ptr::read_unaligned(offset as *const [f64; 3]);
    let sensitivity: [f64; 3] = ptr::read_unaligned(sensitivity as *const [f64; 3]);
    let a: [f64; 9] = ptr::read_unaligned(alignment as *const [f64; 9]);
    let alignment = [[a[0], a[1], a[2]], [a[3], a[4], a[5]], [a[6], a[7], a[8]]];
    input(p, |p| {
        p.write_calibration(
            sensor_id,
            range,
            offset,
            sensitivity,
            alignment,
            Time::new(monotonic_ms, wall_ms),
        )
    })
}

/// Reads the device's clock, from READY: a REAL_TIME_CLOCK event when the reply comes.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_read_real_time_clock(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// Sets the device's clock to `wall_ms`, from READY, as the handshake sets it.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_set_real_time_clock(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// Starts logging to the device's SD card, from READY, as the Java driver's startSDLogging: a
/// LOGGING_RESULT when the device has answered (or not).
#[no_mangle]
pub extern "C" fn shimmer_logandstream_start_logging(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.start_logging(Time::new(monotonic_ms, wall_ms)))
}

/// Stops logging to the device's SD card, from READY: as start_logging.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_stop_logging(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.stop_logging(Time::new(monotonic_ms, wall_ms)))
}

/// Runs the firmware's factory self-test, from READY: a FACTORY_TEST_RESULT, with the report the
/// device printed, when it ends. A suite that is not a byte is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_start_factory_test(
    p: *mut ShimmerLogAndStream,
    suite: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(suite) = u8::try_from(suite) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.start_factory_test(suite, Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the Bluetooth module's version, from READY, as the Java driver's readBtFwVersion: a
/// COMMAND_RESULT when the reply comes, its text the module's.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_read_bluetooth_module_version(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_bluetooth_module_version(Time::new(monotonic_ms, wall_ms))
    })
}

/// Flips the red LED, from READY or while streaming, as the Java driver's toggleLed: a
/// COMMAND_RESULT when the device has acknowledged it (or not).
#[no_mangle]
pub extern "C" fn shimmer_logandstream_toggle_led(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.toggle_led(Time::new(monotonic_ms, wall_ms)))
}

/// Has the device rewrite the configuration file on its SD card, from READY (UPD_SDLOG_CFG): a
/// COMMAND_RESULT when the device has answered (or not).
#[no_mangle]
pub extern "C" fn shimmer_logandstream_update_sd_log_config(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.update_sd_log_config(Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the battery now: a BATTERY event when the reply comes. While streaming, the reply comes
/// among the packets; in another state than READY or STREAMING, it is read once the device is
/// READY or streaming again. A read already on its way is not asked for twice.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_read_battery(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_battery(Time::new(monotonic_ms, wall_ms)))
}

/// Reads the device's status now: a STATUS event when the reply comes. As read_battery.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_read_status(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_status(Time::new(monotonic_ms, wall_ms)))
}

/// The host lost the link; `reason` is UTF-8 (null for none). The protocol stays DISCONNECTED.
///
/// # Safety
/// `reason` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_link_lost(
    p: *mut ShimmerLogAndStream,
    reason: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let reason = if reason.is_null() {
        String::new()
    } else {
        CStr::from_ptr(reason).to_string_lossy().into_owned()
    };
    input(p, |p| {
        p.link_lost(&reason, Time::new(monotonic_ms, wall_ms))
    })
}

// --- Queries ----------------------------------------------------------------------------------

/// DISCONNECTED 0, CONNECTING 1, READY 2, STARTING 3, STREAMING 4, STOPPING 5, FAILED 6, TESTING 7,
/// CONFIGURING 8; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_state(p: *mut ShimmerLogAndStream) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        state_code(p.protocol.state())
    })
}

/// When to call `tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_next_deadline(p: *mut ShimmerLogAndStream) -> i64 {
    with(p, -1, |p| {
        p.protocol.next_deadline().map_or(-1, |d| d as i64)
    })
}

/// The sampling rate in Hz, from the handshake; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sampling_rate(p: *mut ShimmerLogAndStream) -> f64 {
    with(p, f64::NAN, |p| p.protocol.sampling_rate())
}

/// How many values each sample has; 0 until the handshake has read the channel list.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_count(p: *mut ShimmerLogAndStream) -> u32 {
    with(p, 0, |p| p.protocol.channels().len() as u32)
}

/// The configuration bytes the device holds, as the handshake or the last write read them back;
/// null with `*len` 0 before they are read. Valid until the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_configuration(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    if len.is_null() {
        return ptr::null();
    }
    *len = 0;
    with(p, ptr::null(), |p| {
        let config = &p.protocol.model().config;
        if config.is_empty() {
            return ptr::null();
        }
        p.current_configuration = config.clone();
        *len = p.current_configuration.len() as u32;
        p.current_configuration.as_ptr()
    })
}

/// A `SHIMMER_DEVICE_` item: what the handshake read of the device's hardware, firmware and
/// expansion board. -1 before it has read the configuration (the last of them), or for an unknown
/// item.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_device(p: *mut ShimmerLogAndStream, item: i32) -> i32 {
    with(p, -1, |p| {
        let m = p.protocol.model();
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
            SHIMMER_DEVICE_EXPANSION_BOARD_ID => m.expansion_board[0] as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_REVISION => m.expansion_board[1] as i32,
            SHIMMER_DEVICE_EXPANSION_BOARD_SPECIAL => m.expansion_board[2] as i32,
            _ => -1,
        }
    })
}

/// The device's Bluetooth MAC address from its configuration, as the Java driver gives it: 12
/// upper-case hex digits, e.g. "E747AA7D2F31". Null before the handshake has read the
/// configuration, and for a unit not provisioned (all 0xFF). Valid until the next call to this
/// function.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_mac_address(p: *mut ShimmerLogAndStream) -> *const c_char {
    with(p, ptr::null(), |p| match p.protocol.model().mac_address() {
        Some(mac) => {
            p.current_mac_address = c_string(&mac);
            p.current_mac_address.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Channel `i`'s name, e.g. "Accel_LN_X"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_name(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| p.events.channel_name(i))
}

/// Channel `i`'s units, e.g. "m/(s^2)"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_units(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| p.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw (as the device sent it); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_channel_format(p: *mut ShimmerLogAndStream, i: u32) -> i32 {
    with(p, -1, |p| format_code(p.protocol.channels(), i))
}

// --- Output -----------------------------------------------------------------------------------

/// The next write to send to the device, as one write, or null if there is none; its length in
/// `len`. Writes come in the order they must be sent.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_next_write(
    p: *mut ShimmerLogAndStream,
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

/// Makes the next event current and returns its kind (`SHIMMER_EVENT_...`), or
/// `SHIMMER_EVENT_NONE` if there is none.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_next_event(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, SHIMMER_EVENT_NONE, |p| p.events.next())
}

/// The current STATE_CHANGED event's new state (as `shimmer_logandstream_state`); -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_event_state(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| match &p.events.current {
        Some(Event::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message,
/// LINK_LOST's reason, DATA_RATE_RESULT's figures or why the test ended early,
/// CONFIGURATION_RESULT's message, and BATTERY's and STATUS's summary. Null for other events.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_event_text(p: *mut ShimmerLogAndStream) -> *const c_char {
    with(p, ptr::null(), |p| p.events.text())
}

/// The current event's values, `count` of them; null for events without. A SAMPLE's are one per
/// channel, in channel order. DATA_RATE_PROGRESS's and DATA_RATE_RESULT's are seven: bytes, elapsed
/// ms, KiB/s, packets, missing packets, dropped bytes, and complete (1 or 0; always 0 in progress).
/// CONFIGURATION_RESULT's are two: complete (1 or 0) and the sampling rate afterwards. BATTERY's
/// are three: volts, percent (-1 if not known) and the charger's status byte. STATUS's are nine,
/// each 1 or 0: docked, sensing, RTC set, SD logging, streaming, SD card present, SD error, red
/// LED on, and USB plugged in (-1 if the firmware does not say).
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_event_values(
    p: *mut ShimmerLogAndStream,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| p.events.values(count))
}

/// The current SAMPLE event's data packet as received (without its header and checksum), `len`
/// bytes; null for other events.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_event_packet(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| p.events.packet(len))
}

// --- Configurations under edit (ABI 7) ---------------------------------------------------------
//
// A configuration handle edits a device's configuration bytes as the Java driver changes them
// (`configure::Configuration`): settings by name, sensors on and off with the driver's rules, the
// sampling rate. Nothing reaches the device until the host writes the bytes
// (`shimmer_logandstream_write_configuration`). The settings and their options can change with an
// edit (a rate's options follow the low-power mode): read them by index after the edit.

/// The configuration a connected device holds, as its handshake read it, to edit; null before the
/// handshake has read it. Free it with `shimmer_logandstream_config_free`; it does not depend on
/// the protocol afterwards.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_new_from_device(
    p: *mut ShimmerLogAndStream,
) -> *mut ShimmerConfiguration {
    with(p, ptr::null_mut(), |p| {
        Configuration::of(p.protocol.model()).map_or(ptr::null_mut(), ShimmerConfiguration::new)
    })
}

/// Configuration bytes read some other way (a docked device's, a file's), from a LogAndStream
/// device with this hardware version, firmware version and expansion board (as
/// `shimmer_logandstream_device` gives them), to edit; null for bytes too short to be a
/// configuration, or hardware or firmware the library does not support.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_new(
    hardware: u32,
    firmware_major: u32,
    firmware_minor: u32,
    firmware_internal: u32,
    board_id: u32,
    board_revision: u32,
    board_special: u32,
    data: *const u8,
    len: u32,
) -> *mut ShimmerConfiguration {
    let Some(bytes) = bytes(data, len) else {
        return ptr::null_mut();
    };
    let small = |v: u32| u8::try_from(v).ok();
    let (Some(hardware), Ok(major), Some(minor), Some(internal)) = (
        small(hardware),
        u16::try_from(firmware_major),
        small(firmware_minor),
        small(firmware_internal),
    ) else {
        return ptr::null_mut();
    };
    let (Some(id), Some(revision), Some(special)) =
        (small(board_id), small(board_revision), small(board_special))
    else {
        return ptr::null_mut();
    };
    catch_unwind(|| {
        Configuration::for_device(
            hardware,
            (major, minor, internal),
            [id, revision, special],
            bytes,
        )
    })
    .ok()
    .flatten()
    .map_or(ptr::null_mut(), ShimmerConfiguration::new)
}

/// Frees a configuration handle; null is ignored.
///
/// # Safety
/// `c` must be null or a handle from `shimmer_logandstream_config_new*`, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_free(c: *mut ShimmerConfiguration) {
    if !c.is_null() {
        drop(Box::from_raw(c));
    }
}

/// The bytes as edited so far, `len` of them, to write with `write_configuration`; valid until
/// the next edit or the handle is freed.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_bytes(
    c: *mut ShimmerConfiguration,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(c, ptr::null(), |c| {
        *len = c.config.bytes().len() as u32;
        c.config.bytes().as_ptr()
    })
}

/// The sampling rate the bytes hold, in Hz.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_sampling_rate(c: *mut ShimmerConfiguration) -> f64 {
    with(c, f64::NAN, |c| c.config.sampling_rate())
}

/// Sets the sampling rate as the Java driver does: corrected to one the device's clock divides
/// to, and every sensor's own rate re-derived from it.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_set_sampling_rate(
    c: *mut ShimmerConfiguration,
    rate_hz: f64,
) -> i32 {
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.config.set_sampling_rate(rate_hz);
        SHIMMER_OK
    })
}

/// How many settings this configuration has (those its hardware, firmware and board carry).
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.config.settings().len() as u32)
}

/// Setting `i`'s name (e.g. "gyro_range"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_key(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.key),
            None => ptr::null(),
        }
    })
}

/// Setting `i`'s label, as the Java driver names it; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_label(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.settings().get(i as usize) {
            Some(s) => c.name(s.label),
            None => ptr::null(),
        }
    })
}

/// 1 if setting `i` is text (a name: `get_text`, `set_text`), 0 if a number; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_is_text(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> i32 {
    with(c, -1, |c| {
        c.config
            .settings()
            .get(i as usize)
            .map_or(-1, |s| i32::from(s.text))
    })
}

/// Why setting `i` can be read but not set; null if it can be set, or is out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_read_only(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c
            .config
            .settings()
            .get(i as usize)
            .and_then(|s| s.read_only)
        {
            Some(why) => c.name(why),
            None => ptr::null(),
        }
    })
}

/// How many values setting `i` takes, where it is a choice; 0 for a number or text, or out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_option_count(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> u32 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .map_or(0, |s| s.options.len() as u32)
    })
}

/// Option `j` of setting `i`: its value; 0 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_option_value(
    c: *mut ShimmerConfiguration,
    i: u32,
    j: u32,
) -> i64 {
    with(c, 0, |c| {
        c.config
            .settings()
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
            .map_or(0, |o| o.0)
    })
}

/// Option `j` of setting `i`: its label, as the Java driver's; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_setting_option_label(
    c: *mut ShimmerConfiguration,
    i: u32,
    j: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        let settings = c.config.settings();
        match settings
            .get(i as usize)
            .and_then(|s| s.options.get(j as usize))
        {
            Some(o) => c.name(o.1),
            None => ptr::null(),
        }
    })
}

/// A number setting's value into `value`: an option's value, or the number itself. Refused for a
/// setting this configuration does not have, or a text one.
///
/// # Safety
/// `key` must be a NUL-terminated string; `value` must point at a writable i64.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_get(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    value: *mut i64,
) -> i32 {
    let (Some(key), Some(value)) = (host_str(key), value.as_mut()) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| match c.config.get(key) {
        Some(v) => {
            *value = v;
            c.outcome(Ok(()))
        }
        None => c.outcome(Err(format!("no number setting {}", key))),
    })
}

/// Sets a number setting as the Java driver sets it. Refused for a setting this configuration
/// does not have, one that is read-only, or a value it does not take.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_set(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    value: i64,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set(key, value);
        c.outcome(result)
    })
}

/// A text setting's value, UTF-8; null for a setting this configuration does not have, or a
/// number one. Valid until the next call to this function.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_get_text(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
) -> *const c_char {
    let Some(key) = host_str(key) else {
        return ptr::null();
    };
    with(c, ptr::null(), |c| match c.config.get_text(key) {
        Some(text) => {
            c.text = c_string(&text);
            c.text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Sets a text setting (UTF-8) as the Java driver sets it. Refused as `set` is.
///
/// # Safety
/// `key` and `text` must be NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_set_text(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    text: *const c_char,
) -> i32 {
    let (Some(key), Some(text)) = (host_str(key), host_str(text)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        let result = c.config.set_text(key, text);
        c.outcome(result)
    })
}

/// How many sensors this configuration's device can turn on.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_sensor_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.config.sensors().len() as u32)
}

/// Sensor `i`'s name (e.g. "gyro", "ecg"), the same in every release; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_sensor_key(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        match c.config.sensors().get(i as usize) {
            Some(&key) => c.name(key),
            None => ptr::null(),
        }
    })
}

/// 1 if the sensor is on, 0 if off; -1 if the device has no such sensor.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_sensor_enabled(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
) -> i32 {
    let Some(key) = host_str(key) else {
        return -1;
    };
    with(c, -1, |c| {
        c.config.sensor_enabled(key).map_or(-1, i32::from)
    })
}

/// Turns a sensor on (`on` 1) or off (0) with the Java driver's rules: what else that changes (a
/// conflicting sensor turned off, the expansion power) is in the notes (`config_note_count`,
/// `config_note`). Refused for a sensor the device does not have.
///
/// # Safety
/// `key` must be a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_config_set_sensor_enabled(
    c: *mut ShimmerConfiguration,
    key: *const c_char,
    on: i32,
) -> i32 {
    let Some(key) = host_str(key) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if c.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(c, SHIMMER_ERROR_INTERNAL, |c| {
        c.notes.clear();
        match c.config.set_sensor_enabled(key, on != 0) {
            Ok(notes) => {
                c.notes = notes.iter().map(|n| c_string(n)).collect();
                c.outcome(Ok(()))
            }
            Err(why) => c.outcome(Err(why)),
        }
    })
}

/// How many notes the last sensor change made.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_note_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| c.notes.len() as u32)
}

/// Note `i` of the last sensor change; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_note(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.notes.get(i as usize).map_or(ptr::null(), |n| n.as_ptr())
    })
}

/// How many problems the bytes as they stand have (sensors on that conflict, a sensor on the
/// board lacks, an IMU slower than the sampling rate); each is then `config_problem`, until the
/// next call to this function.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_problem_count(c: *mut ShimmerConfiguration) -> u32 {
    with(c, 0, |c| {
        c.problems = c.config.problems().iter().map(|p| c_string(p)).collect();
        c.problems.len() as u32
    })
}

/// Problem `i`, as `config_problem_count` last found them; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_problem(
    c: *mut ShimmerConfiguration,
    i: u32,
) -> *const c_char {
    with(c, ptr::null(), |c| {
        c.problems
            .get(i as usize)
            .map_or(ptr::null(), |p| p.as_ptr())
    })
}

/// Why the last change was refused (SHIMMER_ERROR_REFUSED); empty after one that was not.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_config_message(
    c: *mut ShimmerConfiguration,
) -> *const c_char {
    with(c, ptr::null(), |c| c.message.as_ptr())
}

// --- SD data files ----------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_new() -> *mut ShimmerSdDataFile {
    Box::into_raw(Box::new(ShimmerSdDataFile {
        file: SdDataFile::new(),
        events: Events::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `f` must come from `shimmer_logandstream_sd_data_file_new` and not be used afterwards. Null
/// is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_sd_data_file_free(f: *mut ShimmerSdDataFile) {
    if !f.is_null() {
        drop(Box::from_raw(f));
    }
}

/// The file's next bytes, in order, in chunks of any size.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_sd_data_file_receive(
    f: *mut ShimmerSdDataFile,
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
pub extern "C" fn shimmer_logandstream_sd_data_file_finish(f: *mut ShimmerSdDataFile) -> i32 {
    file_input(f, |f| f.finish())
}

/// The sampling rate in Hz, from the header; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_sampling_rate(
    f: *mut ShimmerSdDataFile,
) -> f64 {
    with(f, f64::NAN, |f| f.file.model().sampling_rate)
}

/// Records read so far, including those dropped.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_records(f: *mut ShimmerSdDataFile) -> u32 {
    with(f, 0, |f| f.file.records() as u32)
}

/// Records dropped because the firmware never stamped them.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_dropped_records(
    f: *mut ShimmerSdDataFile,
) -> u32 {
    with(f, 0, |f| f.file.dropped_records() as u32)
}

/// How many values each sample has; 0 until the header has been read.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_channel_count(
    f: *mut ShimmerSdDataFile,
) -> u32 {
    with(f, 0, |f| f.file.channels().len() as u32)
}

/// Channel `i`'s name; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_channel_name(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.channel_name(i))
}

/// Channel `i`'s units; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_channel_units(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_channel_format(
    f: *mut ShimmerSdDataFile,
    i: u32,
) -> i32 {
    with(f, -1, |f| format_code(f.file.channels(), i))
}

/// Makes the next event current and returns its kind: INITIALISED, SAMPLE, ERROR or DISCARDED;
/// `SHIMMER_EVENT_NONE` if there is none.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_next_event(f: *mut ShimmerSdDataFile) -> i32 {
    with(f, SHIMMER_EVENT_NONE, |f| f.events.next())
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message.
#[no_mangle]
pub extern "C" fn shimmer_logandstream_sd_data_file_event_text(
    f: *mut ShimmerSdDataFile,
) -> *const c_char {
    with(f, ptr::null(), |f| f.events.text())
}

/// The current SAMPLE event's values, one per channel, `count` of them; null for other events.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_logandstream_sd_data_file_event_values(
    f: *mut ShimmerSdDataFile,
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
pub unsafe extern "C" fn shimmer_logandstream_sd_data_file_event_packet(
    f: *mut ShimmerSdDataFile,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(f, ptr::null(), |f| f.events.packet(len))
}
