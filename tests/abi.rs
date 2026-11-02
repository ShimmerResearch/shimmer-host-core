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
    assert_eq!(shimmer_logandstream_abi_version(), 10);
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
