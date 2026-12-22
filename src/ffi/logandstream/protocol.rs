//! A protocol, one per Bluetooth link: its life, its input, its commands and queries, and its output.

use crate::ffi::*;

// --- A protocol's life ------------------------------------------------------------------------

#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_new() -> *mut ShimmerLogAndStream {
    Box::into_raw(Box::new(ShimmerLogAndStream {
        protocol: LogAndStreamProtocol::new(),
        writes: VecDeque::new(),
        current_write: Vec::new(),
        current_configuration: Vec::new(),
        current_mac_address: CString::default(),
        calibrations: Vec::new(),
        calibration_warnings: Vec::new(),
        current_timeline_values: [0.0; 6],
        current_calibration_text: CString::default(),
        current_calibration_values: Vec::new(),
        current_backup_path: CString::default(),
        current_companion_path: CString::default(),
        current_data_path: CString::default(),
        current_names: Default::default(),
        current_name_text: CString::default(),
        current_if820_text: CString::default(),
        current_module_label: CString::default(),
        current_memory_read: Vec::new(),
        current_memory_values: [0.0; 2],
        current_calibration_dump: Vec::new(),
        current_inquiry: Vec::new(),
        current_inquiry_channel_ids: Vec::new(),
        current_status_bytes: Vec::new(),
        events: Events::default(),
        poisoned: false,
    }))
}

/// # Safety
/// `p` must come from `shimmer_host_core_logandstream_new` and not be used afterwards. Null is ignored.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_free(p: *mut ShimmerLogAndStream) {
    if !p.is_null() {
        drop(Box::from_raw(p));
    }
}

// --- Input: each takes the time on both clocks (see Time) --------------------------------------

/// Call once the link is open.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_connect(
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
pub unsafe extern "C" fn shimmer_host_core_logandstream_receive(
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

/// Call when `shimmer_host_core_logandstream_next_deadline` is due (it does no harm to call it more often).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_tick(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.tick(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_start_streaming(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.start_streaming(Time::new(monotonic_ms, wall_ms)))
}

#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_stop_streaming(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.stop_streaming(Time::new(monotonic_ms, wall_ms)))
}

/// Runs the firmware's data-rate test for `duration_ms`, from READY: DATA_RATE_PROGRESS events
/// while it runs, then one DATA_RATE_RESULT, and READY again.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_start_data_rate_test(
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
pub extern "C" fn shimmer_host_core_logandstream_set_sampling_rate(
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
/// (`shimmer_host_core_logandstream_configuration`) with the host's changes in it. Written, read back and
/// reported as `set_sampling_rate`; bytes of another length fail the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_configuration(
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
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_exg_registers(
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
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_calibration(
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

/// Writes a calibration dump the host built, from READY, as the Java driver's writeCalibrationDump:
/// the whole dump (its two length bytes first, as `calibration_dump` gives it) in chunks of 128
/// from address 0 (SET_CALIB_DUMP), each acknowledged and followed by the driver's pause. The
/// firmware applies the dump once it has as many bytes as its first two say, to its configuration
/// too, so the configuration and the dump are then read back and the channels asked for again:
/// CONFIGURING, INITIALISED, one CONFIGURATION_RESULT and READY, as `write_configuration`. The
/// device refuses it while logging (not complete; what it holds is still read back), and a
/// Shimmer3 before LogAndStream v0.6.7, without the dump, is not sent it. No bytes write nothing
/// (a result at once, complete). A dump the firmware would not take whole is not sent either (a
/// result at once, not complete): one outside 10 to 1024 bytes, or whose first two bytes say
/// another number follow them than do (`LogAndStreamProtocol::write_calibration_dump`).
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_calibration_dump(
    p: *mut ShimmerLogAndStream,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(dump) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_calibration_dump(dump, Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads the device's clock, from READY: a REAL_TIME_CLOCK event when the reply comes.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_real_time_clock(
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
pub extern "C" fn shimmer_host_core_logandstream_set_real_time_clock(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_real_time_clock(Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 27: sets the device's clock to `at_ms` milliseconds since the Unix epoch, from READY, as
/// set_real_time_clock sets it to `wall_ms` (`LogAndStreamProtocol::set_real_time_clock_at`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_real_time_clock_at(
    p: *mut ShimmerLogAndStream,
    at_ms: u64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_real_time_clock_at(at_ms, Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 27: asks for the channels again, from READY (INQUIRY): CONFIGURING, then READY,
/// INITIALISED and one COMMAND_RESULT (0x01) (`LogAndStreamProtocol::inquire`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_inquire(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.inquire(Time::new(monotonic_ms, wall_ms)))
}

/// ABI 27: reads the calibration dump again, from READY (GET_CALIB_DUMP's pages): CONFIGURING,
/// then READY and one COMMAND_RESULT (0x9A), complete if a whole dump is now held
/// (`LogAndStreamProtocol::read_calibration_dump`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_calibration_dump(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_calibration_dump(Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 27: whether the core sets the device's clock on its own, at the handshake and before a
/// logging start from READY: `on` 0 never, any other value as the Java driver does (the default).
/// Sends nothing, and takes effect at the next of those (`LogAndStreamProtocol::set_auto_clock`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_auto_clock(
    p: *mut ShimmerLogAndStream,
    on: i32,
) -> i32 {
    input(p, |p| {
        p.set_auto_clock(on != 0);
        Output::default()
    })
}

/// ABI 27: 1 if the core sets the device's clock on its own, 0 if not, -1 for a null handle
/// (`LogAndStreamProtocol::auto_clock`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_auto_clock(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.auto_clock()))
}

/// ABI 38: whether the core keeps a quiet READY link awake with a status read, as the Java
/// driver's status timer does: `on` 0 never, any other value once the link has carried nothing
/// for 5 s (the default). Never while the device logs to its SD card. A host turns it off for a
/// BLE link, which does not slow when quiet. Sends nothing (`LogAndStreamProtocol::set_keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_keep_alive(
    p: *mut ShimmerLogAndStream,
    on: i32,
) -> i32 {
    input(p, |p| {
        p.set_keep_alive(on != 0);
        Output::default()
    })
}

/// ABI 38: 1 if the core keeps a quiet READY link awake, 0 if not, -1 for a null handle
/// (`LogAndStreamProtocol::keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_keep_alive(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.keep_alive()))
}

/// ABI 39: whether the core writes to the device every 2 s while streaming, so that the link
/// never goes quiet from the host's side: `on` 0 no (the default), any other value yes. Android
/// puts a Bluetooth Classic link into sniff mode once the phone has written nothing for 5 s, and a
/// device that accepts sniff then loses samples; a host turns it on for an Android Classic link.
/// Sends nothing (`LogAndStreamProtocol::set_stream_keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_stream_keep_alive(
    p: *mut ShimmerLogAndStream,
    on: i32,
) -> i32 {
    input(p, |p| {
        p.set_stream_keep_alive(on != 0);
        Output::default()
    })
}

/// ABI 39: 1 if the core writes to a streaming link to keep it active, 0 if not, -1 for a null
/// handle (`LogAndStreamProtocol::stream_keep_alive`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_stream_keep_alive(
    p: *mut ShimmerLogAndStream,
) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.stream_keep_alive()))
}

/// ABI 40: whether a Shimmer3R's first stream, or data-rate test, of a link waits until the host
/// has written nothing to the device for 2.5 s: `on` 0 no (the default), any other value yes.
/// macOS reads a connected device's name by itself shortly after the app's writes stop, and a
/// Shimmer3R streaming hard often never answers it, after which no write leaves the host; a host
/// turns it on for a BLE link on macOS. Sends nothing
/// (`LogAndStreamProtocol::set_first_stream_quiet`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_first_stream_quiet(
    p: *mut ShimmerLogAndStream,
    on: i32,
) -> i32 {
    input(p, |p| {
        p.set_first_stream_quiet(on != 0);
        Output::default()
    })
}

/// ABI 40: 1 if a Shimmer3R's first stream waits for the quiet spell, 0 if not, -1 for a null
/// handle (`LogAndStreamProtocol::first_stream_quiet`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_first_stream_quiet(
    p: *mut ShimmerLogAndStream,
) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.first_stream_quiet()))
}

/// ABI 32: whether a stream gets the RealTime channel, each sample's time on the device's clock
/// in ms since 1970: `on` 0 no (the default), any other value yes. It takes effect when the
/// channels are next listed (the handshake's INITIALISED, and after a configuration write or an
/// inquiry), so a host sets it before `connect`. Sends nothing
/// (`LogAndStreamProtocol::set_sensor_clock_time`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_sensor_clock_time(
    p: *mut ShimmerLogAndStream,
    on: i32,
) -> i32 {
    input(p, |p| {
        p.set_sensor_clock_time(on != 0);
        Output::default()
    })
}

/// ABI 32: 1 if a stream gets the RealTime channel, 0 if not, -1 for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sensor_clock_time(
    p: *mut ShimmerLogAndStream,
) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.sensor_clock_time()))
}

/// ABI 32: how the stream's RealTime values were placed, as 6 values: the source (0 not placed
/// yet, 1 the first packet's arrival on the host's clock, 2 estimated from a clock read on a
/// Shimmer3, 3 exact from a clock read on a Shimmer3R), the first sample's time in ms since 1970,
/// how far that may be off in ms (0 exact, half the read's round trip estimated, NaN the host's;
/// an estimated stream is placed 500 ms after its first arrival, its samples held until then),
/// the counter's wraps the host's clock showed a gap hid, and, exact only, the margin in ms before
/// another wrap's value would have been nearer (NaN otherwise). ABI 37 adds the 6th: the device's
/// clock minus the host's in ms, from the clock read (the value read against the host's clock at
/// the read's midpoint, give or take half its round trip; above 0 when the device is ahead), NaN
/// for the host's. `count` gets 6 (5 before ABI 37). Valid until the next call to this function;
/// null for a null handle.
///
/// # Safety
/// `count` must be null or point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_timeline_values(
    p: *mut ShimmerLogAndStream,
    count: *mut u32,
) -> *const f64 {
    let values = with(p, None, |p| {
        let state = p.protocol.model().timeline_state();
        p.current_timeline_values = match state {
            None => [0.0, f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN],
            Some(s) => [
                f64::from(s.source as u8),
                s.first_sample_ms,
                s.uncertainty_ms,
                f64::from(s.recovered_wraps),
                s.wrap_margin_ms,
                s.skew_ms,
            ],
        };
        Some(p.current_timeline_values.as_ptr())
    });
    if !count.is_null() {
        *count = if values.is_some() { 6 } else { 0 };
    }
    values.unwrap_or(ptr::null())
}

/// Starts logging to the device's SD card, from READY, as the Java driver's startSDLogging: a
/// LOGGING_RESULT when the device has answered (or not), not complete when it refused (NACK).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_start_logging(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.start_logging(Time::new(monotonic_ms, wall_ms)))
}

/// Stops logging to the device's SD card, from READY: as start_logging.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_stop_logging(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.stop_logging(Time::new(monotonic_ms, wall_ms)))
}

/// Starts streaming and logging to the SD card together, from READY, as the Java driver's
/// startDataLogAndStreaming (START_SDBT): it goes as start_streaming goes (STARTING, then
/// STREAMING), and its ACK is taken for logging too. The device's status says whether it logs.
/// Refused (NACK), it starts nothing: READY again, with one LOGGING_RESULT, not complete.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_start_streaming_and_logging(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.start_streaming_and_logging(Time::new(monotonic_ms, wall_ms))
    })
}

/// Stops streaming and logging together, as the Java driver's stopStreamingAndLogging (STOP_SDBT):
/// while streaming it goes as stop_streaming goes; from READY it stops logging alone, ending with
/// one LOGGING_RESULT as stop_logging does.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_stop_streaming_and_logging(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.stop_streaming_and_logging(Time::new(monotonic_ms, wall_ms))
    })
}

/// Runs the firmware's factory self-test, from READY: a FACTORY_TEST_RESULT, with the report the
/// device printed, when it ends. The device's status is read first (GET_STATUS): a device that is
/// sensing is not sent the test, which ends refused, a DISCARDED event saying why; an unanswered
/// read does not stop it. A suite that is not a byte is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_start_factory_test(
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
pub extern "C" fn shimmer_host_core_logandstream_read_bluetooth_module_version(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.read_bluetooth_module_version(Time::new(monotonic_ms, wall_ms))
    })
}

/// ABI 48. The Bluetooth module's label, as every host shows it, from the text
/// read_bluetooth_module_version gave (`bluetooth_module::label`): "IF820 v1.4.18.18 test_249",
/// "RN4678 v1.23". A text no rule knows comes back as it came, on one line. Null for an empty text
/// (the firmware read no module) and for a null string. Valid until the next call to this function.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_bluetooth_module_label(
    p: *mut ShimmerLogAndStream,
    text: *const c_char,
) -> *const c_char {
    let Some(text) = host_str(text) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        match crate::logandstream::bluetooth_module::label(text) {
            Some(label) => {
                p.current_module_label = c_string(&label);
                p.current_module_label.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// Flips the red LED, from READY or while streaming, as the Java driver's toggleLed: a
/// COMMAND_RESULT when the device has acknowledged it (or not).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_toggle_led(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.toggle_led(Time::new(monotonic_ms, wall_ms)))
}

/// Has the device rewrite the configuration file on its SD card, from READY (UPD_SDLOG_CFG): a
/// COMMAND_RESULT when the device has answered (or not).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_update_sd_log_config(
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
pub extern "C" fn shimmer_host_core_logandstream_read_battery(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_battery(Time::new(monotonic_ms, wall_ms)))
}

/// Reads the device's status now: a STATUS event when the reply comes. As read_battery.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_status(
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
pub unsafe extern "C" fn shimmer_host_core_logandstream_link_lost(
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

// --- The last small commands (ABI 21) ----------------------------------------------------------

/// Sets the link's checksum mode, from READY, as the Java driver's writeBtCommsCrcMode: 0 off, or
/// 1 or 2 bytes of CRC on every frame from the device, framed for from the command on. A
/// COMMAND_RESULT when the device has acknowledged it (or not); a mode this firmware does not take
/// ends with one at once, not complete, saying why, and nothing is sent. A mode that is not a byte
/// is SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_crc_mode(
    p: *mut ShimmerLogAndStream,
    mode: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Ok(mode) = u8::try_from(mode) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.set_crc_mode(mode, Time::new(monotonic_ms, wall_ms))
    })
}

/// The link's checksum mode as the core last set it: 0 off, or the bytes each frame carries, 1 or
/// 2 (the handshake turns 1 on where the firmware keeps it, or the mode set_handshake_crc_mode
/// chose). -1 for a null handle.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_crc_mode(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.crc_mode()))
}

/// ABI 28: the checksum mode the handshake turns on: 1 byte (the default, as the Java driver), 2,
/// or 0 for none, which the handshake turns off with SET_CRC 0 where the firmware has the command,
/// as a device whose last link dropped unseen keeps that link's mode. With none, nothing from the
/// device is checked: a damaged data packet is decoded as a good sample, a 0xFF met while finding
/// the next frame can be taken for an ACK (an SD download's too), and a STOP's ACK cannot be told
/// from the stream. Set it before `connect`: a handle serves one link, and the setting is read
/// when the firmware version arrives in the handshake
/// (`LogAndStreamProtocol::set_handshake_crc_mode`). Sends nothing. A mode above 2 is
/// SHIMMER_ERROR_ARGUMENT, the setting left as it was.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_handshake_crc_mode(
    p: *mut ShimmerLogAndStream,
    mode: u32,
) -> i32 {
    let Some(mode) = u8::try_from(mode).ok().filter(|mode| *mode <= 2) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        match p.protocol.set_handshake_crc_mode(mode) {
            Ok(()) => SHIMMER_OK,
            Err(_) => SHIMMER_ERROR_ARGUMENT,
        }
    })
}

/// ABI 28: the checksum mode the handshake turns on, as set_handshake_crc_mode left it: 0, 1 or 2;
/// -1 for a null handle (`LogAndStreamProtocol::handshake_crc_mode`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_handshake_crc_mode(
    p: *mut ShimmerLogAndStream,
) -> i32 {
    with(p, -1, |p| i32::from(p.protocol.handshake_crc_mode()))
}

/// How many frames from the device failed their checksum on this link since `connect`: data
/// packets and in-stream replies, each dropped, and replies to commands, reported but not
/// enforced. A damaged frame counts once. 0 with checksums off, when nothing is checked.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_crc_failures(p: *mut ShimmerLogAndStream) -> u64 {
    with(p, 0, |p| p.protocol.crc_failures())
}

/// Reads the device's whole configuration memory again, from READY, and replaces the held
/// configuration with it (GET_INFOMEM in chunks of 128, then the inquiry): CONFIGURING,
/// INITIALISED, one COMMAND_RESULT (0x8E, saying how many bytes differ from what was held) and
/// READY. Nothing is written. Refused unsent, with its COMMAND_RESULT, on a Shimmer3 before
/// LogAndStream v0.5.4; not READY (streaming), it is refused unsent, as a write is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_configuration(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_configuration(Time::new(monotonic_ms, wall_ms)))
}

/// Sets what the device runs, from READY, by setting commands, not a configuration write
/// (`LogAndStreamProtocol::write_running_settings`): the sampling rate in Hz (not above zero:
/// unchanged), the three bytes of the enabled-sensors bitmap (`sensors_len` 0: unchanged, else 3;
/// the bytes are the configuration's own, 3 to 5), the GSR range 0 to 7 and the internal expansion
/// power 0 or 1 (-1 for either: unchanged). Each is sent only if it differs from what the device
/// runs, then the channels are asked for again: CONFIGURING, INITIALISED, one CONFIGURATION_RESULT
/// and READY. The firmware copies each value into its configuration image, as a SET_INFOMEM write
/// does; the configuration the library holds is not changed (`read_configuration` takes it
/// afresh). Another `sensors_len`, a range or a power outside those fails with
/// SHIMMER_ERROR_ARGUMENT, nothing sent.
///
/// # Safety
/// `sensors` must point at `sensors_len` readable bytes (it may be null if `sensors_len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_running_settings(
    p: *mut ShimmerLogAndStream,
    rate_hz: f64,
    sensors: *const u8,
    sensors_len: u32,
    gsr_range: i32,
    internal_exp_power: i32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(sensor_bytes) = bytes(sensors, sensors_len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let sensors = match sensor_bytes {
        [] => None,
        [a, b, c] => Some([*a, *b, *c]),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    let gsr_range = match gsr_range {
        -1 => None,
        0..=7 => Some(gsr_range as u8),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    let internal_exp_power = match internal_exp_power {
        -1 => None,
        0 | 1 => Some(internal_exp_power == 1),
        _ => return SHIMMER_ERROR_ARGUMENT,
    };
    input(p, |p| {
        p.write_running_settings(
            rate_hz,
            sensors,
            gsr_range,
            internal_exp_power,
            Time::new(monotonic_ms, wall_ms),
        )
    })
}

/// Has the device apply its calibration dump again, from READY (UPD_CALIB_DUMP), then reads the
/// configuration back as a configuration write does: CONFIGURING, INITIALISED, one
/// CONFIGURATION_RESULT (saying how many configuration bytes changed; not complete if the device
/// refused it while logging) and READY. Refused unsent, with its CONFIGURATION_RESULT, on a
/// Shimmer3 before LogAndStream v0.6.7.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_update_calibration_dump(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.update_calibration_dump(Time::new(monotonic_ms, wall_ms))
    })
}

/// Reads `length` bytes of the configuration memory from `offset` (0 its first byte), from READY,
/// in chunks of 128 (GET_INFOMEM), leaving the configuration the handshake read as it is: a
/// COMMAND_RESULT (GET_INFOMEM, 0x8E), and the bytes then `memory_read`. A range outside the
/// configuration, or of no bytes, fails the protocol and is not sent; a firmware without the
/// configuration memory ends with a COMMAND_RESULT at once, not complete.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_configuration_memory(
    p: *mut ShimmerLogAndStream,
    offset: u32,
    length: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.read_configuration_memory(offset as usize, length as usize, now)
    })
}

/// Writes `len` bytes into the configuration memory at `offset`, from READY: the device's
/// configuration with those bytes in it, written and read back as `write_configuration` writes
/// (CONFIGURING, INITIALISED, one CONFIGURATION_RESULT, READY). A range outside the configuration,
/// or of no bytes, fails the protocol; a firmware without the configuration memory ends with a
/// CONFIGURATION_RESULT at once, not complete.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_configuration_memory(
    p: *mut ShimmerLogAndStream,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.write_configuration_memory(offset as usize, bytes, now)
    })
}

/// Reads `length` bytes of the expansion board's memory from host `offset` (0 to 2031, after the
/// board's identity), from READY, in chunks of 128 (GET_DAUGHTER_CARD_MEM): a COMMAND_RESULT
/// (0x69), and the bytes then `memory_read`. A range outside the memory, or of no bytes, fails the
/// protocol and is not sent; a firmware without the commands (a Shimmer3 before LogAndStream
/// v1.00.003) ends with a COMMAND_RESULT at once, not complete.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_expansion_board_memory(
    p: *mut ShimmerLogAndStream,
    offset: u32,
    length: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.read_expansion_board_memory(offset as usize, length as usize, now)
    })
}

/// Writes `len` bytes to the expansion board's memory at host `offset`, from READY, in chunks of
/// 128 (SET_DAUGHTER_CARD_MEM), each acknowledged before the next: a COMMAND_RESULT (0x67), not
/// complete if a chunk was refused (the chunks after it are not sent). Nothing is read back. As
/// the read, for the range and the firmware.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_expansion_board_memory(
    p: *mut ShimmerLogAndStream,
    offset: u32,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        let now = Time::new(monotonic_ms, wall_ms);
        p.write_expansion_board_memory(offset as usize, bytes, now)
    })
}

// --- The SR number (ABI 24) -------------------------------------------------------------------

/// Programs the board's identity, its SR number, from READY (`write_expansion_board`): the whole
/// 16-byte identity page, `[board_id, revision, special_revision, 0xFF × 13]`, as Consensys writes
/// it (the Java driver's ExpansionBoardDetails.generateExpBrdIdArray), by SET_DAUGHTER_CARD_ID
/// (0x64), then read back by GET_DAUGHTER_CARD_ID and taken into the device. A COMMAND_RESULT
/// (0x64), complete only if the board read back is the one written; an ID of 0 or 255 ends with one
/// at once, not complete, saying why, and nothing is sent. A value that is not a byte is
/// SHIMMER_ERROR_ARGUMENT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_write_expansion_board(
    p: *mut ShimmerLogAndStream,
    board_id: u32,
    revision: u32,
    special_revision: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(board) = board_bytes(board_id, revision, special_revision) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.write_expansion_board(board, Time::new(monotonic_ms, wall_ms))
    })
}

/// The three values of a board, each a byte; None if one is not.
pub(crate) fn board_bytes(board_id: u32, revision: u32, special_revision: u32) -> Option<[u8; 3]> {
    Some([
        u8::try_from(board_id).ok()?,
        u8::try_from(revision).ok()?,
        u8::try_from(special_revision).ok()?,
    ])
}

/// The boards a host offers for a hardware version (`expansion_board::boards_for`), each with its
/// name and label NUL-terminated, made once per list. 10 is a Shimmer3R; any other value, a
/// Shimmer3 or a hardware not known, gets the Shimmer3's list.
fn sr_boards(hardware: u32) -> &'static [(BoardChoice, CString, CString)] {
    static SHIMMER3R: OnceLock<Vec<(BoardChoice, CString, CString)>> = OnceLock::new();
    static SHIMMER3: OnceLock<Vec<(BoardChoice, CString, CString)>> = OnceLock::new();
    let shimmer3r = hardware == u32::from(crate::logandstream::model::SHIMMER_3R);
    let list = if shimmer3r { &SHIMMER3R } else { &SHIMMER3 };
    list.get_or_init(|| {
        let of = if shimmer3r {
            Some(crate::logandstream::model::SHIMMER_3R)
        } else {
            None
        };
        expansion_board::boards_for(of)
            .into_iter()
            .map(|c| {
                let name = c_string(c.name);
                let label = c_string(&c.label);
                (c, name, label)
            })
            .collect()
    })
}

/// How many boards a host offers for programming a device of `hardware` (10 a Shimmer3R; any
/// other, the Shimmer3's): the five fourth-generation boards for a Shimmer3R, the Shimmer3's
/// sensor boards otherwise, never a dock or the Span (log-and-stream-common
/// `docs/SHIMMER3_BOARD_REVISIONS.md`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sr_board_count(hardware: u32) -> u32 {
    sr_boards(hardware).len() as u32
}

/// Board `i`'s SR number (its ID), in SR order; -1 out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sr_board_id(hardware: u32, i: u32) -> i32 {
    sr_boards(hardware)
        .get(i as usize)
        .map_or(-1, |(c, _, _)| i32::from(c.id))
}

/// Board `i`'s name, e.g. "ECG/EMG/Resp" (ShimmerVerDetails.mMapOfShimmerHardware); null out of
/// range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sr_board_name(
    hardware: u32,
    i: u32,
) -> *const c_char {
    sr_boards(hardware)
        .get(i as usize)
        .map_or(ptr::null(), |(_, name, _)| name.as_ptr())
}

/// Board `i`'s label, e.g. "ECG/EMG/Resp (SR47)", as Consensys lists the boards; null out of
/// range. It lasts as long as the library.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sr_board_label(
    hardware: u32,
    i: u32,
) -> *const c_char {
    sr_boards(hardware)
        .get(i as usize)
        .map_or(ptr::null(), |(_, _, label)| label.as_ptr())
}

/// The bytes the last complete read by address read (`read_configuration_memory`,
/// `read_expansion_board_memory`); null with `*len` 0 before one. Valid until the next call to
/// this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_memory_read(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| match p.protocol.memory_read() {
        Some(read) => {
            p.current_memory_read = read.bytes.clone();
            *len = p.current_memory_read.len() as u32;
            p.current_memory_read.as_ptr()
        }
        None => ptr::null(),
    })
}

/// What the last complete read by address was, `count` (2) values: its command (GET_INFOMEM 0x8E
/// for the configuration memory, GET_DAUGHTER_CARD_MEM 0x69 for the expansion board's) and the
/// offset it was read from, as the call gave it. Null with `*count` 0 before one. Valid until the
/// next call to this function.
///
/// # Safety
/// `count` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_memory_read_values(
    p: *mut ShimmerLogAndStream,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| match p.protocol.memory_read() {
        Some(read) => {
            p.current_memory_values = [f64::from(read.command), read.offset as f64];
            *count = 2;
            p.current_memory_values.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Writes configuration bytes the host built, from READY, on any LogAndStream release. Where the
/// release has configuration memory this is `write_configuration`. On a Shimmer3 before
/// LogAndStream v0.5.4 the bytes are the settings `config_new_from_older_device` edits, and each
/// setting that changed goes out by its own command, as the Java driver's configureFromClone
/// writes such a release, then an INQUIRY reads them back: CONFIGURING, INITIALISED, one
/// CONFIGURATION_RESULT and READY. A refusal (NACK) ends the commands there, with a result that
/// is not complete; bytes that change what no command carries end with one at once, not complete,
/// and nothing is sent; bytes of another length fail the protocol.
///
/// # Safety
/// `data` must point at `len` readable bytes (it may be null if `len` is 0).
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_configure(
    p: *mut ShimmerLogAndStream,
    data: *const u8,
    len: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(bytes) = bytes(data, len) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.configure(bytes, Time::new(monotonic_ms, wall_ms)))
}

// --- The SD card (ABI 14) ---------------------------------------------------------------------

/// The SD card's free and total space (sd_free_space): an SD_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_free_space(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.sd_free_space(Time::new(monotonic_ms, wall_ms)))
}

/// Up to 16 entries of the directory at `path` (UTF-8), from the `start`th: an SD_RESULT with them.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_list_directory(
    p: *mut ShimmerLogAndStream,
    path: *const c_char,
    start: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Some(path), Ok(start)) = (host_str(path), u16::try_from(start)) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.sd_list_directory(path, start, Time::new(monotonic_ms, wall_ms))
    })
}

/// A file's or directory's size and date: an SD_RESULT with it as its one entry.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_file_info(
    p: *mut ShimmerLogAndStream,
    path: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(path) = host_str(path) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.sd_file_info(path, Time::new(monotonic_ms, wall_ms)))
}

/// Deletes a file or an empty directory inside data/: an SD_RESULT.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_delete(
    p: *mut ShimmerLogAndStream,
    path: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(path) = host_str(path) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| p.sd_delete(path, Time::new(monotonic_ms, wall_ms)))
}

/// Downloads a file from `offset` to its end: SD_DATA events, then an SD_RESULT.
///
/// # Safety
/// `path` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_download(
    p: *mut ShimmerLogAndStream,
    path: *const c_char,
    offset: u64,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let Some(path) = host_str(path) else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    input(p, |p| {
        p.sd_download(path, offset, Time::new(monotonic_ms, wall_ms))
    })
}

/// Stops a download under way; nothing if none is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_abort(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.sd_abort(Time::new(monotonic_ms, wall_ms)))
}

/// The current SD_RESULT's entries: a listing's, or a file's details' one; 0 for another event.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_entry_count(
    p: *mut ShimmerLogAndStream,
) -> u32 {
    with(p, 0, |p| p.events.current_sd_names.len() as u32)
}

/// Entry `i`'s name (a listing's) or path (a file's details'); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sd_entry_name(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        p.events
            .current_sd_names
            .get(i as usize)
            .map_or(ptr::null(), |n| n.as_ptr())
    })
}

/// Entry `i`'s `count` (4) values: 1 for a directory (else 0), 1 if its name was cut, its size in
/// bytes, and when it was last written, in milliseconds since the Unix epoch (0 if it has no
/// date). Null if out of range.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_entry_values(
    p: *mut ShimmerLogAndStream,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| match p.events.current_sd_entries.get(i as usize) {
        Some(v) => {
            *count = 4;
            v.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Where a file downloaded from `card_path` goes for Consensys to import it:
/// `<import_stamp>/<this device's MAC, 12 lower-case hex digits>/<card_path>` (the session
/// folder's device name, else Unknown_Shimmer, without a MAC). `import_stamp` is the host's local
/// time as yyyy-MM-dd_HH.mm.ss. Null for a null string, and for a card path that would leave the
/// host's folder (`sd_transfer::local_path_problem`: `..`, an empty name, a `\` or a `:` in one,
/// and the like), for which a host writes no file. Valid until the next call to this function.
///
/// # Safety
/// `card_path` and `import_stamp` must be null or NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_sd_backup_path(
    p: *mut ShimmerLogAndStream,
    card_path: *const c_char,
    import_stamp: *const c_char,
) -> *const c_char {
    let (Some(card_path), Some(stamp)) = (host_str(card_path), host_str(import_stamp)) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        let mac = p.protocol.model().mac_address();
        match crate::logandstream::sd_transfer::backup_path(card_path, mac.as_deref(), stamp) {
            Some(path) => {
                p.current_backup_path = c_string(&path);
                p.current_backup_path.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

// --- The device's names (ABI 15) ----------------------------------------------------------------

/// Reads the device's name record (read_names): a NAMES_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_read_names(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.read_names(Time::new(monotonic_ms, wall_ms)))
}

/// Writes the device's names (write_names), each UTF-8: a NAMES_RESULT once read back.
///
/// # Safety
/// Each name must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_write_names(
    p: *mut ShimmerLogAndStream,
    bt_classic: *const c_char,
    ble: *const c_char,
    usb_product: *const c_char,
    usb_manufacturer: *const c_char,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    let (Some(c), Some(b), Some(u), Some(m)) =
        (host_str(bt_classic), host_str(ble), host_str(usb_product), host_str(usb_manufacturer))
    else {
        return SHIMMER_ERROR_ARGUMENT;
    };
    let names = Names {
        bt_classic: c.into(),
        ble: b.into(),
        usb_product: u.into(),
        usb_manufacturer: m.into(),
    };
    input(p, |p| p.write_names(&names, Time::new(monotonic_ms, wall_ms)))
}

/// Writes this hardware's stock names (restore_stock_names): a NAMES_RESULT once read back.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_restore_stock_names(
    p: *mut ShimmerLogAndStream,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| p.restore_stock_names(Time::new(monotonic_ms, wall_ms)))
}

/// Arms (`arm` non-zero) or disarms the reboot on disconnect: a COMMAND_RESULT.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_set_reboot_on_disconnect(
    p: *mut ShimmerLogAndStream,
    arm: u32,
    monotonic_ms: u64,
    wall_ms: u64,
) -> i32 {
    input(p, |p| {
        p.set_reboot_on_disconnect(arm != 0, Time::new(monotonic_ms, wall_ms))
    })
}

/// A name of the record last read (SHIMMER_NAME_*), as far as it could be read; null before a
/// record has been read, or for another field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_names(
    p: *mut ShimmerLogAndStream,
    field: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        let (Some(record), Some(f)) = (p.protocol.names(), NameField::from_index(field)) else {
            return ptr::null();
        };
        p.current_names[f as usize] = c_string(record.names.get(f));
        p.current_names[f as usize].as_ptr()
    })
}

/// 1 if the record last read is one the firmware takes, 0 if not, -1 before one has been read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_names_valid(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| {
        p.protocol.names().map_or(-1, |r| i32::from(r.valid))
    })
}

/// `names_platform`'s and `dock_names_platform`'s codes (ABI 47): `names::PLATFORM_*`.
pub const SHIMMER_LOGANDSTREAM_NAME_PLATFORM_UNKNOWN: i32 = names::PLATFORM_UNKNOWN as i32;
pub const SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3: i32 = names::PLATFORM_SHIMMER3 as i32;
pub const SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R: i32 = names::PLATFORM_SHIMMER3R as i32;
pub const SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER4_SDK: i32 = names::PLATFORM_SHIMMER4_SDK as i32;

/// ABI 47. The platform that wrote the record last read (`SHIMMER_LOGANDSTREAM_NAME_PLATFORM_*`: 0 unknown, 1
/// Shimmer3, 2 Shimmer3R, 3 the Shimmer4 SDK), as the record's flags give it, whether the record is
/// valid or not: recorded by the firmware that wrote the names, never enforced. -1 before a record
/// has been read.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_names_platform(
    p: *mut ShimmerLogAndStream,
) -> i32 {
    with(p, -1, |p| {
        p.protocol.names().map_or(-1, |r| i32::from(r.platform))
    })
}

/// The most characters of a name this device carries; -1 for another field.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_name_limit(
    p: *mut ShimmerLogAndStream,
    field: u32,
) -> i32 {
    with(p, -1, |p| {
        NameField::from_index(field).map_or(-1, |f| {
            names::name_limit(f, known_hardware(&p.protocol)) as i32
        })
    })
}

/// Why `text` cannot be the name `field` on this device; null if it can, or for a null string or
/// another field. Valid until the next of these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_name_problem(
    p: *mut ShimmerLogAndStream,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        match names::name_problem(f, text, known_hardware(&p.protocol)) {
            Some(why) => {
                p.current_name_text = c_string(&why);
                p.current_name_text.as_ptr()
            }
            None => ptr::null(),
        }
    })
}

/// The name `text` makes on this device, its MAC's last four hex digits added as its firmware adds
/// them (XXXX before the MAC is known); null for a null string or another field. Valid until the
/// next of these name calls.
///
/// # Safety
/// `text` must be null or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_name_preview(
    p: *mut ShimmerLogAndStream,
    field: u32,
    text: *const c_char,
) -> *const c_char {
    let (Some(f), Some(text)) = (NameField::from_index(field), host_str(text)) else {
        return ptr::null();
    };
    with(p, ptr::null(), |p| {
        let mac = p.protocol.model().mac_address();
        let name = names::advertised_name(f, text, mac.as_deref(), known_hardware(&p.protocol));
        p.current_name_text = c_string(&name);
        p.current_name_text.as_ptr()
    })
}

/// This hardware's stock name `field` (a Shimmer3's before the handshake); null for another field.
/// Valid until the next of these name calls.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_stock_name(
    p: *mut ShimmerLogAndStream,
    field: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| match NameField::from_index(field) {
        Some(f) => {
            let stock = names::stock_names(p.protocol.model().hardware_version);
            p.current_name_text = c_string(stock.get(f));
            p.current_name_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// The device's hardware once the handshake has read it.
pub(crate) fn known_hardware(p: &LogAndStreamProtocol) -> Option<u8> {
    let hw = p.model().hardware_version;
    (hw == crate::logandstream::model::SHIMMER_3 || hw == crate::logandstream::model::SHIMMER_3R)
        .then_some(hw)
}

// --- Queries ----------------------------------------------------------------------------------

/// DISCONNECTED 0, CONNECTING 1, READY 2, STARTING 3, STREAMING 4, STOPPING 5, FAILED 6, TESTING 7,
/// CONFIGURING 8, FACTORY_TESTING 9, TRANSFERRING 10; or an error code.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_state(p: *mut ShimmerLogAndStream) -> i32 {
    if p.is_null() {
        return SHIMMER_ERROR_ARGUMENT;
    }
    with(p, SHIMMER_ERROR_INTERNAL, |p| {
        state_code(p.protocol.state())
    })
}

/// When to call `tick` next, on the monotonic clock; -1 if nothing is pending.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_next_deadline(p: *mut ShimmerLogAndStream) -> i64 {
    with(p, -1, |p| {
        p.protocol.next_deadline().map_or(-1, |d| d as i64)
    })
}

/// The sampling rate in Hz, from the handshake; NaN before.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_sampling_rate(p: *mut ShimmerLogAndStream) -> f64 {
    with(p, f64::NAN, |p| p.protocol.sampling_rate())
}

/// How many values each sample has; 0 until the handshake has read the channel list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_channel_count(p: *mut ShimmerLogAndStream) -> u32 {
    with(p, 0, |p| p.protocol.channels().len() as u32)
}

/// The configuration bytes the device holds, as the handshake or the last write read them back;
/// null with `*len` 0 before they are read. Valid until the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_configuration(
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

/// Copies `bytes`, if any, into `held` and returns a pointer to them, `*len` their count; null with
/// `*len` 0 for none. An empty slice gives a pointer that is not null, with `*len` 0.
fn held_bytes(bytes: Option<&[u8]>, held: &mut Vec<u8>, len: &mut u32) -> *const u8 {
    match bytes {
        Some(bytes) => {
            held.clear();
            held.extend_from_slice(bytes);
            *len = held.len() as u32;
            held.as_ptr()
        }
        None => ptr::null(),
    }
}

/// The device's calibration dump as the protocol last read it, by the handshake or by the
/// read-back after a configuration, ExG, calibration or dump write: its two length bytes, then as
/// many as they say, as the device sent them. Null with `*len` 0 while no complete dump is held: a
/// release without the calibration dump, before the handshake reads it, while a write's read-back
/// is under way, and a dump whose length reads 0xFFFF (erased) or more than is read. Valid until
/// the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_dump(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(
            p.protocol.calibration_dump(),
            &mut p.current_calibration_dump,
            len,
        )
    })
}

/// The last inquiry reply's payload, after its opcode (0x02) and without the link's checksum: the
/// divider (2 bytes, LSB first), the sensors' configuration bytes (4 on a Shimmer3, 7 on a
/// Shimmer3R), the channel count, the buffer size, then the channel IDs in packet order. Null with
/// `*len` 0 before an inquiry is answered. Valid until the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_inquiry_response(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(p.protocol.inquiry_response(), &mut p.current_inquiry, len)
    })
}

/// The last inquiry reply's channel IDs, one byte each, in packet order; for a device with no
/// sensor on, none (`*len` 0, the pointer not null). Null with `*len` 0 before an inquiry is
/// answered. Valid until the next call to this function.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_inquiry_channel_ids(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(
            p.protocol.inquiry_channel_ids(),
            &mut p.current_inquiry_channel_ids,
            len,
        )
    })
}

/// The status bytes of the last status the device sent (a reply to GET_STATUS, or one it pushed),
/// as received, without the frame's ACK, 0x8A and 0x71 or the link's checksum: 1 on a Shimmer3,
/// 2 on a Shimmer3R from LogAndStream v1.00.024. Null with `*len` 0 before a status. Valid until
/// the next call to this function. The latest status received as of the last input call, not
/// necessarily the STATUS event being handled: with two statuses in one receive, it is already the
/// second's while the first's event is handled; so is `status_pushed`.
///
/// # Safety
/// `len` must point at a writable u32.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_status_bytes(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| {
        held_bytes(p.protocol.status_bytes(), &mut p.current_status_bytes, len)
    })
}

/// Whether the last status was pushed unasked: 1 pushed, 0 the reply to a GET_STATUS the core
/// sent, -1 before a status (or for a null handle). Taken by when it came: a status that arrives
/// while a GET_STATUS is awaited is its reply, one that arrives when none is awaited is pushed
/// (`LogAndStreamProtocol::status_pushed`).
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_status_pushed(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| match p.protocol.status_pushed() {
        Some(pushed) => i32::from(pushed),
        None => -1,
    })
}

/// How many runs of configuration bytes the firmware rewrites itself on a write: the Bluetooth MAC
/// address and the SD configuration-file flag, for the device's layout (a Shimmer3's or a
/// Shimmer3R's). 0 before the handshake says which device this is.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_rewritten_range_count(
    p: *mut ShimmerLogAndStream,
) -> u32 {
    with(p, 0, |p| {
        p.protocol.model().config_rewritten_bytes().len() as u32
    })
}

/// Run `i` of those bytes: its first byte's offset in the configuration; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_rewritten_range_start(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> i32 {
    with(p, -1, |p| rewritten_range(p, i, |r| r.start as i32))
}

/// Run `i` of those bytes: how many bytes it covers; -1 if `i` is out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_rewritten_range_length(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> i32 {
    with(p, -1, |p| rewritten_range(p, i, |r| r.length as i32))
}

/// Run `i` of those bytes: the bits of each byte that are the firmware's (0xFF the whole byte), so
/// a read-back that differs from what was written only in them is not a fault; -1 if `i` is out of
/// range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_config_rewritten_range_mask(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> i32 {
    with(p, -1, |p| rewritten_range(p, i, |r| i32::from(r.mask)))
}

fn rewritten_range(
    p: &ShimmerLogAndStream,
    i: u32,
    f: impl FnOnce(&crate::logandstream::model::RewrittenBytes) -> i32,
) -> i32 {
    p.protocol
        .model()
        .config_rewritten_bytes()
        .get(i as usize)
        .map_or(-1, f)
}

/// A `SHIMMER_DEVICE_` item: what the handshake read of the device's hardware, firmware and
/// expansion board. -1 before it has read the configuration (the last of them), or for an unknown
/// item.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_device(
    p: *mut ShimmerLogAndStream,
    item: i32,
) -> i32 {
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
            SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID => m.expansion_board[0] as i32,
            SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION => m.expansion_board[1] as i32,
            SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL => m.expansion_board[2] as i32,
            _ => -1,
        }
    })
}

/// The device's Bluetooth MAC address from its configuration, as the Java driver gives it: 12
/// upper-case hex digits, e.g. "E747AA7D2F31". Null before the handshake has read the
/// configuration, and for a unit not provisioned (all 0xFF). Valid until the next call to this
/// function.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_mac_address(
    p: *mut ShimmerLogAndStream,
) -> *const c_char {
    with(p, ptr::null(), |p| match p.protocol.model().mac_address() {
        Some(mac) => {
            p.current_mac_address = c_string(&mac);
            p.current_mac_address.as_ptr()
        }
        None => ptr::null(),
    })
}

// --- The device's calibrations (ABI 13) -----------------------------------------------------

/// How many calibrations the device has: one for every inertial sensor and range, by sensor ID
/// then range, as the calibration dump orders them; what the handshake read (the calibration dump,
/// and the configuration's blocks for the ranges in use) over each sensor's defaults. 0 before the
/// handshake. It lists them afresh; the other calibration_ functions read that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_count(
    p: *mut ShimmerLogAndStream,
) -> u32 {
    with(p, 0, |p| {
        p.calibrations = if p.protocol.model().channels().is_empty() {
            Vec::new()
        } else {
            p.protocol.model().calibration_views()
        };
        p.calibrations.len() as u32
    })
}

/// Calibration `i`'s sensor ID, the calibration dump's, as write_calibration takes it; -1 if out
/// of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_sensor_id(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> i32 {
    with(p, -1, |p| {
        p.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.sensor_id))
    })
}

/// Calibration `i`'s range, as write_calibration takes it; -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_range(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> i32 {
    with(p, -1, |p| {
        p.calibrations
            .get(i as usize)
            .map_or(-1, |c| i32::from(c.range))
    })
}

/// Calibration `i`'s sensor, as config_sensor_key names it ("accel_ln", "gyro", "accel_wr", "mag",
/// "alt_accel", "alt_mag"); null if out of range. Valid until the next calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_sensor_key(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| match p.calibrations.get(i as usize) {
        Some(c) => {
            p.current_calibration_text = c_string(c.sensor_key);
            p.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s range, as the configuration's range setting labels it ("+/- 250dps", "± 2g");
/// null if out of range. Valid until the next calibration_ text call.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_range_label(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| match p.calibrations.get(i as usize) {
        Some(c) => {
            p.current_calibration_text = c_string(&c.range_label);
            p.current_calibration_text.as_ptr()
        }
        None => ptr::null(),
    })
}

/// Calibration `i`'s values, `count` (33) doubles: the calibration in force (the device's own,
/// each part where the device gave it, else the default), then the defaults, each the offset (3),
/// the sensitivity (3) and the alignment (9, row by row), write_calibration's order; then 1 if all
/// of the device's own is in force (else 0), where it was read (SHIMMER_CALIBRATION_FROM_*), and
/// when it was calibrated, in milliseconds since the Unix epoch (0 if undated). Null if out of
/// range. Valid until the next call to this function.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_calibration_values(
    p: *mut ShimmerLogAndStream,
    i: u32,
    count: *mut u32,
) -> *const f64 {
    let Some(count) = count.as_mut() else {
        return ptr::null();
    };
    *count = 0;
    with(p, ptr::null(), |p| match p.calibrations.get(i as usize) {
        Some(c) => {
            p.current_calibration_values = calibration_values(c);
            *count = p.current_calibration_values.len() as u32;
            p.current_calibration_values.as_ptr()
        }
        None => ptr::null(),
    })
}

/// A calibration's 33 values, in calibration_values' order.
pub(crate) fn calibration_values(c: &CalibrationView) -> Vec<f64> {
    let mut v = Vec::with_capacity(33);
    v.extend(c.in_force);
    v.extend(c.defaults);
    v.extend([
        f64::from(u8::from(c.own)),
        f64::from(c.source),
        c.calib_time_ms as f64,
    ]);
    v
}

/// Channel `i`'s name, e.g. "Accel_LN_X"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_channel_name(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| p.events.channel_name(i))
}

/// Channel `i`'s units, e.g. "m/(s^2)"; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_channel_units(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| p.events.channel_units(i))
}

/// Channel `i`'s format: 0 calibrated, 1 raw (as the device sent it); -1 if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_channel_format(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> i32 {
    with(p, -1, |p| format_code(p.protocol.channels(), i))
}

// --- What to tell a person about the device's calibrations (ABI 30) ----------------------------

/// How many warnings the device's calibrations call for (`DeviceModel::calibration_warnings`): a
/// Shimmer3 whose own low-noise accel calibration is the pre-2025 default (offset 2253, sensitivity
/// 92, the Kionix alignment), which reads about 17 % high. The record stays in force, so decoded
/// values are unchanged; a host shows the warning, once a connection. Found afresh by this call
/// from what the handshake read, so 0 before it; the other calibration_warning_ functions read
/// that list.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_warning_count(
    p: *mut ShimmerLogAndStream,
) -> u32 {
    with(p, 0, |p| {
        p.calibration_warnings = p.protocol.model().calibration_warnings();
        p.calibration_warnings.len() as u32
    })
}

/// Warning `i`'s key, as calibration_warning_count last found them, stable for a host to tell them
/// apart ("stale_ln_accel_default"); null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_warning_key(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        warning_text(&p.calibration_warnings, i, CalibrationWarning::key)
    })
}

/// Warning `i`'s message, what to tell a person; null if out of range.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_calibration_warning(
    p: *mut ShimmerLogAndStream,
    i: u32,
) -> *const c_char {
    with(p, ptr::null(), |p| {
        warning_text(&p.calibration_warnings, i, CalibrationWarning::message)
    })
}

/// A warning's key or message, as a string that lasts as long as the library; null if out of range.
pub(crate) fn warning_text(
    warnings: &[CalibrationWarning],
    i: u32,
    part: fn(CalibrationWarning) -> &'static str,
) -> *const c_char {
    warnings.get(i as usize).map_or(ptr::null(), |w| leaked_c_str(part(*w)))
}

// --- Output -----------------------------------------------------------------------------------

/// The next write to send to the device, as one write, or null if there is none; its length in
/// `len`. Writes come in the order they must be sent.
///
/// # Safety
/// `len` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_next_write(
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
pub extern "C" fn shimmer_host_core_logandstream_next_event(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, SHIMMER_EVENT_NONE, |p| p.events.next())
}

/// The current STATE_CHANGED event's new state (as `shimmer_host_core_logandstream_state`); -1 otherwise.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_event_state(p: *mut ShimmerLogAndStream) -> i32 {
    with(p, -1, |p| match &p.events.current {
        Some(Event::StateChanged(s)) => state_code(*s),
        _ => -1,
    })
}

/// The current event's text, UTF-8: INITIALISED's summary, ERROR's and DISCARDED's message,
/// LINK_LOST's reason, DATA_RATE_RESULT's figures or why the test ended early,
/// CONFIGURATION_RESULT's message, and BATTERY's and STATUS's summary. Null for other events.
#[no_mangle]
pub extern "C" fn shimmer_host_core_logandstream_event_text(
    p: *mut ShimmerLogAndStream,
) -> *const c_char {
    with(p, ptr::null(), |p| p.events.text())
}

/// The current event's values, `count` of them; null for events without. A SAMPLE's are one per
/// channel, in channel order. DATA_RATE_PROGRESS's and DATA_RATE_RESULT's are seven: bytes, elapsed
/// ms, KiB/s, packets, missing packets, dropped bytes, and complete (1 or 0; always 0 in progress).
/// CONFIGURATION_RESULT's are two: complete (1 or 0) and the sampling rate afterwards. BATTERY's
/// are three: volts, percent (-1 if not known) and the charger's status byte. STATUS's are eleven
/// (nine before ABI 22), each 1 or 0: docked, sensing, RTC set, SD logging, streaming, SD card
/// present, SD error, red LED on, USB plugged in, audio recording and audio fault (the last three
/// each -1 if the firmware does not say). The event channel's and audio recording's events (ABI
/// 22) say theirs where each is defined.
///
/// # Safety
/// `count` must be a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn shimmer_host_core_logandstream_event_values(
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
pub unsafe extern "C" fn shimmer_host_core_logandstream_event_packet(
    p: *mut ShimmerLogAndStream,
    len: *mut u32,
) -> *const u8 {
    let Some(len) = len.as_mut() else {
        return ptr::null();
    };
    *len = 0;
    with(p, ptr::null(), |p| p.events.packet(len))
}
