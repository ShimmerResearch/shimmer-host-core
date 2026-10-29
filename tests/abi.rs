//! The C ABI (include/shimmer_logandstream.h), called as a C host would: every conformance trace is
//! replayed through it and must come out the same, line for line, the protocol's through a
//! protocol and the SD data files' through a reader. This is the reference trace interpreter that
//! each language's binding mirrors (see conformance/README.md).

mod common;

use std::ffi::{CStr, CString};
use std::fs;

use common::{bits, hex, SD_TRACE_HEADER, TRACE_HEADER};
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

const STATES: [&str; 9] = [
    "DISCONNECTED",
    "CONNECTING",
    "READY",
    "STARTING",
    "STREAMING",
    "STOPPING",
    "FAILED",
    "TESTING",
    "CONFIGURING",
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
        let got = drain(p);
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
    assert_eq!(shimmer_logandstream_abi_version(), 7);
    assert_eq!(
        text(shimmer_logandstream_version()),
        env!("CARGO_PKG_VERSION")
    );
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
