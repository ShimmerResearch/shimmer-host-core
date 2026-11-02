//! The C ABI (include/shimmer_logandstream.h), called as a C host would: every conformance trace is
//! replayed through it and must come out the same, line for line, the protocol's through a
//! protocol and the SD data files' through a reader. This is the reference trace interpreter that
//! each language's binding mirrors (see conformance/README.md).

mod common;

use std::ffi::{CStr, CString};
use std::fs;

use common::{bits, hex, SD_TRACE_HEADER, TRACE_HEADER};
use shimmer_logandstream::configure::Configuration;
use shimmer_logandstream::ffi::*;
use shimmer_logandstream::verisense::message::{
    crc16_ccitt, encode, Message, MessageAssembler, Received,
};
use shimmer_logandstream::verisense::operational_config::OperationalConfig;
use shimmer_logandstream::verisense::payloads::{
    LogEvent, ProductionConfig, RecordBufferDetails, RwcSchedule, StatusPayload, TimePayload,
};
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn text(ptr: *const std::ffi::c_char) -> String {
    assert!(!ptr.is_null());
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_string()
}

const STATES: [&str; 10] = [
    "DISCONNECTED",
    "CONNECTING",
    "READY",
    "STARTING",
    "STREAMING",
    "STOPPING",
    "FAILED",
    "TESTING",
    "CONFIGURING",
    "FACTORY_TESTING",
];

unsafe fn values(p: *mut ShimmerLogAndStream) -> Vec<f64> {
    let mut count = 0;
    let values = shimmer_logandstream_event_values(p, &mut count);
    std::slice::from_raw_parts(values, count as usize).to_vec()
}

/// Everything one call produced, in the trace's form: writes, events, the next deadline.
fn drain(p: *mut ShimmerLogAndStream) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            let mut len = 0;
            let w = shimmer_logandstream_next_write(p, &mut len);
            if w.is_null() {
                break;
            }
            lines.push(format!(
                "write\t{}",
                hex(std::slice::from_raw_parts(w, len as usize))
            ));
        }
        loop {
            match shimmer_logandstream_next_event(p) {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_STATE_CHANGED => {
                    let state = shimmer_logandstream_event_state(p);
                    lines.push(format!("event\tstate\t{}", STATES[state as usize]));
                }
                SHIMMER_EVENT_INITIALISED => {
                    lines.push(format!(
                        "event\tinitialised\t{}",
                        text(shimmer_logandstream_event_text(p))
                    ));
                    for i in 0..shimmer_logandstream_channel_count(p) {
                        let format =
                            ["CAL", "UNCAL"][shimmer_logandstream_channel_format(p, i) as usize];
                        let units = text(shimmer_logandstream_channel_units(p, i));
                        let name = text(shimmer_logandstream_channel_name(p, i));
                        lines.push(format!("channel\t{}\t{}\t{}", format, units, name));
                    }
                }
                SHIMMER_EVENT_SAMPLE => {
                    let mut len = 0;
                    let sample = bits(&values(p));
                    let packet = shimmer_logandstream_event_packet(p, &mut len);
                    let packet = hex(std::slice::from_raw_parts(packet, len as usize));
                    lines.push(format!("event\tsample\t{}\t{}", packet, sample));
                }
                SHIMMER_EVENT_DATA_RATE_PROGRESS => {
                    lines.push(format!("event\trateprogress\t{}", bits(&values(p))));
                }
                SHIMMER_EVENT_DATA_RATE_RESULT => {
                    lines.push(format!(
                        "event\trateresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_CONFIGURATION_RESULT => {
                    lines.push(format!(
                        "event\tconfigresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_BATTERY => {
                    lines.push(format!(
                        "event\tbattery\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_STATUS => {
                    lines.push(format!(
                        "event\tstatus\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_REAL_TIME_CLOCK => {
                    lines.push(format!("event\tclock\t{}", bits(&values(p))));
                }
                SHIMMER_EVENT_LOGGING_RESULT => {
                    lines.push(format!(
                        "event\tloggingresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_FACTORY_TEST_RESULT => {
                    lines.push(format!(
                        "event\tfactorytest\t{}\t{}",
                        bits(&values(p)),
                        hex(text(shimmer_logandstream_event_text(p)).as_bytes())
                    ));
                }
                SHIMMER_EVENT_COMMAND_RESULT => {
                    lines.push(format!(
                        "event\tcommandresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_logandstream_event_text(p))
                    ));
                }
                kind => {
                    let name = match kind {
                        SHIMMER_EVENT_ERROR => "error",
                        SHIMMER_EVENT_DISCARDED => "discarded",
                        SHIMMER_EVENT_LINK_LOST => "linklost",
                        _ => panic!("unknown event kind {}", kind),
                    };
                    lines.push(format!(
                        "event\t{}\t{}",
                        name,
                        text(shimmer_logandstream_event_text(p))
                    ));
                }
            }
        }
        lines.push(match shimmer_logandstream_next_deadline(p) {
            -1 => "deadline\tnone".to_string(),
            d => format!("deadline\t{}", d),
        });
    }
    lines
}

/// Makes one trace call (its line, split at the tabs) through the ABI.
fn make_call(p: *mut ShimmerLogAndStream, call: &[&str]) -> i32 {
    let (mono, wall): (u64, u64) = (call[2].parse().unwrap(), call[3].parse().unwrap());
    unsafe {
        match call[1] {
            "connect" => shimmer_logandstream_connect(p, mono, wall),
            "receive" => {
                let data = unhex(call[4]);
                shimmer_logandstream_receive(p, data.as_ptr(), data.len() as u32, mono, wall)
            }
            "tick" => shimmer_logandstream_tick(p, mono, wall),
            "start" => shimmer_logandstream_start_streaming(p, mono, wall),
            "stop" => shimmer_logandstream_stop_streaming(p, mono, wall),
            "ratetest" => {
                shimmer_logandstream_start_data_rate_test(p, call[4].parse().unwrap(), mono, wall)
            }
            "samplingrate" => shimmer_logandstream_set_sampling_rate(
                p,
                f64::from_bits(u64::from_str_radix(call[4], 16).unwrap()),
                mono,
                wall,
            ),
            "writeconfig" => {
                let data = unhex(call[4]);
                shimmer_logandstream_write_configuration(
                    p,
                    data.as_ptr(),
                    data.len() as u32,
                    mono,
                    wall,
                )
            }
            "writeexg" => {
                let data = unhex(call[4]);
                shimmer_logandstream_write_exg_registers(
                    p,
                    data.as_ptr(),
                    data.len() as u32,
                    mono,
                    wall,
                )
            }
            "writecalibration" => {
                let values: Vec<f64> = call[6]
                    .split(' ')
                    .map(|v| f64::from_bits(u64::from_str_radix(v, 16).unwrap()))
                    .collect();
                shimmer_logandstream_write_calibration(
                    p,
                    call[4].parse().unwrap(),
                    call[5].parse().unwrap(),
                    values[0..3].as_ptr(),
                    values[3..6].as_ptr(),
                    values[6..15].as_ptr(),
                    mono,
                    wall,
                )
            }
            "readclock" => shimmer_logandstream_read_real_time_clock(p, mono, wall),
            "setclock" => shimmer_logandstream_set_real_time_clock(p, mono, wall),
            "startlogging" => shimmer_logandstream_start_logging(p, mono, wall),
            "stoplogging" => shimmer_logandstream_stop_logging(p, mono, wall),
            "factorytest" => {
                shimmer_logandstream_start_factory_test(p, call[4].parse().unwrap(), mono, wall)
            }
            "readbtversion" => shimmer_logandstream_read_bluetooth_module_version(p, mono, wall),
            "toggleled" => shimmer_logandstream_toggle_led(p, mono, wall),
            "updatesdlogconfig" => shimmer_logandstream_update_sd_log_config(p, mono, wall),
            // A query: its answer is the line `replay` reads first.
            "macaddress" => SHIMMER_OK,
            "readbattery" => shimmer_logandstream_read_battery(p, mono, wall),
            "readstatus" => shimmer_logandstream_read_status(p, mono, wall),
            "linklost" => {
                let reason = CString::new(call[4]).unwrap();
                shimmer_logandstream_link_lost(p, reason.as_ptr(), mono, wall)
            }
            other => panic!("unknown call {}", other),
        }
    }
}

/// Replays one trace: each call is made through the ABI, and what it produced must be the
/// trace's lines up to the next call.
fn replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], TRACE_HEADER, "{}", name);
    let p = shimmer_logandstream_new();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let rc = make_call(p, &call);
        assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let mut got = Vec::new();
        if call[1] == "macaddress" {
            let mac = shimmer_logandstream_mac_address(p);
            let mac = if mac.is_null() {
                "none".into()
            } else {
                text(mac)
            };
            got.push(format!("macaddress\t{}", mac));
        }
        got.extend(drain(p));
        let expected: Vec<String> = lines[i + 1..end].iter().map(|l| l.to_string()).collect();
        assert_eq!(
            got,
            expected,
            "{}: the output of the call on line {}",
            name,
            i + 1
        );
        i = end;
    }
    unsafe { shimmer_logandstream_free(p) };
}

/// What one call into an SD data file's reader produced, in the trace's form: its events, then
/// the records read so far.
fn sd_drain(f: *mut ShimmerSdDataFile) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            match shimmer_logandstream_sd_data_file_next_event(f) {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_INITIALISED => {
                    lines.push(format!(
                        "event\tinitialised\t{}",
                        text(shimmer_logandstream_sd_data_file_event_text(f))
                    ));
                    for i in 0..shimmer_logandstream_sd_data_file_channel_count(f) {
                        let format = ["CAL", "UNCAL"]
                            [shimmer_logandstream_sd_data_file_channel_format(f, i) as usize];
                        let units = text(shimmer_logandstream_sd_data_file_channel_units(f, i));
                        let name = text(shimmer_logandstream_sd_data_file_channel_name(f, i));
                        lines.push(format!("channel\t{}\t{}\t{}", format, units, name));
                    }
                }
                SHIMMER_EVENT_SAMPLE => {
                    let (mut count, mut len) = (0, 0);
                    let values = shimmer_logandstream_sd_data_file_event_values(f, &mut count);
                    let values = std::slice::from_raw_parts(values, count as usize);
                    let packet = shimmer_logandstream_sd_data_file_event_packet(f, &mut len);
                    let packet = std::slice::from_raw_parts(packet, len as usize);
                    lines.push(format!("event\tsample\t{}\t{}", hex(packet), bits(values)));
                }
                kind => {
                    let name = match kind {
                        SHIMMER_EVENT_ERROR => "error",
                        SHIMMER_EVENT_DISCARDED => "discarded",
                        _ => panic!("an SD data file has no event kind {}", kind),
                    };
                    lines.push(format!(
                        "event\t{}\t{}",
                        name,
                        text(shimmer_logandstream_sd_data_file_event_text(f))
                    ));
                }
            }
        }
        lines.push(format!(
            "records\t{}\t{}",
            shimmer_logandstream_sd_data_file_records(f),
            shimmer_logandstream_sd_data_file_dropped_records(f)
        ));
    }
    lines
}

/// Replays one SD data file's trace through a reader.
fn sd_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], SD_TRACE_HEADER, "{}", name);
    let f = shimmer_logandstream_sd_data_file_new();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let rc = unsafe {
            match call[1] {
                "receive" => {
                    let data = unhex(call[2]);
                    shimmer_logandstream_sd_data_file_receive(f, data.as_ptr(), data.len() as u32)
                }
                "finish" => shimmer_logandstream_sd_data_file_finish(f),
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            }
        };
        assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let expected: Vec<String> = lines[i + 1..end].iter().map(|l| l.to_string()).collect();
        assert_eq!(
            sd_drain(f),
            expected,
            "{}: the output of the call on line {}",
            name,
            i + 1
        );
        i = end;
    }
    unsafe { shimmer_logandstream_sd_data_file_free(f) };
}

#[test]
fn every_trace_replays_identically_through_the_c_abi() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let (mut protocol, mut sd) = (0, 0);
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "trace") {
            let trace = fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            if trace.starts_with(SD_TRACE_HEADER) {
                sd_replay(name, &trace);
                sd += 1;
            } else {
                replay(name, &trace);
                protocol += 1;
            }
        }
    }
    assert!(protocol >= 20, "only {} protocol traces", protocol);
    assert!(sd >= 7, "only {} SD data file traces", sd);
}

#[test]
fn the_abi_reports_its_version() {
    assert_eq!(shimmer_logandstream_abi_version(), 11);
    assert_eq!(
        text(shimmer_logandstream_version()),
        env!("CARGO_PKG_VERSION")
    );
}

/// A factory test suite is a byte: one that is not is refused as an argument, and nothing happens.
#[test]
fn a_factory_test_suite_that_is_not_a_byte_is_an_argument_error() {
    let p = shimmer_logandstream_new();
    assert_eq!(shimmer_logandstream_connect(p, 1000, 2000), SHIMMER_OK);
    drain(p);
    assert_eq!(
        shimmer_logandstream_start_factory_test(p, 256, 1010, 2010),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(drain(p), ["deadline\t1300"]);
    assert_eq!(shimmer_logandstream_state(p), 1, "still CONNECTING");
    unsafe { shimmer_logandstream_free(p) };
}

/// What a host building configuration bytes reads: the device's configuration as the handshake
/// read it (in this trace, the bytes then written back unchanged), and the device it came from.
#[test]
fn a_host_reads_the_configuration_and_the_device_it_came_from() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("config_bytes_unchanged.trace")).unwrap();
    let p = shimmer_logandstream_new();
    let device = |item| shimmer_logandstream_device(p, item);
    let mut len = 7;
    unsafe {
        assert!(shimmer_logandstream_configuration(p, &mut len).is_null());
        assert_eq!(len, 0, "nothing before the handshake");
        assert_eq!(device(SHIMMER_DEVICE_HARDWARE_VERSION), -1);
        let mut written = Vec::new();
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            if call[1] == "writeconfig" {
                written = unhex(call[4]);
                break;
            }
            assert_eq!(make_call(p, &call), SHIMMER_OK);
            drain(p);
        }
        let config = shimmer_logandstream_configuration(p, &mut len);
        assert_eq!(len, 384);
        assert_eq!(
            std::slice::from_raw_parts(config, len as usize),
            &written[..]
        );
        assert!(shimmer_logandstream_configuration(p, std::ptr::null_mut()).is_null());
    }
    assert_eq!(device(SHIMMER_DEVICE_HARDWARE_VERSION), 10);
    assert_eq!(device(SHIMMER_DEVICE_FIRMWARE_IDENTIFIER), 3);
    let firmware = [
        SHIMMER_DEVICE_FIRMWARE_MAJOR,
        SHIMMER_DEVICE_FIRMWARE_MINOR,
        SHIMMER_DEVICE_FIRMWARE_INTERNAL,
    ];
    assert_eq!(firmware.map(device), [1, 1, 16]);
    let board = [
        SHIMMER_DEVICE_EXPANSION_BOARD_ID,
        SHIMMER_DEVICE_EXPANSION_BOARD_REVISION,
        SHIMMER_DEVICE_EXPANSION_BOARD_SPECIAL,
    ];
    assert_eq!(board.map(device), [48, 8, 1]);
    assert_eq!(device(99), -1, "an unknown item");
    unsafe { shimmer_logandstream_free(p) };
}

#[test]
fn null_pointers_are_refused_not_dereferenced() {
    let null = std::ptr::null_mut();
    let mut len = 7;
    unsafe {
        assert_eq!(
            shimmer_logandstream_connect(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_start_logging(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_stop_logging(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_start_factory_test(null, 0, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_read_bluetooth_module_version(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_toggle_led(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_update_sd_log_config(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_logandstream_mac_address(null).is_null());
        assert_eq!(
            shimmer_logandstream_receive(null, std::ptr::null(), 0, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_logandstream_state(null), SHIMMER_ERROR_ARGUMENT);
        assert_eq!(shimmer_logandstream_next_deadline(null), -1);
        assert!(shimmer_logandstream_next_write(null, &mut len).is_null());
        assert_eq!(len, 0);
        assert_eq!(shimmer_logandstream_next_event(null), SHIMMER_EVENT_NONE);
        shimmer_logandstream_free(null);

        let p = shimmer_logandstream_new();
        assert_eq!(
            shimmer_logandstream_receive(p, std::ptr::null(), 3, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_receive(p, std::ptr::null(), 0, 0, 0),
            SHIMMER_OK
        );
        assert!(shimmer_logandstream_next_write(p, std::ptr::null_mut()).is_null());
        assert!(
            shimmer_logandstream_channel_name(p, 0).is_null(),
            "no channels before the handshake"
        );
        assert_eq!(shimmer_logandstream_channel_format(p, 0), -1);
        shimmer_logandstream_free(p);

        let no_file = std::ptr::null_mut();
        assert_eq!(
            shimmer_logandstream_sd_data_file_receive(no_file, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_sd_data_file_finish(no_file),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_logandstream_sd_data_file_sampling_rate(no_file).is_nan());
        assert_eq!(shimmer_logandstream_sd_data_file_records(no_file), 0);
        assert_eq!(
            shimmer_logandstream_sd_data_file_next_event(no_file),
            SHIMMER_EVENT_NONE
        );
        shimmer_logandstream_sd_data_file_free(no_file);

        let f = shimmer_logandstream_sd_data_file_new();
        assert_eq!(
            shimmer_logandstream_sd_data_file_receive(f, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_sd_data_file_receive(f, std::ptr::null(), 0),
            SHIMMER_OK
        );
        assert!(shimmer_logandstream_sd_data_file_sampling_rate(f).is_nan());
        assert!(
            shimmer_logandstream_sd_data_file_channel_name(f, 0).is_null(),
            "no channels before the header"
        );
        assert!(shimmer_logandstream_sd_data_file_event_values(f, std::ptr::null_mut()).is_null());
        shimmer_logandstream_sd_data_file_free(f);
    }
}

/// A configuration edited through the C ABI comes out as the same edits make it in Rust: the
/// settings and sensors listed, a range and a name set, a sensor turned off with what the rules
/// changed, a refusal and why, and the bytes. A connected device's configuration is the bytes its
/// handshake read.
#[test]
fn a_host_edits_a_configuration_as_the_core_does() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("config_bytes_unchanged.trace")).unwrap();
    let p = shimmer_logandstream_new();
    let key = |k: &str| CString::new(k).unwrap();
    unsafe {
        assert!(shimmer_logandstream_config_new_from_device(p).is_null());
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            if call[1] == "writeconfig" {
                break;
            }
            assert_eq!(make_call(p, &call), SHIMMER_OK);
            drain(p);
        }
        let mut len = 0;
        let held = shimmer_logandstream_configuration(p, &mut len);
        let held = std::slice::from_raw_parts(held, len as usize).to_vec();
        let from_device = shimmer_logandstream_config_new_from_device(p);
        assert!(!from_device.is_null());
        let bytes = shimmer_logandstream_config_bytes(from_device, &mut len);
        assert_eq!(std::slice::from_raw_parts(bytes, len as usize), &held[..]);
        shimmer_logandstream_config_free(from_device);

        let c = shimmer_logandstream_config_new(10, 1, 1, 16, 48, 8, 1, held.as_ptr(), len);
        assert!(!c.is_null());
        let mut ours = Configuration::for_device(10, (1, 1, 16), [48, 8, 1], &held).unwrap();
        let settings = ours.settings();
        assert_eq!(
            shimmer_logandstream_config_setting_count(c),
            settings.len() as u32
        );
        for (i, s) in settings.iter().enumerate() {
            let i = i as u32;
            assert_eq!(text(shimmer_logandstream_config_setting_key(c, i)), s.key);
            assert_eq!(
                text(shimmer_logandstream_config_setting_label(c, i)),
                s.label
            );
            assert_eq!(
                shimmer_logandstream_config_setting_is_text(c, i),
                i32::from(s.text)
            );
            let read_only = shimmer_logandstream_config_setting_read_only(c, i);
            assert_eq!(
                (!read_only.is_null()).then(|| text(read_only)),
                s.read_only.map(String::from)
            );
            assert_eq!(
                shimmer_logandstream_config_setting_option_count(c, i),
                s.options.len() as u32
            );
            for (j, &(value, label)) in s.options.iter().enumerate() {
                let j = j as u32;
                assert_eq!(
                    shimmer_logandstream_config_setting_option_value(c, i, j),
                    value
                );
                let option = shimmer_logandstream_config_setting_option_label(c, i, j);
                assert_eq!(text(option), label);
            }
        }
        let n = settings.len() as u32;
        assert!(shimmer_logandstream_config_setting_key(c, n).is_null());
        assert_eq!(shimmer_logandstream_config_setting_is_text(c, n), -1);
        let sensors = ours.sensors();
        assert_eq!(
            shimmer_logandstream_config_sensor_count(c),
            sensors.len() as u32
        );
        for (i, s) in sensors.iter().enumerate() {
            assert_eq!(
                text(shimmer_logandstream_config_sensor_key(c, i as u32)),
                *s
            );
        }

        // A range, a name, a sensor off and the sampling rate, each as the core makes it.
        let gyro_range = key("gyro_range");
        assert_eq!(
            shimmer_logandstream_config_set(c, gyro_range.as_ptr(), 2),
            SHIMMER_OK
        );
        ours.set("gyro_range", 2).unwrap();
        let mut value = -1;
        assert_eq!(
            shimmer_logandstream_config_get(c, gyro_range.as_ptr(), &mut value),
            SHIMMER_OK
        );
        assert_eq!(value, 2);
        let (device_name, name) = (key("device_name"), key("Bench_2F31"));
        assert_eq!(
            shimmer_logandstream_config_set_text(c, device_name.as_ptr(), name.as_ptr()),
            SHIMMER_OK
        );
        ours.set_text("device_name", "Bench_2F31").unwrap();
        let read = shimmer_logandstream_config_get_text(c, device_name.as_ptr());
        assert_eq!(text(read), "Bench_2F31");
        let gsr = key("gsr");
        assert_eq!(
            shimmer_logandstream_config_sensor_enabled(c, gsr.as_ptr()),
            i32::from(ours.sensor_enabled("gsr").unwrap())
        );
        assert_eq!(
            shimmer_logandstream_config_set_sensor_enabled(c, gsr.as_ptr(), 0),
            SHIMMER_OK
        );
        let notes = ours.set_sensor_enabled("gsr", false).unwrap();
        assert_eq!(
            shimmer_logandstream_config_note_count(c),
            notes.len() as u32
        );
        for (i, note) in notes.iter().enumerate() {
            assert_eq!(&text(shimmer_logandstream_config_note(c, i as u32)), note);
        }
        assert_eq!(
            shimmer_logandstream_config_sensor_enabled(c, gsr.as_ptr()),
            0
        );
        assert_eq!(
            shimmer_logandstream_config_set_sampling_rate(c, 102.4),
            SHIMMER_OK
        );
        ours.set_sampling_rate(102.4);
        assert_eq!(
            shimmer_logandstream_config_sampling_rate(c),
            ours.sampling_rate()
        );
        let bytes = shimmer_logandstream_config_bytes(c, &mut len);
        assert_eq!(
            std::slice::from_raw_parts(bytes, len as usize),
            ours.bytes()
        );
        let problems = ours.problems();
        assert_eq!(
            shimmer_logandstream_config_problem_count(c),
            problems.len() as u32
        );
        for (i, problem) in problems.iter().enumerate() {
            assert_eq!(
                &text(shimmer_logandstream_config_problem(c, i as u32)),
                problem
            );
        }

        // Refusals: why is in the message, and the bytes stay as they were.
        let why = ours.set("gyro_range", 9).unwrap_err();
        assert_eq!(
            shimmer_logandstream_config_set(c, gyro_range.as_ptr(), 9),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(text(shimmer_logandstream_config_message(c)), why);
        let unknown = key("no_such_setting");
        assert_eq!(
            shimmer_logandstream_config_get(c, unknown.as_ptr(), &mut value),
            SHIMMER_ERROR_REFUSED
        );
        assert!(!text(shimmer_logandstream_config_message(c)).is_empty());
        assert_eq!(
            shimmer_logandstream_config_set_sensor_enabled(c, unknown.as_ptr(), 1),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            shimmer_logandstream_config_sensor_enabled(c, unknown.as_ptr()),
            -1
        );
        assert!(shimmer_logandstream_config_get_text(c, gyro_range.as_ptr()).is_null());
        assert_eq!(
            shimmer_logandstream_config_set(c, gyro_range.as_ptr(), 1),
            SHIMMER_OK
        );
        assert_eq!(text(shimmer_logandstream_config_message(c)), "");
        ours.set("gyro_range", 1).unwrap();
        let bytes = shimmer_logandstream_config_bytes(c, &mut len);
        assert_eq!(
            std::slice::from_raw_parts(bytes, len as usize),
            ours.bytes()
        );

        // Bytes the library does not edit, and null pointers.
        let short = shimmer_logandstream_config_new(10, 1, 1, 16, 48, 8, 1, held.as_ptr(), 100);
        assert!(short.is_null());
        let shimmer2 = shimmer_logandstream_config_new(2, 1, 1, 16, 48, 8, 1, held.as_ptr(), len);
        assert!(shimmer2.is_null());
        let old = shimmer_logandstream_config_new(3, 1, 1, 2, 48, 4, 2, held.as_ptr(), len);
        assert!(old.is_null(), "LogAndStream before v1.01.003");
        let board = shimmer_logandstream_config_new(10, 1, 1, 16, 48, 8, 256, held.as_ptr(), len);
        assert!(board.is_null());
        assert_eq!(
            shimmer_logandstream_config_set(c, std::ptr::null(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        let no_value = std::ptr::null_mut();
        assert_eq!(
            shimmer_logandstream_config_get(c, gyro_range.as_ptr(), no_value),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_logandstream_config_bytes(c, std::ptr::null_mut()).is_null());
        let null = std::ptr::null_mut();
        assert_eq!(
            shimmer_logandstream_config_set(null, gyro_range.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_config_get(null, gyro_range.as_ptr(), &mut value),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_config_set_text(null, device_name.as_ptr(), name.as_ptr()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_config_set_sensor_enabled(null, gsr.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_config_set_sampling_rate(null, 51.2),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_logandstream_config_setting_count(null), 0);
        assert!(shimmer_logandstream_config_message(null).is_null());
        assert!(shimmer_logandstream_config_new_from_device(std::ptr::null_mut()).is_null());
        shimmer_logandstream_config_free(null);
        shimmer_logandstream_config_free(c);
        shimmer_logandstream_free(p);
    }
}

// --- Verisense (ABI 11) --------------------------------------------------------------------------

/// The request the messages handle last built, or why it refused it.
unsafe fn verisense_request(
    m: *mut ShimmerVerisenseMessages,
    request: i32,
    time_ms: i64,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let rc = shimmer_logandstream_verisense_request(
        m,
        request,
        time_ms,
        data.as_ptr(),
        data.len() as u32,
    );
    let mut len = 7;
    let bytes = shimmer_logandstream_verisense_request_bytes(m, &mut len);
    match rc {
        SHIMMER_OK => {
            assert_eq!(text(shimmer_logandstream_verisense_refusal(m)), "");
            Ok(std::slice::from_raw_parts(bytes, len as usize).to_vec())
        }
        SHIMMER_ERROR_REFUSED => {
            assert!(bytes.is_null() && len == 0, "nothing built after a refusal");
            Err(text(shimmer_logandstream_verisense_refusal(m)))
        }
        rc => panic!("request {} returned {}", request, rc),
    }
}

/// A production configuration of 13 bytes, as `ProductionConfig::new` makes one, from this
/// firmware.
fn production_config(major: u8, minor: u8, internal: u16) -> Vec<u8> {
    let firmware = FirmwareVersion {
        major,
        minor,
        internal,
    };
    let hardware = HardwareVersion {
        major: 61,
        minor: 5,
    };
    ProductionConfig::new("ef29", "26011401", hardware, firmware)
        .bytes()
        .unwrap()
}

/// Every request through the C ABI is the bytes the core builds, and each refusal the core's.
#[test]
fn a_host_builds_each_verisense_request_as_the_core_does() {
    use shimmer_logandstream::verisense::message as vm;
    type Build = fn() -> Vec<u8>;
    let plain: [(i32, Build); 21] = [
        (SHIMMER_VERISENSE_REQUEST_READ_STATUS, vm::read_status),
        (SHIMMER_VERISENSE_REQUEST_READ_STATUS2, vm::read_status2),
        (
            SHIMMER_VERISENSE_REQUEST_READ_PENDING_EVENTS,
            vm::read_pending_events,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_START_STREAMING,
            vm::start_streaming,
        ),
        (SHIMMER_VERISENSE_REQUEST_STOP_STREAMING, vm::stop_streaming),
        (SHIMMER_VERISENSE_REQUEST_READ_TIME, vm::read_time),
        (
            SHIMMER_VERISENSE_REQUEST_READ_LOGGED_DATA,
            vm::read_logged_data,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_ACK,
            vm::write_logged_data_ack,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_WRITE_LOGGED_DATA_NACK,
            vm::write_logged_data_nack,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_READ_PRODUCTION_CONFIG,
            vm::read_production_config,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_READ_OPERATIONAL_CONFIG,
            vm::read_operational_config,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_WRITE_DISCONNECT_DEVICE_SIDE,
            vm::write_disconnect_device_side,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_READ_RWC_SCHEDULE,
            vm::read_rwc_schedule,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_READ_FLASH_LOOKUP_TABLE,
            vm::read_flash_lookup_table,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_READ_SENSOR_EVENT_LOG,
            vm::read_sensor_event_log,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_READ_RECORD_BUFFER_DETAILS,
            vm::read_record_buffer_details,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_PRODUCTION_CONFIGURATION,
            vm::write_erase_production_configuration,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_OPERATIONAL_CONFIGURATION,
            vm::write_erase_operational_configuration,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_WRITE_CLEAR_PENDING_EVENTS,
            vm::write_clear_pending_events,
        ),
        (
            SHIMMER_VERISENSE_REQUEST_WRITE_ERASE_LOGGED_DATA,
            vm::write_erase_logged_data,
        ),
        // The arguments are ignored where a request takes none.
        (SHIMMER_VERISENSE_REQUEST_READ_STATUS, vm::read_status),
    ];
    let m = shimmer_logandstream_verisense_new();
    unsafe {
        for (request, ours) in plain {
            assert_eq!(verisense_request(m, request, -5, &[1, 2]), Ok(ours()));
        }
        for ms in [0, 999, 1_790_960_012_345, -1, -60_001, i64::MIN] {
            assert_eq!(
                verisense_request(m, SHIMMER_VERISENSE_REQUEST_WRITE_TIME, ms, &[]),
                vm::write_time(ms),
                "{}",
                ms
            );
        }
        for len in [0, 10, 11, 13, 55, 56, 57] {
            let config = vec![0x5A; len];
            assert_eq!(
                verisense_request(
                    m,
                    SHIMMER_VERISENSE_REQUEST_WRITE_PRODUCTION_CONFIG,
                    0,
                    &config
                ),
                vm::write_production_config(&config),
                "{}",
                len
            );
        }
        for len in [0, 49, 50, 72, 92, 120] {
            let config = vec![0x5A; len];
            assert_eq!(
                verisense_request(
                    m,
                    SHIMMER_VERISENSE_REQUEST_WRITE_OPERATIONAL_CONFIG,
                    0,
                    &config
                ),
                vm::write_operational_config(&config),
                "{}",
                len
            );
        }
        // The BLE link's requests, by the firmware of the production configuration passed.
        let version = |major, minor, internal| FirmwareVersion {
            major,
            minor,
            internal,
        };
        for (config, firmware) in [
            (production_config(1, 4, 23), Some(version(1, 4, 23))),
            (production_config(2, 1, 3), Some(version(2, 1, 3))),
            (production_config(1, 4, 22), Some(version(1, 4, 22))),
            (production_config(0, 0, 0), Some(version(0, 0, 0))),
            (production_config(0xFF, 0, 0), Some(version(0xFF, 0, 0))),
            (Vec::new(), None),
            (vec![0xFF; 56], None),
        ] {
            assert_eq!(
                verisense_request(
                    m,
                    SHIMMER_VERISENSE_REQUEST_READ_BLE_LINK_PARAMETERS,
                    0,
                    &config
                ),
                vm::read_ble_link_parameters(firmware),
                "{:?}",
                firmware
            );
            assert_eq!(
                verisense_request(
                    m,
                    SHIMMER_VERISENSE_REQUEST_WRITE_BLE_LINK_OPTIMISATION,
                    0,
                    &config
                ),
                vm::write_ble_link_optimisation(firmware),
                "{:?}",
                firmware
            );
        }
        // An unknown request changes nothing: the last request is still there.
        let status = verisense_request(m, SHIMMER_VERISENSE_REQUEST_READ_STATUS, 0, &[]).unwrap();
        for unknown in [0, 26, -1] {
            assert_eq!(
                shimmer_logandstream_verisense_request(m, unknown, 0, std::ptr::null(), 0),
                SHIMMER_ERROR_ARGUMENT
            );
        }
        let mut len = 0;
        let bytes = shimmer_logandstream_verisense_request_bytes(m, &mut len);
        assert_eq!(std::slice::from_raw_parts(bytes, len as usize), &status[..]);
        shimmer_logandstream_verisense_free(m);
    }
}

/// What the messages handle drained after a notification, in the core's terms.
unsafe fn verisense_received(m: *mut ShimmerVerisenseMessages) -> Vec<Received> {
    let mut received = Vec::new();
    loop {
        match shimmer_logandstream_verisense_next_received(m) {
            SHIMMER_VERISENSE_RECEIVED_NONE => break,
            SHIMMER_VERISENSE_RECEIVED_MESSAGE => {
                assert_eq!(shimmer_logandstream_verisense_received_dropped(m), 0);
                let mut len = 7;
                let payload = shimmer_logandstream_verisense_received_payload(m, &mut len);
                assert!(!payload.is_null());
                received.push(Received::Message(Message {
                    header: shimmer_logandstream_verisense_received_header(m) as u8,
                    payload: std::slice::from_raw_parts(payload, len as usize).to_vec(),
                }));
            }
            SHIMMER_VERISENSE_RECEIVED_DROPPED => {
                assert_eq!(shimmer_logandstream_verisense_received_header(m), -1);
                let mut len = 7;
                let payload = shimmer_logandstream_verisense_received_payload(m, &mut len);
                assert!(payload.is_null() && len == 0);
                received.push(Received::Dropped(
                    shimmer_logandstream_verisense_received_dropped(m) as usize,
                ));
            }
            kind => panic!("unknown kind received {}", kind),
        }
    }
    received
}

/// Notifications joined through the C ABI give what the core's assembler gives: messages split
/// across notifications and several in one, bytes skipped, a message kept until a reset.
#[test]
fn a_host_joins_verisense_notifications_as_the_core_does() {
    let stream = |samples: &[u8]| {
        let mut payload = samples.to_vec();
        let crc = crc16_ccitt(&payload);
        payload.extend_from_slice(&crc.to_le_bytes());
        encode(0x3A, &payload)
    };
    let sample = stream(&[0x06, 0x10, 0x20, 0x30, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);
    let mut corrupted = sample.clone();
    corrupted[6] ^= 0x01;
    let long = stream(&(0..700).map(|i| (i * 7) as u8).collect::<Vec<u8>>());
    let status = encode(0x31, &[0x11; 69]);
    let mut notifications: Vec<Option<Vec<u8>>> = vec![
        Some(vec![0x31, 0x02, 0x00, 0xAA, 0xBB]),
        Some(vec![0x4A, 0x00, 0x00, 0x35, 0x04]),
        Some(vec![0x00, 0x01, 0x02]),
        Some(vec![0x03, 0x04, 0x05, 0x06, 0x07]),
        Some([&[0x00, 0x00, 0x7F][..], &sample, &sample].concat()),
        Some(corrupted.clone()),
        Some(status[..43].to_vec()),
        Some(vec![0x44, 0x00, 0x00]),
        None,
        Some(vec![0x44, 0x00, 0x00]),
        Some(vec![0x31, 0x45]),
        None,
        Some(Vec::new()),
    ];
    notifications.extend(long.chunks(244).map(|c| Some(c.to_vec())));
    notifications.extend(sample.chunks(5).map(|c| Some(c.to_vec())));
    let m = shimmer_logandstream_verisense_new();
    let mut ours = MessageAssembler::new();
    let mut messages = 0;
    unsafe {
        for n in notifications {
            match n {
                Some(n) => {
                    let expected = ours.push(&n);
                    let rc = shimmer_logandstream_verisense_receive(m, n.as_ptr(), n.len() as u32);
                    assert_eq!(rc, SHIMMER_OK);
                    assert_eq!(verisense_received(m), expected, "{:02x?}", n);
                    messages += expected.len();
                }
                None => {
                    ours.reset();
                    assert_eq!(shimmer_logandstream_verisense_reset(m), SHIMMER_OK);
                }
            }
        }
        assert!(messages > 10);
        // A notification's messages wait until drained, across another notification and a reset.
        let ack = [0x44, 0x00, 0x00];
        shimmer_logandstream_verisense_receive(m, ack.as_ptr(), 3);
        shimmer_logandstream_verisense_reset(m);
        shimmer_logandstream_verisense_receive(m, ack.as_ptr(), 3);
        assert_eq!(verisense_received(m).len(), 2);
        assert_eq!(
            shimmer_logandstream_verisense_crc_check(sample[3..].as_ptr(), 12),
            1
        );
        assert_eq!(
            shimmer_logandstream_verisense_crc_check(corrupted[3..].as_ptr(), 12),
            0
        );
        assert_eq!(
            shimmer_logandstream_verisense_crc_check(std::ptr::null(), 0),
            0
        );
        assert_eq!(
            shimmer_logandstream_verisense_crc_check(std::ptr::null(), 2),
            SHIMMER_ERROR_ARGUMENT
        );
        shimmer_logandstream_verisense_free(m);
    }
}

/// A payload's field as the C ABI gives it: its name, and its number (Ok) or text (Err).
type Field = (String, Result<f64, String>);

/// A payload read through the C ABI, as named fields: record by record, each field's name and
/// value or text, or the refusal.
unsafe fn verisense_payload(
    m: *mut ShimmerVerisenseMessages,
    kind: i32,
    payload: &[u8],
) -> Result<Vec<Vec<Field>>, String> {
    let rc = shimmer_logandstream_verisense_parse_payload(
        m,
        kind,
        payload.as_ptr(),
        payload.len() as u32,
    );
    if rc == SHIMMER_ERROR_REFUSED {
        assert_eq!(shimmer_logandstream_verisense_payload_record_count(m), 0);
        return Err(text(shimmer_logandstream_verisense_refusal(m)));
    }
    assert_eq!(rc, SHIMMER_OK);
    assert_eq!(text(shimmer_logandstream_verisense_refusal(m)), "");
    let records = shimmer_logandstream_verisense_payload_record_count(m);
    Ok((0..records)
        .map(|r| {
            let n = shimmer_logandstream_verisense_payload_field_count(m, r);
            assert!(shimmer_logandstream_verisense_payload_field_key(m, r, n).is_null());
            (0..n)
                .map(|i| {
                    let key = text(shimmer_logandstream_verisense_payload_field_key(m, r, i));
                    let t = shimmer_logandstream_verisense_payload_field_text(m, r, i);
                    let number = shimmer_logandstream_verisense_payload_field_number(m, r, i);
                    if t.is_null() {
                        (key, Ok(number))
                    } else {
                        assert!(number.is_nan(), "a text field has no number");
                        (key, Err(text(t)))
                    }
                })
                .collect()
        })
        .collect())
}

fn number(record: &[Field], key: &str) -> Option<f64> {
    record
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| *v.as_ref().unwrap())
}

fn field_text(record: &[Field], key: &str) -> Option<String> {
    record
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone().unwrap_err())
}

/// A status of 66 bytes, as the firmware builds it (asm_payload_parse.c), each field distinct:
/// tests/verisense_payloads.rs's.
fn status_66() -> Vec<u8> {
    let mut p = vec![0u8; 66];
    p[..6].copy_from_slice(&[0x29, 0xEF, 0x01, 0x14, 0x01, 0x26]);
    p[6..10].copy_from_slice(&1000u32.to_le_bytes());
    p[10..12].copy_from_slice(&3300u16.to_le_bytes());
    p[12] = 200;
    p[13..17].copy_from_slice(&[0xFF; 4]);
    p[17..21].copy_from_slice(&900u32.to_le_bytes());
    p[21..24].copy_from_slice(&[0x01, 0x02, 0x03]);
    p[24..26].copy_from_slice(&7u16.to_le_bytes());
    p[26..34].copy_from_slice(&[0x89, 0x02, 0x00, 0x03, 0x00, 0x04, 0x00, 0xC8]);
    p[34..37].copy_from_slice(&[0x00, 0x40, 0x00]);
    p[40..43].copy_from_slice(&[0x00, 0x80, 0x00]);
    p[43..47].copy_from_slice(&1200u32.to_le_bytes());
    p[47..50].copy_from_slice(&[0x10, 0x00, 0x00]);
    p[50..53].copy_from_slice(&[0x20, 0x00, 0x00]);
    p[53..57].copy_from_slice(&[0x30, 0x00, 0x00, 0x01]);
    p[57..60].copy_from_slice(&[0x04, 0x05, 0x06]);
    p[60..64].copy_from_slice(&0x0080_0000u32.to_le_bytes());
    p[64] = 0x01 | 4 << 1;
    p[65] = 0x01;
    p
}

/// Each payload's fields through the C ABI are its fields as the core reads them, checked here
/// against the payloads' own types rather than the field list the ABI is built on.
#[test]
fn a_host_reads_each_verisense_payload_as_the_core_reads_it() {
    let m = shimmer_logandstream_verisense_new();
    unsafe {
        // The status, whole: every field the firmware sends.
        let full = status_66();
        let s = StatusPayload::parse(&full).unwrap();
        let records = verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_STATUS, &full).unwrap();
        assert_eq!(records.len(), 1);
        let r = &records[0];
        assert_eq!(field_text(r, "verisense_id"), Some(s.verisense_id.clone()));
        assert_eq!(
            number(r, "status_timestamp_ms"),
            Some(s.status_timestamp_ms)
        );
        assert_eq!(number(r, "battery_level_millivolts"), Some(3300.0));
        assert_eq!(number(r, "battery_percentage"), Some(200.0));
        assert_eq!(number(r, "last_transfer_success_timestamp_ms"), None);
        assert_eq!(
            number(r, "last_transfer_fail_timestamp_ms"),
            s.last_transfer_fail_timestamp_ms
        );
        assert_eq!(number(r, "storage_free_kb"), Some(0x0403_0201 as f64));
        assert_eq!(number(r, "storage_bad_kb"), Some(0x0100_0030 as f64));
        assert_eq!(
            number(r, "storage_other_kb"),
            s.storage_other_kb.map(|v| v as f64)
        );
        assert_eq!(number(r, "usb_powered"), Some(1.0));
        assert_eq!(number(r, "recording_paused"), Some(0.0));
        assert_eq!(number(r, "repeated_battery_measurement"), Some(1.0));
        assert_eq!(number(r, "flash_write_fail_counter"), Some(4.0));
        assert_eq!(
            number(r, "failed_ble_connection_attempt_count"),
            Some(200.0)
        );
        assert_eq!(number(r, "next_sync_attempt_minutes"), Some(1200.0));
        assert_eq!(number(r, "charger_present"), Some(1.0));
        assert_eq!(number(r, "charger_status_value"), Some(4.0));
        assert_eq!(
            field_text(r, "charger_status").as_deref(),
            Some("TRICKLE_CHARGING")
        );
        assert_eq!(number(r, "usb_dfu_bootloader"), Some(1.0));
        // Cut to 24 bytes: only what those hold (the last success is all 0xFF: none).
        let records = verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_STATUS, &full[..24]).unwrap();
        let keys: Vec<&str> = records[0].iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "verisense_id",
                "status_timestamp_ms",
                "battery_level_millivolts",
                "battery_percentage",
                "last_transfer_fail_timestamp_ms",
                "storage_free_kb"
            ][..]
        );
        assert_eq!(
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_STATUS, &full[..23]),
            Err(StatusPayload::parse(&full[..23]).unwrap_err())
        );

        // A production configuration of 56 bytes, and what its board gives.
        let mut p = vec![0x5A, 0x29, 0xEF, 0x01, 0x14, 0x01, 0x26, 61, 5, 2, 0, 19, 0];
        p.extend_from_slice(&[0x01, 0x00]);
        p.extend_from_slice(b"01");
        p.extend_from_slice(&[0; 6]);
        p.extend_from_slice(b"Trial-");
        p.resize(55, 0xFF);
        p.push(0x01);
        let c = ProductionConfig::parse(&p).unwrap();
        let records =
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_PRODUCTION_CONFIG, &p).unwrap();
        let r = &records[0];
        assert_eq!(field_text(r, "verisense_id"), Some(c.verisense_id()));
        assert_eq!(field_text(r, "mac_id_short").as_deref(), Some("EF29"));
        assert_eq!(number(r, "hardware_major"), Some(61.0));
        assert_eq!(number(r, "firmware_internal"), Some(19.0));
        assert_eq!(number(r, "hardware_internal"), Some(1.0));
        assert_eq!(field_text(r, "passkey_id").as_deref(), Some("01"));
        // The passkey the firmware masks reads as six NULs, which a C string gives as spaces.
        assert_eq!(field_text(r, "passkey").as_deref(), Some("      "));
        assert_eq!(
            field_text(r, "advertising_name_prefix").as_deref(),
            Some("Trial-")
        );
        assert_eq!(field_text(r, "advertised_name"), c.advertised_name());
        assert_eq!(field_text(r, "clinical_trial_passkey"), None);
        assert_eq!(field_text(r, "charger_chip").as_deref(), Some("XC6803"));
        assert_eq!(number(r, "lipo_present"), Some(1.0));
        assert_eq!(number(r, "dfu_enabled"), Some(1.0));
        // 13 bytes: no extension, so no hardware internal version and no charger chip.
        let records =
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_PRODUCTION_CONFIG, &p[..13]).unwrap();
        assert_eq!(number(&records[0], "hardware_internal"), None);
        assert_eq!(field_text(&records[0], "charger_chip"), None);
        assert_eq!(
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_PRODUCTION_CONFIG, &[0xFF; 56]),
            Err(ProductionConfig::parse(&[0xFF; 56]).unwrap_err())
        );

        // The time, the pending events and the BLE link: their own fields.
        let t = [0x02, 0x00, 0x00, 0x00, 0x3D, 0xD5, 0x15];
        let time = TimePayload::parse(&t).unwrap();
        let records = verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_TIME, &t).unwrap();
        assert_eq!(number(&records[0], "minutes"), Some(2.0));
        assert_eq!(number(&records[0], "time_ms"), Some(time.ms()));
        let records =
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_PENDING_EVENTS, &[0x02]).unwrap();
        assert_eq!(
            records[0],
            [
                ("status".to_string(), Ok(0.0)),
                ("data".to_string(), Ok(1.0)),
                ("time_sync".to_string(), Ok(0.0))
            ]
        );
        let l = [0xF7, 0x00, 0xFB, 0x00, 0x0C, 0x00, 0x02, 0x02, 0x07, 0x01];
        let records =
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_BLE_LINK_PARAMETERS, &l).unwrap();
        assert_eq!(number(&records[0], "att_mtu"), Some(247.0));
        assert_eq!(number(&records[0], "connection_interval_ms"), Some(15.0));
        assert_eq!(number(&records[0], "phy_update_requested"), Some(1.0));
        assert_eq!(number(&records[0], "not_connected"), Some(0.0));

        // Payloads of entries: record 0 its own fields, then one record each.
        let table = [0x34, 0x12, 0x78, 0x56, 0x81, 0x01, 0x00, 0x03, 0x2A, 0x00];
        let records =
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_FLASH_LOOKUP_TABLE, &table).unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(number(&records[0], "tail"), Some(0x1234 as f64));
        assert_eq!(number(&records[0], "head"), Some(0x5678 as f64));
        assert_eq!(
            field_text(&records[1], "bank_status").as_deref(),
            Some("FULL")
        );
        assert_eq!(
            number(&records[1], "waiting_to_be_written_to_flash"),
            Some(1.0)
        );
        assert_eq!(
            field_text(&records[2], "bank_status").as_deref(),
            Some("EMPTY")
        );
        assert_eq!(number(&records[2], "payload_index"), Some(42.0));
        let mut log = TimePayload::from_ms(1_716_800_000_000.0).bytes().to_vec();
        log.push(LogEvent::BleConnected.code());
        log.extend_from_slice(&[0xE4, 0x0C, 0x00, 0, 0, 0, 0, 20]);
        log.extend_from_slice(&[0; 8]);
        log.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 99]);
        let records = verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_EVENT_LOG, &log).unwrap();
        assert_eq!(
            records.len(),
            4,
            "the payload's own (none), then three events"
        );
        assert!(records[0].is_empty());
        assert_eq!(number(&records[1], "event"), Some(26.0));
        assert_eq!(
            field_text(&records[1], "event_name").as_deref(),
            Some("BLE_CONNECTED")
        );
        assert_eq!(
            number(&records[1], "time_ms"),
            Some(TimePayload::from_ms(1_716_800_000_000.0).ms())
        );
        assert_eq!(number(&records[2], "millivolts"), Some(3300.0));
        assert_eq!(
            field_text(&records[2], "event_name").as_deref(),
            Some("BATTERY_VOLTAGE")
        );
        assert_eq!(
            field_text(&records[3], "event_name"),
            None,
            "no name for 99"
        );
        let records = verisense_payload(
            m,
            SHIMMER_VERISENSE_PAYLOAD_CRC_ERROR_BANK_INDEXES,
            &[0x01, 0x00, 0x34, 0x12],
        )
        .unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(number(&records[2], "bank_index"), Some(4660.0));
        let buffers = [
            [
                1u8, 2, 0x34, 0x12, 0x78, 0x56, 0x9A, 0xBC, 0x11, 0x22, 1, 0, 0, 0, 3, 2, 1, 0x10,
                0,
            ]
            .to_vec(),
            [
                2u8, 2, 0x34, 0x12, 0x78, 0x56, 0x9A, 0xBC, 0x11, 0x22, 1, 0, 0, 0, 3, 2, 1, 0x10,
                0,
            ]
            .to_vec(),
        ]
        .concat();
        let ours = RecordBufferDetails::parse(&buffers).unwrap();
        let records =
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_RECORD_BUFFER_DETAILS, &buffers)
                .unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(number(&records[2], "buffer_index"), Some(2.0));
        assert_eq!(
            number(&records[1], "packaged_payload_index"),
            Some(ours[0].packaged_payload_index as f64)
        );
        assert_eq!(
            number(&records[1], "data_ts_uc_clock_minutes"),
            None,
            "19-byte buffers"
        );

        // The RWC schedule's names; a refusal leaves no records; an unknown kind changes nothing.
        let mut rwc = vec![0u8; 63];
        rwc[7] = 0xFF;
        rwc[60] = 4;
        let records = verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_RWC_SCHEDULE, &rwc).unwrap();
        assert_eq!(
            field_text(&records[0], "ble_control_counter").as_deref(),
            Some("NEVER")
        );
        assert_eq!(
            field_text(&records[0], "flash_write_retry_current_operation").as_deref(),
            Some("SENSOR_PAUSED_UNTIL_USB_PLUG_IN")
        );
        assert_eq!(
            verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_RWC_SCHEDULE, &rwc[..41]),
            Err(RwcSchedule::parse(&rwc[..41]).unwrap_err())
        );
        let before = verisense_payload(m, SHIMMER_VERISENSE_PAYLOAD_TIME, &t).unwrap();
        for unknown in [0, 11, -1] {
            assert_eq!(
                shimmer_logandstream_verisense_parse_payload(m, unknown, t.as_ptr(), 7),
                SHIMMER_ERROR_ARGUMENT
            );
        }
        assert_eq!(shimmer_logandstream_verisense_payload_record_count(m), 1);
        assert_eq!(
            text(shimmer_logandstream_verisense_payload_field_key(m, 0, 0)),
            before[0][0].0
        );
        assert!(shimmer_logandstream_verisense_payload_field_text(m, 0, 0).is_null());
        assert!(shimmer_logandstream_verisense_payload_field_number(m, 1, 0).is_nan());
        assert!(shimmer_logandstream_verisense_payload_field_number(m, 0, 9).is_nan());
        shimmer_logandstream_verisense_free(m);
    }
}

/// The driver's default operational configuration (OperationalConfigPayload
/// .DEFAULT_OP_CONFIG_BYTES_FW_1_02_70), with Bluetooth, USB, the device and recording on, every
/// sensor and every rate off: tests/verisense_operational_config_edits.rs's.
fn verisense_defaults() -> Vec<u8> {
    let mut bytes = unhex(
        "5a000000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
         183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001",
    );
    bytes[1] = 0x1B;
    bytes
}

unsafe fn verisense_bytes(c: *mut ShimmerVerisenseConfig) -> Vec<u8> {
    let mut len = 0;
    let bytes = shimmer_logandstream_verisense_config_bytes(c, &mut len);
    std::slice::from_raw_parts(bytes, len as usize).to_vec()
}

unsafe fn verisense_notes(c: *mut ShimmerVerisenseConfig) -> Vec<String> {
    (0..shimmer_logandstream_verisense_config_note_count(c))
        .map(|i| text(shimmer_logandstream_verisense_config_note(c, i)))
        .collect()
}

/// An operational configuration edited through the C ABI comes out as the same edits make it in
/// Rust: padded, its settings and sensors listed, settings and sensors changed with the notes the
/// core makes, the refusals and why, and the bytes.
#[test]
fn a_host_edits_a_verisense_operational_configuration_as_the_core_does() {
    let key = |k: &str| CString::new(k).unwrap();
    let firmware = FirmwareVersion {
        major: 2,
        minor: 1,
        internal: 2,
    };
    let bytes = verisense_defaults();
    unsafe {
        for (major, minor) in [
            (61, 1),
            (61, 5),
            (62, 7),
            (63, 0),
            (64, 1),
            (68, 8),
            (68, 9),
        ] {
            let hardware = HardwareVersion { major, minor };
            let c = shimmer_logandstream_verisense_config_new(
                major as u32,
                minor as u32,
                2,
                1,
                2,
                bytes.as_ptr(),
                bytes.len() as u32,
            );
            assert!(!c.is_null());
            let mut ours = OperationalConfig::new(hardware, firmware, &bytes).unwrap();
            ours.pad();
            assert_eq!(verisense_bytes(c), ours.bytes(), "padded to 92 bytes");
            let settings = ours.settings();
            assert_eq!(
                shimmer_logandstream_verisense_config_setting_count(c),
                settings.len() as u32
            );
            for (i, s) in settings.iter().enumerate() {
                let i = i as u32;
                assert_eq!(
                    text(shimmer_logandstream_verisense_config_setting_key(c, i)),
                    s.key
                );
                assert_eq!(
                    text(shimmer_logandstream_verisense_config_setting_label(c, i)),
                    s.label
                );
                assert!(
                    !s.text && s.read_only.is_none(),
                    "every setting a number, settable"
                );
                assert_eq!(
                    shimmer_logandstream_verisense_config_setting_option_count(c, i),
                    s.options.len() as u32
                );
                for (j, &(value, label)) in s.options.iter().enumerate() {
                    let j = j as u32;
                    assert_eq!(
                        shimmer_logandstream_verisense_config_setting_option_value(c, i, j),
                        value
                    );
                    assert_eq!(
                        text(shimmer_logandstream_verisense_config_setting_option_label(
                            c, i, j
                        )),
                        label
                    );
                }
                let mut value = -1;
                let k = key(s.key);
                assert_eq!(
                    shimmer_logandstream_verisense_config_get(c, k.as_ptr(), &mut value),
                    SHIMMER_OK
                );
                assert_eq!(Some(value), ours.get(s.key), "{}", s.key);
            }
            let n = settings.len() as u32;
            assert!(shimmer_logandstream_verisense_config_setting_key(c, n).is_null());
            assert_eq!(
                shimmer_logandstream_verisense_config_setting_option_count(c, n),
                0
            );
            let sensors = ours.sensors();
            assert_eq!(
                shimmer_logandstream_verisense_config_sensor_count(c),
                sensors.len() as u32
            );
            // Every sensor on, then off: the bits, the rates and the notes as the core makes them.
            for (i, s) in sensors.iter().enumerate() {
                assert_eq!(
                    text(shimmer_logandstream_verisense_config_sensor_key(
                        c, i as u32
                    )),
                    *s
                );
                let k = key(s);
                for on in [true, false] {
                    let notes = ours.set_sensor_enabled(s, on).unwrap();
                    assert_eq!(
                        shimmer_logandstream_verisense_config_set_sensor_enabled(
                            c,
                            k.as_ptr(),
                            i32::from(on)
                        ),
                        SHIMMER_OK
                    );
                    assert_eq!(verisense_notes(c), notes, "{} {}", s, on);
                    assert_eq!(verisense_bytes(c), ours.bytes(), "{} {}", s, on);
                    assert_eq!(
                        shimmer_logandstream_verisense_config_sensor_enabled(c, k.as_ptr()),
                        i32::from(on)
                    );
                }
            }
            // Bluetooth off before v2.01.003: kept on, with a note.
            let bluetooth = key("bluetooth_enabled");
            let notes = ours.set("bluetooth_enabled", 0).unwrap();
            assert!(!notes.is_empty());
            assert_eq!(
                shimmer_logandstream_verisense_config_set(c, bluetooth.as_ptr(), 0),
                SHIMMER_OK
            );
            assert_eq!(verisense_notes(c), notes);
            assert_eq!(verisense_bytes(c), ours.bytes());
            shimmer_logandstream_verisense_config_free(c);
        }

        // A value past its field held to it; refusals, and why; a refusal clears the notes.
        let c = shimmer_logandstream_verisense_config_new(61, 1, 2, 1, 2, bytes.as_ptr(), 72);
        let mut ours = OperationalConfig::new(
            HardwareVersion {
                major: 61,
                minor: 1,
            },
            firmware,
            &bytes,
        )
        .unwrap();
        ours.pad();
        let rate = key("accel1_rate");
        ours.set("accel1_rate", 99).unwrap();
        assert_eq!(
            shimmer_logandstream_verisense_config_set(c, rate.as_ptr(), 99),
            SHIMMER_OK
        );
        assert_eq!(verisense_bytes(c), ours.bytes());
        assert_eq!(text(shimmer_logandstream_verisense_config_refusal(c)), "");
        shimmer_logandstream_verisense_config_set(c, key("bluetooth_enabled").as_ptr(), 0);
        assert_eq!(verisense_notes(c).len(), 1);
        let compression = key("data_compression_mode");
        assert_eq!(
            shimmer_logandstream_verisense_config_set(c, compression.as_ptr(), 3),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_logandstream_verisense_config_refusal(c)),
            ours.set("data_compression_mode", 3).unwrap_err()
        );
        assert!(verisense_notes(c).is_empty());
        let unknown = key("no_such_setting");
        let mut value = -1;
        assert_eq!(
            shimmer_logandstream_verisense_config_get(c, unknown.as_ptr(), &mut value),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(value, -1);
        assert_eq!(
            text(shimmer_logandstream_verisense_config_refusal(c)),
            "no setting no_such_setting"
        );
        assert_eq!(
            shimmer_logandstream_verisense_config_set(c, unknown.as_ptr(), 1),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_logandstream_verisense_config_refusal(c)),
            ours.set("no_such_setting", 1).unwrap_err()
        );
        let gsr = key("gsr");
        assert_eq!(
            shimmer_logandstream_verisense_config_sensor_enabled(c, gsr.as_ptr()),
            -1
        );
        assert_eq!(
            shimmer_logandstream_verisense_config_set_sensor_enabled(c, gsr.as_ptr(), 1),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_logandstream_verisense_config_refusal(c)),
            ours.set_sensor_enabled("gsr", true).unwrap_err()
        );

        // Bytes that are no Verisense's operational configuration, and versions out of range.
        let new = |major, minor, fw_major, fw_internal, data: &[u8]| {
            shimmer_logandstream_verisense_config_new(
                major,
                minor,
                fw_major,
                2,
                fw_internal,
                data.as_ptr(),
                data.len() as u32,
            )
        };
        assert!(new(61, 1, 1, 88, &bytes[..49]).is_null(), "under 50 bytes");
        let mut erased = bytes.clone();
        erased[0] = 0xFF;
        assert!(new(61, 1, 1, 88, &erased).is_null(), "not 0x5A");
        assert!(new(65, 1, 1, 88, &bytes).is_null(), "no Verisense board");
        assert!(new(1, 0, 1, 88, &bytes).is_null(), "the legacy IMU is 61");
        assert!(new(256 + 61, 1, 1, 88, &bytes).is_null());
        assert!(new(61, 1, 256, 88, &bytes).is_null());
        assert!(new(61, 1, 1, 65536, &bytes).is_null());
        let fifty = new(61, 1, 1, 88, &bytes[..50]);
        assert_eq!(verisense_bytes(fifty).len(), 92, "padded");
        shimmer_logandstream_verisense_config_free(fifty);
        assert!(
            shimmer_logandstream_verisense_config_new(61, 1, 1, 2, 88, std::ptr::null(), 72)
                .is_null()
        );

        // Null pointers.
        let null_config = std::ptr::null_mut();
        assert_eq!(
            shimmer_logandstream_verisense_config_set(null_config, rate.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_config_get(null_config, rate.as_ptr(), &mut value),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_config_get(c, rate.as_ptr(), std::ptr::null_mut()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_config_set(c, std::ptr::null(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_config_set_sensor_enabled(null_config, gsr.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_config_setting_count(null_config),
            0
        );
        assert!(shimmer_logandstream_verisense_config_refusal(null_config).is_null());
        assert!(shimmer_logandstream_verisense_config_bytes(c, std::ptr::null_mut()).is_null());
        shimmer_logandstream_verisense_config_free(null_config);
        shimmer_logandstream_verisense_config_free(c);

        let null = std::ptr::null_mut();
        let mut len = 7;
        assert_eq!(
            shimmer_logandstream_verisense_request(null, 1, 0, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_receive(null, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_reset(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_parse_payload(null, 1, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_next_received(null),
            SHIMMER_VERISENSE_RECEIVED_NONE
        );
        assert!(shimmer_logandstream_verisense_request_bytes(null, &mut len).is_null());
        assert_eq!(len, 0);
        assert!(shimmer_logandstream_verisense_refusal(null).is_null());
        shimmer_logandstream_verisense_free(null);
        let m = shimmer_logandstream_verisense_new();
        assert_eq!(
            shimmer_logandstream_verisense_receive(m, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_logandstream_verisense_request(m, 11, 0, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_logandstream_verisense_received_payload(m, std::ptr::null_mut()).is_null());
        assert_eq!(shimmer_logandstream_verisense_received_header(m), -1);
        assert_eq!(text(shimmer_logandstream_verisense_refusal(m)), "");
        shimmer_logandstream_verisense_free(m);
    }
}

// --- The Verisense vectors -------------------------------------------------------------------------

/// The requests as the vectors name them, in the order of their SHIMMER_VERISENSE_REQUEST_ codes.
const VERISENSE_REQUESTS: [&str; 25] = [
    "read_status",
    "read_status2",
    "read_pending_events",
    "start_streaming",
    "stop_streaming",
    "write_time",
    "read_time",
    "read_logged_data",
    "write_logged_data_ack",
    "write_logged_data_nack",
    "write_production_config",
    "read_production_config",
    "read_operational_config",
    "write_operational_config",
    "write_disconnect_device_side",
    "read_rwc_schedule",
    "read_flash_lookup_table",
    "read_sensor_event_log",
    "read_record_buffer_details",
    "read_ble_link_parameters",
    "write_ble_link_optimisation",
    "write_erase_production_configuration",
    "write_erase_operational_configuration",
    "write_clear_pending_events",
    "write_erase_logged_data",
];

/// The payloads as the vectors name them, in the order of their SHIMMER_VERISENSE_PAYLOAD_ codes.
const VERISENSE_PAYLOADS: [&str; 10] = [
    "status",
    "production_config",
    "time",
    "pending_events",
    "rwc_schedule",
    "record_buffer_details",
    "event_log",
    "flash_lookup_table",
    "crc_error_bank_indexes",
    "ble_link_parameters",
];

fn code_of(names: &[&str], name: &str) -> i32 {
    names.iter().position(|&n| n == name).unwrap() as i32 + 1
}

/// What a change to an operational configuration gave, as the vectors write it.
unsafe fn verisense_changed(c: *mut ShimmerVerisenseConfig, rc: i32) -> Vec<String> {
    let mut lines = vec![match rc {
        SHIMMER_OK => "ok".to_string(),
        SHIMMER_ERROR_REFUSED => format!(
            "refused\t{}",
            text(shimmer_logandstream_verisense_config_refusal(c))
        ),
        rc => panic!("a change returned {}", rc),
    }];
    lines.extend(verisense_notes(c).iter().map(|n| format!("note\t{}", n)));
    lines.push(format!("bytes\t{}", hex(&verisense_bytes(c))));
    lines
}

/// Makes one vector call (its line, split at the tabs) through the ABI; what it gave, as the
/// vectors write it.
unsafe fn verisense_call(
    m: *mut ShimmerVerisenseMessages,
    c: &mut *mut ShimmerVerisenseConfig,
    call: &[&str],
) -> Vec<String> {
    let mut lines = Vec::new();
    match call[1] {
        "request" => {
            let request = code_of(&VERISENSE_REQUESTS, call[2]);
            let data = unhex(call[4]);
            lines.push(
                match verisense_request(m, request, call[3].parse().unwrap(), &data) {
                    Ok(bytes) => format!("request\t{}", hex(&bytes)),
                    Err(why) => format!("refused\t{}", why),
                },
            );
        }
        "receive" => {
            let data = unhex(call[2]);
            let rc = shimmer_logandstream_verisense_receive(m, data.as_ptr(), data.len() as u32);
            assert_eq!(rc, SHIMMER_OK);
            for r in verisense_received(m) {
                lines.push(match r {
                    Received::Message(m) => {
                        format!("message\t{:02x}\t{}", m.header, hex(&m.payload))
                    }
                    Received::Dropped(n) => format!("dropped\t{}", n),
                });
            }
        }
        "reset" => assert_eq!(shimmer_logandstream_verisense_reset(m), SHIMMER_OK),
        "payload" => {
            let kind = code_of(&VERISENSE_PAYLOADS, call[2]);
            match verisense_payload(m, kind, &unhex(call[3])) {
                Err(why) => lines.push(format!("refused\t{}", why)),
                Ok(records) => {
                    for (i, record) in records.iter().enumerate() {
                        lines.push(format!("record\t{}", i));
                        for (key, value) in record {
                            lines.push(match value {
                                Ok(n) => format!("number\t{}\t{}", key, bits(&[*n])),
                                Err(t) => format!("text\t{}\t{}", key, t),
                            });
                        }
                    }
                }
            }
        }
        "crccheck" => {
            let data = unhex(call[2]);
            let ok = shimmer_logandstream_verisense_crc_check(data.as_ptr(), data.len() as u32);
            lines.push(format!("crccheck\t{}", ok));
        }
        "config" => {
            shimmer_logandstream_verisense_config_free(*c);
            let n = |i: usize| call[i].parse::<u32>().unwrap();
            let data = unhex(call[7]);
            *c = shimmer_logandstream_verisense_config_new(
                n(2),
                n(3),
                n(4),
                n(5),
                n(6),
                data.as_ptr(),
                data.len() as u32,
            );
            if c.is_null() {
                lines.push("config\tnone".to_string());
                return lines;
            }
            let c = *c;
            lines.push(format!("bytes\t{}", hex(&verisense_bytes(c))));
            for i in 0..shimmer_logandstream_verisense_config_setting_count(c) {
                let key = shimmer_logandstream_verisense_config_setting_key(c, i);
                let mut value = 0;
                let rc = shimmer_logandstream_verisense_config_get(c, key, &mut value);
                assert_eq!(rc, SHIMMER_OK);
                lines.push(format!(
                    "setting\t{}\t{}\t{}",
                    text(key),
                    text(shimmer_logandstream_verisense_config_setting_label(c, i)),
                    value
                ));
                for j in 0..shimmer_logandstream_verisense_config_setting_option_count(c, i) {
                    lines.push(format!(
                        "option\t{}\t{}",
                        shimmer_logandstream_verisense_config_setting_option_value(c, i, j),
                        text(shimmer_logandstream_verisense_config_setting_option_label(
                            c, i, j
                        ))
                    ));
                }
            }
            for i in 0..shimmer_logandstream_verisense_config_sensor_count(c) {
                let key = shimmer_logandstream_verisense_config_sensor_key(c, i);
                let on = shimmer_logandstream_verisense_config_sensor_enabled(c, key);
                lines.push(format!("sensor\t{}\t{}", text(key), on));
            }
        }
        "set" => {
            let key = CString::new(call[2]).unwrap();
            let value = call[3].parse().unwrap();
            let rc = shimmer_logandstream_verisense_config_set(*c, key.as_ptr(), value);
            lines.extend(verisense_changed(*c, rc));
        }
        "get" => {
            let key = CString::new(call[2]).unwrap();
            let mut value = 0;
            lines.push(
                match shimmer_logandstream_verisense_config_get(*c, key.as_ptr(), &mut value) {
                    SHIMMER_OK => format!("value\t{}", value),
                    _ => format!(
                        "refused\t{}",
                        text(shimmer_logandstream_verisense_config_refusal(*c))
                    ),
                },
            );
        }
        "sensor" => {
            let key = CString::new(call[2]).unwrap();
            let on = call[3].parse().unwrap();
            let rc = shimmer_logandstream_verisense_config_set_sensor_enabled(*c, key.as_ptr(), on);
            lines.extend(verisense_changed(*c, rc));
        }
        other => panic!("unknown call {}", other),
    }
    lines
}

/// Every Verisense vector, replayed through the C ABI: one messages handle per file, and an
/// operational configuration from each `config` call to the next; what each call gives must be
/// the file's lines up to the next call.
#[test]
fn every_verisense_vector_replays_identically_through_the_c_abi() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/verisense");
    let mut files = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "vectors") {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        let vectors = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = vectors.lines().collect();
        assert_eq!(
            lines[0], "shimmer-logandstream-verisense-vectors\t1",
            "{}",
            name
        );
        let m = shimmer_logandstream_verisense_new();
        let mut c = std::ptr::null_mut();
        let mut i = 1;
        while i < lines.len() {
            let call: Vec<&str> = lines[i].split('\t').collect();
            assert_eq!(call[0], "call", "{} line {}", name, i + 1);
            let got = unsafe { verisense_call(m, &mut c, &call) };
            let end = (i + 1..lines.len())
                .find(|&j| lines[j].starts_with("call\t"))
                .unwrap_or(lines.len());
            assert_eq!(
                got,
                lines[i + 1..end],
                "{}: the output of the call on line {}",
                name,
                i + 1
            );
            i = end;
        }
        unsafe {
            shimmer_logandstream_verisense_config_free(c);
            shimmer_logandstream_verisense_free(m);
        }
        files += 1;
    }
    assert_eq!(files, 4);
}
