//! The C ABI (include/shimmer_host_core.h), called as a C host would: every conformance trace is
//! replayed through it and must come out the same, line for line, the protocol's through a
//! protocol, the SD data files' and sessions' through a reader, the factory test reports' through a
//! report, and a Verisense's sessions and firmware updates through theirs. This is the reference
//! trace interpreter that
//! each language's binding mirrors (see conformance/README.md).

use crate::common;

use std::ffi::{CStr, CString};
use std::fs;

use common::{
    bits, hex, BUTTON_MODE_TRACE_HEADER, DOCK_TRACE_HEADER, FACTORY_REPORT_TRACE_HEADER,
    FILE_RECORDS_TRACE_HEADER, IF820_TRACE_HEADER, NODE_TRACE_HEADER, RECONNECT_TRACE_HEADER,
    SD_SESSION_TRACE_HEADER, SD_TRACE_HEADER, SMART_DOCK_TRACE_HEADER, SPAN_TRACE_HEADER,
    TRACE_HEADER, VERISENSE_DFU_TRACE_HEADER, VERISENSE_SESSION_TRACE_HEADER,
};
use shimmer_host_core::common::record::{Record, Value};
use shimmer_host_core::ffi::*;
use shimmer_host_core::logandstream::configure::Configuration;
use shimmer_host_core::logandstream::{dock, names};
use shimmer_host_core::verisense::data_block::{decode_stream_payload, DataBlock, DataState};
use shimmer_host_core::verisense::data_file::{read_data_file, recover_rtc, DataFile};
use shimmer_host_core::verisense::fields;
use shimmer_host_core::verisense::message::{
    crc16_ccitt, encode, Message, MessageAssembler, Received,
};
use shimmer_host_core::verisense::operational_config::OperationalConfig;
use shimmer_host_core::verisense::payloads::{
    LogEvent, ProductionConfig, RecordBufferDetails, RwcSchedule, StatusPayload, TimePayload,
};
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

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

const STATES: [&str; 11] = [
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
    "TRANSFERRING",
];

unsafe fn values(p: *mut ShimmerLogAndStream) -> Vec<f64> {
    let mut count = 0;
    let values = shimmer_host_core_logandstream_event_values(p, &mut count);
    std::slice::from_raw_parts(values, count as usize).to_vec()
}

/// Everything one call produced, in the trace's form: writes, events, the next deadline.
fn drain(p: *mut ShimmerLogAndStream) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            let mut len = 0;
            let w = shimmer_host_core_logandstream_next_write(p, &mut len);
            if w.is_null() {
                break;
            }
            lines.push(format!(
                "write\t{}",
                hex(std::slice::from_raw_parts(w, len as usize))
            ));
        }
        loop {
            match shimmer_host_core_logandstream_next_event(p) {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_STATE_CHANGED => {
                    let state = shimmer_host_core_logandstream_event_state(p);
                    lines.push(format!("event\tstate\t{}", STATES[state as usize]));
                }
                SHIMMER_EVENT_INITIALISED => {
                    lines.push(format!(
                        "event\tinitialised\t{}",
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                    for i in 0..shimmer_host_core_logandstream_channel_count(p) {
                        let format = ["CAL", "UNCAL"]
                            [shimmer_host_core_logandstream_channel_format(p, i) as usize];
                        let units = text(shimmer_host_core_logandstream_channel_units(p, i));
                        let name = text(shimmer_host_core_logandstream_channel_name(p, i));
                        lines.push(format!("channel\t{}\t{}\t{}", format, units, name));
                    }
                }
                SHIMMER_EVENT_LOGANDSTREAM_SAMPLE => {
                    let mut len = 0;
                    let sample = bits(&values(p));
                    let packet = shimmer_host_core_logandstream_event_packet(p, &mut len);
                    let packet = hex(std::slice::from_raw_parts(packet, len as usize));
                    lines.push(format!("event\tsample\t{}\t{}", packet, sample));
                }
                SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_PROGRESS => {
                    lines.push(format!("event\trateprogress\t{}", bits(&values(p))));
                }
                SHIMMER_EVENT_LOGANDSTREAM_DATA_RATE_RESULT => {
                    lines.push(format!(
                        "event\trateresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_LOGANDSTREAM_CONFIGURATION_RESULT => {
                    lines.push(format!(
                        "event\tconfigresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_BATTERY => {
                    lines.push(format!(
                        "event\tbattery\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_LOGANDSTREAM_STATUS => {
                    lines.push(format!(
                        "event\tstatus\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_REAL_TIME_CLOCK => {
                    lines.push(format!("event\tclock\t{}", bits(&values(p))));
                }
                SHIMMER_EVENT_LOGANDSTREAM_LOGGING_RESULT => {
                    lines.push(format!(
                        "event\tloggingresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_RESULT => {
                    lines.push(format!(
                        "event\tfactorytest\t{}\t{}",
                        bits(&values(p)),
                        hex(text(shimmer_host_core_logandstream_event_text(p)).as_bytes())
                    ));
                }
                SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_REPORT_TEXT => {
                    assert!(values(p).is_empty(), "a report's part has no values");
                    lines.push(format!(
                        "event\tfactorytestreporttext\t{}",
                        hex(text(shimmer_host_core_logandstream_event_text(p)).as_bytes())
                    ));
                }
                SHIMMER_EVENT_LOGANDSTREAM_SD_RESULT => {
                    lines.push(format!(
                        "event\tsdresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                    for i in 0..shimmer_host_core_logandstream_sd_entry_count(p) {
                        let mut count = 0;
                        let v = shimmer_host_core_logandstream_sd_entry_values(p, i, &mut count);
                        lines.push(format!(
                            "sdentry\t{}\t{}",
                            bits(std::slice::from_raw_parts(v, count as usize)),
                            text(shimmer_host_core_logandstream_sd_entry_name(p, i))
                        ));
                    }
                }
                SHIMMER_EVENT_LOGANDSTREAM_NAMES_RESULT => {
                    lines.push(format!(
                        "event\tnamesresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
                SHIMMER_EVENT_LOGANDSTREAM_SD_DATA => {
                    let mut len = 0;
                    let offset = bits(&values(p));
                    let bytes = shimmer_host_core_logandstream_event_packet(p, &mut len);
                    let bytes = hex(std::slice::from_raw_parts(bytes, len as usize));
                    lines.push(format!("event\tsddata\t{}\t{}", offset, bytes));
                }
                SHIMMER_EVENT_LOGANDSTREAM_COMMAND_RESULT => {
                    lines.push(format!(
                        "event\tcommandresult\t{}\t{}",
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
                // The event channel's and audio recording's (ABI 22): values, then text.
                kind @ (SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT
                | SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD
                | SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS
                | SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT
                | SHIMMER_EVENT_LOGANDSTREAM_AUDIO_STATUS) => {
                    let name = match kind {
                        SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT => "eventstream",
                        SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD => "eventrecord",
                        SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS => "eventstatus",
                        SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT => "audiosupport",
                        _ => "audiostatus",
                    };
                    lines.push(format!(
                        "event\t{}\t{}\t{}",
                        name,
                        bits(&values(p)),
                        text(shimmer_host_core_logandstream_event_text(p))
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
                        text(shimmer_host_core_logandstream_event_text(p))
                    ));
                }
            }
        }
        lines.push(match shimmer_host_core_logandstream_next_deadline(p) {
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
            "connect" => shimmer_host_core_logandstream_connect(p, mono, wall),
            "receive" => {
                let data = unhex(call[4]);
                shimmer_host_core_logandstream_receive(
                    p,
                    data.as_ptr(),
                    data.len() as u32,
                    mono,
                    wall,
                )
            }
            "tick" => shimmer_host_core_logandstream_tick(p, mono, wall),
            "start" => shimmer_host_core_logandstream_start_streaming(p, mono, wall),
            "stop" => shimmer_host_core_logandstream_stop_streaming(p, mono, wall),
            "ratetest" => shimmer_host_core_logandstream_start_data_rate_test(
                p,
                call[4].parse().unwrap(),
                mono,
                wall,
            ),
            "samplingrate" => shimmer_host_core_logandstream_set_sampling_rate(
                p,
                f64::from_bits(u64::from_str_radix(call[4], 16).unwrap()),
                mono,
                wall,
            ),
            "writeconfig" => {
                let data = unhex(call[4]);
                shimmer_host_core_logandstream_write_configuration(
                    p,
                    data.as_ptr(),
                    data.len() as u32,
                    mono,
                    wall,
                )
            }
            "writecalibdump" => {
                let data = unhex(call[4]);
                shimmer_host_core_logandstream_write_calibration_dump(
                    p,
                    data.as_ptr(),
                    data.len() as u32,
                    mono,
                    wall,
                )
            }
            "writeexg" => {
                let data = unhex(call[4]);
                shimmer_host_core_logandstream_write_exg_registers(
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
                shimmer_host_core_logandstream_write_calibration(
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
            "readclock" => shimmer_host_core_logandstream_read_real_time_clock(p, mono, wall),
            "setclock" => shimmer_host_core_logandstream_set_real_time_clock(p, mono, wall),
            "setclockat" => shimmer_host_core_logandstream_set_real_time_clock_at(
                p,
                call[4].parse().unwrap(),
                mono,
                wall,
            ),
            "autoclock" => {
                shimmer_host_core_logandstream_set_auto_clock(p, call[4].parse().unwrap())
            }
            "keepalive" => {
                let on: i32 = call[4].parse().unwrap();
                let code = shimmer_host_core_logandstream_set_keep_alive(p, on);
                assert_eq!(
                    shimmer_host_core_logandstream_keep_alive(p),
                    on,
                    "read back as set"
                );
                code
            }
            "streamkeepalive" => {
                let on: i32 = call[4].parse().unwrap();
                let code = shimmer_host_core_logandstream_set_stream_keep_alive(p, on);
                assert_eq!(
                    shimmer_host_core_logandstream_stream_keep_alive(p),
                    on,
                    "read back as set"
                );
                code
            }
            "firststreamquiet" => {
                let on: i32 = call[4].parse().unwrap();
                let code = shimmer_host_core_logandstream_set_first_stream_quiet(p, on);
                assert_eq!(
                    shimmer_host_core_logandstream_first_stream_quiet(p),
                    on,
                    "read back as set"
                );
                code
            }
            "sensorclocktime" => {
                let on: i32 = call[4].parse().unwrap();
                let rc = shimmer_host_core_logandstream_set_sensor_clock_time(p, on);
                assert_eq!(shimmer_host_core_logandstream_sensor_clock_time(p), on);
                rc
            }
            "handshakecrc" => {
                shimmer_host_core_logandstream_set_handshake_crc_mode(p, call[4].parse().unwrap())
            }
            "inquire" => shimmer_host_core_logandstream_inquire(p, mono, wall),
            "readcalibdump" => shimmer_host_core_logandstream_read_calibration_dump(p, mono, wall),
            "startlogging" => shimmer_host_core_logandstream_start_logging(p, mono, wall),
            "stoplogging" => shimmer_host_core_logandstream_stop_logging(p, mono, wall),
            "startstreamingandlogging" => {
                shimmer_host_core_logandstream_start_streaming_and_logging(p, mono, wall)
            }
            "stopstreamingandlogging" => {
                shimmer_host_core_logandstream_stop_streaming_and_logging(p, mono, wall)
            }
            "factorytest" => shimmer_host_core_logandstream_start_factory_test(
                p,
                call[4].parse().unwrap(),
                mono,
                wall,
            ),
            "readbtversion" => {
                shimmer_host_core_logandstream_read_bluetooth_module_version(p, mono, wall)
            }
            "toggleled" => shimmer_host_core_logandstream_toggle_led(p, mono, wall),
            "updatesdlogconfig" => {
                shimmer_host_core_logandstream_update_sd_log_config(p, mono, wall)
            }
            "crcmode" => {
                shimmer_host_core_logandstream_set_crc_mode(p, call[4].parse().unwrap(), mono, wall)
            }
            "updatecalibdump" => {
                shimmer_host_core_logandstream_update_calibration_dump(p, mono, wall)
            }
            "readconfig" => shimmer_host_core_logandstream_read_configuration(p, mono, wall),
            "runsettings" => {
                let rate = f64::from_bits(u64::from_str_radix(call[4], 16).unwrap());
                let sensors = if call[5] == "-" {
                    Vec::new()
                } else {
                    unhex(call[5])
                };
                shimmer_host_core_logandstream_write_running_settings(
                    p,
                    rate,
                    sensors.as_ptr(),
                    sensors.len() as u32,
                    call[6].parse().unwrap(),
                    call[7].parse().unwrap(),
                    mono,
                    wall,
                )
            }
            "readinfomem" => {
                let (offset, length) = (call[4].parse().unwrap(), call[5].parse().unwrap());
                shimmer_host_core_logandstream_read_configuration_memory(
                    p, offset, length, mono, wall,
                )
            }
            "writeinfomem" => {
                let (offset, data) = (call[4].parse().unwrap(), unhex(call[5]));
                let len = data.len() as u32;
                shimmer_host_core_logandstream_write_configuration_memory(
                    p,
                    offset,
                    data.as_ptr(),
                    len,
                    mono,
                    wall,
                )
            }
            "readcardmem" => {
                let (offset, length) = (call[4].parse().unwrap(), call[5].parse().unwrap());
                shimmer_host_core_logandstream_read_expansion_board_memory(
                    p, offset, length, mono, wall,
                )
            }
            "writecardmem" => {
                let (offset, data) = (call[4].parse().unwrap(), unhex(call[5]));
                let len = data.len() as u32;
                shimmer_host_core_logandstream_write_expansion_board_memory(
                    p,
                    offset,
                    data.as_ptr(),
                    len,
                    mono,
                    wall,
                )
            }
            "writeboard" => {
                let board: Vec<u32> = call[4..7].iter().map(|v| v.parse().unwrap()).collect();
                shimmer_host_core_logandstream_write_expansion_board(
                    p, board[0], board[1], board[2], mono, wall,
                )
            }
            "configure" => {
                let data = unhex(call[4]);
                shimmer_host_core_logandstream_configure(
                    p,
                    data.as_ptr(),
                    data.len() as u32,
                    mono,
                    wall,
                )
            }
            "sdfreespace" => shimmer_host_core_logandstream_sd_free_space(p, mono, wall),
            "sdlist" => {
                let path = CString::new(call[5]).unwrap();
                let start = call[4].parse().unwrap();
                shimmer_host_core_logandstream_sd_list_directory(
                    p,
                    path.as_ptr(),
                    start,
                    mono,
                    wall,
                )
            }
            "sdinfo" => {
                let path = CString::new(call[4]).unwrap();
                shimmer_host_core_logandstream_sd_file_info(p, path.as_ptr(), mono, wall)
            }
            "sddelete" => {
                let path = CString::new(call[4]).unwrap();
                shimmer_host_core_logandstream_sd_delete(p, path.as_ptr(), mono, wall)
            }
            "sddownload" => {
                let path = CString::new(call[5]).unwrap();
                let offset = call[4].parse().unwrap();
                shimmer_host_core_logandstream_sd_download(p, path.as_ptr(), offset, mono, wall)
            }
            "sdabort" => shimmer_host_core_logandstream_sd_abort(p, mono, wall),
            "readnames" => shimmer_host_core_logandstream_read_names(p, mono, wall),
            "writenames" => {
                let n: Vec<CString> = call[4..8]
                    .iter()
                    .map(|s| CString::new(*s).unwrap())
                    .collect();
                shimmer_host_core_logandstream_write_names(
                    p,
                    n[0].as_ptr(),
                    n[1].as_ptr(),
                    n[2].as_ptr(),
                    n[3].as_ptr(),
                    mono,
                    wall,
                )
            }
            "restorestocknames" => {
                shimmer_host_core_logandstream_restore_stock_names(p, mono, wall)
            }
            "rebootondisconnect" => shimmer_host_core_logandstream_set_reboot_on_disconnect(
                p,
                call[4].parse().unwrap(),
                mono,
                wall,
            ),
            "probeevents" => shimmer_host_core_logandstream_probe_event_channel(p, mono, wall),
            "eventstream" => shimmer_host_core_logandstream_set_event_stream(
                p,
                call[4].parse().unwrap(),
                mono,
                wall,
            ),
            "readeventstatus" => {
                shimmer_host_core_logandstream_read_event_channel_status(p, mono, wall)
            }
            "probeaudio" => shimmer_host_core_logandstream_probe_audio(p, mono, wall),
            "readaudiostatus" => shimmer_host_core_logandstream_read_audio_status(p, mono, wall),
            // A query: its answer is the line `replay` reads first.
            "macaddress"
            | "calibrations"
            | "sdbackuppath"
            | "names"
            | "namecheck"
            | "if820unsupported"
            | "crc"
            | "memoryread"
            | "olderconfig"
            | "eventchannel"
            | "audio"
            | "firmwarerules"
            | "calibdump"
            | "inquiry"
            | "statusbytes"
            | "calibrationwarnings"
            | "timeline"
            | "rewrittenbytes"
            | "sensorunavailable"
            | "exgmodes"
            | "raterows"
            | "settinggate" => SHIMMER_OK,
            "readbattery" => shimmer_host_core_logandstream_read_battery(p, mono, wall),
            "readstatus" => shimmer_host_core_logandstream_read_status(p, mono, wall),
            "linklost" => {
                let reason = CString::new(call[4]).unwrap();
                shimmer_host_core_logandstream_link_lost(p, reason.as_ptr(), mono, wall)
            }
            other => panic!("unknown call {}", other),
        }
    }
}

/// Replays one trace: each call is made through the ABI, and what it produced must be the
/// trace's lines up to the next call.
/// A connected device's configuration with a trace's `edits` made, and the view `call` asks of it
/// (see `Traced::config_view`): the answer line without its op.
fn config_view(p: *mut ShimmerLogAndStream, call: &[&str]) -> String {
    let c = shimmer_host_core_logandstream_config_new_from_device(p);
    assert!(!c.is_null(), "a configuration after the handshake");
    let edits = call[4];
    if edits != "-" {
        for edit in edits.split(',') {
            let (name, value) = edit.split_once('=').unwrap();
            let number = || value.parse::<i64>().unwrap();
            let key = |k: &str| CString::new(k).unwrap();
            let rc = unsafe {
                if let Some(sensor) = name.strip_prefix("sensor:") {
                    shimmer_host_core_logandstream_config_set_sensor_enabled(
                        c,
                        key(sensor).as_ptr(),
                        number() as i32,
                    )
                } else {
                    match name {
                        "exgmode" => {
                            shimmer_host_core_logandstream_config_set_exg_mode(c, number() as i32)
                        }
                        "eventchannel" => shimmer_host_core_logandstream_config_set_event_channel(
                            c,
                            number() as u32,
                        ),
                        "audio" => {
                            shimmer_host_core_logandstream_config_set_audio(c, number() as u32)
                        }
                        "sampling" => shimmer_host_core_logandstream_config_set_sampling_rate(
                            c,
                            value.parse().unwrap(),
                        ),
                        _ => shimmer_host_core_logandstream_config_set(
                            c,
                            key(name).as_ptr(),
                            number(),
                        ),
                    }
                }
            };
            assert_eq!(rc, SHIMMER_OK, "{}", edit);
        }
    }
    let reason = |t: *const std::os::raw::c_char| if t.is_null() { "none".to_string() } else { text(t) };
    let answer = match call[1] {
        "sensorunavailable" => {
            let key = CString::new(call[5]).unwrap();
            let why = unsafe {
                shimmer_host_core_logandstream_config_sensor_unavailable(c, key.as_ptr())
            };
            format!("{}	{}", call[5], reason(why))
        }
        "settinggate" => {
            let key = CString::new(call[5]).unwrap();
            let why =
                unsafe { shimmer_host_core_logandstream_config_setting_gate(c, key.as_ptr()) };
            format!("{}	{}", call[5], reason(why))
        }
        "exgmodes" => {
            let labels: Vec<String> = (0..shimmer_host_core_logandstream_config_exg_mode_count(c))
                .map(|i| text(shimmer_host_core_logandstream_config_exg_mode_label(c, i)))
                .collect();
            let mut len = 0;
            let bytes = unsafe { shimmer_host_core_logandstream_config_bytes(c, &mut len) };
            let bytes = unsafe { std::slice::from_raw_parts(bytes, len as usize) };
            format!(
                "{}	{}	{}",
                shimmer_host_core_logandstream_config_exg_mode(c),
                if labels.is_empty() {
                    "none".to_string()
                } else {
                    labels.join("|")
                },
                hex(bytes)
            )
        }
        _ => {
            let rows: Vec<String> = (0..shimmer_host_core_logandstream_config_rate_row_count(c))
                .map(|i| {
                    let (mut sensor, mut hz, mut covers) = (std::ptr::null(), 0.0, 0);
                    let rc = unsafe {
                        shimmer_host_core_logandstream_config_rate_row(
                            c,
                            i,
                            &mut sensor,
                            &mut hz,
                            &mut covers,
                        )
                    };
                    assert_eq!(rc, SHIMMER_OK);
                    format!("{}:{:016x}:{}", text(sensor), f64::to_bits(hz), covers)
                })
                .collect();
            let problems: Vec<String> = (0..shimmer_host_core_logandstream_config_problem_count(c))
                .map(|i| text(shimmer_host_core_logandstream_config_problem(c, i)))
                .collect();
            format!(
                "{}	{}",
                if rows.is_empty() { "none".to_string() } else { rows.join(" ") },
                if problems.is_empty() { "none".to_string() } else { problems.join("|") }
            )
        }
    };
    unsafe { shimmer_host_core_logandstream_config_free(c) };
    answer
}

fn replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], TRACE_HEADER, "{}", name);
    let p = shimmer_host_core_logandstream_new();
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
            let mac = shimmer_host_core_logandstream_mac_address(p);
            let mac = if mac.is_null() {
                "none".into()
            } else {
                text(mac)
            };
            got.push(format!("macaddress\t{}", mac));
        }
        if call[1] == "rewrittenbytes" {
            let ranges: Vec<String> = (0
                ..shimmer_host_core_logandstream_config_rewritten_range_count(p))
                .map(|i| {
                    let start = shimmer_host_core_logandstream_config_rewritten_range_start(p, i);
                    let length = shimmer_host_core_logandstream_config_rewritten_range_length(p, i);
                    let mask = shimmer_host_core_logandstream_config_rewritten_range_mask(p, i);
                    format!("{}+{}/{:02x}", start, length, mask)
                })
                .collect();
            got.push(format!(
                "rewrittenbytes	{}",
                if ranges.is_empty() { "none".into() } else { ranges.join(" ") }
            ));
        }
        if call[1] == "if820unsupported" {
            let why = shimmer_host_core_if820_unsupported(p);
            got.push(format!(
                "if820unsupported\t{}",
                if why.is_null() {
                    "none".into()
                } else {
                    text(why)
                }
            ));
        }
        if call[1] == "names" {
            got.push(match shimmer_host_core_logandstream_names_valid(p) {
                -1 => "names\tnone".to_string(),
                valid => {
                    let field = |f| text(shimmer_host_core_logandstream_names(p, f));
                    format!(
                        "names\t{}\t{}\t{}\t{}\t{}",
                        valid,
                        field(0),
                        field(1),
                        field(2),
                        field(3)
                    )
                }
            });
        }
        if call[1] == "namecheck" {
            let (field, name) = (call[4].parse().unwrap(), CString::new(call[5]).unwrap());
            let limit = shimmer_host_core_logandstream_name_limit(p, field);
            let problem =
                unsafe { shimmer_host_core_logandstream_name_problem(p, field, name.as_ptr()) };
            let problem = if problem.is_null() {
                "none".to_string()
            } else {
                text(problem)
            };
            let preview = text(unsafe {
                shimmer_host_core_logandstream_name_preview(p, field, name.as_ptr())
            });
            let stock = text(shimmer_host_core_logandstream_stock_name(p, field));
            got.push(format!(
                "namecheck\t{}\t{}\t{}\t{}",
                limit, problem, preview, stock
            ));
        }
        if call[1] == "crc" {
            got.push(format!(
                "crc\t{}\t{}",
                shimmer_host_core_logandstream_crc_mode(p),
                shimmer_host_core_logandstream_crc_failures(p)
            ));
        }
        if call[1] == "memoryread" {
            let (mut len, mut count) = (0, 0);
            let bytes = unsafe { shimmer_host_core_logandstream_memory_read(p, &mut len) };
            let values =
                unsafe { shimmer_host_core_logandstream_memory_read_values(p, &mut count) };
            got.push(if bytes.is_null() {
                assert!(values.is_null() && count == 0);
                "memoryread\tnone".to_string()
            } else {
                let bytes = unsafe { std::slice::from_raw_parts(bytes, len as usize) };
                let values = unsafe { std::slice::from_raw_parts(values, count as usize) };
                format!("memoryread\t{}\t{}\t{}", values[0], values[1], hex(bytes))
            });
        }
        if call[1] == "calibdump" {
            let mut len = 0;
            let dump = unsafe { shimmer_host_core_logandstream_calibration_dump(p, &mut len) };
            got.push(if dump.is_null() {
                assert_eq!(len, 0);
                "calibdump\tnone".to_string()
            } else {
                let dump = unsafe { std::slice::from_raw_parts(dump, len as usize) };
                format!("calibdump\t{}", hex(dump))
            });
        }
        if call[1] == "inquiry" {
            let (mut len, mut count) = (0, 0);
            let bytes = unsafe { shimmer_host_core_logandstream_inquiry_response(p, &mut len) };
            let ids = unsafe { shimmer_host_core_logandstream_inquiry_channel_ids(p, &mut count) };
            got.push(if bytes.is_null() {
                assert!(ids.is_null() && len == 0 && count == 0);
                "inquiry\tnone".to_string()
            } else {
                assert!(!ids.is_null());
                let bytes = unsafe { std::slice::from_raw_parts(bytes, len as usize) };
                let ids = unsafe { std::slice::from_raw_parts(ids, count as usize) };
                format!("inquiry\t{}\t{}", hex(bytes), hex(ids))
            });
        }
        if call[1] == "statusbytes" {
            let mut len = 0;
            let bytes = unsafe { shimmer_host_core_logandstream_status_bytes(p, &mut len) };
            let pushed = shimmer_host_core_logandstream_status_pushed(p);
            got.push(if bytes.is_null() {
                assert_eq!((len, pushed), (0, -1));
                "statusbytes\tnone".to_string()
            } else {
                let bytes = unsafe { std::slice::from_raw_parts(bytes, len as usize) };
                format!("statusbytes\t{}\t{}", hex(bytes), pushed)
            });
        }
        if call[1] == "olderconfig" {
            let c = shimmer_host_core_logandstream_config_new_from_older_device(p);
            got.push(if c.is_null() {
                "olderconfig\tnone".to_string()
            } else {
                let mut len = 0;
                let bytes = unsafe { shimmer_host_core_logandstream_config_bytes(c, &mut len) };
                let bytes = unsafe { std::slice::from_raw_parts(bytes, len as usize) };
                let line = format!("olderconfig\t{}", hex(bytes));
                unsafe { shimmer_host_core_logandstream_config_free(c) };
                line
            });
        }
        if call[1] == "eventchannel" {
            got.push(format!(
                "eventchannel\t{}",
                shimmer_host_core_logandstream_event_channel(p)
            ));
        }
        if call[1] == "audio" {
            got.push(format!(
                "audio\t{}",
                shimmer_host_core_logandstream_audio(p)
            ));
        }
        if call[1] == "firmwarerules" {
            // A configuration of the trace's bytes for the connected device, as `device` gives
            // it, then the firmware's checks made on it for that device.
            let bytes = unhex(call[4]);
            let device = |item| shimmer_host_core_logandstream_device(p, item) as u32;
            let c = unsafe {
                shimmer_host_core_logandstream_config_new(
                    device(SHIMMER_DEVICE_HARDWARE_VERSION),
                    device(SHIMMER_DEVICE_FIRMWARE_MAJOR),
                    device(SHIMMER_DEVICE_FIRMWARE_MINOR),
                    device(SHIMMER_DEVICE_FIRMWARE_INTERNAL),
                    device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID),
                    device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION),
                    device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL),
                    bytes.as_ptr(),
                    bytes.len() as u32,
                )
            };
            got.push(if c.is_null() {
                "firmwarerules\tnone".to_string()
            } else {
                let changed = shimmer_host_core_logandstream_config_apply_firmware_rules(p, c);
                let mut len = 0;
                let after = unsafe { shimmer_host_core_logandstream_config_bytes(c, &mut len) };
                let after = unsafe { std::slice::from_raw_parts(after, len as usize) };
                let line = format!("firmwarerules\t{}\t{}", changed, hex(after));
                unsafe { shimmer_host_core_logandstream_config_free(c) };
                line
            });
        }
        if matches!(call[1], "sensorunavailable" | "exgmodes" | "raterows" | "settinggate") {
            got.push(format!("{}	{}", call[1], config_view(p, &call)));
        }
        if call[1] == "sdbackuppath" {
            let (stamp, card) = (
                CString::new(call[4]).unwrap(),
                CString::new(call[5]).unwrap(),
            );
            let path = unsafe {
                shimmer_host_core_logandstream_sd_backup_path(p, card.as_ptr(), stamp.as_ptr())
            };
            // Null for a path that would leave the host's folder: an empty line, as every binding
            // gives it.
            let path = if path.is_null() {
                String::new()
            } else {
                text(path)
            };
            got.push(format!("sdbackuppath\t{}", path));
        }
        if call[1] == "timeline" {
            let mut count = 0;
            let values = unsafe { shimmer_host_core_logandstream_timeline_values(p, &mut count) };
            assert_eq!(count, 6);
            let values = unsafe { std::slice::from_raw_parts(values, count as usize) };
            got.push(format!("timeline\t{}", bits(values)));
        }
        if call[1] == "calibrationwarnings" {
            for i in 0..shimmer_host_core_logandstream_calibration_warning_count(p) {
                got.push(format!(
                    "calibrationwarning\t{}\t{}",
                    text(shimmer_host_core_logandstream_calibration_warning_key(p, i)),
                    text(shimmer_host_core_logandstream_calibration_warning(p, i))
                ));
            }
            // Out of range: null.
            let n = shimmer_host_core_logandstream_calibration_warning_count(p);
            assert!(shimmer_host_core_logandstream_calibration_warning_key(p, n).is_null());
            assert!(shimmer_host_core_logandstream_calibration_warning(p, n).is_null());
        }
        if call[1] == "calibrations" {
            for i in 0..shimmer_host_core_logandstream_calibration_count(p) {
                let mut count = 0;
                let values =
                    unsafe { shimmer_host_core_logandstream_calibration_values(p, i, &mut count) };
                let values = unsafe { std::slice::from_raw_parts(values, count as usize) };
                got.push(format!(
                    "calibration\t{}\t{}\t{}\t{}\t{}",
                    shimmer_host_core_logandstream_calibration_sensor_id(p, i),
                    shimmer_host_core_logandstream_calibration_range(p, i),
                    text(shimmer_host_core_logandstream_calibration_sensor_key(p, i)),
                    text(shimmer_host_core_logandstream_calibration_range_label(p, i)),
                    bits(values)
                ));
            }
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
    unsafe { shimmer_host_core_logandstream_free(p) };
}

/// What one call into an SD data file's reader produced, in the trace's form: its events, then
/// the records read so far.
fn sd_drain(f: *mut ShimmerLogAndStreamSdDataFile) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            match shimmer_host_core_logandstream_sd_data_file_next_event(f) {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_INITIALISED => {
                    lines.push(format!(
                        "event\tinitialised\t{}",
                        text(shimmer_host_core_logandstream_sd_data_file_event_text(f))
                    ));
                    for i in 0..shimmer_host_core_logandstream_sd_data_file_channel_count(f) {
                        let format = ["CAL", "UNCAL"]
                            [shimmer_host_core_logandstream_sd_data_file_channel_format(f, i)
                                as usize];
                        let units = text(
                            shimmer_host_core_logandstream_sd_data_file_channel_units(f, i),
                        );
                        let name = text(shimmer_host_core_logandstream_sd_data_file_channel_name(
                            f, i,
                        ));
                        lines.push(format!("channel\t{}\t{}\t{}", format, units, name));
                    }
                }
                SHIMMER_EVENT_LOGANDSTREAM_SAMPLE => {
                    let (mut count, mut len) = (0, 0);
                    let values =
                        shimmer_host_core_logandstream_sd_data_file_event_values(f, &mut count);
                    let values = std::slice::from_raw_parts(values, count as usize);
                    let packet =
                        shimmer_host_core_logandstream_sd_data_file_event_packet(f, &mut len);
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
                        text(shimmer_host_core_logandstream_sd_data_file_event_text(f))
                    ));
                }
            }
        }
        lines.push(format!(
            "records\t{}\t{}",
            shimmer_host_core_logandstream_sd_data_file_records(f),
            shimmer_host_core_logandstream_sd_data_file_dropped_records(f)
        ));
    }
    lines
}

/// Replays one SD data file's trace through a reader.
fn sd_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], SD_TRACE_HEADER, "{}", name);
    let f = shimmer_host_core_logandstream_sd_data_file_new();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let rc = unsafe {
            match call[1] {
                "receive" => {
                    let data = unhex(call[2]);
                    shimmer_host_core_logandstream_sd_data_file_receive(
                        f,
                        data.as_ptr(),
                        data.len() as u32,
                    )
                }
                "finish" => shimmer_host_core_logandstream_sd_data_file_finish(f),
                // A query: its answer is the warnings, not the reader's events.
                "calibrationwarnings" => SHIMMER_OK,
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            }
        };
        assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let expected: Vec<String> = lines[i + 1..end].iter().map(|l| l.to_string()).collect();
        let got = if call[1] == "calibrationwarnings" {
            let n = shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(f);
            assert!(
                shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(f, n).is_null()
            );
            (0..n)
                .map(|i| {
                    format!(
                        "calibrationwarning\t{}\t{}",
                        text(
                            shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(
                                f, i
                            )
                        ),
                        text(shimmer_host_core_logandstream_sd_data_file_calibration_warning(f, i))
                    )
                })
                .collect()
        } else {
            sd_drain(f)
        };
        assert_eq!(
            got,
            expected,
            "{}: the output of the call on line {}",
            name,
            i + 1
        );
        i = end;
    }
    unsafe { shimmer_host_core_logandstream_sd_data_file_free(f) };
}

/// Drains the update's steps as trace lines, then its deadline.
fn if820_drain(u: *mut ShimmerIf820Update) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        let kind = shimmer_host_core_if820_update_next_step(u);
        if kind == SHIMMER_IF820_STEP_NONE {
            break;
        }
        let mut count = 0u32;
        let values: Vec<i64> = unsafe {
            let ptr = shimmer_host_core_if820_update_step_values(u, &mut count);
            if ptr.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(ptr, count as usize).iter().map(|&v| v as i64).collect()
            }
        };
        let step_text = || text(shimmer_host_core_if820_update_step_text(u));
        lines.push(match kind {
            SHIMMER_IF820_STEP_OPEN => format!("step\topen\t{}", values[0]),
            SHIMMER_IF820_STEP_RECONNECT => format!("step\treconnect\t{}", values[0]),
            SHIMMER_IF820_STEP_DROP => "step\tdrop".to_string(),
            SHIMMER_IF820_STEP_WRITE => {
                let mut len = 0u32;
                let bytes = unsafe {
                    let ptr = shimmer_host_core_if820_update_step_bytes(u, &mut len);
                    std::slice::from_raw_parts(ptr, len as usize).to_vec()
                };
                format!("step\twrite\t{}\t{}\t{}", values[0], values[1], hex(&bytes))
            }
            SHIMMER_IF820_STEP_PROGRESS => format!("step\tprogress\t{}\t{}", values[0], values[1]),
            SHIMMER_IF820_STEP_STATUS => format!("step\tstatus\t{}", step_text()),
            SHIMMER_IF820_STEP_FINISHED => {
                let numbers: Vec<String> = values.iter().map(i64::to_string).collect();
                format!("step\tfinished\t{}\t{}", numbers.join("\t"), step_text())
            }
            other => panic!("unknown step {}", other),
        });
    }
    let deadline = shimmer_host_core_if820_update_next_deadline(u);
    lines.push(if deadline < 0 { "deadline\tnone".to_string() } else { format!("deadline\t{}", deadline) });
    lines
}

/// Drains a reconnector's actions as trace lines, then its deadline.
fn reconnect_drain(r: *mut ShimmerReconnector) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        let kind = shimmer_host_core_reconnector_next_action(r);
        if kind == SHIMMER_RECONNECT_ACTION_NONE {
            break;
        }
        let mut count = 0;
        let v = unsafe {
            let p = shimmer_host_core_reconnector_action_values(r, &mut count);
            std::slice::from_raw_parts(p, count as usize).to_vec()
        };
        assert_eq!(v.len(), 3);
        let attempt = v[0] as u32;
        lines.push(match kind {
            SHIMMER_RECONNECT_ACTION_START_ATTEMPT => format!("action\tstart\t{}", attempt),
            SHIMMER_RECONNECT_ACTION_ABANDON_ATTEMPT => format!(
                "action\tabandon\t{}\t{}",
                attempt,
                match v[1] as i32 {
                    SHIMMER_RECONNECT_ABANDONED_TIMEOUT => "timeout",
                    SHIMMER_RECONNECT_ABANDONED_CANCELLED => "cancelled",
                    other => panic!("no reason {}", other),
                }
            ),
            SHIMMER_RECONNECT_ACTION_ATTEMPT_FAILED => format!(
                "action\tfailed\t{}\t{}\t{}",
                attempt,
                v[1] as i32,
                if v[2] < 0.0 { "none".to_string() } else { (v[2] as u64).to_string() }
            ),
            SHIMMER_RECONNECT_ACTION_CLOSE_LATE_LINK => format!("action\tcloselate\t{}", attempt),
            SHIMMER_RECONNECT_ACTION_FINISHED => format!(
                "action\tfinished\t{}",
                match v[1] as i32 {
                    SHIMMER_RECONNECT_OUTCOME_CONNECTED => "connected",
                    SHIMMER_RECONNECT_OUTCOME_CANCELLED => "cancelled",
                    SHIMMER_RECONNECT_OUTCOME_GAVE_UP => "gaveup",
                    other => panic!("no outcome {}", other),
                }
            ),
            other => panic!("no action {}", other),
        });
    }
    let deadline = shimmer_host_core_reconnector_next_deadline(r);
    lines.push(format!(
        "deadline\t{}",
        if deadline < 0 { "none".to_string() } else { deadline.to_string() }
    ));
    lines
}

/// ABI 33: the default policy's reconnector (`reconnector_new`), which no trace makes: the first
/// try 1 s after the loss and allowed 30 s, a failure followed by a 2 s wait, and a cancel ending
/// it.
#[test]
fn the_default_reconnector_tries_at_one_second() {
    let r = shimmer_host_core_reconnector_new(0);
    assert_eq!(shimmer_host_core_reconnector_next_deadline(r), 1000);
    assert_eq!(shimmer_host_core_reconnector_tick(r, 1000), SHIMMER_OK);
    assert_eq!(reconnect_drain(r), ["action	start	1", "deadline	31000"]);
    assert_eq!(shimmer_host_core_reconnector_attempt_failed(r, 1, 1500), SHIMMER_OK);
    assert_eq!(reconnect_drain(r), ["action	failed	1	0	2000", "deadline	3500"]);
    assert_eq!(shimmer_host_core_reconnector_cancel(r), SHIMMER_OK);
    assert_eq!(reconnect_drain(r), ["action	finished	cancelled", "deadline	none"]);
    // A null handle: no deadline, an argument error, no action, no values.
    let none = std::ptr::null_mut();
    assert_eq!(shimmer_host_core_reconnector_next_deadline(none), -1);
    assert_eq!(shimmer_host_core_reconnector_tick(none, 0), SHIMMER_ERROR_ARGUMENT);
    assert_eq!(shimmer_host_core_reconnector_next_action(none), SHIMMER_RECONNECT_ACTION_NONE);
    let mut count = 9;
    assert!(unsafe { shimmer_host_core_reconnector_action_values(none, &mut count) }.is_null());
    assert_eq!(count, 0);
    unsafe { shimmer_host_core_reconnector_free(r) };
}

/// Replays one reconnect trace through a reconnector (ABI 33).
fn reconnect_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], RECONNECT_TRACE_HEADER, "{}", name);
    let p: Vec<&str> = lines[1].split('\t').collect();
    assert_eq!(p[0], "new", "{}", name);
    let r = shimmer_host_core_reconnector_new_with_policy(
        p[1].parse().unwrap(),
        p[2].parse().unwrap(),
        p[3].parse().unwrap(),
        p[4].parse().unwrap(),
        p[5].parse().unwrap(),
        p[6].parse().unwrap(),
        p[7].parse().unwrap(),
        p[8].parse().unwrap(),
        p[9].parse().unwrap(),
    );
    let mut i = 2;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let expected: Vec<String> = lines[i + 1..end].iter().map(|l| l.to_string()).collect();
        let got = if call[1] == "resume" {
            let n: Vec<i32> = call[2..6].iter().map(|v| v.parse().unwrap()).collect();
            let action = shimmer_host_core_logandstream_plan_stream_resume(n[0], n[1], n[2], n[3]);
            vec![format!(
                "resume\t{}",
                match action {
                    SHIMMER_LOGANDSTREAM_STREAM_RESUME_NONE => "none",
                    SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING => "start",
                    SHIMMER_LOGANDSTREAM_STREAM_RESUME_START_STREAMING_AND_LOGGING => "startandlog",
                    other => panic!("no resume {}", other),
                }
            )]
        } else {
            let rc = match call[1] {
                "tick" => shimmer_host_core_reconnector_tick(r, call[2].parse().unwrap()),
                "succeeded" => shimmer_host_core_reconnector_attempt_succeeded(
                    r,
                    call[2].parse().unwrap(),
                    call[3].parse().unwrap(),
                ),
                "failed" => shimmer_host_core_reconnector_attempt_failed(
                    r,
                    call[2].parse().unwrap(),
                    call[3].parse().unwrap(),
                ),
                "cancel" => shimmer_host_core_reconnector_cancel(r),
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            };
            assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
            reconnect_drain(r)
        };
        assert_eq!(got, expected, "{}: the output of the call on line {}", name, i + 1);
        i = end;
    }
    unsafe { shimmer_host_core_reconnector_free(r) };
}

/// Replays one update's trace through the update's handle.
fn if820_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], IF820_TRACE_HEADER, "{}", name);
    let new: Vec<&str> = lines[1].split('\t').collect();
    assert_eq!(new[0], "new", "{}", name);
    let image = unhex(new[1]);
    let u = unsafe {
        shimmer_host_core_if820_update_new(image.as_ptr(), image.len() as u32, new[2].parse().unwrap())
    };
    let mut i = 2;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let n = |k: usize| call[k].parse::<u64>().unwrap();
        let rc = unsafe {
            match call[1] {
                "start" => shimmer_host_core_if820_update_start(u, n(2)),
                "opened" => shimmer_host_core_if820_update_opened(u, n(2) as u32, n(3) as u32, n(4)),
                "openfailed" => {
                    let why = CString::new(call[5]).unwrap();
                    shimmer_host_core_if820_update_open_failed(u, n(2) as u32, why.as_ptr(), n(3) as u32, n(4))
                }
                "written" => shimmer_host_core_if820_update_written(u, n(2) as u32, n(3) as u32, n(4)),
                "status" => shimmer_host_core_if820_update_status(u, n(2) as u32, n(3)),
                "linklost" => shimmer_host_core_if820_update_link_lost(u, n(2)),
                "cancel" => shimmer_host_core_if820_update_cancel(u, n(2)),
                "tick" => shimmer_host_core_if820_update_tick(u, n(2)),
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            }
        };
        assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let expected: Vec<String> = lines[i + 1..end].iter().map(|l| l.to_string()).collect();
        assert_eq!(if820_drain(u), expected, "{}: the output of the call on line {}", name, i + 1);
        i = end;
    }
    unsafe { shimmer_host_core_if820_update_free(u) };
}

/// An empty image: the update's start ends it, once.
#[test]
fn an_update_of_an_empty_image_ends_at_its_start() {
    let u = unsafe { shimmer_host_core_if820_update_new(std::ptr::null(), 0, 0) };
    assert!(!u.is_null());
    assert_eq!(shimmer_host_core_if820_update_start(u, 1000), SHIMMER_OK);
    assert_eq!(
        if820_drain(u),
        ["step\tfinished\t0\t0\t0\t-1\t0\t0\t0\t-1\t0\tthe image is empty", "deadline\tnone"]
    );
    shimmer_host_core_if820_update_start(u, 1001);
    assert_eq!(if820_drain(u), ["deadline\tnone"]);
    unsafe { shimmer_host_core_if820_update_free(u) };
    let refused = unsafe { shimmer_host_core_if820_update_new(std::ptr::null(), 4, 0) };
    assert!(refused.is_null(), "a null image with a length");
}

/// Which modules an image is offered to, through the C ABI.
#[test]
fn the_update_is_offered_through_the_c_abi_only_to_an_older_if820() {
    let banner = CString::new("CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0103, hardware=0x00").unwrap();
    let rn = CString::new("RN4678 V1.23").unwrap();
    let latest = CString::new("1.4.18.18").unwrap();
    unsafe {
        assert_eq!(
            shimmer_host_core_if820_update_available(banner.as_ptr(), latest.as_ptr()),
            1
        );
        assert_eq!(
            shimmer_host_core_if820_update_available(rn.as_ptr(), latest.as_ptr()),
            0
        );
        assert_eq!(
            shimmer_host_core_if820_update_available(std::ptr::null(), latest.as_ptr()),
            SHIMMER_ERROR_ARGUMENT
        );
        let p = shimmer_host_core_logandstream_new();
        assert_eq!(
            text(shimmer_host_core_if820_module_version(p, banner.as_ptr())),
            "1.4.16.16"
        );
        assert!(shimmer_host_core_if820_module_version(p, rn.as_ptr()).is_null());
        assert_eq!(
            text(shimmer_host_core_if820_unsupported(p)),
            "the sensor's hardware and firmware versions are not known"
        );
        shimmer_host_core_logandstream_free(p);
    }
}

/// A test build's image through the C ABI: the build a module runs, which modules it is offered
/// to, and when it has taken. The module's label, from a protocol and from a dock.
#[test]
fn a_test_build_and_the_module_label_through_the_c_abi() {
    let c = |s: &str| CString::new(s).unwrap();
    let v18 = c("CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50");
    let t254 = c("CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50, build=test_254");
    let t249 = c("CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50, build=test_249");
    let rn = c("RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc");
    let (version, build) = (c("1.4.18.18"), c("test_249"));
    let replaces = c("release, test_254");
    unsafe {
        let p = shimmer_host_core_logandstream_new();
        assert_eq!(text(shimmer_host_core_if820_module_build(p, t249.as_ptr())), "test_249");
        assert!(shimmer_host_core_if820_module_build(p, v18.as_ptr()).is_null());
        assert!(shimmer_host_core_if820_module_build(p, std::ptr::null()).is_null());

        let offered = |banner: &CString, replaces: *const std::os::raw::c_char| {
            shimmer_host_core_if820_update_offered(banner.as_ptr(), version.as_ptr(), build.as_ptr(), replaces)
        };
        assert_eq!(offered(&v18, replaces.as_ptr()), 1);
        assert_eq!(offered(&t254, replaces.as_ptr()), 1);
        assert_eq!(offered(&t249, replaces.as_ptr()), 0);
        assert_eq!(offered(&rn, replaces.as_ptr()), 0);
        assert_eq!(offered(&v18, std::ptr::null()), 0, "no list: same version not offered");
        assert_eq!(
            shimmer_host_core_if820_update_offered(std::ptr::null(), version.as_ptr(), build.as_ptr(), replaces.as_ptr()),
            SHIMMER_ERROR_ARGUMENT
        );
        // An empty build is a public release.
        let none = c("");
        assert_eq!(
            shimmer_host_core_if820_update_offered(t254.as_ptr(), version.as_ptr(), none.as_ptr(), c("test_254").as_ptr()),
            1
        );

        assert_eq!(shimmer_host_core_if820_update_installed(t249.as_ptr(), version.as_ptr(), build.as_ptr()), 1);
        assert_eq!(shimmer_host_core_if820_update_installed(t254.as_ptr(), version.as_ptr(), build.as_ptr()), 0);
        assert_eq!(shimmer_host_core_if820_update_installed(v18.as_ptr(), version.as_ptr(), std::ptr::null()), 1);
        assert_eq!(
            shimmer_host_core_if820_update_installed(v18.as_ptr(), std::ptr::null(), std::ptr::null()),
            SHIMMER_ERROR_ARGUMENT
        );

        assert_eq!(text(shimmer_host_core_logandstream_bluetooth_module_label(p, t249.as_ptr())), "IF820 v1.4.18.18 test_249");
        assert_eq!(text(shimmer_host_core_logandstream_bluetooth_module_label(p, rn.as_ptr())), "RN4678 v1.23");
        assert!(shimmer_host_core_logandstream_bluetooth_module_label(p, c("").as_ptr()).is_null());
        assert!(shimmer_host_core_logandstream_bluetooth_module_label(p, std::ptr::null()).is_null());
        shimmer_host_core_logandstream_free(p);

        let d = shimmer_host_core_logandstream_dock_new();
        assert_eq!(text(shimmer_host_core_logandstream_dock_bluetooth_module_label(d, v18.as_ptr())), "IF820 v1.4.18.18");
        assert!(shimmer_host_core_logandstream_dock_bluetooth_module_label(d, c("  \r\n").as_ptr()).is_null());
        shimmer_host_core_logandstream_dock_free(d);
    }
}

#[test]
fn every_trace_replays_identically_through_the_c_abi() {
    let (mut protocol, mut sd, mut if820, mut docks, mut bases) = (0, 0, 0, 0, 0);
    let (mut sessions, mut reports) = (0, 0);
    let (mut verisense_sessions, mut dfus) = (0, 0);
    let (mut files, mut events, mut audio) = (0, 0, 0);
    let mut button_modes = 0;
    let mut reconnects = 0;
    let mut spans = 0;
    for path in common::all_traces() {
        if path.extension().is_some_and(|e| e == "trace") {
            let trace = fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            if trace.starts_with(SD_TRACE_HEADER) {
                sd_replay(name, &trace);
                sd += 1;
            } else if trace.starts_with(IF820_TRACE_HEADER) {
                if820_replay(name, &trace);
                if820 += 1;
            } else if trace.starts_with(RECONNECT_TRACE_HEADER) {
                reconnect_replay(name, &trace);
                reconnects += 1;
            } else if trace.starts_with(DOCK_TRACE_HEADER) {
                dock_replay(name, &trace);
                docks += 1;
            } else if trace.starts_with(SMART_DOCK_TRACE_HEADER) {
                smart_dock_replay(name, &trace);
                bases += 1;
            } else if trace.starts_with(SD_SESSION_TRACE_HEADER) {
                sd_session_replay(name, &trace);
                sessions += 1;
            } else if trace.starts_with(FACTORY_REPORT_TRACE_HEADER) {
                factory_report_replay(name, &trace);
                reports += 1;
            } else if trace.starts_with(VERISENSE_SESSION_TRACE_HEADER) {
                verisense_session_replay(name, &trace);
                verisense_sessions += 1;
            } else if trace.starts_with(VERISENSE_DFU_TRACE_HEADER) {
                verisense_dfu_replay(name, &trace);
                dfus += 1;
            } else if trace.starts_with(FILE_RECORDS_TRACE_HEADER) {
                file_records_replay(name, &trace);
                files += 1;
            } else if trace.starts_with(BUTTON_MODE_TRACE_HEADER) {
                button_mode_replay(name, &trace);
                button_modes += 1;
            } else if trace.starts_with(SPAN_TRACE_HEADER) {
                span_replay(name, &trace);
                spans += 1;
            } else {
                replay(name, &trace);
                protocol += 1;
                events += usize::from(name.starts_with("event_channel_"));
                audio += usize::from(name.starts_with("audio_"));
            }
        }
    }
    assert!(protocol >= 20, "only {} protocol traces", protocol);
    assert!(sd >= 7, "only {} SD data file traces", sd);
    assert!(if820 >= 10, "only {} module update traces", if820);
    assert!(docks >= 20, "only {} dock traces", docks);
    assert!(bases >= 20, "only {} smart dock traces", bases);
    assert!(sessions >= 3, "only {} SD session traces", sessions);
    assert!(reports >= 11, "only {} factory report traces", reports);
    assert!(verisense_sessions >= 19, "only {} Verisense session traces", verisense_sessions);
    assert!(dfus >= 6, "only {} Verisense DFU traces", dfus);
    assert!(files >= 3, "only {} file records traces", files);
    assert_eq!(button_modes, 1, "button mode traces");
    assert!(reconnects >= 5, "only {} reconnect traces", reconnects);
    assert!(spans >= 8, "only {} Span traces", spans);
    assert!(events >= 12, "only {} event channel traces", events);
    assert!(audio >= 9, "only {} audio traces", audio);
}

/// ABI 28: the handshake's checksum mode, 1 until set; 0, 1 and 2 taken; a mode above 2 an invalid
/// argument, as a mode that is not a byte is to set_crc_mode, and the setting kept; a null handle
/// refused.
#[test]
fn the_handshake_checksum_mode_is_set_and_a_mode_above_2_refused() {
    let p = shimmer_host_core_logandstream_new();
    assert_eq!(shimmer_host_core_logandstream_handshake_crc_mode(p), 1);
    for mode in [0u32, 2, 1, 2] {
        assert_eq!(
            shimmer_host_core_logandstream_set_handshake_crc_mode(p, mode),
            SHIMMER_OK
        );
        assert_eq!(
            shimmer_host_core_logandstream_handshake_crc_mode(p),
            mode as i32
        );
    }
    for mode in [3u32, 255, 256, u32::MAX] {
        assert_eq!(
            shimmer_host_core_logandstream_set_handshake_crc_mode(p, mode),
            SHIMMER_ERROR_ARGUMENT,
            "mode {}",
            mode
        );
        assert_eq!(shimmer_host_core_logandstream_handshake_crc_mode(p), 2);
    }
    let null = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_logandstream_set_handshake_crc_mode(null, 1),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(shimmer_host_core_logandstream_handshake_crc_mode(null), -1);
    unsafe { shimmer_host_core_logandstream_free(p) };
}

#[test]
fn the_abi_reports_its_version() {
    assert_eq!(shimmer_host_core_abi_version(), 51);
    assert_eq!(
        text(shimmer_host_core_version()),
        env!("CARGO_PKG_VERSION")
    );
}

/// A factory test suite is a byte: one that is not is refused as an argument, and nothing happens.
#[test]
fn a_factory_test_suite_that_is_not_a_byte_is_an_argument_error() {
    let p = shimmer_host_core_logandstream_new();
    assert_eq!(
        shimmer_host_core_logandstream_connect(p, 1000, 2000),
        SHIMMER_OK
    );
    drain(p);
    assert_eq!(
        shimmer_host_core_logandstream_start_factory_test(p, 256, 1010, 2010),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(drain(p), ["deadline\t1300"]);
    assert_eq!(
        shimmer_host_core_logandstream_state(p),
        1,
        "still CONNECTING"
    );
    unsafe { shimmer_host_core_logandstream_free(p) };
}

/// What a host building configuration bytes reads: the device's configuration as the handshake
/// read it (in this trace, the bytes then written back unchanged), and the device it came from.
#[test]
fn a_host_reads_the_configuration_and_the_device_it_came_from() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/config_bytes_unchanged.trace")).unwrap();
    let p = shimmer_host_core_logandstream_new();
    let device = |item| shimmer_host_core_logandstream_device(p, item);
    let mut len = 7;
    unsafe {
        assert!(shimmer_host_core_logandstream_configuration(p, &mut len).is_null());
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
        let config = shimmer_host_core_logandstream_configuration(p, &mut len);
        assert_eq!(len, 384);
        assert_eq!(
            std::slice::from_raw_parts(config, len as usize),
            &written[..]
        );
        assert!(shimmer_host_core_logandstream_configuration(p, std::ptr::null_mut()).is_null());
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
        SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID,
        SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION,
        SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL,
    ];
    assert_eq!(board.map(device), [48, 8, 1]);
    assert_eq!(device(99), -1, "an unknown item");
    unsafe { shimmer_host_core_logandstream_free(p) };
}

#[test]
fn null_pointers_are_refused_not_dereferenced() {
    let null = std::ptr::null_mut();
    let mut len = 7;
    unsafe {
        assert_eq!(
            shimmer_host_core_logandstream_connect(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_start_logging(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_stop_logging(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_start_factory_test(null, 0, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_read_bluetooth_module_version(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_toggle_led(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_update_sd_log_config(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_logandstream_mac_address(null).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_sd_free_space(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_abort(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        let path = CString::new("data").unwrap();
        for rc in [
            shimmer_host_core_logandstream_sd_list_directory(null, path.as_ptr(), 0, 0, 0),
            shimmer_host_core_logandstream_sd_file_info(null, path.as_ptr(), 0, 0),
            shimmer_host_core_logandstream_sd_delete(null, path.as_ptr(), 0, 0),
            shimmer_host_core_logandstream_sd_download(null, path.as_ptr(), 0, 0, 0),
        ] {
            assert_eq!(rc, SHIMMER_ERROR_ARGUMENT);
        }
        assert_eq!(
            shimmer_host_core_logandstream_read_names(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_restore_stock_names(null, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_set_reboot_on_disconnect(null, 1, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_write_names(
                null,
                path.as_ptr(),
                path.as_ptr(),
                path.as_ptr(),
                path.as_ptr(),
                0,
                0
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_logandstream_names(null, 0).is_null());
        assert_eq!(shimmer_host_core_logandstream_names_valid(null), -1);
        assert_eq!(shimmer_host_core_logandstream_name_limit(null, 0), -1);
        assert!(shimmer_host_core_logandstream_name_problem(null, 0, path.as_ptr()).is_null());
        assert!(shimmer_host_core_logandstream_name_preview(null, 0, path.as_ptr()).is_null());
        assert!(shimmer_host_core_logandstream_stock_name(null, 0).is_null());
        assert_eq!(shimmer_host_core_logandstream_sd_entry_count(null), 0);
        assert!(shimmer_host_core_logandstream_sd_entry_name(null, 0).is_null());
        let mut count = 7;
        assert!(shimmer_host_core_logandstream_sd_entry_values(null, 0, &mut count).is_null());
        assert_eq!(count, 0);
        assert!(
            shimmer_host_core_logandstream_sd_backup_path(null, path.as_ptr(), path.as_ptr())
                .is_null()
        );
        assert_eq!(shimmer_host_core_logandstream_calibration_count(null), 0);
        assert_eq!(
            shimmer_host_core_logandstream_calibration_sensor_id(null, 0),
            -1
        );
        assert_eq!(
            shimmer_host_core_logandstream_calibration_range(null, 0),
            -1
        );
        assert!(shimmer_host_core_logandstream_calibration_sensor_key(null, 0).is_null());
        assert!(shimmer_host_core_logandstream_calibration_range_label(null, 0).is_null());
        let mut count = 7;
        assert!(shimmer_host_core_logandstream_calibration_values(null, 0, &mut count).is_null());
        assert_eq!(count, 0);
        assert_eq!(
            shimmer_host_core_logandstream_receive(null, std::ptr::null(), 0, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_state(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_host_core_logandstream_next_deadline(null), -1);
        assert!(shimmer_host_core_logandstream_next_write(null, &mut len).is_null());
        assert_eq!(len, 0);
        assert_eq!(
            shimmer_host_core_logandstream_next_event(null),
            SHIMMER_EVENT_NONE
        );
        shimmer_host_core_logandstream_free(null);

        let p = shimmer_host_core_logandstream_new();
        assert_eq!(
            shimmer_host_core_logandstream_receive(p, std::ptr::null(), 3, 0, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_receive(p, std::ptr::null(), 0, 0, 0),
            SHIMMER_OK
        );
        assert!(shimmer_host_core_logandstream_next_write(p, std::ptr::null_mut()).is_null());
        assert!(
            shimmer_host_core_logandstream_channel_name(p, 0).is_null(),
            "no channels before the handshake"
        );
        assert_eq!(shimmer_host_core_logandstream_channel_format(p, 0), -1);
        // ABI 32: the RealTime channel off by default, and nothing placed before a stream.
        assert_eq!(shimmer_host_core_logandstream_sensor_clock_time(p), 0);
        assert_eq!(
            shimmer_host_core_logandstream_sensor_clock_time(std::ptr::null_mut()),
            -1
        );
        let mut count = 9;
        let none = shimmer_host_core_logandstream_timeline_values(std::ptr::null_mut(), &mut count);
        assert!(none.is_null());
        assert_eq!(count, 0);
        let values = shimmer_host_core_logandstream_timeline_values(p, &mut count);
        assert_eq!(count, 6);
        assert_eq!(*values, 0.0);
        // ABI 37: no skew before a stream is placed.
        assert!((*values.add(5)).is_nan());
        // ABI 30: no calibration warnings before the handshake, and none for a null handle.
        assert_eq!(
            shimmer_host_core_logandstream_calibration_warning_count(p),
            0
        );
        assert!(shimmer_host_core_logandstream_calibration_warning_key(p, 0).is_null());
        assert!(shimmer_host_core_logandstream_calibration_warning(p, 0).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_calibration_warning_count(std::ptr::null_mut()),
            0
        );
        assert!(
            shimmer_host_core_logandstream_calibration_warning(std::ptr::null_mut(), 0).is_null()
        );
        shimmer_host_core_logandstream_free(p);

        let no_file = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_calibration_warning_count(no_file),
            0
        );
        assert!(
            shimmer_host_core_logandstream_sd_data_file_calibration_warning_key(no_file, 0)
                .is_null()
        );
        assert!(
            shimmer_host_core_logandstream_sd_data_file_calibration_warning(no_file, 0).is_null()
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_receive(no_file, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_finish(no_file),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_logandstream_sd_data_file_sampling_rate(no_file).is_nan());
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_records(no_file),
            0
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_next_event(no_file),
            SHIMMER_EVENT_NONE
        );
        shimmer_host_core_logandstream_sd_data_file_free(no_file);

        let f = shimmer_host_core_logandstream_sd_data_file_new();
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_receive(f, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_receive(f, std::ptr::null(), 0),
            SHIMMER_OK
        );
        assert!(shimmer_host_core_logandstream_sd_data_file_sampling_rate(f).is_nan());
        assert!(
            shimmer_host_core_logandstream_sd_data_file_channel_name(f, 0).is_null(),
            "no channels before the header"
        );
        assert!(
            shimmer_host_core_logandstream_sd_data_file_event_values(f, std::ptr::null_mut())
                .is_null()
        );
        shimmer_host_core_logandstream_sd_data_file_free(f);
    }
}

/// A configuration edited through the C ABI comes out as the same edits make it in Rust: the
/// settings and sensors listed, a range and a name set, a sensor turned off with what the rules
/// changed, a refusal and why, and the bytes. A connected device's configuration is the bytes its
/// handshake read.
#[test]
fn a_host_edits_a_configuration_as_the_core_does() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/config_bytes_unchanged.trace")).unwrap();
    let p = shimmer_host_core_logandstream_new();
    let key = |k: &str| CString::new(k).unwrap();
    unsafe {
        assert!(shimmer_host_core_logandstream_config_new_from_device(p).is_null());
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            if call[1] == "writeconfig" {
                break;
            }
            assert_eq!(make_call(p, &call), SHIMMER_OK);
            drain(p);
        }
        let mut len = 0;
        let held = shimmer_host_core_logandstream_configuration(p, &mut len);
        let held = std::slice::from_raw_parts(held, len as usize).to_vec();
        let from_device = shimmer_host_core_logandstream_config_new_from_device(p);
        assert!(!from_device.is_null());
        let bytes = shimmer_host_core_logandstream_config_bytes(from_device, &mut len);
        assert_eq!(std::slice::from_raw_parts(bytes, len as usize), &held[..]);
        shimmer_host_core_logandstream_config_free(from_device);

        let c =
            shimmer_host_core_logandstream_config_new(10, 1, 1, 16, 48, 8, 1, held.as_ptr(), len);
        assert!(!c.is_null());
        let mut ours = Configuration::for_device(10, (1, 1, 16), [48, 8, 1], &held).unwrap();
        let settings = ours.settings();
        assert_eq!(
            shimmer_host_core_logandstream_config_setting_count(c),
            settings.len() as u32
        );
        for (i, s) in settings.iter().enumerate() {
            let i = i as u32;
            assert_eq!(
                text(shimmer_host_core_logandstream_config_setting_key(c, i)),
                s.key
            );
            assert_eq!(
                text(shimmer_host_core_logandstream_config_setting_label(c, i)),
                s.label
            );
            assert_eq!(
                shimmer_host_core_logandstream_config_setting_is_text(c, i),
                i32::from(s.text)
            );
            let read_only = shimmer_host_core_logandstream_config_setting_read_only(c, i);
            assert_eq!(
                (!read_only.is_null()).then(|| text(read_only)),
                s.read_only.map(String::from)
            );
            assert_eq!(
                shimmer_host_core_logandstream_config_setting_option_count(c, i),
                s.options.len() as u32
            );
            for (j, &(value, label)) in s.options.iter().enumerate() {
                let j = j as u32;
                assert_eq!(
                    shimmer_host_core_logandstream_config_setting_option_value(c, i, j),
                    value
                );
                let option = shimmer_host_core_logandstream_config_setting_option_label(c, i, j);
                assert_eq!(text(option), label);
            }
        }
        let n = settings.len() as u32;
        assert!(shimmer_host_core_logandstream_config_setting_key(c, n).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_config_setting_is_text(c, n),
            -1
        );
        let sensors = ours.sensors();
        assert_eq!(
            shimmer_host_core_logandstream_config_sensor_count(c),
            sensors.len() as u32
        );
        for (i, s) in sensors.iter().enumerate() {
            assert_eq!(
                text(shimmer_host_core_logandstream_config_sensor_key(
                    c, i as u32
                )),
                *s
            );
        }

        // A range, a name, a sensor off and the sampling rate, each as the core makes it.
        let gyro_range = key("gyro_range");
        assert_eq!(
            shimmer_host_core_logandstream_config_set(c, gyro_range.as_ptr(), 2),
            SHIMMER_OK
        );
        ours.set("gyro_range", 2).unwrap();
        let mut value = -1;
        assert_eq!(
            shimmer_host_core_logandstream_config_get(c, gyro_range.as_ptr(), &mut value),
            SHIMMER_OK
        );
        assert_eq!(value, 2);
        let (device_name, name) = (key("device_name"), key("Bench_2F31"));
        assert_eq!(
            shimmer_host_core_logandstream_config_set_text(c, device_name.as_ptr(), name.as_ptr()),
            SHIMMER_OK
        );
        ours.set_text("device_name", "Bench_2F31").unwrap();
        let read = shimmer_host_core_logandstream_config_get_text(c, device_name.as_ptr());
        assert_eq!(text(read), "Bench_2F31");
        let gsr = key("gsr");
        assert_eq!(
            shimmer_host_core_logandstream_config_sensor_enabled(c, gsr.as_ptr()),
            i32::from(ours.sensor_enabled("gsr").unwrap())
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_sensor_enabled(c, gsr.as_ptr(), 0),
            SHIMMER_OK
        );
        let notes = ours.set_sensor_enabled("gsr", false).unwrap();
        assert_eq!(
            shimmer_host_core_logandstream_config_note_count(c),
            notes.len() as u32
        );
        for (i, note) in notes.iter().enumerate() {
            assert_eq!(
                &text(shimmer_host_core_logandstream_config_note(c, i as u32)),
                note
            );
        }
        assert_eq!(
            shimmer_host_core_logandstream_config_sensor_enabled(c, gsr.as_ptr()),
            0
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_sampling_rate(c, 102.4),
            SHIMMER_OK
        );
        ours.set_sampling_rate(102.4);
        assert_eq!(
            shimmer_host_core_logandstream_config_sampling_rate(c),
            ours.sampling_rate()
        );
        let bytes = shimmer_host_core_logandstream_config_bytes(c, &mut len);
        assert_eq!(
            std::slice::from_raw_parts(bytes, len as usize),
            ours.bytes()
        );
        let problems = ours.problems();
        assert_eq!(
            shimmer_host_core_logandstream_config_problem_count(c),
            problems.len() as u32
        );
        for (i, problem) in problems.iter().enumerate() {
            assert_eq!(
                &text(shimmer_host_core_logandstream_config_problem(c, i as u32)),
                problem
            );
        }

        // Refusals: why is in the message, and the bytes stay as they were.
        let why = ours.set("gyro_range", 9).unwrap_err();
        assert_eq!(
            shimmer_host_core_logandstream_config_set(c, gyro_range.as_ptr(), 9),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(text(shimmer_host_core_logandstream_config_message(c)), why);
        let unknown = key("no_such_setting");
        assert_eq!(
            shimmer_host_core_logandstream_config_get(c, unknown.as_ptr(), &mut value),
            SHIMMER_ERROR_REFUSED
        );
        assert!(!text(shimmer_host_core_logandstream_config_message(c)).is_empty());
        assert_eq!(
            shimmer_host_core_logandstream_config_set_sensor_enabled(c, unknown.as_ptr(), 1),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_sensor_enabled(c, unknown.as_ptr()),
            -1
        );
        assert!(shimmer_host_core_logandstream_config_get_text(c, gyro_range.as_ptr()).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_config_set(c, gyro_range.as_ptr(), 1),
            SHIMMER_OK
        );
        assert_eq!(text(shimmer_host_core_logandstream_config_message(c)), "");
        ours.set("gyro_range", 1).unwrap();
        let bytes = shimmer_host_core_logandstream_config_bytes(c, &mut len);
        assert_eq!(
            std::slice::from_raw_parts(bytes, len as usize),
            ours.bytes()
        );

        // Bytes the library does not edit, and null pointers.
        let short =
            shimmer_host_core_logandstream_config_new(10, 1, 1, 16, 48, 8, 1, held.as_ptr(), 100);
        assert!(short.is_null());
        let shimmer2 =
            shimmer_host_core_logandstream_config_new(2, 1, 1, 16, 48, 8, 1, held.as_ptr(), len);
        assert!(shimmer2.is_null());
        let old =
            shimmer_host_core_logandstream_config_new(3, 0, 5, 3, 48, 4, 2, held.as_ptr(), len);
        assert!(old.is_null(), "v0.5.3 has no configuration memory");
        let board =
            shimmer_host_core_logandstream_config_new(10, 1, 1, 16, 48, 8, 256, held.as_ptr(), len);
        assert!(board.is_null());
        assert_eq!(
            shimmer_host_core_logandstream_config_set(c, std::ptr::null(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        let no_value = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_logandstream_config_get(c, gyro_range.as_ptr(), no_value),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_logandstream_config_bytes(c, std::ptr::null_mut()).is_null());
        let null = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_logandstream_config_set(null, gyro_range.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_get(null, gyro_range.as_ptr(), &mut value),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_text(
                null,
                device_name.as_ptr(),
                name.as_ptr()
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_sensor_enabled(null, gsr.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_sampling_rate(null, 51.2),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_host_core_logandstream_config_setting_count(null), 0);
        assert!(shimmer_host_core_logandstream_config_message(null).is_null());
        assert!(
            shimmer_host_core_logandstream_config_new_from_device(std::ptr::null_mut()).is_null()
        );
        shimmer_host_core_logandstream_config_free(null);
        shimmer_host_core_logandstream_config_free(c);
        shimmer_host_core_logandstream_free(p);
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
    let rc = shimmer_host_core_verisense_request(
        m,
        request,
        time_ms,
        data.as_ptr(),
        data.len() as u32,
    );
    let mut len = 7;
    let bytes = shimmer_host_core_verisense_request_bytes(m, &mut len);
    match rc {
        SHIMMER_OK => {
            assert_eq!(text(shimmer_host_core_verisense_refusal(m)), "");
            Ok(std::slice::from_raw_parts(bytes, len as usize).to_vec())
        }
        SHIMMER_ERROR_REFUSED => {
            assert!(bytes.is_null() && len == 0, "nothing built after a refusal");
            Err(text(shimmer_host_core_verisense_refusal(m)))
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
    use shimmer_host_core::verisense::message as vm;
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
    let m = shimmer_host_core_verisense_new();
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
        for unknown in [0, 27, -1] {
            assert_eq!(
                shimmer_host_core_verisense_request(m, unknown, 0, std::ptr::null(), 0),
                SHIMMER_ERROR_ARGUMENT
            );
        }
        let mut len = 0;
        let bytes = shimmer_host_core_verisense_request_bytes(m, &mut len);
        assert_eq!(std::slice::from_raw_parts(bytes, len as usize), &status[..]);
        shimmer_host_core_verisense_free(m);
    }
}

/// What the messages handle drained after a notification, in the core's terms.
unsafe fn verisense_received(m: *mut ShimmerVerisenseMessages) -> Vec<Received> {
    let mut received = Vec::new();
    loop {
        match shimmer_host_core_verisense_next_received(m) {
            SHIMMER_VERISENSE_RECEIVED_NONE => break,
            SHIMMER_VERISENSE_RECEIVED_MESSAGE => {
                assert_eq!(shimmer_host_core_verisense_received_dropped(m), 0);
                let mut len = 7;
                let payload = shimmer_host_core_verisense_received_payload(m, &mut len);
                assert!(!payload.is_null());
                received.push(Received::Message(Message {
                    header: shimmer_host_core_verisense_received_header(m) as u8,
                    payload: std::slice::from_raw_parts(payload, len as usize).to_vec(),
                }));
            }
            SHIMMER_VERISENSE_RECEIVED_DROPPED => {
                assert_eq!(shimmer_host_core_verisense_received_header(m), -1);
                let mut len = 7;
                let payload = shimmer_host_core_verisense_received_payload(m, &mut len);
                assert!(payload.is_null() && len == 0);
                received.push(Received::Dropped(
                    shimmer_host_core_verisense_received_dropped(m) as usize,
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
    let m = shimmer_host_core_verisense_new();
    let mut ours = MessageAssembler::new();
    let mut messages = 0;
    unsafe {
        for n in notifications {
            match n {
                Some(n) => {
                    let expected = ours.push(&n);
                    let rc = shimmer_host_core_verisense_receive(m, n.as_ptr(), n.len() as u32);
                    assert_eq!(rc, SHIMMER_OK);
                    assert_eq!(verisense_received(m), expected, "{:02x?}", n);
                    messages += expected.len();
                }
                None => {
                    ours.reset();
                    assert_eq!(shimmer_host_core_verisense_reset(m), SHIMMER_OK);
                }
            }
        }
        assert!(messages > 10);
        // A notification's messages wait until drained, across another notification and a reset.
        let ack = [0x44, 0x00, 0x00];
        shimmer_host_core_verisense_receive(m, ack.as_ptr(), 3);
        shimmer_host_core_verisense_reset(m);
        shimmer_host_core_verisense_receive(m, ack.as_ptr(), 3);
        assert_eq!(verisense_received(m).len(), 2);
        assert_eq!(
            shimmer_host_core_verisense_crc_check(sample[3..].as_ptr(), 12),
            1
        );
        assert_eq!(
            shimmer_host_core_verisense_crc_check(corrupted[3..].as_ptr(), 12),
            0
        );
        assert_eq!(
            shimmer_host_core_verisense_crc_check(std::ptr::null(), 0),
            0
        );
        assert_eq!(
            shimmer_host_core_verisense_crc_check(std::ptr::null(), 2),
            SHIMMER_ERROR_ARGUMENT
        );
        shimmer_host_core_verisense_free(m);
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
    let rc = shimmer_host_core_verisense_parse_payload(
        m,
        kind,
        payload.as_ptr(),
        payload.len() as u32,
    );
    if rc == SHIMMER_ERROR_REFUSED {
        assert_eq!(shimmer_host_core_verisense_payload_record_count(m), 0);
        return Err(text(shimmer_host_core_verisense_refusal(m)));
    }
    assert_eq!(rc, SHIMMER_OK);
    assert_eq!(text(shimmer_host_core_verisense_refusal(m)), "");
    let records = shimmer_host_core_verisense_payload_record_count(m);
    Ok((0..records)
        .map(|r| {
            let n = shimmer_host_core_verisense_payload_field_count(m, r);
            assert!(shimmer_host_core_verisense_payload_field_key(m, r, n).is_null());
            (0..n)
                .map(|i| {
                    let key = text(shimmer_host_core_verisense_payload_field_key(m, r, i));
                    let t = shimmer_host_core_verisense_payload_field_text(m, r, i);
                    let number = shimmer_host_core_verisense_payload_field_number(m, r, i);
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
/// tests/verisense/payloads.rs's.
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
    let m = shimmer_host_core_verisense_new();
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
                shimmer_host_core_verisense_parse_payload(m, unknown, t.as_ptr(), 7),
                SHIMMER_ERROR_ARGUMENT
            );
        }
        assert_eq!(shimmer_host_core_verisense_payload_record_count(m), 1);
        assert_eq!(
            text(shimmer_host_core_verisense_payload_field_key(m, 0, 0)),
            before[0][0].0
        );
        assert!(shimmer_host_core_verisense_payload_field_text(m, 0, 0).is_null());
        assert!(shimmer_host_core_verisense_payload_field_number(m, 1, 0).is_nan());
        assert!(shimmer_host_core_verisense_payload_field_number(m, 0, 9).is_nan());
        shimmer_host_core_verisense_free(m);
    }
}

/// The driver's default operational configuration (OperationalConfigPayload
/// .DEFAULT_OP_CONFIG_BYTES_FW_1_02_70), with Bluetooth, USB, the device and recording on, every
/// sensor and every rate off: tests/verisense/operational_config_edits.rs's.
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
    let bytes = shimmer_host_core_verisense_config_bytes(c, &mut len);
    std::slice::from_raw_parts(bytes, len as usize).to_vec()
}

unsafe fn verisense_notes(c: *mut ShimmerVerisenseConfig) -> Vec<String> {
    (0..shimmer_host_core_verisense_config_note_count(c))
        .map(|i| text(shimmer_host_core_verisense_config_note(c, i)))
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
            let c = shimmer_host_core_verisense_config_new(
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
                shimmer_host_core_verisense_config_setting_count(c),
                settings.len() as u32
            );
            for (i, s) in settings.iter().enumerate() {
                let i = i as u32;
                assert_eq!(
                    text(shimmer_host_core_verisense_config_setting_key(c, i)),
                    s.key
                );
                assert_eq!(
                    text(shimmer_host_core_verisense_config_setting_label(c, i)),
                    s.label
                );
                assert!(
                    !s.text && s.read_only.is_none(),
                    "every setting a number, settable"
                );
                assert_eq!(
                    shimmer_host_core_verisense_config_setting_option_count(c, i),
                    s.options.len() as u32
                );
                for (j, &(value, label)) in s.options.iter().enumerate() {
                    let j = j as u32;
                    assert_eq!(
                        shimmer_host_core_verisense_config_setting_option_value(c, i, j),
                        value
                    );
                    assert_eq!(
                        text(shimmer_host_core_verisense_config_setting_option_label(
                            c, i, j
                        )),
                        label
                    );
                }
                let mut value = -1;
                let k = key(s.key);
                assert_eq!(
                    shimmer_host_core_verisense_config_get(c, k.as_ptr(), &mut value),
                    SHIMMER_OK
                );
                assert_eq!(Some(value), ours.get(s.key), "{}", s.key);
            }
            let n = settings.len() as u32;
            assert!(shimmer_host_core_verisense_config_setting_key(c, n).is_null());
            assert_eq!(
                shimmer_host_core_verisense_config_setting_option_count(c, n),
                0
            );
            let sensors = ours.sensors();
            assert_eq!(
                shimmer_host_core_verisense_config_sensor_count(c),
                sensors.len() as u32
            );
            // Every sensor on, then off: the bits, the rates and the notes as the core makes them.
            for (i, s) in sensors.iter().enumerate() {
                assert_eq!(
                    text(shimmer_host_core_verisense_config_sensor_key(
                        c, i as u32
                    )),
                    *s
                );
                let k = key(s);
                for on in [true, false] {
                    let notes = ours.set_sensor_enabled(s, on).unwrap();
                    assert_eq!(
                        shimmer_host_core_verisense_config_set_sensor_enabled(
                            c,
                            k.as_ptr(),
                            i32::from(on)
                        ),
                        SHIMMER_OK
                    );
                    assert_eq!(verisense_notes(c), notes, "{} {}", s, on);
                    assert_eq!(verisense_bytes(c), ours.bytes(), "{} {}", s, on);
                    assert_eq!(
                        shimmer_host_core_verisense_config_sensor_enabled(c, k.as_ptr()),
                        i32::from(on)
                    );
                }
            }
            // Bluetooth off before v2.01.003: kept on, with a note.
            let bluetooth = key("bluetooth_enabled");
            let notes = ours.set("bluetooth_enabled", 0).unwrap();
            assert!(!notes.is_empty());
            assert_eq!(
                shimmer_host_core_verisense_config_set(c, bluetooth.as_ptr(), 0),
                SHIMMER_OK
            );
            assert_eq!(verisense_notes(c), notes);
            assert_eq!(verisense_bytes(c), ours.bytes());
            shimmer_host_core_verisense_config_free(c);
        }

        // A value past its field held to it; refusals, and why; a refusal clears the notes.
        let c = shimmer_host_core_verisense_config_new(61, 1, 2, 1, 2, bytes.as_ptr(), 72);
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
            shimmer_host_core_verisense_config_set(c, rate.as_ptr(), 99),
            SHIMMER_OK
        );
        assert_eq!(verisense_bytes(c), ours.bytes());
        assert_eq!(text(shimmer_host_core_verisense_config_refusal(c)), "");
        shimmer_host_core_verisense_config_set(c, key("bluetooth_enabled").as_ptr(), 0);
        assert_eq!(verisense_notes(c).len(), 1);
        let compression = key("data_compression_mode");
        assert_eq!(
            shimmer_host_core_verisense_config_set(c, compression.as_ptr(), 3),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_host_core_verisense_config_refusal(c)),
            ours.set("data_compression_mode", 3).unwrap_err()
        );
        assert!(verisense_notes(c).is_empty());
        let unknown = key("no_such_setting");
        let mut value = -1;
        assert_eq!(
            shimmer_host_core_verisense_config_get(c, unknown.as_ptr(), &mut value),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(value, -1);
        assert_eq!(
            text(shimmer_host_core_verisense_config_refusal(c)),
            "no setting no_such_setting"
        );
        assert_eq!(
            shimmer_host_core_verisense_config_set(c, unknown.as_ptr(), 1),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_host_core_verisense_config_refusal(c)),
            ours.set("no_such_setting", 1).unwrap_err()
        );
        let gsr = key("gsr");
        assert_eq!(
            shimmer_host_core_verisense_config_sensor_enabled(c, gsr.as_ptr()),
            -1
        );
        assert_eq!(
            shimmer_host_core_verisense_config_set_sensor_enabled(c, gsr.as_ptr(), 1),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_host_core_verisense_config_refusal(c)),
            ours.set_sensor_enabled("gsr", true).unwrap_err()
        );

        // Bytes that are no Verisense's operational configuration, and versions out of range.
        let new = |major, minor, fw_major, fw_internal, data: &[u8]| {
            shimmer_host_core_verisense_config_new(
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
        shimmer_host_core_verisense_config_free(fifty);
        assert!(
            shimmer_host_core_verisense_config_new(61, 1, 1, 2, 88, std::ptr::null(), 72)
                .is_null()
        );

        // Null pointers.
        let null_config = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_verisense_config_set(null_config, rate.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_config_get(null_config, rate.as_ptr(), &mut value),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_config_get(c, rate.as_ptr(), std::ptr::null_mut()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_config_set(c, std::ptr::null(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_config_set_sensor_enabled(null_config, gsr.as_ptr(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_config_setting_count(null_config),
            0
        );
        assert!(shimmer_host_core_verisense_config_refusal(null_config).is_null());
        assert!(shimmer_host_core_verisense_config_bytes(c, std::ptr::null_mut()).is_null());
        // The algorithm hub's calls (ABI 29): 0 or null for a null handle, null for an issue out of
        // range, and null before any count has found the issues.
        assert_eq!(
            shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(null_config),
            0
        );
        assert_eq!(
            shimmer_host_core_verisense_config_issue_count(null_config),
            0
        );
        assert!(shimmer_host_core_verisense_config_issue_key(null_config, 0).is_null());
        assert!(shimmer_host_core_verisense_config_issue(null_config, 0).is_null());
        assert!(shimmer_host_core_verisense_config_issue_key(c, 0).is_null());
        assert!(shimmer_host_core_verisense_config_issue(c, 0).is_null());
        assert_eq!(shimmer_host_core_verisense_config_issue_count(c), 0);
        assert!(shimmer_host_core_verisense_config_issue_key(c, 0).is_null());
        assert!(shimmer_host_core_verisense_config_issue_key(c, u32::MAX).is_null());
        assert!(shimmer_host_core_verisense_config_issue(c, u32::MAX).is_null());
        let hub_bytes = verisense_defaults();
        let hub = shimmer_host_core_verisense_config_new(
            68,
            10,
            2,
            1,
            5,
            hub_bytes.as_ptr(),
            hub_bytes.len() as u32,
        );
        assert!(!hub.is_null());
        let ppg = CString::new("ppg_green").unwrap();
        assert_eq!(
            shimmer_host_core_verisense_config_set_sensor_enabled(hub, ppg.as_ptr(), 1),
            SHIMMER_OK
        );
        assert_eq!(shimmer_host_core_verisense_config_issue_count(hub), 1);
        assert!(!shimmer_host_core_verisense_config_issue_key(hub, 0).is_null());
        assert!(shimmer_host_core_verisense_config_issue_key(hub, 1).is_null());
        assert!(shimmer_host_core_verisense_config_issue(hub, 1).is_null());
        assert!(shimmer_host_core_verisense_config_issue(hub, u32::MAX).is_null());
        shimmer_host_core_verisense_config_free(hub);
        shimmer_host_core_verisense_config_free(null_config);
        shimmer_host_core_verisense_config_free(c);

        let null = std::ptr::null_mut();
        let mut len = 7;
        assert_eq!(
            shimmer_host_core_verisense_request(null, 1, 0, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_receive(null, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_reset(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_parse_payload(null, 1, std::ptr::null(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_next_received(null),
            SHIMMER_VERISENSE_RECEIVED_NONE
        );
        assert!(shimmer_host_core_verisense_request_bytes(null, &mut len).is_null());
        assert_eq!(len, 0);
        assert!(shimmer_host_core_verisense_refusal(null).is_null());
        shimmer_host_core_verisense_free(null);
        let m = shimmer_host_core_verisense_new();
        assert_eq!(
            shimmer_host_core_verisense_receive(m, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_request(m, 11, 0, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_verisense_received_payload(m, std::ptr::null_mut()).is_null());
        assert_eq!(shimmer_host_core_verisense_received_header(m), -1);
        assert_eq!(text(shimmer_host_core_verisense_refusal(m)), "");
        shimmer_host_core_verisense_free(m);
    }
}

// --- A Verisense's data (ABI 12) ---------------------------------------------------------------------

/// A data block read through the C ABI: its fields, its channels (name, units, whether it has raw
/// values), and every sample's time and every channel's calibrated and raw values, channel by
/// channel.
struct Block {
    fields: Vec<Field>,
    channels: Vec<(String, String, bool)>,
    times: Vec<f64>,
    calibrated: Vec<f64>,
    raw: Vec<f64>,
}

type Doubles = unsafe extern "C" fn(*mut ShimmerVerisenseBlock, *mut u32) -> *const f64;

/// A block's doubles: null exactly when there are none.
unsafe fn block_doubles(b: *mut ShimmerVerisenseBlock, doubles: Doubles) -> Vec<f64> {
    let mut count = 99;
    let values = doubles(b, &mut count);
    assert_eq!(values.is_null(), count == 0);
    if values.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(values, count as usize).to_vec()
}

/// A record's fields through the C ABI, by its accessors: each field's name and value or text.
unsafe fn record_fields(
    count: u32,
    key: impl Fn(u32) -> *const std::ffi::c_char,
    number: impl Fn(u32) -> f64,
    text_of: impl Fn(u32) -> *const std::ffi::c_char,
) -> Vec<Field> {
    assert!(key(count).is_null());
    assert!(number(count).is_nan());
    (0..count)
        .map(|i| {
            let t = text_of(i);
            if t.is_null() {
                (text(key(i)), Ok(number(i)))
            } else {
                assert!(number(i).is_nan(), "a text field has no number");
                (text(key(i)), Err(text(t)))
            }
        })
        .collect()
}

unsafe fn verisense_block(b: *mut ShimmerVerisenseBlock) -> Block {
    assert!(!b.is_null());
    let fields = record_fields(
        shimmer_host_core_verisense_block_field_count(b),
        |i| shimmer_host_core_verisense_block_field_key(b, i),
        |i| shimmer_host_core_verisense_block_field_number(b, i),
        |i| shimmer_host_core_verisense_block_field_text(b, i),
    );
    let n = shimmer_host_core_verisense_block_channel_count(b);
    assert!(shimmer_host_core_verisense_block_channel_name(b, n).is_null());
    assert!(shimmer_host_core_verisense_block_channel_units(b, n).is_null());
    assert_eq!(
        shimmer_host_core_verisense_block_channel_has_raw(b, n),
        -1
    );
    let channels = (0..n)
        .map(|i| {
            let raw = shimmer_host_core_verisense_block_channel_has_raw(b, i);
            assert!(raw == 0 || raw == 1);
            (
                text(shimmer_host_core_verisense_block_channel_name(b, i)),
                text(shimmer_host_core_verisense_block_channel_units(b, i)),
                raw == 1,
            )
        })
        .collect();
    Block {
        fields,
        channels,
        times: block_doubles(b, shimmer_host_core_verisense_block_times),
        calibrated: block_doubles(b, shimmer_host_core_verisense_block_calibrated),
        raw: block_doubles(b, shimmer_host_core_verisense_block_raw),
    }
}

/// A Rust record of fields as the C ABI gives it (a NUL in text is a space).
fn abi_fields(record: &Record) -> Vec<Field> {
    record
        .iter()
        .map(|(key, value)| {
            let value = match value {
                Value::Number(n) => Ok(*n),
                Value::Text(t) => Err(t.replace('\0', " ")),
            };
            (key.to_string(), value)
        })
        .collect()
}

/// Two records' fields alike, numbers by their bits.
fn same_fields(got: &[Field], want: &[Field]) -> bool {
    got.len() == want.len()
        && got.iter().zip(want).all(|(g, w)| {
            g.0 == w.0
                && match (&g.1, &w.1) {
                    (Ok(a), Ok(b)) => a.to_bits() == b.to_bits(),
                    (Err(a), Err(b)) => a == b,
                    _ => false,
                }
        })
}

/// A block through the C ABI is the core's: its fields; its channels, those its samples hold in
/// the order they first hold them, each with its units and whether any has a raw value; every
/// sample's time; and each value at its channel's and sample's place, NaN where the sample holds
/// none, all to the last bit.
fn assert_block(got: &Block, record: &Record, block: &DataBlock, at: &str) {
    assert!(
        same_fields(&got.fields, &abi_fields(record)),
        "{}: fields",
        at
    );
    let mut channels: Vec<(String, String, bool)> = Vec::new();
    for v in block.samples.iter().flat_map(|s| &s.values) {
        match channels.iter_mut().find(|c| c.0 == v.channel) {
            Some(c) => c.2 |= v.raw.is_some(),
            None => channels.push((v.channel.into(), v.units.into(), v.raw.is_some())),
        }
    }
    assert_eq!(got.channels, channels, "{}: channels", at);
    let n = block.samples.len();
    assert_eq!(got.times.len(), n, "{}: times", at);
    assert_eq!(got.calibrated.len(), n * channels.len(), "{}", at);
    assert_eq!(got.raw.len(), n * channels.len(), "{}", at);
    let mut held = vec![false; n * channels.len()];
    for (s, sample) in block.samples.iter().enumerate() {
        assert_eq!(
            got.times[s].to_bits(),
            sample.time_ms.to_bits(),
            "{}: time {}",
            at,
            s
        );
        for v in &sample.values {
            let c = channels.iter().position(|c| c.0 == v.channel).unwrap();
            let i = c * n + s;
            held[i] = true;
            assert_eq!(
                got.calibrated[i].to_bits(),
                v.calibrated.to_bits(),
                "{}",
                at
            );
            assert_eq!(
                got.raw[i].to_bits(),
                v.raw.unwrap_or(f64::NAN).to_bits(),
                "{}: {} raw {}",
                at,
                v.channel,
                s
            );
        }
    }
    for (i, held) in held.iter().enumerate() {
        if !held {
            assert!(got.calibrated[i].is_nan() && got.raw[i].is_nan(), "{}", at);
        }
    }
}

/// The Java driver's data reference's cases: (name, board, firmware, operational configuration,
/// stream payloads).
type DataCase = (
    String,
    HardwareVersion,
    FirmwareVersion,
    Vec<u8>,
    Vec<Vec<u8>>,
);

fn data_cases() -> Vec<DataCase> {
    let mut cases: Vec<DataCase> = Vec::new();
    for line in common::repo_text("tests/data/java_verisense_data.txt").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let n = |i: usize| f[i].parse::<u16>().unwrap();
        match f[0] {
            "CASE" => cases.push((
                f[1].to_string(),
                HardwareVersion {
                    major: n(2) as u8,
                    minor: n(3) as u8,
                },
                FirmwareVersion {
                    major: n(4) as u8,
                    minor: n(5) as u8,
                    internal: n(6),
                },
                unhex(f[8]),
                Vec::new(),
            )),
            "BLOCK" => cases.last_mut().unwrap().4.push(unhex(f[3])),
            _ => {}
        }
    }
    cases
}

/// Every stream payload of the Java driver's data reference, decoded through the C ABI, comes out
/// as the core decodes it: one stream a case, made from an operational configuration handle
/// (padded, and freed at once, the stream holding its own copy), each payload in turn; a refusal
/// with the core's reason and no block. The stream's calls refuse what is not a stream.
#[test]
fn a_host_decodes_a_verisense_stream_as_the_core_does() {
    let mut blocks = 0;
    let mut refused = 0;
    unsafe {
        for (name, hardware, firmware, config, payloads) in data_cases() {
            let c = shimmer_host_core_verisense_config_new(
                hardware.major as u32,
                hardware.minor as u32,
                firmware.major as u32,
                firmware.minor as u32,
                firmware.internal as u32,
                config.as_ptr(),
                config.len() as u32,
            );
            let s = shimmer_host_core_verisense_stream_new(c);
            shimmer_host_core_verisense_config_free(c);
            assert!(!s.is_null(), "{}", name);
            assert!(shimmer_host_core_verisense_stream_block(s).is_null());
            assert_eq!(text(shimmer_host_core_verisense_stream_refusal(s)), "");
            let ours = OperationalConfig::new(hardware, firmware, &config).unwrap();
            let mut state = DataState::new();
            for (i, p) in payloads.iter().enumerate() {
                let at = format!("{} block {}", name, i);
                let rc =
                    shimmer_host_core_verisense_stream_decode(s, p.as_ptr(), p.len() as u32);
                let b = shimmer_host_core_verisense_stream_block(s);
                let why = text(shimmer_host_core_verisense_stream_refusal(s));
                match decode_stream_payload(&ours, p, &mut state) {
                    Ok(block) => {
                        assert_eq!(rc, SHIMMER_OK, "{}", at);
                        assert_eq!(why, "", "{}", at);
                        let got = verisense_block(b);
                        assert_block(&got, &fields::data_block(&block), &block, &at);
                        blocks += 1;
                    }
                    Err(e) => {
                        assert_eq!(rc, SHIMMER_ERROR_REFUSED, "{}", at);
                        assert_eq!(why, e, "{}", at);
                        assert!(b.is_null(), "{}", at);
                        refused += 1;
                    }
                }
            }
            shimmer_host_core_verisense_stream_free(s);
        }
        assert!(blocks > 190 && refused > 15, "{} {}", blocks, refused);

        // What is not a stream, or a payload, refused as an argument.
        assert!(shimmer_host_core_verisense_stream_new(std::ptr::null_mut()).is_null());
        let p = [0u8; 6];
        assert_eq!(
            shimmer_host_core_verisense_stream_decode(std::ptr::null_mut(), p.as_ptr(), 6),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_verisense_stream_block(std::ptr::null_mut()).is_null());
        assert!(shimmer_host_core_verisense_stream_refusal(std::ptr::null_mut()).is_null());
        shimmer_host_core_verisense_stream_free(std::ptr::null_mut());
        let (_, hardware, firmware, config, payloads) = data_cases().swap_remove(0);
        let c = shimmer_host_core_verisense_config_new(
            hardware.major as u32,
            hardware.minor as u32,
            firmware.major as u32,
            firmware.minor as u32,
            firmware.internal as u32,
            config.as_ptr(),
            config.len() as u32,
        );
        let s = shimmer_host_core_verisense_stream_new(c);
        assert_eq!(
            shimmer_host_core_verisense_stream_decode(s, std::ptr::null(), 6),
            SHIMMER_ERROR_ARGUMENT
        );
        let p = &payloads[0];
        assert_eq!(
            shimmer_host_core_verisense_stream_decode(s, p.as_ptr(), p.len() as u32),
            SHIMMER_OK
        );
        let b = shimmer_host_core_verisense_stream_block(s);
        let mut count = 7;
        assert!(shimmer_host_core_verisense_block_times(b, std::ptr::null_mut()).is_null());
        assert!(
            shimmer_host_core_verisense_block_times(std::ptr::null_mut(), &mut count).is_null()
        );
        assert_eq!(count, 0);
        let none = std::ptr::null_mut();
        assert_eq!(shimmer_host_core_verisense_block_field_count(none), 0);
        assert!(shimmer_host_core_verisense_block_field_key(none, 0).is_null());
        assert!(shimmer_host_core_verisense_block_field_number(none, 0).is_nan());
        assert!(shimmer_host_core_verisense_block_field_text(none, 0).is_null());
        assert_eq!(shimmer_host_core_verisense_block_channel_count(none), 0);
        assert!(shimmer_host_core_verisense_block_channel_name(none, 0).is_null());
        assert_eq!(
            shimmer_host_core_verisense_block_channel_has_raw(none, 0),
            -1
        );
        shimmer_host_core_verisense_stream_free(s);
        shimmer_host_core_verisense_config_free(c);
    }
}

/// ASM_PC's reference files: (name, bytes).
fn data_files() -> Vec<(String, Vec<u8>)> {
    common::repo_text("tests/data/java_verisense_files.txt")
        .lines()
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| f[0] == "FILE")
        .map(|f| (f[1].to_string(), unhex(f[2])))
        .collect()
}

/// File `i` of a files handle is the core's file read: each payload's fields and blocks, and each
/// problem.
unsafe fn assert_file(f: *mut ShimmerVerisenseFiles, i: u32, file: &DataFile, at: &str) {
    let payloads = shimmer_host_core_verisense_files_payload_count(f, i);
    assert_eq!(payloads as usize, file.payloads.len(), "{}: payloads", at);
    for (p, payload) in (0..payloads).zip(&file.payloads) {
        let got = record_fields(
            shimmer_host_core_verisense_files_payload_field_count(f, i, p),
            |k| shimmer_host_core_verisense_files_payload_field_key(f, i, p, k),
            |k| shimmer_host_core_verisense_files_payload_field_number(f, i, p, k),
            |k| shimmer_host_core_verisense_files_payload_field_text(f, i, p, k),
        );
        let want = abi_fields(&fields::logged_payload(payload));
        assert!(same_fields(&got, &want), "{} payload {}", at, p);
        let blocks = shimmer_host_core_verisense_files_block_count(f, i, p);
        assert_eq!(blocks as usize, payload.blocks.len(), "{}", at);
        assert!(shimmer_host_core_verisense_files_block(f, i, p, blocks).is_null());
        for (b, block) in (0..blocks).zip(&payload.blocks) {
            let got = verisense_block(shimmer_host_core_verisense_files_block(f, i, p, b));
            let at = format!("{} payload {} block {}", at, p, b);
            assert_block(&got, &fields::logged_block(block), &block.block, &at);
        }
    }
    let problems = shimmer_host_core_verisense_files_problem_count(f, i);
    assert_eq!(problems as usize, file.problems.len(), "{}: problems", at);
    for (k, problem) in (0..problems).zip(&file.problems) {
        let got = record_fields(
            shimmer_host_core_verisense_files_problem_field_count(f, i, k),
            |j| shimmer_host_core_verisense_files_problem_field_key(f, i, k, j),
            |j| shimmer_host_core_verisense_files_problem_field_number(f, i, k, j),
            |j| shimmer_host_core_verisense_files_problem_field_text(f, i, k, j),
        );
        assert!(
            same_fields(&got, &abi_fields(&fields::problem(problem))),
            "{}",
            at
        );
    }
}

/// Every file of ASM_PC's reference, read through the C ABI one after another into one files
/// handle, comes out as the core reads it; RTC recovery over a boot's files, and a file read after
/// it, as the core recovers and reads them; and what is out of range, or not files, is none.
#[test]
fn a_host_reads_each_verisense_file_as_the_core_reads_it() {
    let files = data_files();
    assert!(files.len() > 40);
    unsafe {
        let f = shimmer_host_core_verisense_files_new();
        assert_eq!(shimmer_host_core_verisense_files_count(f), 0);
        for (i, (name, bytes)) in files.iter().enumerate() {
            let rc =
                shimmer_host_core_verisense_files_read(f, bytes.as_ptr(), bytes.len() as u32);
            assert_eq!(rc, SHIMMER_OK);
            assert_eq!(shimmer_host_core_verisense_files_count(f), i as u32 + 1);
            assert_file(f, i as u32, &read_data_file(bytes), name);
        }
        // Each earlier file is still as it was read.
        assert_file(f, 0, &read_data_file(&files[0].1), &files[0].0);
        shimmer_host_core_verisense_files_free(f);

        let bytes = |name: &str| files.iter().find(|(n, _)| n == name).unwrap().1.clone();
        let boot = [
            bytes("rtc_unset_file"),
            bytes("rtc_set_file"),
            bytes("rtc_other_boot_file"),
        ];
        let f = shimmer_host_core_verisense_files_new();
        for b in &boot {
            shimmer_host_core_verisense_files_read(f, b.as_ptr(), b.len() as u32);
        }
        assert_eq!(
            shimmer_host_core_verisense_files_recover_rtc(f),
            SHIMMER_OK
        );
        let ours = recover_rtc(&[&boot[0], &boot[1], &boot[2]]);
        assert_eq!(shimmer_host_core_verisense_files_count(f), 3);
        for (i, file) in ours.iter().enumerate() {
            assert_file(f, i as u32, file, "recovered");
        }
        assert_ne!(ours[0], read_data_file(&boot[0]));
        let later = bytes("rtc_set_within_file");
        shimmer_host_core_verisense_files_read(f, later.as_ptr(), later.len() as u32);
        assert_file(f, 3, &read_data_file(&later), "read after");

        // Out of range, and not files.
        assert_eq!(shimmer_host_core_verisense_files_payload_count(f, 4), 0);
        assert_eq!(shimmer_host_core_verisense_files_problem_count(f, 4), 0);
        assert_eq!(
            shimmer_host_core_verisense_files_block_count(f, 0, 99),
            0
        );
        assert!(shimmer_host_core_verisense_files_block(f, 4, 0, 0).is_null());
        assert_eq!(
            shimmer_host_core_verisense_files_payload_field_count(f, 0, 99),
            0
        );
        assert!(shimmer_host_core_verisense_files_payload_field_key(f, 0, 0, 99).is_null());
        assert!(shimmer_host_core_verisense_files_payload_field_number(f, 9, 0, 0).is_nan());
        assert!(shimmer_host_core_verisense_files_payload_field_text(f, 0, 0, 0).is_null());
        assert_eq!(
            shimmer_host_core_verisense_files_problem_field_count(f, 0, 9),
            0
        );
        assert!(shimmer_host_core_verisense_files_problem_field_key(f, 2, 9, 0).is_null());
        assert_eq!(
            shimmer_host_core_verisense_files_read(f, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_host_core_verisense_files_count(f), 4);
        shimmer_host_core_verisense_files_free(f);
        let none = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_verisense_files_read(none, later.as_ptr(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_files_recover_rtc(none),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_host_core_verisense_files_count(none), 0);
        assert!(shimmer_host_core_verisense_files_block(none, 0, 0, 0).is_null());
        shimmer_host_core_verisense_files_free(none);
    }
}

// --- The Verisense vectors -------------------------------------------------------------------------

/// The requests as the vectors name them, in the order of their SHIMMER_VERISENSE_REQUEST_ codes.
const VERISENSE_REQUESTS: [&str; 26] = [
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
    "write_dfu_mode",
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
            text(shimmer_host_core_verisense_config_refusal(c))
        ),
        rc => panic!("a change returned {}", rc),
    }];
    lines.extend(verisense_notes(c).iter().map(|n| format!("note\t{}", n)));
    lines.push(format!("bytes\t{}", hex(&verisense_bytes(c))));
    lines
}

/// A record's fields as the vectors write them.
fn field_lines(fields: &[Field]) -> Vec<String> {
    fields
        .iter()
        .map(|(key, value)| match value {
            Ok(n) => format!("number\t{}\t{}", key, bits(&[*n])),
            Err(t) => format!("text\t{}\t{}", key, t),
        })
        .collect()
}

/// A block as the vectors write it, read through the ABI: its fields, its channels, its times, its
/// values.
unsafe fn block_lines(b: *mut ShimmerVerisenseBlock) -> Vec<String> {
    let block = verisense_block(b);
    let mut lines = field_lines(&block.fields);
    for (name, units, raw) in &block.channels {
        lines.push(format!("channel\t{}\t{}\t{}", name, units, u8::from(*raw)));
    }
    lines.push(format!("times\t{}", bits(&block.times)));
    lines.push(format!("calibrated\t{}", bits(&block.calibrated)));
    lines.push(format!("raw\t{}", bits(&block.raw)));
    lines
}

/// File `i` of a files handle as the vectors write it, read through the ABI.
unsafe fn file_lines(f: *mut ShimmerVerisenseFiles, i: u32) -> Vec<String> {
    let mut lines = vec![format!("file\t{}", i)];
    for p in 0..shimmer_host_core_verisense_files_payload_count(f, i) {
        lines.push(format!("payload\t{}", p));
        lines.extend(field_lines(&record_fields(
            shimmer_host_core_verisense_files_payload_field_count(f, i, p),
            |k| shimmer_host_core_verisense_files_payload_field_key(f, i, p, k),
            |k| shimmer_host_core_verisense_files_payload_field_number(f, i, p, k),
            |k| shimmer_host_core_verisense_files_payload_field_text(f, i, p, k),
        )));
        for b in 0..shimmer_host_core_verisense_files_block_count(f, i, p) {
            lines.push(format!("block\t{}", b));
            lines.extend(block_lines(shimmer_host_core_verisense_files_block(
                f, i, p, b,
            )));
        }
    }
    for k in 0..shimmer_host_core_verisense_files_problem_count(f, i) {
        lines.push(format!("problem\t{}", k));
        lines.extend(field_lines(&record_fields(
            shimmer_host_core_verisense_files_problem_field_count(f, i, k),
            |j| shimmer_host_core_verisense_files_problem_field_key(f, i, k, j),
            |j| shimmer_host_core_verisense_files_problem_field_number(f, i, k, j),
            |j| shimmer_host_core_verisense_files_problem_field_text(f, i, k, j),
        )));
    }
    lines
}

/// Makes one vector call (its line, split at the tabs) through the ABI; what it gave, as the
/// vectors write it. The configuration, stream and files are each the last a call made.
unsafe fn verisense_call(
    m: *mut ShimmerVerisenseMessages,
    c: &mut *mut ShimmerVerisenseConfig,
    s: &mut *mut ShimmerVerisenseStream,
    f: &mut *mut ShimmerVerisenseFiles,
    b: &mut *mut ShimmerVerisenseCalibration,
    call: &[&str],
) -> Vec<String> {
    let mut lines = Vec::new();
    let n = |i: usize| call[i].parse::<u32>().unwrap();
    match call[1] {
        "usbdfurefused" => {
            let header = i32::from_str_radix(call[2], 16).unwrap();
            let refused = shimmer_host_core_verisense_usb_dfu_refused(header);
            lines.push(format!("usbdfurefused\t{}", refused));
        }
        "calibration" => {
            shimmer_host_core_verisense_calibration_free(*b);
            *b = shimmer_host_core_verisense_calibration_new();
        }
        "parsecalibration" => {
            let data = unhex(call[2]);
            match shimmer_host_core_verisense_calibration_parse(
                *b,
                data.as_ptr(),
                data.len() as u32,
            ) {
                SHIMMER_OK => lines.extend(calibration_lines(*b)),
                SHIMMER_ERROR_REFUSED => lines.push(format!(
                    "refused\t{}",
                    text(shimmer_host_core_verisense_calibration_refusal(*b))
                )),
                rc => panic!("parse returned {}", rc),
            }
        }
        "seed" => {
            let rc =
                shimmer_host_core_verisense_calibration_seed(*b, n(2), n(3), n(4), n(5), n(6));
            assert_eq!(rc, SHIMMER_OK);
            lines.extend(calibration_lines(*b));
        }
        "imu" => {
            let mut count = 0;
            let imu = shimmer_host_core_verisense_calibration_imu(*b, n(2), n(3), &mut count);
            lines.push(if imu.is_null() {
                "imu\tnone".to_string()
            } else {
                format!("imu\t{}", bits(&doubles(imu, count)))
            });
        }
        "calibrationcrc" => {
            let data = unhex(call[2]);
            let crc =
                shimmer_host_core_verisense_calibration_crc(data.as_ptr(), data.len() as u32);
            lines.push(format!("crc\t{}", crc));
        }
        "calibrationsensors" => {
            let count = shimmer_host_core_verisense_calibration_sensor_count(n(2), n(3));
            let ids: Vec<String> = (0..count)
                .map(|i| {
                    shimmer_host_core_verisense_calibration_sensor(n(2), n(3), i).to_string()
                })
                .collect();
            lines.push(["sensors".to_string(), ids.join("\t")].join("\t"));
        }
        "hasblob" => {
            let has =
                shimmer_host_core_verisense_calibration_firmware_has_blob(n(2), n(3), n(4));
            lines.push(format!("hasblob\t{}", has));
        }
        "streamcalibration" => {
            let blob = if n(2) == 1 { *b } else { std::ptr::null_mut() };
            assert_eq!(
                shimmer_host_core_verisense_stream_set_calibration(*s, blob),
                SHIMMER_OK
            );
        }
        "filescalibration" => {
            let blob = if n(2) == 1 { *b } else { std::ptr::null_mut() };
            assert_eq!(
                shimmer_host_core_verisense_files_set_calibration(*f, blob),
                SHIMMER_OK
            );
        }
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
            let rc = shimmer_host_core_verisense_receive(m, data.as_ptr(), data.len() as u32);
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
        "reset" => assert_eq!(shimmer_host_core_verisense_reset(m), SHIMMER_OK),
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
            let ok = shimmer_host_core_verisense_crc_check(data.as_ptr(), data.len() as u32);
            lines.push(format!("crccheck\t{}", ok));
        }
        "config" => {
            shimmer_host_core_verisense_config_free(*c);
            let n = |i: usize| call[i].parse::<u32>().unwrap();
            let data = unhex(call[7]);
            *c = shimmer_host_core_verisense_config_new(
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
            for i in 0..shimmer_host_core_verisense_config_setting_count(c) {
                let key = shimmer_host_core_verisense_config_setting_key(c, i);
                let mut value = 0;
                let rc = shimmer_host_core_verisense_config_get(c, key, &mut value);
                assert_eq!(rc, SHIMMER_OK);
                lines.push(format!(
                    "setting\t{}\t{}\t{}",
                    text(key),
                    text(shimmer_host_core_verisense_config_setting_label(c, i)),
                    value
                ));
                for j in 0..shimmer_host_core_verisense_config_setting_option_count(c, i) {
                    lines.push(format!(
                        "option\t{}\t{}",
                        shimmer_host_core_verisense_config_setting_option_value(c, i, j),
                        text(shimmer_host_core_verisense_config_setting_option_label(
                            c, i, j
                        ))
                    ));
                }
            }
            for i in 0..shimmer_host_core_verisense_config_sensor_count(c) {
                let key = shimmer_host_core_verisense_config_sensor_key(c, i);
                let on = shimmer_host_core_verisense_config_sensor_enabled(c, key);
                lines.push(format!("sensor\t{}\t{}", text(key), on));
            }
        }
        "set" => {
            let key = CString::new(call[2]).unwrap();
            let value = call[3].parse().unwrap();
            let rc = shimmer_host_core_verisense_config_set(*c, key.as_ptr(), value);
            lines.extend(verisense_changed(*c, rc));
        }
        "get" => {
            let key = CString::new(call[2]).unwrap();
            let mut value = 0;
            lines.push(
                match shimmer_host_core_verisense_config_get(*c, key.as_ptr(), &mut value) {
                    SHIMMER_OK => format!("value\t{}", value),
                    _ => format!(
                        "refused\t{}",
                        text(shimmer_host_core_verisense_config_refusal(*c))
                    ),
                },
            );
        }
        "sensor" => {
            let key = CString::new(call[2]).unwrap();
            let on = call[3].parse().unwrap();
            let rc = shimmer_host_core_verisense_config_set_sensor_enabled(*c, key.as_ptr(), on);
            lines.extend(verisense_changed(*c, rc));
        }
        "ppgneedshub" => {
            lines.push(format!(
                "ppgneedshub\t{}",
                shimmer_host_core_verisense_config_ppg_needs_algorithm_hub(*c)
            ));
        }
        "hubissues" => {
            let count = shimmer_host_core_verisense_config_issue_count(*c);
            lines.push(format!("issues\t{}", count));
            for i in 0..count {
                lines.push(format!(
                    "issue\t{}\t{}",
                    text(shimmer_host_core_verisense_config_issue_key(*c, i)),
                    text(shimmer_host_core_verisense_config_issue(*c, i))
                ));
            }
        }
        "stream" => {
            shimmer_host_core_verisense_stream_free(*s);
            let n = |i: usize| call[i].parse::<u32>().unwrap();
            let data = unhex(call[7]);
            let config = shimmer_host_core_verisense_config_new(
                n(2),
                n(3),
                n(4),
                n(5),
                n(6),
                data.as_ptr(),
                data.len() as u32,
            );
            assert!(!config.is_null());
            *s = shimmer_host_core_verisense_stream_new(config);
            shimmer_host_core_verisense_config_free(config);
        }
        "decode" => {
            let data = unhex(call[2]);
            match shimmer_host_core_verisense_stream_decode(*s, data.as_ptr(), data.len() as u32)
            {
                SHIMMER_OK => {
                    lines.extend(block_lines(shimmer_host_core_verisense_stream_block(*s)))
                }
                SHIMMER_ERROR_REFUSED => lines.push(format!(
                    "refused\t{}",
                    text(shimmer_host_core_verisense_stream_refusal(*s))
                )),
                rc => panic!("decode returned {}", rc),
            }
        }
        "files" => {
            shimmer_host_core_verisense_files_free(*f);
            *f = shimmer_host_core_verisense_files_new();
        }
        "read" => {
            let data = unhex(call[2]);
            let rc =
                shimmer_host_core_verisense_files_read(*f, data.as_ptr(), data.len() as u32);
            assert_eq!(rc, SHIMMER_OK);
            lines.extend(file_lines(
                *f,
                shimmer_host_core_verisense_files_count(*f) - 1,
            ));
        }
        "recover" => {
            assert_eq!(
                shimmer_host_core_verisense_files_recover_rtc(*f),
                SHIMMER_OK
            );
            for i in 0..shimmer_host_core_verisense_files_count(*f) {
                lines.extend(file_lines(*f, i));
            }
        }
        _ => lines = verisense_utility_call(m, call),
    }
    lines
}

/// A host's utilities (ABI 23): the one line each call gives, its text, `none` or `refused` and
/// why.
unsafe fn verisense_utility_call(m: *mut ShimmerVerisenseMessages, call: &[&str]) -> Vec<String> {
    let c = |i: usize| CString::new(call[i]).unwrap();
    let n = |i: usize| call[i].parse::<u32>().unwrap();
    let ms = |i: usize| call[i].parse::<i64>().unwrap();
    // The text a call gave, or why it was refused.
    let given = |what: &str, ptr: *const std::ffi::c_char| {
        if ptr.is_null() {
            format!(
                "refused\t{}",
                text(shimmer_host_core_verisense_refusal(m))
            )
        } else {
            assert_eq!(text(shimmer_host_core_verisense_refusal(m)), "");
            format!("{}\t{}", what, text(ptr))
        }
    };
    // The text a call gave, or `none`.
    let maybe = |what: &str, ptr: *const std::ffi::c_char| {
        if ptr.is_null() {
            format!("{}\tnone", what)
        } else {
            format!("{}\t{}", what, text(ptr))
        }
    };
    let line = match call[1] {
        "pairingpin" => given(
            "pin",
            shimmer_host_core_verisense_pairing_pin(m, c(2).as_ptr()),
        ),
        "defaultpasskey" => maybe(
            "passkey",
            shimmer_host_core_verisense_default_passkey(c(2).as_ptr()),
        ),
        "parsename" => {
            let name = c(2);
            let parts: Vec<String> = (0..3)
                .map_while(|part| {
                    let p = shimmer_host_core_verisense_advertised_name_part(
                        m,
                        name.as_ptr(),
                        part,
                    );
                    (!p.is_null()).then(|| text(p))
                })
                .collect();
            assert!(shimmer_host_core_verisense_advertised_name_part(m, name.as_ptr(), 3)
                .is_null());
            if parts.is_empty() {
                "name\tnone".to_string()
            } else {
                format!("name\t{}", parts.join("\t"))
            }
        }
        "buildname" => maybe(
            "name",
            shimmer_host_core_verisense_build_advertised_name(
                m,
                c(2).as_ptr(),
                c(3).as_ptr(),
                c(4).as_ptr(),
            ),
        ),
        "macid" => maybe(
            "macid",
            shimmer_host_core_verisense_mac_id_from_name(m, c(2).as_ptr()),
        ),
        "filetag" => given(
            "filetag",
            shimmer_host_core_verisense_device_file_tag(m, c(2).as_ptr()),
        ),
        "binaryfilename" => given(
            "filename",
            shimmer_host_core_verisense_binary_file_name(m, ms(2), n(3)),
        ),
        "calibrationfilename" => given(
            "filename",
            shimmer_host_core_verisense_calibration_file_name(m, ms(2), n(3)),
        ),
        "csvfilename" => given(
            "filename",
            shimmer_host_core_verisense_parsed_csv_file_name(m, ms(2), c(3).as_ptr(), n(4)),
        ),
        "folders" => format!(
            "folders\t{}\t{}\t{}",
            SHIMMER_VERISENSE_BINARY_FILES_FOLDER,
            SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER,
            SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER
        ),
        "sensorfolders" => {
            let ids = (c(2), c(3), c(4));
            let folder = |i| {
                shimmer_host_core_verisense_sensor_folder(
                    m,
                    ids.0.as_ptr(),
                    ids.1.as_ptr(),
                    ids.2.as_ptr(),
                    i,
                )
            };
            assert!(folder(3).is_null());
            let first = folder(0);
            if first.is_null() {
                given("segments", first)
            } else {
                let segments: Vec<String> = (0..3).map(|i| text(folder(i))).collect();
                format!("segments\t{}", segments.join("\t"))
            }
        }
        "duplicate" => given(
            "filename",
            shimmer_host_core_verisense_duplicate_file_name(m, c(2).as_ptr(), n(3)),
        ),
        "nextavailable" => {
            let mut existing = Vec::new();
            for name in &call[3..] {
                existing.extend_from_slice(name.as_bytes());
                existing.push(0);
            }
            given(
                "filename",
                shimmer_host_core_verisense_next_available_file_name(
                    m,
                    c(2).as_ptr(),
                    existing.as_ptr(),
                    existing.len() as u32,
                ),
            )
        }
        "chargerstatus" => maybe(
            "charger",
            shimmer_host_core_verisense_charger_status_text(n(2), n(3), n(4), n(5)),
        ),
        "firmwaretext" => given(
            "firmware",
            shimmer_host_core_verisense_firmware_version_text(m, n(2), n(3), n(4)),
        ),
        other => panic!("unknown call {}", other),
    };
    vec![line]
}

/// The Verisense utilities refuse what they cannot take: null strings and handles, and numbers
/// out of their fields' range, give null with nothing refused; names that are not UTF-8 or not
/// ended, null.
#[test]
fn a_hosts_verisense_utilities_refuse_what_they_cannot_take() {
    let m = shimmer_host_core_verisense_new();
    let null = std::ptr::null();
    let id = CString::new("2107150342A9").unwrap();
    unsafe {
        let refusal = || text(shimmer_host_core_verisense_refusal(m));
        assert!(shimmer_host_core_verisense_pairing_pin(m, null).is_null());
        assert_eq!(refusal(), "");
        assert!(
            shimmer_host_core_verisense_pairing_pin(std::ptr::null_mut(), id.as_ptr())
                .is_null()
        );
        assert!(shimmer_host_core_verisense_default_passkey(null).is_null());
        assert!(shimmer_host_core_verisense_binary_file_name(m, 0, 65536).is_null());
        assert!(shimmer_host_core_verisense_calibration_file_name(m, 0, 65536).is_null());
        assert!(shimmer_host_core_verisense_firmware_version_text(m, 256, 0, 0).is_null());
        assert!(shimmer_host_core_verisense_firmware_version_text(m, 0, 0, 65536).is_null());
        assert!(shimmer_host_core_verisense_charger_status_text(68, 9, 0, 256).is_null());
        assert!(shimmer_host_core_verisense_charger_status_text(68, 9, 65536, 2).is_null());
        assert_eq!(refusal(), "");
        // A refusal is kept until the next call, which clears it.
        let empty = CString::new("").unwrap();
        assert!(shimmer_host_core_verisense_pairing_pin(m, empty.as_ptr()).is_null());
        assert!(refusal().contains("not a Verisense ID"));
        assert!(!shimmer_host_core_verisense_pairing_pin(m, id.as_ptr()).is_null());
        assert_eq!(refusal(), "");
        // The names already there: each ended by a NUL, and UTF-8.
        let name = CString::new("a.csv").unwrap();
        let next = |existing: &[u8]| {
            shimmer_host_core_verisense_next_available_file_name(
                m,
                name.as_ptr(),
                existing.as_ptr(),
                existing.len() as u32,
            )
        };
        assert_eq!(text(next(b"a.csv\0")), "a (2).csv");
        assert!(next(b"a.csv").is_null());
        assert!(next(b"\xFF\0").is_null());
        assert_eq!(
            text(shimmer_host_core_verisense_next_available_file_name(
                m,
                name.as_ptr(),
                null.cast(),
                0
            )),
            "a.csv"
        );
        assert!(shimmer_host_core_verisense_next_available_file_name(
            m,
            name.as_ptr(),
            null.cast(),
            1
        )
        .is_null());
        shimmer_host_core_verisense_free(m);
    }
}

// --- The button mode in two parts (ABI 23) ---------------------------------------------------------

/// Replays one button mode trace: each pure call, and what it gave.
fn button_mode_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], BUTTON_MODE_TRACE_HEADER, "{}", name);
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let n = |i: usize| call[i].parse::<u32>().unwrap();
        let got = match call[1] {
            "split" => vec![format!(
                "split\t{}\t{}",
                shimmer_host_core_logandstream_button_mode_records_presses(n(2)),
                shimmer_host_core_logandstream_button_mode_logging(n(2))
            )],
            "join" => vec![
                match shimmer_host_core_logandstream_join_button_mode(n(2), n(3) as i32) {
                    SHIMMER_ERROR_REFUSED => "join\tnone".to_string(),
                    mode => format!("join\t{}", mode),
                },
            ],
            "canrecord" => vec![format!(
                "canrecord\t{}",
                shimmer_host_core_logandstream_can_record_presses_with(n(2) as i32)
            )],
            "withrecording" => vec![format!(
                "withrecording\t{}",
                shimmer_host_core_logandstream_with_press_recording(n(2), n(3))
            )],
            "options" => (0..shimmer_host_core_logandstream_button_logging_option_count())
                .map(|i| {
                    format!(
                        "option\t{}\t{}",
                        shimmer_host_core_logandstream_button_logging_option_value(i),
                        text(shimmer_host_core_logandstream_button_logging_option_label(
                            i
                        ))
                    )
                })
                .collect(),
            other => panic!("{} line {}: unknown call {}", name, i + 1, other),
        };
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
}

/// The button mode's calls refuse a value that is not a byte, and a logging choice that is not
/// one; the options end where the choices do.
#[test]
fn the_button_mode_calls_refuse_what_they_cannot_take() {
    assert_eq!(
        shimmer_host_core_logandstream_button_mode_records_presses(256),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_button_mode_logging(256),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_with_press_recording(256, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    for logging in [-1, 4] {
        assert_eq!(
            shimmer_host_core_logandstream_join_button_mode(0, logging),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_can_record_presses_with(logging),
            SHIMMER_ERROR_ARGUMENT
        );
    }
    assert_eq!(
        shimmer_host_core_logandstream_button_logging_option_count(),
        4
    );
    assert_eq!(
        shimmer_host_core_logandstream_button_logging_option_value(4),
        -1
    );
    assert!(shimmer_host_core_logandstream_button_logging_option_label(4).is_null());
}

/// The boards a host offers when it programs the SR number (C ABI 24), as the library lists them
/// (`expansion_board::boards_for`): a Shimmer3R's five, the Shimmer3's twelve for any other
/// hardware, each with its name and label; -1 and null out of range.
#[test]
fn the_sr_boards_are_listed_as_the_library_lists_them() {
    for (hardware, of) in [(10u32, Some(10u8)), (3, Some(3)), (0, None), (1000, None)] {
        let boards = shimmer_host_core::logandstream::expansion_board::boards_for(of);
        let n = shimmer_host_core_logandstream_sr_board_count(hardware);
        assert_eq!(n as usize, boards.len(), "hardware {}", hardware);
        for (i, board) in boards.iter().enumerate() {
            let i = i as u32;
            assert_eq!(
                shimmer_host_core_logandstream_sr_board_id(hardware, i),
                i32::from(board.id)
            );
            assert_eq!(
                text(shimmer_host_core_logandstream_sr_board_name(hardware, i)),
                board.name
            );
            assert_eq!(
                text(shimmer_host_core_logandstream_sr_board_label(hardware, i)),
                board.label
            );
        }
        assert_eq!(shimmer_host_core_logandstream_sr_board_id(hardware, n), -1);
        assert!(shimmer_host_core_logandstream_sr_board_name(hardware, n).is_null());
        assert!(shimmer_host_core_logandstream_sr_board_label(hardware, n).is_null());
    }
    assert_eq!(shimmer_host_core_logandstream_sr_board_count(10), 5);
    assert_eq!(shimmer_host_core_logandstream_sr_board_count(3), 12);
    assert_eq!(
        text(shimmer_host_core_logandstream_sr_board_label(10, 2)),
        "ECG/EMG/Resp (SR47)"
    );
}

/// The docked device's calibrations, warnings and rewritten bytes (C ABI 36): none before the
/// connection, and the "none" values for a null handle and a null count; the dock traces replay
/// them after one.
#[test]
fn the_docks_calibrations_are_none_before_the_connection() {
    for d in [
        std::ptr::null_mut(),
        shimmer_host_core_logandstream_dock_new(),
    ] {
        assert_eq!(shimmer_host_core_logandstream_dock_calibration_count(d), 0);
        assert_eq!(
            shimmer_host_core_logandstream_dock_calibration_sensor_id(d, 0),
            -1
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_calibration_range(d, 0),
            -1
        );
        assert!(shimmer_host_core_logandstream_dock_calibration_sensor_key(d, 0).is_null());
        assert!(shimmer_host_core_logandstream_dock_calibration_range_label(d, 0).is_null());
        let mut count = 7;
        assert!(unsafe {
            shimmer_host_core_logandstream_dock_calibration_values(d, 0, &mut count)
        }
        .is_null());
        assert_eq!(count, 0);
        assert!(unsafe {
            shimmer_host_core_logandstream_dock_calibration_values(d, 0, std::ptr::null_mut())
        }
        .is_null());
        assert_eq!(
            shimmer_host_core_logandstream_dock_calibration_warning_count(d),
            0
        );
        assert!(shimmer_host_core_logandstream_dock_calibration_warning_key(d, 0).is_null());
        assert!(shimmer_host_core_logandstream_dock_calibration_warning(d, 0).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_dock_config_rewritten_range_count(d),
            0
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, 0),
            -1
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, 0),
            -1
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, 0),
            -1
        );
        unsafe { shimmer_host_core_logandstream_dock_free(d) };
    }
}

/// The SR number's writes (C ABI 24) refuse a null handle and a value that is not a byte, and send
/// nothing; an ID of 0 or 255 is the core's to refuse, with a result.
#[test]
fn the_sr_number_writes_refuse_what_is_not_a_byte() {
    let null = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_logandstream_write_expansion_board(null, 47, 8, 1, 1000, 2000),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_dock_write_expansion_board(
            std::ptr::null_mut(),
            47,
            8,
            1,
            1000,
            2000
        ),
        SHIMMER_ERROR_ARGUMENT
    );
    // ABI 31: the clock with a configuration write, on by default; -1 and an argument error for a
    // null handle.
    assert_eq!(
        shimmer_host_core_logandstream_dock_clock_with_configuration(std::ptr::null_mut()),
        -1
    );
    assert_eq!(
        shimmer_host_core_logandstream_dock_set_clock_with_configuration(std::ptr::null_mut(), 0),
        SHIMMER_ERROR_ARGUMENT
    );
    let p = shimmer_host_core_logandstream_new();
    let d = shimmer_host_core_logandstream_dock_new();
    assert_eq!(
        shimmer_host_core_logandstream_dock_clock_with_configuration(d),
        1
    );
    assert_eq!(
        shimmer_host_core_logandstream_dock_set_clock_with_configuration(d, 0),
        SHIMMER_OK
    );
    assert_eq!(
        shimmer_host_core_logandstream_dock_clock_with_configuration(d),
        0
    );
    assert_eq!(
        shimmer_host_core_logandstream_dock_set_clock_with_configuration(d, 7),
        SHIMMER_OK
    );
    assert_eq!(
        shimmer_host_core_logandstream_dock_clock_with_configuration(d),
        1
    );
    for (id, rev, special) in [(256, 8, 1), (47, 256, 1), (47, 8, 256)] {
        assert_eq!(
            shimmer_host_core_logandstream_write_expansion_board(p, id, rev, special, 1000, 2000),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_write_expansion_board(
                d, id, rev, special, 1000, 2000
            ),
            SHIMMER_ERROR_ARGUMENT
        );
    }
    assert_eq!(
        shimmer_host_core_logandstream_state(p),
        0,
        "still DISCONNECTED"
    );
    let mut len = 0;
    assert!(unsafe { shimmer_host_core_logandstream_next_write(p, &mut len) }.is_null());
    unsafe {
        shimmer_host_core_logandstream_free(p);
        shimmer_host_core_logandstream_dock_free(d);
    }
}

/// A session's operations refuse a null handle and a null pointer with a length, a debug command
/// that is not one or an argument out of its range, and a hardware version or suite out of
/// theirs; each leaves the session as it was. Out of place, they fail it.
#[test]
fn a_verisense_sessions_operations_refuse_what_they_cannot_take() {
    let null = std::ptr::null_mut();
    unsafe {
        assert_eq!(
            shimmer_host_core_verisense_session_read_calibration(null, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_session_max86xxx_led_test(null, 1, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        let s = shimmer_host_core_verisense_session_new();
        assert_eq!(
            shimmer_host_core_verisense_session_write_calibration(s, std::ptr::null(), 1, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        for (command, arg0, arg1) in [
            (SHIMMER_VERISENSE_DEBUG_LED_TEST as u32, 256, 0),
            (SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST as u32, 65536, 0),
            (SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST as u32, 0, 65536),
            // The PPG LED test is a call of its own; the transfer loop, a request alone.
            (0x0E, 1, 0),
            (0x0B, 0, 0),
            (0x100 | SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET as u32, 0, 0),
        ] {
            assert_eq!(
                shimmer_host_core_verisense_session_debug_command(s, command, arg0, arg1, 0),
                SHIMMER_ERROR_ARGUMENT,
                "0x{:X}",
                command
            );
        }
        for (major, minor, internal, suite) in
            [(256, 9, 0, 0), (68, 256, 0, 0), (68, 9, 65536, 0), (68, 9, 0, 256)]
        {
            assert_eq!(
                shimmer_host_core_verisense_session_run_factory_test_report(
                    s, major, minor, internal, suite, 120_000, 0
                ),
                SHIMMER_ERROR_ARGUMENT
            );
        }
        // Nothing happened: the session is as it was made.
        assert_eq!(verisense_session_drain(s), ["deadline\tnone"]);
        assert_eq!(shimmer_host_core_verisense_session_state(s), 0);
        // Before the bootstrap, an operation is out of place: the session fails.
        assert_eq!(
            shimmer_host_core_verisense_session_read_calibration(s, 0),
            SHIMMER_OK
        );
        assert_eq!(
            shimmer_host_core_verisense_session_state(s),
            6,
            "FAILED"
        );
        shimmer_host_core_verisense_session_free(s);
    }
}

/// Every Verisense vector, replayed through the C ABI: one messages handle per file, and an
/// operational configuration, a stream and files each from the call that makes it to the next;
/// what each call gives must be the file's lines up to the next call.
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
            lines[0], "shimmer-host-core-verisense-vectors\t1",
            "{}",
            name
        );
        let m = shimmer_host_core_verisense_new();
        let mut c = std::ptr::null_mut();
        let mut s = std::ptr::null_mut();
        let mut f = std::ptr::null_mut();
        let mut b = std::ptr::null_mut();
        let mut i = 1;
        while i < lines.len() {
            let call: Vec<&str> = lines[i].split('\t').collect();
            assert_eq!(call[0], "call", "{} line {}", name, i + 1);
            let got = unsafe { verisense_call(m, &mut c, &mut s, &mut f, &mut b, &call) };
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
            shimmer_host_core_verisense_config_free(c);
            shimmer_host_core_verisense_stream_free(s);
            shimmer_host_core_verisense_files_free(f);
            shimmer_host_core_verisense_calibration_free(b);
            shimmer_host_core_verisense_free(m);
        }
        files += 1;
    }
    assert_eq!(files, 9);
}

// --- The dock protocol (ABI 17) ------------------------------------------------------------------

unsafe fn dock_values(d: *mut ShimmerLogAndStreamDock) -> Vec<f64> {
    let mut count = 0;
    let values = shimmer_host_core_logandstream_dock_event_values(d, &mut count);
    if values.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(values, count as usize).to_vec()
}

/// Everything one dock call produced, in the trace's form: writes, events, the next deadline.
fn dock_drain(d: *mut ShimmerLogAndStreamDock) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            let mut len = 0;
            let w = shimmer_host_core_logandstream_dock_next_write(d, &mut len);
            if w.is_null() {
                break;
            }
            let bytes = std::slice::from_raw_parts(w, len as usize);
            lines.push(format!("write\t{}", hex(bytes)));
        }
        loop {
            let kind = shimmer_host_core_logandstream_dock_next_event(d);
            let event_text = || text(shimmer_host_core_logandstream_dock_event_text(d));
            lines.push(match kind {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_STATE_CHANGED => {
                    let state = shimmer_host_core_logandstream_dock_event_state(d);
                    format!("event\tstate\t{}", STATES[state as usize])
                }
                SHIMMER_EVENT_INITIALISED => format!("event\tinitialised\t{}", event_text()),
                SHIMMER_EVENT_ERROR => format!("event\terror\t{}", event_text()),
                SHIMMER_EVENT_DISCARDED => format!("event\tdiscarded\t{}", event_text()),
                SHIMMER_EVENT_LINK_LOST => format!("event\tlinklost\t{}", event_text()),
                SHIMMER_EVENT_BATTERY => {
                    format!(
                        "event\tbattery\t{}\t{}",
                        bits(&dock_values(d)),
                        event_text()
                    )
                }
                SHIMMER_EVENT_REAL_TIME_CLOCK => {
                    format!("event\tclock\t{}", bits(&dock_values(d)))
                }
                SHIMMER_EVENT_LOGANDSTREAM_EXPANSION_BOARD_MEMORY => {
                    let mut len = 0;
                    let bytes = shimmer_host_core_logandstream_dock_event_bytes(d, &mut len);
                    let bytes = std::slice::from_raw_parts(bytes, len as usize);
                    format!("event\tmemory\t{}\t{}", bits(&dock_values(d)), hex(bytes))
                }
                SHIMMER_EVENT_LOGANDSTREAM_DOCK_RESULT => {
                    format!(
                        "event\tdockresult\t{}\t{}",
                        bits(&dock_values(d)),
                        event_text()
                    )
                }
                SHIMMER_EVENT_LOGANDSTREAM_FACTORY_TEST_RESULT => format!(
                    "event\tfactorytest\t{}\t{}",
                    bits(&dock_values(d)),
                    hex(event_text().as_bytes())
                ),
                other => panic!("a dock has no event kind {}", other),
            });
        }
        lines.push(match shimmer_host_core_logandstream_dock_next_deadline(d) {
            -1 => "deadline\tnone".to_string(),
            t => format!("deadline\t{}", t),
        });
    }
    lines
}

/// A query's answer, the trace's lines before the deadline.
unsafe fn dock_answer(d: *mut ShimmerLogAndStreamDock, call: &[&str]) -> Vec<String> {
    let maybe = |p: *const std::ffi::c_char| {
        if p.is_null() {
            "none".to_string()
        } else {
            text(p)
        }
    };
    match call[1] {
        "identity" => {
            let device: Vec<String> = (1..=8)
                .map(|item| shimmer_host_core_logandstream_dock_device(d, item))
                .map(|v| v.to_string())
                .collect();
            let device = if device[0] == "-1" {
                "none".to_string()
            } else {
                device.join("\t")
            };
            let mut len = 0;
            let config = shimmer_host_core_logandstream_dock_configuration(d, &mut len);
            let config = if config.is_null() {
                "none".to_string()
            } else {
                hex(std::slice::from_raw_parts(config, len as usize))
            };
            vec![
                format!(
                    "identity\t{}\t{}",
                    maybe(shimmer_host_core_logandstream_dock_mac_address(d)),
                    device
                ),
                format!("configuration\t{}", config),
            ]
        }
        "clocksettime" => {
            let ms = shimmer_host_core_logandstream_dock_clock_set_time(d);
            let ms = if ms.is_nan() {
                "none".to_string()
            } else {
                bits(&[ms])
            };
            vec![format!("clocksettime\t{}", ms)]
        }
        "namesunsupported" => vec![format!(
            "namesunsupported\t{}",
            maybe(shimmer_host_core_logandstream_dock_names_unsupported(d))
        )],
        "readnames" => {
            let record = unhex(call[4]);
            let valid = shimmer_host_core_logandstream_dock_read_names(
                d,
                record.as_ptr(),
                record.len() as u32,
            );
            let names: Vec<String> = (0..4)
                .map(|f| text(shimmer_host_core_logandstream_dock_names(d, f)))
                .collect();
            let problem = maybe(shimmer_host_core_logandstream_dock_names_problem(d));
            vec![format!(
                "names\t{}\t{}\t{}",
                valid,
                names.join("\t"),
                problem
            )]
        }
        "buildnames" => {
            let names: Vec<CString> = call[4..8]
                .iter()
                .map(|n| CString::new(*n).unwrap())
                .collect();
            let mut len = 0;
            let record = shimmer_host_core_logandstream_dock_build_names(
                d,
                names[0].as_ptr(),
                names[1].as_ptr(),
                names[2].as_ptr(),
                names[3].as_ptr(),
                &mut len,
            );
            let record = if record.is_null() {
                "none".to_string()
            } else {
                hex(std::slice::from_raw_parts(record, len as usize))
            };
            vec![format!("record\t{}", record)]
        }
        "namecheck" => {
            let field: u32 = call[4].parse().unwrap();
            let name = CString::new(call[5]).unwrap();
            let limit = shimmer_host_core_logandstream_dock_name_limit(d, field);
            let problem = maybe(shimmer_host_core_logandstream_dock_name_problem(
                d,
                field,
                name.as_ptr(),
            ));
            let preview = text(shimmer_host_core_logandstream_dock_name_preview(
                d,
                field,
                name.as_ptr(),
            ));
            let stock = text(shimmer_host_core_logandstream_dock_stock_name(d, field));
            vec![format!(
                "namecheck\t{}\t{}\t{}\t{}",
                limit, problem, preview, stock
            )]
        }
        // C ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
        "calibrations" => {
            let n = shimmer_host_core_logandstream_dock_calibration_count(d);
            let mut lines = Vec::new();
            for i in 0..n {
                let mut count = 0;
                let values =
                    shimmer_host_core_logandstream_dock_calibration_values(d, i, &mut count);
                assert_eq!(count, 33);
                let values = std::slice::from_raw_parts(values, count as usize).to_vec();
                lines.push(format!(
                    "calibration\t{}\t{}\t{}\t{}\t{}",
                    shimmer_host_core_logandstream_dock_calibration_sensor_id(d, i),
                    shimmer_host_core_logandstream_dock_calibration_range(d, i),
                    text(shimmer_host_core_logandstream_dock_calibration_sensor_key(
                        d, i
                    )),
                    text(shimmer_host_core_logandstream_dock_calibration_range_label(
                        d, i
                    )),
                    bits(&values)
                ));
            }
            // Out of range: -1 and null.
            let mut count = 7;
            assert!(
                shimmer_host_core_logandstream_dock_calibration_values(d, n, &mut count).is_null()
            );
            assert_eq!(count, 0);
            assert_eq!(
                shimmer_host_core_logandstream_dock_calibration_sensor_id(d, n),
                -1
            );
            assert_eq!(
                shimmer_host_core_logandstream_dock_calibration_range(d, n),
                -1
            );
            assert!(shimmer_host_core_logandstream_dock_calibration_sensor_key(d, n).is_null());
            assert!(shimmer_host_core_logandstream_dock_calibration_range_label(d, n).is_null());
            lines
        }
        "calibrationwarnings" => {
            let n = shimmer_host_core_logandstream_dock_calibration_warning_count(d);
            let lines = (0..n)
                .map(|i| {
                    format!(
                        "calibrationwarning\t{}\t{}",
                        text(shimmer_host_core_logandstream_dock_calibration_warning_key(
                            d, i
                        )),
                        text(shimmer_host_core_logandstream_dock_calibration_warning(
                            d, i
                        ))
                    )
                })
                .collect();
            assert!(shimmer_host_core_logandstream_dock_calibration_warning_key(d, n).is_null());
            assert!(shimmer_host_core_logandstream_dock_calibration_warning(d, n).is_null());
            lines
        }
        "hostcalibrations" => {
            let c = shimmer_host_core_logandstream_config_new_from_dock(d);
            assert!(!c.is_null());
            let file = if call[4] == "-" { Vec::new() } else { unhex(call[4]) };
            let taken = shimmer_host_core_logandstream_config_apply_calibration_dump(
                c,
                file.as_ptr(),
                file.len() as u32,
            );
            assert!(taken >= 0);
            for edit in call[5].split(',').filter(|e| *e != "-") {
                let (name, value) = edit.split_once('=').unwrap();
                let rc = if let Some(at) = name.strip_prefix("calibration:") {
                    let f: Vec<&str> = at.split(':').collect();
                    let v: Vec<f64> = value.split(';').map(|v| v.parse().unwrap()).collect();
                    shimmer_host_core_logandstream_config_set_calibration_for_range(
                        c,
                        f[0].parse().unwrap(),
                        f[1].parse().unwrap(),
                        v[0..3].as_ptr(),
                        v[3..6].as_ptr(),
                        v[6..15].as_ptr(),
                        f[2].parse().unwrap(),
                    )
                } else {
                    let key = CString::new(name).unwrap();
                    shimmer_host_core_logandstream_config_set(c, key.as_ptr(), value.parse().unwrap())
                };
                assert_eq!(rc, SHIMMER_OK, "{}", edit);
            }
            let mut len = 0;
            let bytes = shimmer_host_core_logandstream_config_bytes(c, &mut len);
            let bytes = hex(std::slice::from_raw_parts(bytes, len as usize));
            let mut dump_len = 0;
            let dump = shimmer_host_core_logandstream_config_calibration_dump(c, &mut dump_len);
            let dump = if dump.is_null() {
                "none".to_string()
            } else {
                hex(std::slice::from_raw_parts(dump, dump_len as usize))
            };
            shimmer_host_core_logandstream_config_free(c);
            vec![format!("hostcalibrations\t{}\t{}\t{}", taken, bytes, dump)]
        }
        "rewrittenbytes" => {
            let n = shimmer_host_core_logandstream_dock_config_rewritten_range_count(d);
            let ranges: Vec<String> = (0..n)
                .map(|i| {
                    format!(
                        "{}+{}/{:02x}",
                        shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, i),
                        shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, i),
                        shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, i)
                    )
                })
                .collect();
            assert_eq!(
                shimmer_host_core_logandstream_dock_config_rewritten_range_start(d, n),
                -1
            );
            assert_eq!(
                shimmer_host_core_logandstream_dock_config_rewritten_range_length(d, n),
                -1
            );
            assert_eq!(
                shimmer_host_core_logandstream_dock_config_rewritten_range_mask(d, n),
                -1
            );
            vec![format!(
                "rewrittenbytes\t{}",
                if ranges.is_empty() {
                    "none".into()
                } else {
                    ranges.join(" ")
                }
            )]
        }
        _ => Vec::new(),
    }
}

/// Makes one dock trace call through the ABI; a query makes none.
unsafe fn dock_call(d: *mut ShimmerLogAndStreamDock, call: &[&str]) -> i32 {
    let (mono, wall): (u64, u64) = (call[2].parse().unwrap(), call[3].parse().unwrap());
    match call[1] {
        "connect" => shimmer_host_core_logandstream_dock_connect(d, mono, wall),
        "receive" => {
            let data = unhex(call[4]);
            shimmer_host_core_logandstream_dock_receive(
                d,
                data.as_ptr(),
                data.len() as u32,
                mono,
                wall,
            )
        }
        "tick" => shimmer_host_core_logandstream_dock_tick(d, mono, wall),
        "linklost" => {
            let reason = CString::new(call[4]).unwrap();
            shimmer_host_core_logandstream_dock_link_lost(d, reason.as_ptr(), mono, wall)
        }
        "readbattery" => shimmer_host_core_logandstream_dock_read_battery(d, mono, wall),
        "readclock" => shimmer_host_core_logandstream_dock_read_real_time_clock(d, mono, wall),
        "setclock" => shimmer_host_core_logandstream_dock_set_real_time_clock(d, mono, wall),
        "readconfig" => shimmer_host_core_logandstream_dock_read_configuration(d, mono, wall),
        "clockwithconfig" => {
            let on: i32 = call[4].parse().unwrap();
            let rc = shimmer_host_core_logandstream_dock_set_clock_with_configuration(d, on);
            assert_eq!(
                shimmer_host_core_logandstream_dock_clock_with_configuration(d),
                on
            );
            rc
        }
        "writeconfig" => {
            let data = unhex(call[4]);
            let len = data.len() as u32;
            shimmer_host_core_logandstream_dock_write_configuration(
                d,
                data.as_ptr(),
                len,
                mono,
                wall,
            )
        }
        "readmemory" => {
            let (offset, length) = (call[4].parse().unwrap(), call[5].parse().unwrap());
            shimmer_host_core_logandstream_dock_read_expansion_board_memory(
                d, offset, length, mono, wall,
            )
        }
        "writememory" => {
            let (offset, data) = (call[4].parse().unwrap(), unhex(call[5]));
            let len = data.len() as u32;
            shimmer_host_core_logandstream_dock_write_expansion_board_memory(
                d,
                offset,
                data.as_ptr(),
                len,
                mono,
                wall,
            )
        }
        "readbtversion" => {
            shimmer_host_core_logandstream_dock_read_bluetooth_module_version(d, mono, wall)
        }
        "factorytest" => shimmer_host_core_logandstream_dock_start_factory_test(
            d,
            call[4].parse().unwrap(),
            mono,
            wall,
        ),
        "readclocksettime" => {
            shimmer_host_core_logandstream_dock_read_clock_set_time(d, mono, wall)
        }
        "writeboardid" => {
            let (offset, data) = (call[4].parse().unwrap(), unhex(call[5]));
            let len = data.len() as u32;
            shimmer_host_core_logandstream_dock_write_expansion_board_id(
                d,
                offset,
                data.as_ptr(),
                len,
                mono,
                wall,
            )
        }
        "enterbootloader" => shimmer_host_core_logandstream_dock_enter_bootloader(
            d,
            call[4].parse().unwrap(),
            mono,
            wall,
        ),
        "writeboard" => {
            let board: Vec<u32> = call[4..7].iter().map(|v| v.parse().unwrap()).collect();
            shimmer_host_core_logandstream_dock_write_expansion_board(
                d, board[0], board[1], board[2], mono, wall,
            )
        }
        "identity" | "namesunsupported" | "readnames" | "buildnames" | "namecheck"
        | "clocksettime" | "calibrations" | "calibrationwarnings" | "rewrittenbytes"
        | "hostcalibrations" => SHIMMER_OK,
        other => panic!("unknown dock call {}", other),
    }
}

/// Replays one dock trace through a dock handle.
fn dock_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], DOCK_TRACE_HEADER, "{}", name);
    let d = shimmer_host_core_logandstream_dock_new();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let rc = unsafe { dock_call(d, &call) };
        assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let mut got = unsafe { dock_answer(d, &call) };
        got.extend(dock_drain(d));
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
    unsafe { shimmer_host_core_logandstream_dock_free(d) };
}

/// The codes a binding takes from the header are the library's: each `#define` of the dock's
/// requests and outcomes, and its two events.
#[test]
fn the_header_gives_the_dock_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let defined = |name: &str| -> i32 {
        let line = header
            .lines()
            .find(|l| l.split_whitespace().nth(1) == Some(name) && l.starts_with("#define"))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    let codes = [
        (
            "SHIMMER_EVENT_LOGANDSTREAM_EXPANSION_BOARD_MEMORY",
            SHIMMER_EVENT_LOGANDSTREAM_EXPANSION_BOARD_MEMORY,
        ),
        (
            "SHIMMER_EVENT_LOGANDSTREAM_DOCK_RESULT",
            SHIMMER_EVENT_LOGANDSTREAM_DOCK_RESULT,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BATTERY",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BATTERY,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_REAL_TIME_CLOCK",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_REAL_TIME_CLOCK,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_SET_REAL_TIME_CLOCK",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_SET_REAL_TIME_CLOCK,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CONFIGURATION",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CONFIGURATION,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_CONFIGURATION",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_CONFIGURATION,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_EXPANSION_BOARD_MEMORY",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_EXPANSION_BOARD_MEMORY,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_MEMORY",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_MEMORY,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BLUETOOTH_MODULE_VERSION",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_BLUETOOTH_MODULE_VERSION,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_COMPLETE",
            SHIMMER_LOGANDSTREAM_DOCK_COMPLETE,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND",
            SHIMMER_LOGANDSTREAM_DOCK_BAD_COMMAND,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_BAD_ARGUMENT",
            SHIMMER_LOGANDSTREAM_DOCK_BAD_ARGUMENT,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_BAD_CRC",
            SHIMMER_LOGANDSTREAM_DOCK_BAD_CRC,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_UNANSWERED",
            SHIMMER_LOGANDSTREAM_DOCK_UNANSWERED,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_DAMAGED_REPLY",
            SHIMMER_LOGANDSTREAM_DOCK_DAMAGED_REPLY,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_MALFORMED_REPLY",
            SHIMMER_LOGANDSTREAM_DOCK_MALFORMED_REPLY,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_UNFINISHED",
            SHIMMER_LOGANDSTREAM_DOCK_UNFINISHED,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CLOCK_SET_TIME",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_READ_CLOCK_SET_TIME,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_WRITE_EXPANSION_BOARD_ID,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_REQUEST_ENTER_BOOTLOADER",
            SHIMMER_LOGANDSTREAM_DOCK_REQUEST_ENTER_BOOTLOADER,
        ),
        (
            "SHIMMER_LOGANDSTREAM_DOCK_EXPANSION_BOARD_MEMORY_SIZE",
            2032,
        ),
        (
            "SHIMMER_LOGANDSTREAM_NAME_RECORD_OFFSET",
            i32::from(names::RECORD_HOST_OFFSET),
        ),
        (
            "SHIMMER_LOGANDSTREAM_NAME_RECORD_SIZE",
            names::RECORD_SIZE as i32,
        ),
        ("SHIMMER_HOST_CORE_ABI_VERSION", ABI_VERSION as i32),
    ];
    for (name, code) in codes {
        assert_eq!(defined(name), code, "{}", name);
    }
    assert_eq!(
        dock::EXPANSION_BOARD_MEMORY_SIZE,
        2032,
        "the memory the dock reaches"
    );
}

/// What a dock takes that is not a byte or 16 bits is an argument error, and nothing happens;
/// null handles and pointers are refused.
#[test]
fn a_dock_refuses_arguments_it_cannot_take() {
    let d = shimmer_host_core_logandstream_dock_new();
    unsafe {
        assert_eq!(
            shimmer_host_core_logandstream_dock_connect(d, 1000, 2000),
            SHIMMER_OK
        );
        dock_drain(d);
        assert_eq!(
            shimmer_host_core_logandstream_dock_start_factory_test(d, 256, 1010, 2010),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_read_expansion_board_memory(
                d, 65536, 1, 1010, 2010
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        let data = [0u8; 4];
        assert_eq!(
            shimmer_host_core_logandstream_dock_write_expansion_board_memory(
                d,
                70000,
                data.as_ptr(),
                4,
                1010,
                2010
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(dock_drain(d), ["deadline\t1500"]);
        assert_eq!(
            shimmer_host_core_logandstream_dock_state(d),
            1,
            "still CONNECTING"
        );
        let null = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_logandstream_dock_connect(null, 1, 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_state(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_receive(d, std::ptr::null(), 3, 1, 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_read_names(d, std::ptr::null(), 80),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_logandstream_dock_next_write(d, std::ptr::null_mut()).is_null());
        assert!(
            shimmer_host_core_logandstream_dock_configuration(d, std::ptr::null_mut()).is_null()
        );
        assert!(
            shimmer_host_core_logandstream_config_new_from_dock(d).is_null(),
            "nothing read yet"
        );
        let mut len = 9;
        let none = CString::new("Acme").unwrap();
        let record = shimmer_host_core_logandstream_dock_build_names(
            d,
            none.as_ptr(),
            none.as_ptr(),
            none.as_ptr(),
            none.as_ptr(),
            &mut len,
        );
        assert!(
            record.is_null() && len == 0,
            "no record before the device is known"
        );
        shimmer_host_core_logandstream_dock_free(d);
        shimmer_host_core_logandstream_dock_free(null);
    }
}

/// The configuration a dock read is edited with the configuration handle, as a connected
/// protocol's is: the same bytes, the same settings.
#[test]
fn a_host_edits_the_docked_device_s_configuration() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/dock_connect_shimmer3r.trace")).unwrap();
    let d = shimmer_host_core_logandstream_dock_new();
    unsafe {
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            assert_eq!(dock_call(d, &call), SHIMMER_OK);
            dock_drain(d);
        }
        let c = shimmer_host_core_logandstream_config_new_from_dock(d);
        assert!(!c.is_null());
        let (mut a, mut b) = (0, 0);
        let edited = shimmer_host_core_logandstream_config_bytes(c, &mut a);
        let held = shimmer_host_core_logandstream_dock_configuration(d, &mut b);
        assert_eq!(
            std::slice::from_raw_parts(edited, a as usize),
            std::slice::from_raw_parts(held, b as usize)
        );
        let key = CString::new("gyro_range").unwrap();
        assert_eq!(
            shimmer_host_core_logandstream_config_set(c, key.as_ptr(), 2),
            SHIMMER_OK
        );
        let mut value = 0;
        assert_eq!(
            shimmer_host_core_logandstream_config_get(c, key.as_ptr(), &mut value),
            SHIMMER_OK
        );
        assert_eq!(value, 2);
        shimmer_host_core_logandstream_config_free(c);
        shimmer_host_core_logandstream_dock_free(d);
    }
}

// --- A multi-slot dock's own protocol (ABI 18) -------------------------------------------------

unsafe fn smart_dock_values(b: *mut ShimmerSmartDock) -> Vec<f64> {
    let mut count = 0;
    let values = shimmer_host_core_smartdock_event_values(b, &mut count);
    if values.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(values, count as usize).to_vec()
}

/// Everything one base call produced, in the trace's form: writes, events, the next deadline.
fn smart_dock_drain(b: *mut ShimmerSmartDock) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            let mut len = 0;
            let w = shimmer_host_core_smartdock_next_write(b, &mut len);
            if w.is_null() {
                break;
            }
            let bytes = std::slice::from_raw_parts(w, len as usize);
            lines.push(format!("write\t{}", hex(bytes)));
        }
        loop {
            let kind = shimmer_host_core_smartdock_next_event(b);
            let event_text = || text(shimmer_host_core_smartdock_event_text(b));
            lines.push(match kind {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_STATE_CHANGED => {
                    let state = shimmer_host_core_smartdock_event_state(b);
                    format!("event\tstate\t{}", STATES[state as usize])
                }
                SHIMMER_EVENT_INITIALISED => format!("event\tinitialised\t{}", event_text()),
                SHIMMER_EVENT_ERROR => format!("event\terror\t{}", event_text()),
                SHIMMER_EVENT_DISCARDED => format!("event\tdiscarded\t{}", event_text()),
                SHIMMER_EVENT_LINK_LOST => format!("event\tlinklost\t{}", event_text()),
                SHIMMER_EVENT_SMARTDOCK_OCCUPANCY => {
                    format!("event\toccupancy\t{}", bits(&smart_dock_values(b)))
                }
                SHIMMER_EVENT_SMARTDOCK_ACTIVE_SLOT => {
                    format!("event\tactiveslot\t{}", bits(&smart_dock_values(b)))
                }
                SHIMMER_EVENT_SMARTDOCK_RESTARTED => "event\trestarted".to_string(),
                SHIMMER_EVENT_SMARTDOCK_RESULT => format!(
                    "event\tbaseresult\t{}\t{}",
                    bits(&smart_dock_values(b)),
                    event_text()
                ),
                other => panic!("a base has no event kind {}", other),
            });
        }
        lines.push(match shimmer_host_core_smartdock_next_deadline(b) {
            -1 => "deadline\tnone".to_string(),
            t => format!("deadline\t{}", t),
        });
    }
    lines
}

/// Makes one base call through the ABI; a query makes none.
unsafe fn smart_dock_call(b: *mut ShimmerSmartDock, call: &[&str]) -> i32 {
    let (mono, wall): (u64, u64) = (call[2].parse().unwrap(), call[3].parse().unwrap());
    match call[1] {
        "connect" => shimmer_host_core_smartdock_connect(b, mono, wall),
        "receive" => {
            let data = unhex(call[4]);
            shimmer_host_core_smartdock_receive(b, data.as_ptr(), data.len() as u32, mono, wall)
        }
        "tick" => shimmer_host_core_smartdock_tick(b, mono, wall),
        "linklost" => {
            let reason = CString::new(call[4]).unwrap();
            shimmer_host_core_smartdock_link_lost(b, reason.as_ptr(), mono, wall)
        }
        "readoccupancy" => shimmer_host_core_smartdock_read_occupancy(b, mono, wall),
        "readactiveslot" => shimmer_host_core_smartdock_read_active_slot(b, mono, wall),
        "selectslot" => {
            let (slot, access) = (call[4].parse().unwrap(), call[5].parse().unwrap());
            shimmer_host_core_smartdock_select_slot(b, slot, access, mono, wall)
        }
        "disconnectall" => shimmer_host_core_smartdock_disconnect_all_slots(b, mono, wall),
        "base" => SHIMMER_OK,
        other => panic!("unknown base call {}", other),
    }
}

/// Replays one smart dock trace through a base handle, and a dock handle for its Shimmer's UART:
/// a new one at each `uartconnect`, as a host makes one per slot.
fn smart_dock_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], SMART_DOCK_TRACE_HEADER, "{}", name);
    let b = shimmer_host_core_smartdock_new();
    let mut uart: *mut ShimmerLogAndStreamDock = std::ptr::null_mut();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let got = unsafe {
            if let Some(op) = call[1].strip_prefix("uart") {
                if op == "connect" {
                    shimmer_host_core_logandstream_dock_free(uart);
                    uart = shimmer_host_core_logandstream_dock_new();
                }
                let mut dock_call_fields = call.clone();
                dock_call_fields[1] = op;
                let rc = dock_call(uart, &dock_call_fields);
                assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
                dock_drain(uart)
            } else {
                let rc = smart_dock_call(b, &call);
                assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
                let mut got = Vec::new();
                if call[1] == "base" {
                    let version: Vec<String> = (1..=5)
                        .map(|item| shimmer_host_core_smartdock_base(b, item).to_string())
                        .collect();
                    let version = if version[0] == "-1" {
                        "none".to_string()
                    } else {
                        version.join("\t")
                    };
                    let slots = shimmer_host_core_smartdock_slot_count(b);
                    got.push(format!("base\t{}\t{}", version, slots));
                }
                got.extend(smart_dock_drain(b));
                got
            }
        };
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
    unsafe {
        shimmer_host_core_logandstream_dock_free(uart);
        shimmer_host_core_smartdock_free(b);
    }
}

/// The codes a binding takes from the header are the library's: each `#define` of the base's
/// events, requests, outcomes and slot access.
#[test]
fn the_header_gives_the_base_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let defined = |name: &str| -> i32 {
        let line = header
            .lines()
            .find(|l| l.split_whitespace().nth(1) == Some(name) && l.starts_with("#define"))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    let codes = [
        (
            "SHIMMER_EVENT_SMARTDOCK_OCCUPANCY",
            SHIMMER_EVENT_SMARTDOCK_OCCUPANCY,
        ),
        (
            "SHIMMER_EVENT_SMARTDOCK_ACTIVE_SLOT",
            SHIMMER_EVENT_SMARTDOCK_ACTIVE_SLOT,
        ),
        (
            "SHIMMER_EVENT_SMARTDOCK_RESTARTED",
            SHIMMER_EVENT_SMARTDOCK_RESTARTED,
        ),
        (
            "SHIMMER_EVENT_SMARTDOCK_RESULT",
            SHIMMER_EVENT_SMARTDOCK_RESULT,
        ),
        (
            "SHIMMER_SMARTDOCK_REQUEST_READ_OCCUPANCY",
            SHIMMER_SMARTDOCK_REQUEST_READ_OCCUPANCY,
        ),
        (
            "SHIMMER_SMARTDOCK_REQUEST_READ_ACTIVE_SLOT",
            SHIMMER_SMARTDOCK_REQUEST_READ_ACTIVE_SLOT,
        ),
        (
            "SHIMMER_SMARTDOCK_REQUEST_SELECT_SLOT",
            SHIMMER_SMARTDOCK_REQUEST_SELECT_SLOT,
        ),
        (
            "SHIMMER_SMARTDOCK_REQUEST_DISCONNECT_ALL_SLOTS",
            SHIMMER_SMARTDOCK_REQUEST_DISCONNECT_ALL_SLOTS,
        ),
        ("SHIMMER_SMARTDOCK_COMPLETE", SHIMMER_SMARTDOCK_COMPLETE),
        ("SHIMMER_SMARTDOCK_REFUSED", SHIMMER_SMARTDOCK_REFUSED),
        ("SHIMMER_SMARTDOCK_UNANSWERED", SHIMMER_SMARTDOCK_UNANSWERED),
        (
            "SHIMMER_SMARTDOCK_MALFORMED_REPLY",
            SHIMMER_SMARTDOCK_MALFORMED_REPLY,
        ),
        ("SHIMMER_SMARTDOCK_OTHER_SLOT", SHIMMER_SMARTDOCK_OTHER_SLOT),
        ("SHIMMER_SMARTDOCK_UNFINISHED", SHIMMER_SMARTDOCK_UNFINISHED),
        (
            "SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD",
            SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD,
        ),
        (
            "SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD",
            SHIMMER_SMARTDOCK_SLOT_WITH_SD_CARD,
        ),
    ];
    for (name, code) in codes {
        assert_eq!(defined(name), code, "{}", name);
    }
}

/// What a base takes that is not a byte or an access is an argument error, and nothing happens;
/// null handles and pointers are refused.
#[test]
fn a_base_refuses_arguments_it_cannot_take() {
    let b = shimmer_host_core_smartdock_new();
    unsafe {
        assert_eq!(shimmer_host_core_smartdock_slot_count(b), 0);
        assert_eq!(
            shimmer_host_core_smartdock_base(b, SHIMMER_DEVICE_HARDWARE_VERSION),
            -1
        );
        assert_eq!(
            shimmer_host_core_smartdock_connect(b, 1000, 2000),
            SHIMMER_OK
        );
        smart_dock_drain(b);
        for (slot, access) in [
            (256, SHIMMER_SMARTDOCK_SLOT_WITHOUT_SD_CARD),
            (1, 2),
            (1, -1),
        ] {
            assert_eq!(
                shimmer_host_core_smartdock_select_slot(b, slot, access, 1010, 2010),
                SHIMMER_ERROR_ARGUMENT
            );
        }
        assert_eq!(smart_dock_drain(b), ["deadline\t2000"]);
        assert_eq!(shimmer_host_core_smartdock_state(b), 1, "still CONNECTING");
        let null = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_smartdock_connect(null, 1, 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_smartdock_state(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_smartdock_slot_count(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_smartdock_receive(b, std::ptr::null(), 3, 1, 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert!(shimmer_host_core_smartdock_next_write(b, std::ptr::null_mut()).is_null());
        assert!(shimmer_host_core_smartdock_event_values(b, std::ptr::null_mut()).is_null());
        shimmer_host_core_smartdock_free(b);
        shimmer_host_core_smartdock_free(null);
    }
}

// --- SD sessions (ABI 19) ------------------------------------------------------------------------

/// What one call into an SD session's reader produced, in the trace's form: its events, then the
/// records read so far.
fn sd_session_drain(s: *mut ShimmerLogAndStreamSdSession) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            match shimmer_host_core_logandstream_sd_session_next_event(s) {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_INITIALISED => {
                    lines.push(format!(
                        "event\tinitialised\t{}",
                        text(shimmer_host_core_logandstream_sd_session_event_text(s))
                    ));
                    for i in 0..shimmer_host_core_logandstream_sd_session_channel_count(s) {
                        let format = ["CAL", "UNCAL"]
                            [shimmer_host_core_logandstream_sd_session_channel_format(s, i)
                                as usize];
                        let units = text(shimmer_host_core_logandstream_sd_session_channel_units(
                            s, i,
                        ));
                        let name =
                            text(shimmer_host_core_logandstream_sd_session_channel_name(s, i));
                        lines.push(format!("channel\t{}\t{}\t{}", format, units, name));
                    }
                }
                SHIMMER_EVENT_LOGANDSTREAM_SAMPLE => {
                    let (mut count, mut len) = (0, 0);
                    let values =
                        shimmer_host_core_logandstream_sd_session_event_values(s, &mut count);
                    let values = std::slice::from_raw_parts(values, count as usize);
                    let packet =
                        shimmer_host_core_logandstream_sd_session_event_packet(s, &mut len);
                    let packet = std::slice::from_raw_parts(packet, len as usize);
                    lines.push(format!("event\tsample\t{}\t{}", hex(packet), bits(values)));
                }
                kind => {
                    let name = match kind {
                        SHIMMER_EVENT_ERROR => "error",
                        SHIMMER_EVENT_DISCARDED => "discarded",
                        _ => panic!("an SD session has no event kind {}", kind),
                    };
                    lines.push(format!(
                        "event\t{}\t{}",
                        name,
                        text(shimmer_host_core_logandstream_sd_session_event_text(s))
                    ));
                }
            }
        }
        lines.push(format!(
            "records\t{}\t{}",
            shimmer_host_core_logandstream_sd_session_records(s),
            shimmer_host_core_logandstream_sd_session_dropped_records(s)
        ));
    }
    lines
}

/// `sd_session_choose_files` of names, as a trace's `choosefiles` line holds them: its answer line.
unsafe fn sd_session_choose(s: *mut ShimmerLogAndStreamSdSession, names: &[&str]) -> String {
    let joined = CString::new(names.join("\n")).unwrap();
    let rc = shimmer_host_core_logandstream_sd_session_choose_files(s, joined.as_ptr());
    if rc == SHIMMER_ERROR_REFUSED {
        return format!(
            "refused\t{}",
            text(shimmer_host_core_logandstream_sd_session_refusal(s))
        );
    }
    assert!(rc >= 0, "choose_files returned {}", rc);
    assert_eq!(
        text(shimmer_host_core_logandstream_sd_session_refusal(s)),
        ""
    );
    let files: Vec<String> = (0..rc as u32)
        .map(|i| text(shimmer_host_core_logandstream_sd_session_file_name(s, i)))
        .collect();
    assert!(shimmer_host_core_logandstream_sd_session_file_name(s, rc as u32).is_null());
    ["files".to_string(), files.join("\t")].join("\t")
}

/// Replays one SD session's trace through a session's reader.
fn sd_session_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], SD_SESSION_TRACE_HEADER, "{}", name);
    let s = shimmer_host_core_logandstream_sd_session_new();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let got = unsafe {
            if call[1] == "choosefiles" {
                vec![sd_session_choose(s, &call[2..])]
            } else {
                let rc = match call[1] {
                    "startfile" => {
                        let file = CString::new(call[2]).unwrap();
                        shimmer_host_core_logandstream_sd_session_start_file(s, file.as_ptr())
                    }
                    "receive" => {
                        let data = unhex(call[2]);
                        shimmer_host_core_logandstream_sd_session_receive(
                            s,
                            data.as_ptr(),
                            data.len() as u32,
                        )
                    }
                    "finishfile" => shimmer_host_core_logandstream_sd_session_finish_file(s),
                    "finish" => shimmer_host_core_logandstream_sd_session_finish(s),
                    other => panic!("{} line {}: unknown call {}", name, i + 1, other),
                };
                assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
                sd_session_drain(s)
            }
        };
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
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
    unsafe { shimmer_host_core_logandstream_sd_session_free(s) };
}

/// The session's calls refuse what they cannot take, and a session read through the C ABI gives
/// its rate and channels.
#[test]
fn an_sd_session_refuses_arguments_it_cannot_take() {
    let s = shimmer_host_core_logandstream_sd_session_new();
    let null = std::ptr::null_mut();
    unsafe {
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_choose_files(s, std::ptr::null()),
            SHIMMER_ERROR_ARGUMENT
        );
        let names = CString::new("000").unwrap();
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_choose_files(null, names.as_ptr()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_start_file(s, std::ptr::null()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_start_file(null, names.as_ptr()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_receive(s, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_finish(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_finish_file(null),
            SHIMMER_ERROR_ARGUMENT
        );
        // Bytes before a file is started are ignored.
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_receive(s, [1u8].as_ptr(), 1),
            SHIMMER_OK
        );
        assert_eq!(sd_session_drain(s), ["records\t0\t0"]);
        assert!(shimmer_host_core_logandstream_sd_session_sampling_rate(s).is_nan());
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_channel_count(s),
            0
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_channel_format(s, 0),
            -1
        );
        assert!(shimmer_host_core_logandstream_sd_session_channel_name(s, 0).is_null());
        assert!(shimmer_host_core_logandstream_sd_session_event_text(s).is_null());
        assert!(
            shimmer_host_core_logandstream_sd_session_event_values(s, std::ptr::null_mut())
                .is_null()
        );
        assert!(
            shimmer_host_core_logandstream_sd_session_event_packet(s, std::ptr::null_mut())
                .is_null()
        );
        // The choice: refused, then chosen, then refused again, which forgets the files.
        let empty = CString::new("").unwrap();
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_choose_files(s, empty.as_ptr()),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_host_core_logandstream_sd_session_refusal(s)),
            "no data file: a session's files are named by their numbers, 000, 001, ..."
        );
        assert_eq!(
            sd_session_choose(s, &["1000", "999", "x.txt"]),
            "files\t999\t1000"
        );
        assert_eq!(
            sd_session_choose(s, &["000", "0"]),
            "refused\tfile 0 is given twice, as \"0\" and \"000\""
        );
        assert!(shimmer_host_core_logandstream_sd_session_file_name(s, 0).is_null());
        assert!(shimmer_host_core_logandstream_sd_session_file_name(null, 0).is_null());
        assert!(shimmer_host_core_logandstream_sd_session_refusal(null).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_next_event(null),
            SHIMMER_EVENT_NONE
        );

        // The good trace's session, read again: its rate once INITIALISED.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
        let trace =
            fs::read_to_string(dir.join("logandstream/sd_session_read_in_order.trace")).unwrap();
        for line in trace
            .lines()
            .filter(|l| l.starts_with("call\tstartfile") || l.starts_with("call\treceive"))
        {
            let call: Vec<&str> = line.split('\t').collect();
            let rc = if call[1] == "startfile" {
                let file = CString::new(call[2]).unwrap();
                shimmer_host_core_logandstream_sd_session_start_file(s, file.as_ptr())
            } else {
                let data = unhex(call[2]);
                shimmer_host_core_logandstream_sd_session_receive(
                    s,
                    data.as_ptr(),
                    data.len() as u32,
                )
            };
            assert_eq!(rc, SHIMMER_OK);
        }
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_sampling_rate(s),
            51.2
        );
        assert_eq!(shimmer_host_core_logandstream_sd_session_records(s), 9);
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_dropped_records(s),
            0
        );
        shimmer_host_core_logandstream_sd_session_free(s);
        shimmer_host_core_logandstream_sd_session_free(null);
    }
}

// --- The factory test report (ABI 19) -------------------------------------------------------------

/// A report read through the C ABI, in the trace's form: each record's fields, then each failed
/// bit.
unsafe fn report_lines(r: *mut ShimmerFactoryTestReport) -> Vec<String> {
    let mut lines = Vec::new();
    for record in 0..shimmer_host_core_factory_test_report_record_count(r) {
        lines.push(format!("record\t{}", record));
        for i in 0..shimmer_host_core_factory_test_report_field_count(r, record) {
            let key = text(shimmer_host_core_factory_test_report_field_key(
                r, record, i,
            ));
            let t = shimmer_host_core_factory_test_report_field_text(r, record, i);
            let number = shimmer_host_core_factory_test_report_field_number(r, record, i);
            lines.push(if t.is_null() {
                format!("number\t{}\t{}", key, bits(&[number]))
            } else {
                assert!(number.is_nan(), "{}: text and a number", key);
                format!("text\t{}\t{}", key, hex(CStr::from_ptr(t).to_bytes()))
            });
        }
    }
    for i in 0..shimmer_host_core_factory_test_report_failed_count(r) {
        let test = shimmer_host_core_factory_test_report_failed_test(r, i);
        lines.push(format!(
            "failed\t{}\t{}",
            shimmer_host_core_factory_test_report_failed_number(r, i),
            if test.is_null() {
                "none".to_string()
            } else {
                text(test)
            }
        ));
    }
    lines
}

/// Replays one factory report trace: each text read through a report of its own.
fn factory_report_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], FACTORY_REPORT_TRACE_HEADER, "{}", name);
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let text = CString::new(unhex(call[2])).unwrap();
        let got = unsafe {
            let r = match call[1] {
                "parse" => shimmer_host_core_logandstream_factory_test_report_parse(text.as_ptr()),
                "verisenseparse" => {
                    shimmer_host_core_verisense_factory_test_report_parse(text.as_ptr())
                }
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            };
            assert!(!r.is_null(), "{} line {}", name, i + 1);
            let got = report_lines(r);
            shimmer_host_core_factory_test_report_free(r);
            got
        };
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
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
}

/// What is out of range is null, NaN, -1 or 0; a null string or one that is not UTF-8 reads no
/// report; and text that is no report reads as one not started.
#[test]
fn a_factory_test_report_refuses_what_it_cannot_read() {
    unsafe {
        assert!(
            shimmer_host_core_logandstream_factory_test_report_parse(std::ptr::null()).is_null()
        );
        let bad = CString::new(vec![b'T', 0xFF, b'E']).unwrap();
        assert!(shimmer_host_core_logandstream_factory_test_report_parse(bad.as_ptr()).is_null());
        let hello = CString::new("hello").unwrap();
        let r = shimmer_host_core_logandstream_factory_test_report_parse(hello.as_ptr());
        assert_eq!(
            shimmer_host_core_factory_test_report_record_count(r),
            1,
            "no tests"
        );
        assert_eq!(
            report_lines(r)[..3],
            [
                "record\t0".to_string(),
                format!("number\tstarted\t{}", bits(&[0.0])),
                format!("number\tcomplete\t{}", bits(&[0.0])),
            ]
        );
        assert_eq!(
            shimmer_host_core_factory_test_report_field_count(r, 1),
            0
        );
        assert!(shimmer_host_core_factory_test_report_field_key(r, 0, 999).is_null());
        assert!(shimmer_host_core_factory_test_report_field_key(r, 1, 0).is_null());
        assert!(shimmer_host_core_factory_test_report_field_number(r, 1, 0).is_nan());
        assert!(
            shimmer_host_core_factory_test_report_field_text(r, 0, 0).is_null(),
            "a number"
        );
        assert_eq!(shimmer_host_core_factory_test_report_failed_count(r), 0);
        assert_eq!(
            shimmer_host_core_factory_test_report_failed_number(r, 0),
            -1
        );
        assert!(shimmer_host_core_factory_test_report_failed_test(r, 0).is_null());
        shimmer_host_core_factory_test_report_free(r);
        let null = std::ptr::null_mut();
        assert_eq!(
            shimmer_host_core_factory_test_report_record_count(null),
            0
        );
        assert_eq!(
            shimmer_host_core_factory_test_report_failed_number(null, 0),
            -1
        );
        assert!(shimmer_host_core_factory_test_report_field_key(null, 0, 0).is_null());
        shimmer_host_core_factory_test_report_free(null);
    }
}

/// The report the FACTORY_TEST_RESULT event carries is read as the core reads it: the traces'
/// Shimmer3R report, failing, its tests in order and its failed bits named.
#[test]
fn a_host_reads_the_factory_test_result_s_report_test_by_test() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace =
        fs::read_to_string(dir.join("logandstream/factory_test_everything_fail.trace")).unwrap();
    let report = trace
        .lines()
        .find_map(|l| l.strip_prefix("event\tfactorytest\t"))
        .and_then(|l| l.split('\t').nth(1))
        .map(unhex)
        .unwrap();
    let report = String::from_utf8(report).unwrap();
    let core =
        shimmer_host_core::logandstream::factory_test_report::FactoryTestReport::parse(&report);
    let text = CString::new(report).unwrap();
    unsafe {
        let r = shimmer_host_core_logandstream_factory_test_report_parse(text.as_ptr());
        assert_eq!(
            shimmer_host_core_factory_test_report_record_count(r) as usize,
            1 + core.tests.len()
        );
        let lines = report_lines(r);
        assert!(lines.contains(&format!("text\tverdict\t{}", hex(b"FAIL"))));
        assert!(lines.contains(&format!("number\tfailure_mask\t{}", bits(&[8_392_768.0]))));
        assert!(lines.contains(&format!(
            "number\tfailure_mask_meant\t{}",
            bits(&[8_392_704.0])
        )));
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("failed\t"))
                .collect::<Vec<_>>(),
            ["failed\t13\tSD_CARD", "failed\t24\tI2C4"]
        );
        shimmer_host_core_factory_test_report_free(r);
    }
}

// --- Streaming and logging together, and the factory test's status read (ABI 19) ----------------

/// Both new protocol calls take a null handle as an argument error, and from a state they cannot
/// go in are refused unsent, as every call is, and the session goes on (DEV-1694).
#[test]
fn streaming_and_logging_together_refuse_a_null_handle_and_a_call_out_of_place() {
    let null = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_logandstream_start_streaming_and_logging(null, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_stop_streaming_and_logging(null, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    let p = shimmer_host_core_logandstream_new();
    assert_eq!(
        shimmer_host_core_logandstream_connect(p, 1000, 2000),
        SHIMMER_OK
    );
    drain(p);
    assert_eq!(
        shimmer_host_core_logandstream_start_streaming_and_logging(p, 1010, 2010),
        SHIMMER_OK
    );
    let lines = drain(p);
    assert!(
        lines.contains(
            &"event\tdiscarded\tstart_streaming_and_logging() not sent; called in state Connecting"
                .to_string()
        ),
        "{:?}",
        lines
    );
    assert_eq!(
        shimmer_host_core_logandstream_state(p),
        1,
        "still CONNECTING"
    );
    unsafe { shimmer_host_core_logandstream_free(p) };
}

// --- A Verisense on one link (ABI 20) -------------------------------------------------------------

const VERISENSE_CAUSES: [&str; 4] = ["timeout", "linklost", "unexpectedreply", "refused"];
const VERISENSE_SESSION_REQUESTS: [&str; 3] = [
    "start_streaming",
    "stop_streaming",
    "write_operational_config",
];
/// A VERISENSE_OPERATION_RESULT's operation by its code, as the traces name it (ABI 23): a debug
/// command by its own name instead.
const VERISENSE_OPERATIONS: [&str; 6] = [
    "read_calibration",
    "write_calibration",
    "start_ppg_led_test",
    "stop_ppg_led_test",
    "debug_command",
    "factory_test_report",
];
/// Why the PPG LED test did not pass, by its code, as the traces name it.
const PPG_LED_TEST_FAILURES: [&str; 4] = ["ppg-comms", "not-supported", "no-response", "unknown"];

/// A debug command's name, as the traces give it, by its `SHIMMER_VERISENSE_DEBUG_*`.
fn debug_command_name(code: i32) -> &'static str {
    match code {
        SHIMMER_VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE => "erase_flash_lookup_table",
        SHIMMER_VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH => "erase_long_term_flash",
        SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1 => "erase_short_term_flash_1",
        SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2 => "erase_short_term_flash_2",
        SHIMMER_VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE => "load_test_lookup_table",
        SHIMMER_VERISENSE_DEBUG_LED_TEST => "led_test",
        SHIMMER_VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS => "check_payload_crc_errors",
        SHIMMER_VERISENSE_DEBUG_POWER_PROFILER => "power_profiler",
        SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET => "system_reset",
        SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST => "ic_power_consumption_test",
        SHIMMER_VERISENSE_DEBUG_DELETE_ALL_BONDS => "delete_all_bonds",
        other => panic!("no debug command {}", other),
    }
}

/// A trace's `debugcommand` request bytes as the call's arguments: the debug mode after the
/// header and the length, then the first argument (one byte, or two LSB first) and the second
/// (two, LSB first).
fn debug_command_arguments(request: &[u8]) -> (u32, u32, u32) {
    let le = |bytes: &[u8]| {
        bytes
            .iter()
            .rev()
            .fold(0u32, |n, &b| (n << 8) | u32::from(b))
    };
    let args = &request[4..];
    let (arg0, arg1) = args.split_at(args.len().min(2));
    (u32::from(request[3]), le(arg0), le(arg1))
}

/// The bytes a buffer call gives, `len` of them; empty for null.
unsafe fn buffer(ptr: *const u8, len: u32) -> Vec<u8> {
    if ptr.is_null() {
        Vec::new()
    } else {
        std::slice::from_raw_parts(ptr, len as usize).to_vec()
    }
}

/// The doubles a values call gives, `count` of them; empty for null.
unsafe fn doubles(ptr: *const f64, count: u32) -> Vec<f64> {
    if ptr.is_null() {
        Vec::new()
    } else {
        std::slice::from_raw_parts(ptr, count as usize).to_vec()
    }
}

/// Drains a Verisense session's writes and events as trace lines, then its deadline.
unsafe fn verisense_session_drain(s: *mut ShimmerVerisenseSession) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        let mut len = 0;
        let w = shimmer_host_core_verisense_session_next_write(s, &mut len);
        if w.is_null() {
            assert_eq!(
                shimmer_host_core_verisense_session_write_with_response(s),
                -1
            );
            break;
        }
        let with_response = shimmer_host_core_verisense_session_write_with_response(s);
        lines.push(format!(
            "write\t{}\t{}",
            with_response,
            hex(&buffer(w, len))
        ));
    }
    loop {
        let kind = shimmer_host_core_verisense_session_next_event(s);
        if kind == SHIMMER_EVENT_NONE {
            break;
        }
        let mut count = 0;
        let values = doubles(
            shimmer_host_core_verisense_session_event_values(s, &mut count),
            count,
        );
        let event_text = || text(shimmer_host_core_verisense_session_event_text(s));
        let mut len = 0;
        let bytes = buffer(
            shimmer_host_core_verisense_session_event_bytes(s, &mut len),
            len,
        );
        match kind {
            SHIMMER_EVENT_STATE_CHANGED => {
                let state = shimmer_host_core_verisense_session_event_state(s);
                lines.push(format!("event\tstate\t{}", STATES[state as usize]));
            }
            SHIMMER_EVENT_VERISENSE_READY => {
                lines.push("event\tready".to_string());
                let n = shimmer_host_core_verisense_session_production_field_count(s);
                lines.push(format!("production\t{}", n));
                for i in 0..n {
                    let key = text(shimmer_host_core_verisense_session_production_field_key(
                        s, i,
                    ));
                    let t = shimmer_host_core_verisense_session_production_field_text(s, i);
                    lines.push(if t.is_null() {
                        let n =
                            shimmer_host_core_verisense_session_production_field_number(s, i);
                        format!("number\t{}\t{}", key, bits(&[n]))
                    } else {
                        format!("text\t{}\t{}", key, text(t))
                    });
                }
                let mut len = 0;
                let op = shimmer_host_core_verisense_session_operational(s, &mut len);
                lines.push(if op.is_null() {
                    "operational\tnone".to_string()
                } else {
                    format!("operational\t{}", hex(&buffer(op, len)))
                });
            }
            SHIMMER_EVENT_VERISENSE_RESULT => lines.push(format!(
                "event\tresult\t{}\t{}\t{}",
                VERISENSE_SESSION_REQUESTS[values[0] as usize],
                values[1],
                event_text()
            )),
            SHIMMER_EVENT_VERISENSE_STREAM => lines.push(format!("event\tstream\t{}", hex(&bytes))),
            SHIMMER_EVENT_VERISENSE_SYNC_DATA => {
                lines.push(format!("event\tsyncdata\t{}\t{}", values[0], hex(&bytes)))
            }
            SHIMMER_EVENT_VERISENSE_SYNC_RESULT => lines.push(format!(
                "event\tsyncresult\t{}\t{}\t{}",
                values[0],
                values[1],
                event_text()
            )),
            SHIMMER_EVENT_DISCARDED => lines.push(format!("event\tdiscarded\t{}", event_text())),
            SHIMMER_EVENT_ERROR => lines.push(format!(
                "event\terror\t{}\t{}",
                VERISENSE_CAUSES[values[0] as usize],
                event_text()
            )),
            SHIMMER_EVENT_VERISENSE_CALIBRATION => {
                let blocks = if values[0] < 0.0 {
                    "none".to_string()
                } else {
                    values[0].to_string()
                };
                lines.push(format!("event\tcalibration\t{}\t{}", blocks, hex(&bytes)))
            }
            SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED => {
                let support = match values[1] {
                    v if v < 0.0 => "unknown".to_string(),
                    v => v.to_string(),
                };
                lines.push(format!(
                    "event\tppgledtestfailed\t{}\t{}",
                    PPG_LED_TEST_FAILURES[values[0] as usize],
                    support
                ))
            }
            SHIMMER_EVENT_VERISENSE_DEBUG_REPLY => lines.push(format!(
                "event\tdebugreply\t{}\t{}",
                debug_command_name(values[0] as i32),
                hex(&bytes)
            )),
            SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS => {
                let banks: Vec<String> = values.iter().map(f64::to_string).collect();
                lines.push(format!(
                    "event\tpayloadcrcerrors\t{}\t{}",
                    banks.len(),
                    banks.join(",")
                ))
            }
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT => lines.push(format!(
                "event\tfactorytestreporttext\t{}",
                hex(event_text().as_bytes())
            )),
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT => lines.push(format!(
                "event\tfactorytestreport\t{}\t{}",
                values[0],
                hex(event_text().as_bytes())
            )),
            SHIMMER_EVENT_VERISENSE_OPERATION_RESULT => {
                let operation = match values[0] as i32 {
                    SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND => {
                        debug_command_name(values[2] as i32)
                    }
                    other => {
                        assert_eq!(values[2], -1.0);
                        VERISENSE_OPERATIONS[other as usize]
                    }
                };
                lines.push(format!(
                    "event\toperation\t{}\t{}\t{}",
                    operation,
                    values[1],
                    event_text()
                ))
            }
            other => panic!("unknown event {}", other),
        }
    }
    let deadline = shimmer_host_core_verisense_session_next_deadline(s);
    lines.push(if deadline < 0 {
        "deadline\tnone".to_string()
    } else {
        format!("deadline\t{}", deadline)
    });
    lines
}

/// Replays one Verisense session trace: a session (made afresh at each `new`) and a connection's
/// retries.
fn verisense_session_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], VERISENSE_SESSION_TRACE_HEADER, "{}", name);
    let mut s = shimmer_host_core_verisense_session_new();
    let mut r: *mut ShimmerVerisenseConnectRetry = std::ptr::null_mut();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let t = || call[2].parse::<u64>().unwrap();
        let got = unsafe {
            let input = |rc: i32| {
                assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
                verisense_session_drain(s)
            };
            match call[1] {
                "connect" => input(shimmer_host_core_verisense_session_connect(s, t())),
                "receive" => {
                    let data = unhex(call[3]);
                    input(shimmer_host_core_verisense_session_receive(
                        s,
                        data.as_ptr(),
                        data.len() as u32,
                        t(),
                    ))
                }
                "tick" => input(shimmer_host_core_verisense_session_tick(s, t())),
                "linklost" => input(shimmer_host_core_verisense_session_link_lost(s, t())),
                "start" => input(shimmer_host_core_verisense_session_start_streaming(
                    s,
                    t(),
                )),
                "stop" => input(shimmer_host_core_verisense_session_stop_streaming(
                    s,
                    t(),
                )),
                "writeconfig" => {
                    let data = unhex(call[3]);
                    input(
                        shimmer_host_core_verisense_session_write_operational_config(
                            s,
                            data.as_ptr(),
                            data.len() as u32,
                            t(),
                        ),
                    )
                }
                "sync" => input(shimmer_host_core_verisense_session_sync(s, t())),
                "readcalibration" => input(
                    shimmer_host_core_verisense_session_read_calibration(s, t()),
                ),
                "writecalibration" => {
                    let data = unhex(call[3]);
                    input(shimmer_host_core_verisense_session_write_calibration(
                        s,
                        data.as_ptr(),
                        data.len() as u32,
                        t(),
                    ))
                }
                "ppgledtest" => input(
                    shimmer_host_core_verisense_session_max86xxx_led_test(
                        s,
                        call[3].parse().unwrap(),
                        t(),
                    ),
                ),
                "debugcommand" => {
                    let (command, arg0, arg1) = debug_command_arguments(&unhex(call[3]));
                    input(shimmer_host_core_verisense_session_debug_command(
                        s, command, arg0, arg1, t(),
                    ))
                }
                "factorytestreport" => {
                    let n = |i: usize| call[i].parse::<u32>().unwrap();
                    input(
                        shimmer_host_core_verisense_session_run_factory_test_report(
                            s,
                            n(3),
                            n(4),
                            n(5),
                            n(6),
                            call[7].parse().unwrap(),
                            t(),
                        ),
                    )
                }
                "new" => {
                    shimmer_host_core_verisense_session_free(s);
                    s = shimmer_host_core_verisense_session_new();
                    Vec::new()
                }
                "retry" => {
                    shimmer_host_core_verisense_connect_retry_free(r);
                    r = shimmer_host_core_verisense_connect_retry_new(call[2].parse().unwrap());
                    Vec::new()
                }
                "retrybegin" => {
                    assert_eq!(
                        shimmer_host_core_verisense_connect_retry_begin(r),
                        SHIMMER_OK
                    );
                    Vec::new()
                }
                "retrycancel" => {
                    assert_eq!(
                        shimmer_host_core_verisense_connect_retry_cancel(r),
                        SHIMMER_OK
                    );
                    Vec::new()
                }
                "retryfailed" => {
                    let cause = match call[2] {
                        "other" => -1,
                        c => VERISENSE_CAUSES.iter().position(|&n| n == c).unwrap() as i32,
                    };
                    vec![
                        match shimmer_host_core_verisense_connect_retry_failed(r, cause) {
                            SHIMMER_VERISENSE_RETRY_AGAIN => format!(
                                "again\t{}\t{}",
                                shimmer_host_core_verisense_connect_retry_again(r),
                                text(shimmer_host_core_verisense_connect_retry_reason(r))
                            ),
                            SHIMMER_VERISENSE_RETRY_CANCELLED => "cancelled".to_string(),
                            SHIMMER_VERISENSE_RETRY_GIVE_UP => "giveup".to_string(),
                            other => panic!("{} line {}: {}", name, i + 1, other),
                        },
                    ]
                }
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            }
        };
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
        shimmer_host_core_verisense_session_free(s);
        shimmer_host_core_verisense_connect_retry_free(r);
    }
}

/// A session refuses a null handle and a null pointer with a length, gives nothing before the
/// bootstrap, and a call out of place fails it.
#[test]
fn a_verisense_session_refuses_what_it_cannot_take() {
    let null = std::ptr::null_mut();
    unsafe {
        assert_eq!(
            shimmer_host_core_verisense_session_connect(null, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_session_sync(null, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_session_state(null),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_session_next_deadline(null),
            -1
        );
        assert_eq!(
            shimmer_host_core_verisense_session_next_event(null),
            SHIMMER_EVENT_NONE
        );
        let s = shimmer_host_core_verisense_session_new();
        assert_eq!(
            shimmer_host_core_verisense_session_receive(s, std::ptr::null(), 4, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_session_write_operational_config(
                s,
                std::ptr::null(),
                4,
                0
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_session_state(s),
            0,
            "DISCONNECTED"
        );
        assert_eq!(
            shimmer_host_core_verisense_session_production_field_count(s),
            0
        );
        assert!(shimmer_host_core_verisense_session_production_field_key(s, 0).is_null());
        assert!(shimmer_host_core_verisense_session_production_field_number(s, 0).is_nan());
        let mut len = 9;
        assert!(shimmer_host_core_verisense_session_operational(s, &mut len).is_null());
        assert_eq!(len, 0);
        assert!(
            shimmer_host_core_verisense_session_operational(s, std::ptr::null_mut()).is_null()
        );
        assert!(
            shimmer_host_core_verisense_session_next_write(s, std::ptr::null_mut()).is_null()
        );
        assert_eq!(
            shimmer_host_core_verisense_session_write_with_response(s),
            -1
        );
        assert_eq!(shimmer_host_core_verisense_session_event_state(s), -1);
        assert!(shimmer_host_core_verisense_session_event_text(s).is_null());
        assert_eq!(
            shimmer_host_core_verisense_session_start_streaming(s, 1000),
            SHIMMER_OK
        );
        assert_eq!(
            verisense_session_drain(s),
            [
                "event\terror\trefused\tstart_streaming() called in state Disconnected",
                "event\tstate\tFAILED",
                "deadline\tnone"
            ]
        );
        assert_eq!(shimmer_host_core_verisense_session_state(s), 6);
        shimmer_host_core_verisense_session_free(s);
        shimmer_host_core_verisense_session_free(null);

        assert_eq!(
            shimmer_host_core_verisense_connect_retry_begin(std::ptr::null_mut()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_connect_retry_cancel(std::ptr::null_mut()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_connect_retry_failed(std::ptr::null_mut(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        let r = shimmer_host_core_verisense_connect_retry_new(
            SHIMMER_VERISENSE_CONNECT_RETRIES as u32,
        );
        assert_eq!(
            shimmer_host_core_verisense_connect_retry_failed(r, 4),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_connect_retry_failed(r, -2),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_host_core_verisense_connect_retry_again(r), 0);
        assert!(shimmer_host_core_verisense_connect_retry_reason(r).is_null());
        assert_eq!(
            shimmer_host_core_verisense_connect_retry_failed(r, SHIMMER_VERISENSE_CAUSE_TIMEOUT),
            SHIMMER_VERISENSE_RETRY_AGAIN
        );
        assert_eq!(
            text(shimmer_host_core_verisense_connect_retry_reason(r)),
            "request-timeout"
        );
        shimmer_host_core_verisense_connect_retry_free(r);
        shimmer_host_core_verisense_connect_retry_free(std::ptr::null_mut());
    }
}

// --- A Verisense's firmware update (ABI 20) -------------------------------------------------------

const DFU_CHANNELS: [&str; 4] = ["serial", "controlpoint", "packet", "buttonless"];
const DFU_OBJECTS: [&str; 2] = ["init", "firmware"];

/// Drains a DFU's steps as trace lines, then its deadline.
unsafe fn verisense_dfu_drain(d: *mut ShimmerVerisenseDfu) -> Vec<String> {
    let mut lines = Vec::new();
    loop {
        let kind = shimmer_host_core_verisense_dfu_next_step(d);
        if kind == SHIMMER_VERISENSE_DFU_STEP_NONE {
            break;
        }
        let mut count = 0;
        let v = doubles(
            shimmer_host_core_verisense_dfu_step_values(d, &mut count),
            count,
        );
        let step_text = || text(shimmer_host_core_verisense_dfu_step_text(d));
        lines.push(match kind {
            SHIMMER_VERISENSE_DFU_STEP_WRITE => {
                let mut len = 0;
                let bytes = buffer(
                    shimmer_host_core_verisense_dfu_step_bytes(d, &mut len),
                    len,
                );
                format!(
                    "step\twrite\t{}\t{}\t{}",
                    v[0],
                    DFU_CHANNELS[v[1] as usize],
                    hex(&bytes)
                )
            }
            SHIMMER_VERISENSE_DFU_STEP_PROGRESS => {
                format!(
                    "step\tprogress\t{}\t{}\t{}",
                    DFU_OBJECTS[v[0] as usize], v[1], v[2]
                )
            }
            SHIMMER_VERISENSE_DFU_STEP_STATUS => format!("step\tstatus\t{}", step_text()),
            SHIMMER_VERISENSE_DFU_STEP_LOG => format!("step\tlog\t{}", step_text()),
            SHIMMER_VERISENSE_DFU_STEP_FINISHED => format!(
                "step\tfinished\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                v[0],
                v[1],
                v[2],
                v[3],
                v[4],
                v[5],
                step_text()
            ),
            other => panic!("unknown step {}", other),
        });
    }
    let deadline = shimmer_host_core_verisense_dfu_next_deadline(d);
    lines.push(if deadline < 0 {
        "deadline\tnone".to_string()
    } else {
        format!("deadline\t{}", deadline)
    });
    lines
}

/// What a run of attempts says of the attempt being made.
fn attempt_line(a: *mut ShimmerVerisenseDfuAttempts) -> String {
    format!(
        "attempt\t{}\t{}",
        shimmer_host_core_verisense_dfu_attempts_attempt(a),
        shimmer_host_core_verisense_dfu_attempts_total(a)
    )
}

/// Replays one Verisense DFU trace: an attempt or buttonless entry (each made afresh at its call)
/// and a run of attempts.
fn verisense_dfu_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], VERISENSE_DFU_TRACE_HEADER, "{}", name);
    let mut d: *mut ShimmerVerisenseDfu = std::ptr::null_mut();
    let mut a: *mut ShimmerVerisenseDfuAttempts = std::ptr::null_mut();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let n = |k: usize| call[k].parse::<u64>().unwrap();
        let got = unsafe {
            let input = |rc: i32| {
                assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
                verisense_dfu_drain(d)
            };
            match call[1] {
                "secure" => {
                    shimmer_host_core_verisense_dfu_free(d);
                    let transport = match call[2] {
                        "serial" => SHIMMER_VERISENSE_DFU_SERIAL,
                        _ => SHIMMER_VERISENSE_DFU_BLE,
                    };
                    let (init, image) = (unhex(call[8]), unhex(call[9]));
                    d = shimmer_host_core_verisense_dfu_new(
                        transport,
                        n(3) as u32,
                        n(4) as u32,
                        init.as_ptr(),
                        init.len() as u32,
                        image.as_ptr(),
                        image.len() as u32,
                        n(5) as u32,
                        n(6) as u32,
                        n(7) as u32,
                    );
                    assert!(!d.is_null(), "{} line {}", name, i + 1);
                    Vec::new()
                }
                "buttonless" => {
                    shimmer_host_core_verisense_dfu_free(d);
                    d = shimmer_host_core_verisense_dfu_new_buttonless();
                    Vec::new()
                }
                "start" => input(shimmer_host_core_verisense_dfu_start(d, n(2))),
                "received" => {
                    let data = unhex(call[3]);
                    input(shimmer_host_core_verisense_dfu_received(
                        d,
                        data.as_ptr(),
                        data.len() as u32,
                        n(2),
                    ))
                }
                "written" => input(shimmer_host_core_verisense_dfu_written(
                    d,
                    n(2) as u32,
                    n(3) as u32,
                    n(4),
                )),
                "linklost" => input(shimmer_host_core_verisense_dfu_link_lost(d, n(2))),
                "cancel" => input(shimmer_host_core_verisense_dfu_cancel(d, n(2))),
                "tick" => input(shimmer_host_core_verisense_dfu_tick(d, n(2))),
                "writesize" => vec![format!(
                    "writesize\t{}",
                    shimmer_host_core_verisense_dfu_write_size(d)
                )],
                "attempts" => {
                    shimmer_host_core_verisense_dfu_attempts_free(a);
                    let stage = match call[2] {
                        "enterdfumode" => SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE,
                        _ => SHIMMER_VERISENSE_DFU_STAGE_TRANSFER,
                    };
                    a = shimmer_host_core_verisense_dfu_attempts_new(stage, n(3) as u32);
                    vec![attempt_line(a)]
                }
                "attemptfailed" => {
                    let next = shimmer_host_core_verisense_dfu_attempts_failed(
                        a,
                        n(2) as u32,
                        n(3) as u32,
                        n(4) as u32,
                    );
                    let retry = if next == 0 {
                        assert!(shimmer_host_core_verisense_dfu_attempts_status(a).is_null());
                        "retry\tnone".to_string()
                    } else {
                        format!(
                            "retry\t{}\t{}\t{}",
                            next,
                            SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS,
                            text(shimmer_host_core_verisense_dfu_attempts_status(a))
                        )
                    };
                    vec![retry, attempt_line(a)]
                }
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            }
        };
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
        shimmer_host_core_verisense_dfu_free(d);
        shimmer_host_core_verisense_dfu_attempts_free(a);
    }
}

/// A DFU refuses what it cannot take: another transport or stage, a PING id past a byte, a null
/// pointer with a length, a null handle; and a buttonless entry has no write size or cancel.
#[test]
fn a_verisense_dfu_refuses_what_it_cannot_take() {
    let null = std::ptr::null_mut();
    unsafe {
        let some = [1u8];
        let new = |transport: i32, ping: u32, init: *const u8| {
            shimmer_host_core_verisense_dfu_new(
                transport,
                20,
                0,
                init,
                1,
                some.as_ptr(),
                1,
                ping,
                0,
                0,
            )
        };
        assert!(new(2, 7, some.as_ptr()).is_null(), "another transport");
        assert!(
            new(SHIMMER_VERISENSE_DFU_SERIAL, 256, some.as_ptr()).is_null(),
            "a PING id past a byte"
        );
        assert!(
            new(SHIMMER_VERISENSE_DFU_BLE, 7, std::ptr::null()).is_null(),
            "a null init packet"
        );
        assert!(shimmer_host_core_verisense_dfu_attempts_new(2, 3).is_null());
        assert_eq!(
            shimmer_host_core_verisense_dfu_start(null, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_dfu_next_step(null),
            SHIMMER_VERISENSE_DFU_STEP_NONE
        );
        assert_eq!(shimmer_host_core_verisense_dfu_next_deadline(null), -1);
        let d = shimmer_host_core_verisense_dfu_new_buttonless();
        assert_eq!(
            shimmer_host_core_verisense_dfu_received(d, std::ptr::null(), 3, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_host_core_verisense_dfu_write_size(d), 0);
        assert_eq!(shimmer_host_core_verisense_dfu_cancel(d, 0), SHIMMER_OK);
        assert_eq!(verisense_dfu_drain(d), ["deadline\tnone"]);
        assert!(shimmer_host_core_verisense_dfu_step_values(d, std::ptr::null_mut()).is_null());
        assert!(shimmer_host_core_verisense_dfu_step_text(d).is_null());
        shimmer_host_core_verisense_dfu_free(d);
        shimmer_host_core_verisense_dfu_free(null);
        let a = shimmer_host_core_verisense_dfu_attempts_new(
            SHIMMER_VERISENSE_DFU_STAGE_TRANSFER,
            SHIMMER_VERISENSE_DFU_ATTEMPTS as u32,
        );
        assert_eq!(attempt_line(a), "attempt\t1\t3");
        assert_eq!(
            shimmer_host_core_verisense_dfu_attempts_failed(a, 0, 0, 1),
            2
        );
        assert_eq!(
            shimmer_host_core_verisense_dfu_attempts_failed(a, 0, 1, 1),
            0,
            "cancelled"
        );
        assert!(shimmer_host_core_verisense_dfu_attempts_status(a).is_null());
        shimmer_host_core_verisense_dfu_attempts_free(a);
        assert_eq!(
            shimmer_host_core_verisense_dfu_attempts_total(std::ptr::null_mut()),
            0
        );
        assert_eq!(shimmer_host_core_verisense_usb_dfu_refused(0x76), 1);
        assert_eq!(shimmer_host_core_verisense_usb_dfu_refused(0x46), 0);
        assert_eq!(
            shimmer_host_core_verisense_usb_dfu_refused(256),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_usb_dfu_refused(-1),
            SHIMMER_ERROR_ARGUMENT
        );
    }
}

// --- A Verisense's calibration blob (ABI 20) ------------------------------------------------------

/// A calibration handle's blob, as the Verisense vectors write it.
unsafe fn calibration_lines(c: *mut ShimmerVerisenseCalibration) -> Vec<String> {
    let mut len = 0;
    let bytes = buffer(
        shimmer_host_core_verisense_calibration_bytes(c, &mut len),
        len,
    );
    let mut count = 0;
    let header = doubles(
        shimmer_host_core_verisense_calibration_values(c, &mut count),
        count,
    );
    let mut lines = vec![
        format!("bytes\t{}", hex(&bytes)),
        format!("header\t{}", bits(&header)),
    ];
    for i in 0..shimmer_host_core_verisense_calibration_block_count(c) {
        let values = doubles(
            shimmer_host_core_verisense_calibration_block_values(c, i, &mut count),
            count,
        );
        let data = buffer(
            shimmer_host_core_verisense_calibration_block_data(c, i, &mut len),
            len,
        );
        lines.push(format!("block\t{}\t{}\t{}", i, bits(&values), hex(&data)));
    }
    lines
}

/// A calibration handle refuses what it cannot take, and holds nothing until it reads a blob.
#[test]
fn a_verisense_calibration_refuses_what_it_cannot_take() {
    let null = std::ptr::null_mut();
    unsafe {
        let c = shimmer_host_core_verisense_calibration_new();
        let mut len = 9;
        assert!(shimmer_host_core_verisense_calibration_bytes(c, &mut len).is_null());
        assert_eq!(len, 0);
        assert_eq!(shimmer_host_core_verisense_calibration_block_count(c), 0);
        assert!(shimmer_host_core_verisense_calibration_values(c, &mut len).is_null());
        assert!(shimmer_host_core_verisense_calibration_imu(c, 37, 0, &mut len).is_null());
        assert_eq!(
            text(shimmer_host_core_verisense_calibration_refusal(c)),
            ""
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_parse(c, std::ptr::null(), 3),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_seed(c, 256, 0, 2, 0, 4),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_seed(c, 68, 9, 2, 0, 65536),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_seed(c, 68, 9, 2, 0, 4),
            SHIMMER_OK
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_block_count(c),
            14
        );
        assert!(shimmer_host_core_verisense_calibration_block_values(c, 14, &mut len).is_null());
        assert!(shimmer_host_core_verisense_calibration_block_data(c, 14, &mut len).is_null());
        assert!(shimmer_host_core_verisense_calibration_imu(c, 37, 256, &mut len).is_null());
        assert!(
            shimmer_host_core_verisense_calibration_imu(c, 37, 0, std::ptr::null_mut())
                .is_null()
        );
        let short = [0u8; 4];
        assert_eq!(
            shimmer_host_core_verisense_calibration_parse(c, short.as_ptr(), 4),
            SHIMMER_ERROR_REFUSED
        );
        assert_eq!(
            text(shimmer_host_core_verisense_calibration_refusal(c)),
            "a calibration blob is at least 12 bytes; this is 4"
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_block_count(c),
            0,
            "none held"
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_crc(std::ptr::null(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_crc(std::ptr::null(), 0),
            0xFFFF
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_sensor_count(256, 0),
            0
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_sensor(68, 9, 4),
            -1
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_sensor(68, 9, 0),
            SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL
        );
        assert_eq!(
            shimmer_host_core_verisense_calibration_firmware_has_blob(2, 0, 65536),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_stream_set_calibration(null, c),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_verisense_files_set_calibration(std::ptr::null_mut(), c),
            SHIMMER_ERROR_ARGUMENT
        );
        let f = shimmer_host_core_verisense_files_new();
        assert_eq!(
            shimmer_host_core_verisense_files_set_calibration(f, std::ptr::null_mut()),
            SHIMMER_OK,
            "the defaults"
        );
        shimmer_host_core_verisense_files_free(f);
        shimmer_host_core_verisense_calibration_free(c);
        shimmer_host_core_verisense_calibration_free(std::ptr::null_mut());
        assert!(shimmer_host_core_verisense_calibration_refusal(std::ptr::null_mut()).is_null());
    }
}

/// The Verisense report is read into the Shimmer report's handle, and refuses what it does too.
#[test]
fn a_verisense_factory_test_report_reads_into_the_shimmer_reports_handle() {
    unsafe {
        assert!(
            shimmer_host_core_verisense_factory_test_report_parse(std::ptr::null()).is_null()
        );
        let bad = CString::new(vec![b'T', 0xFF, b'E']).unwrap();
        assert!(shimmer_host_core_verisense_factory_test_report_parse(bad.as_ptr()).is_null());
        let hello = CString::new("hello").unwrap();
        let r = shimmer_host_core_verisense_factory_test_report_parse(hello.as_ptr());
        assert_eq!(shimmer_host_core_factory_test_report_record_count(r), 1);
        let lines = report_lines(r);
        assert!(lines.contains(&format!("text\tboard\t{}", hex(b"VERISENSE"))));
        assert!(lines.contains(&format!("text\tunread\t{}", hex(b"hello"))));
        shimmer_host_core_factory_test_report_free(r);
    }
}

/// Every code the header gives the ABI 20 calls is the library's.
#[test]
fn the_header_gives_the_verisense_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let defined = |name: &str| -> i32 {
        let line = header
            .lines()
            .find(|l| l.split_whitespace().nth(1) == Some(name) && l.starts_with("#define"))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    let codes = [
        (
            "SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE",
            SHIMMER_VERISENSE_REQUEST_WRITE_DFU_MODE,
        ),
        (
            "SHIMMER_EVENT_VERISENSE_READY",
            SHIMMER_EVENT_VERISENSE_READY,
        ),
        (
            "SHIMMER_EVENT_VERISENSE_RESULT",
            SHIMMER_EVENT_VERISENSE_RESULT,
        ),
        (
            "SHIMMER_EVENT_VERISENSE_STREAM",
            SHIMMER_EVENT_VERISENSE_STREAM,
        ),
        (
            "SHIMMER_EVENT_VERISENSE_SYNC_DATA",
            SHIMMER_EVENT_VERISENSE_SYNC_DATA,
        ),
        (
            "SHIMMER_EVENT_VERISENSE_SYNC_RESULT",
            SHIMMER_EVENT_VERISENSE_SYNC_RESULT,
        ),
        (
            "SHIMMER_VERISENSE_SESSION_START_STREAMING",
            SHIMMER_VERISENSE_SESSION_START_STREAMING,
        ),
        (
            "SHIMMER_VERISENSE_SESSION_STOP_STREAMING",
            SHIMMER_VERISENSE_SESSION_STOP_STREAMING,
        ),
        (
            "SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG",
            SHIMMER_VERISENSE_SESSION_WRITE_OPERATIONAL_CONFIG,
        ),
        (
            "SHIMMER_VERISENSE_CAUSE_TIMEOUT",
            SHIMMER_VERISENSE_CAUSE_TIMEOUT,
        ),
        (
            "SHIMMER_VERISENSE_CAUSE_LINK_LOST",
            SHIMMER_VERISENSE_CAUSE_LINK_LOST,
        ),
        (
            "SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY",
            SHIMMER_VERISENSE_CAUSE_UNEXPECTED_REPLY,
        ),
        (
            "SHIMMER_VERISENSE_CAUSE_REFUSED",
            SHIMMER_VERISENSE_CAUSE_REFUSED,
        ),
        (
            "SHIMMER_VERISENSE_RETRY_GIVE_UP",
            SHIMMER_VERISENSE_RETRY_GIVE_UP,
        ),
        (
            "SHIMMER_VERISENSE_RETRY_AGAIN",
            SHIMMER_VERISENSE_RETRY_AGAIN,
        ),
        (
            "SHIMMER_VERISENSE_RETRY_CANCELLED",
            SHIMMER_VERISENSE_RETRY_CANCELLED,
        ),
        (
            "SHIMMER_VERISENSE_CONNECT_RETRIES",
            SHIMMER_VERISENSE_CONNECT_RETRIES,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STEP_NONE",
            SHIMMER_VERISENSE_DFU_STEP_NONE,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STEP_WRITE",
            SHIMMER_VERISENSE_DFU_STEP_WRITE,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STEP_PROGRESS",
            SHIMMER_VERISENSE_DFU_STEP_PROGRESS,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STEP_STATUS",
            SHIMMER_VERISENSE_DFU_STEP_STATUS,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STEP_LOG",
            SHIMMER_VERISENSE_DFU_STEP_LOG,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STEP_FINISHED",
            SHIMMER_VERISENSE_DFU_STEP_FINISHED,
        ),
        (
            "SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL",
            SHIMMER_VERISENSE_DFU_CHANNEL_SERIAL,
        ),
        (
            "SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT",
            SHIMMER_VERISENSE_DFU_CHANNEL_CONTROL_POINT,
        ),
        (
            "SHIMMER_VERISENSE_DFU_CHANNEL_PACKET",
            SHIMMER_VERISENSE_DFU_CHANNEL_PACKET,
        ),
        (
            "SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS",
            SHIMMER_VERISENSE_DFU_CHANNEL_BUTTONLESS,
        ),
        (
            "SHIMMER_VERISENSE_DFU_OBJECT_INIT",
            SHIMMER_VERISENSE_DFU_OBJECT_INIT,
        ),
        (
            "SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE",
            SHIMMER_VERISENSE_DFU_OBJECT_FIRMWARE,
        ),
        ("SHIMMER_VERISENSE_DFU_SERIAL", SHIMMER_VERISENSE_DFU_SERIAL),
        ("SHIMMER_VERISENSE_DFU_BLE", SHIMMER_VERISENSE_DFU_BLE),
        (
            "SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS",
            SHIMMER_VERISENSE_DFU_BLE_PACKET_GAP_MS,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE",
            SHIMMER_VERISENSE_DFU_STAGE_ENTER_DFU_MODE,
        ),
        (
            "SHIMMER_VERISENSE_DFU_STAGE_TRANSFER",
            SHIMMER_VERISENSE_DFU_STAGE_TRANSFER,
        ),
        (
            "SHIMMER_VERISENSE_DFU_ATTEMPTS",
            SHIMMER_VERISENSE_DFU_ATTEMPTS,
        ),
        (
            "SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS",
            SHIMMER_VERISENSE_DFU_RETRY_DELAY_MS,
        ),
        (
            "SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL",
            SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_ACCEL,
        ),
        (
            "SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO",
            SHIMMER_VERISENSE_CALIBRATION_LSM6DSV_GYRO,
        ),
        (
            "SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL",
            SHIMMER_VERISENSE_CALIBRATION_LIS2DW12_ACCEL,
        ),
        (
            "SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL",
            SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_ACCEL,
        ),
        (
            "SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO",
            SHIMMER_VERISENSE_CALIBRATION_LSM6DS3_GYRO,
        ),
        (
            "SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG",
            SHIMMER_VERISENSE_CALIBRATION_LIS2MDL_MAG,
        ),
    ];
    for (name, code) in codes {
        assert_eq!(defined(name), code, "{}", name);
    }
}

// --- The event channel, audio recording and the files beside a data file (ABI 22) ----------------

/// What a file read through the ABI holds, in the trace's form: why it does not read, or each
/// record's fields.
unsafe fn file_records_lines(r: *mut ShimmerFileRecords) -> Vec<String> {
    let refusal = shimmer_host_core_file_records_refusal(r);
    if !refusal.is_null() {
        assert_eq!(shimmer_host_core_file_records_record_count(r), 0);
        return vec![format!("refused\t{}", text(refusal))];
    }
    let mut lines = Vec::new();
    for record in 0..shimmer_host_core_file_records_record_count(r) {
        lines.push(format!("record\t{}", record));
        for i in 0..shimmer_host_core_file_records_field_count(r, record) {
            let key = text(shimmer_host_core_file_records_field_key(r, record, i));
            let t = shimmer_host_core_file_records_field_text(r, record, i);
            let number = shimmer_host_core_file_records_field_number(r, record, i);
            lines.push(if t.is_null() {
                format!("number\t{}\t{}", key, bits(&[number]))
            } else {
                assert!(number.is_nan(), "{}: text and a number", key);
                format!("text\t{}\t{}", key, hex(CStr::from_ptr(t).to_bytes()))
            });
        }
    }
    lines
}

/// Replays one file records trace: each file read through a handle of its own.
fn file_records_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], FILE_RECORDS_TRACE_HEADER, "{}", name);
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let got = unsafe {
            let r = match call[1] {
                "eventfile" => {
                    let bytes = unhex(call[2]);
                    shimmer_host_core_logandstream_event_file_parse(
                        bytes.as_ptr(),
                        bytes.len() as u32,
                    )
                }
                "audiowav" => {
                    let bytes = unhex(call[3]);
                    shimmer_host_core_logandstream_audio_wav_header_parse(
                        bytes.as_ptr(),
                        bytes.len() as u32,
                        call[2].parse().unwrap(),
                    )
                }
                "audiofingerprint" => {
                    let bytes = unhex(call[2]);
                    shimmer_host_core_logandstream_audio_fingerprint_file_parse(
                        bytes.as_ptr(),
                        bytes.len() as u32,
                    )
                }
                other => panic!("{} line {}: unknown call {}", name, i + 1, other),
            };
            assert!(!r.is_null(), "{} line {}", name, i + 1);
            let got = file_records_lines(r);
            shimmer_host_core_file_records_free(r);
            got
        };
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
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
}

/// A protocol that has made every call of a protocol trace, what each produced drained.
fn after_trace(name: &str) -> *mut ShimmerLogAndStream {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join(name)).unwrap();
    let p = shimmer_host_core_logandstream_new();
    for line in trace.lines().filter(|l| l.starts_with("call\t")) {
        let call: Vec<&str> = line.split('\t').collect();
        assert_eq!(make_call(p, &call), SHIMMER_OK);
        drain(p);
    }
    p
}

/// The keys of a configuration's settings, in order.
fn setting_keys(c: *mut ShimmerLogAndStreamConfiguration) -> Vec<String> {
    (0..shimmer_host_core_logandstream_config_setting_count(c))
        .map(|i| text(shimmer_host_core_logandstream_config_setting_key(c, i)))
        .collect()
}

/// The codes a binding takes from the header are the library's: the five events and the
/// extension that is none.
#[test]
fn the_header_gives_the_event_channel_and_audio_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let defined = |name: &str| -> i32 {
        let line = header
            .lines()
            .find(|l| l.split_whitespace().nth(1) == Some(name) && l.starts_with("#define"))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        let value = line.split_whitespace().nth(2).unwrap();
        value
            .trim_matches(|c| c == '(' || c == ')')
            .parse()
            .unwrap()
    };
    let codes = [
        (
            "SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT",
            SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT,
        ),
        (
            "SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD",
            SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD,
        ),
        (
            "SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS",
            SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS,
        ),
        (
            "SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT",
            SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT,
        ),
        (
            "SHIMMER_EVENT_LOGANDSTREAM_AUDIO_STATUS",
            SHIMMER_EVENT_LOGANDSTREAM_AUDIO_STATUS,
        ),
        (
            "SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION",
            SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION,
        ),
        ("SHIMMER_HOST_CORE_ABI_VERSION", ABI_VERSION as i32),
    ];
    for (name, code) in codes {
        assert_eq!(defined(name), code, "{}", name);
    }
    assert_eq!(
        [
            SHIMMER_EVENT_LOGANDSTREAM_EVENT_STREAM_RESULT,
            SHIMMER_EVENT_LOGANDSTREAM_EVENT_RECORD,
            SHIMMER_EVENT_LOGANDSTREAM_EVENT_CHANNEL_STATUS,
            SHIMMER_EVENT_LOGANDSTREAM_AUDIO_SUPPORT,
            SHIMMER_EVENT_LOGANDSTREAM_AUDIO_STATUS
        ],
        [30, 31, 32, 33, 34]
    );
}

/// A connected device's configuration has byte 232's settings exactly where the device has said
/// it has the event channel, and byte 233's exactly where it has said it records audio; bytes
/// read some other way have them once the host says so.
#[test]
fn a_configuration_has_bytes_232_and_233s_settings_where_the_device_has_them() {
    let has = |keys: &[String], wanted: &[&str]| -> Vec<bool> {
        wanted.iter().map(|w| keys.iter().any(|k| k == w)).collect()
    };
    let wanted = [
        "button_mode",
        "log_triggers",
        "ttl_input",
        "audio_mode",
        "sound_level",
    ];
    let cases = [
        // The event channel found, audio never asked about. Each device's button mode is "As
        // before", so its log triggers are held, not offered (`setting_gate`).
        (
            "logandstream/event_channel_probe_answered.trace",
            [1, -1],
            [true, false, true, false, false],
        ),
        (
            "logandstream/event_channel_probe_refused.trace",
            [0, -1],
            [false; 5],
        ),
        (
            "logandstream/event_channel_not_asked_v1_00_051.trace",
            [0, -1],
            [false; 5],
        ),
        // Audio found, the event channel never asked about.
        (
            "logandstream/audio_probe_answered.trace",
            [-1, 1],
            [false, false, false, true, true],
        ),
        (
            "logandstream/audio_not_asked_v1_01_026.trace",
            [-1, 1],
            [false, false, false, true, true],
        ),
        (
            "logandstream/audio_probe_unanswered.trace",
            [-1, 0],
            [false; 5],
        ),
        (
            "logandstream/audio_not_asked_v1_01_024.trace",
            [-1, 0],
            [false; 5],
        ),
    ];
    for (trace, answers, settings) in cases {
        let p = after_trace(trace);
        assert_eq!(
            [
                shimmer_host_core_logandstream_event_channel(p),
                shimmer_host_core_logandstream_audio(p)
            ],
            answers,
            "{}",
            trace
        );
        let c = shimmer_host_core_logandstream_config_new_from_device(p);
        assert!(!c.is_null(), "{}", trace);
        let keys = setting_keys(c);
        assert_eq!(has(&keys, &wanted), settings, "{}", trace);

        // The same bytes read some other way: neither byte's settings until the host says so,
        // and then the rest as they were.
        let (mut len, device) = (0, |item| {
            shimmer_host_core_logandstream_device(p, item) as u32
        });
        let other = unsafe {
            let bytes = shimmer_host_core_logandstream_config_bytes(c, &mut len);
            shimmer_host_core_logandstream_config_new(
                device(SHIMMER_DEVICE_HARDWARE_VERSION),
                device(SHIMMER_DEVICE_FIRMWARE_MAJOR),
                device(SHIMMER_DEVICE_FIRMWARE_MINOR),
                device(SHIMMER_DEVICE_FIRMWARE_INTERNAL),
                device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID),
                device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION),
                device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL),
                bytes,
                len,
            )
        };
        assert!(!other.is_null(), "{}", trace);
        let plain = setting_keys(other);
        assert_eq!(has(&plain, &wanted), [false; 5], "{}", trace);
        assert_eq!(
            shimmer_host_core_logandstream_config_set_event_channel(other, 1),
            SHIMMER_OK
        );
        assert_eq!(
            has(&setting_keys(other), &wanted),
            [true, false, true, false, false]
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_audio(other, 7),
            SHIMMER_OK
        );
        let all = setting_keys(other);
        assert_eq!(has(&all, &wanted), [true, false, true, true, true]);
        assert_eq!(all.len(), plain.len() + 4, "and nothing else changed");
        assert_eq!(
            shimmer_host_core_logandstream_config_set_event_channel(other, 0),
            SHIMMER_OK
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_audio(other, 0),
            SHIMMER_OK
        );
        assert_eq!(setting_keys(other), plain);
        unsafe {
            shimmer_host_core_logandstream_config_free(other);
            shimmer_host_core_logandstream_config_free(c);
            shimmer_host_core_logandstream_free(p);
        }
    }

    // A Shimmer3 has no microphone: saying it records audio brings nothing in.
    let p = after_trace("logandstream/status_read_shimmer3.trace");
    assert_eq!(
        shimmer_host_core_logandstream_device(p, SHIMMER_DEVICE_HARDWARE_VERSION),
        3
    );
    let c = shimmer_host_core_logandstream_config_new_from_device(p);
    let before = setting_keys(c);
    assert_eq!(
        shimmer_host_core_logandstream_config_set_audio(c, 1),
        SHIMMER_OK
    );
    assert_eq!(setting_keys(c), before);
    unsafe {
        shimmer_host_core_logandstream_config_free(c);
        shimmer_host_core_logandstream_free(p);
    }

    let null = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_logandstream_config_set_event_channel(null, 1),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_config_set_audio(null, 1),
        SHIMMER_ERROR_ARGUMENT
    );
}

/// The firmware's checks are made through the ABI as the library makes them, for the connected
/// device; a null handle is an argument error, and before the handshake only the TCXO goes.
#[test]
fn a_host_makes_the_firmwares_checks_on_a_configuration() {
    let p = after_trace("logandstream/event_channel_probe_answered.trace");
    let c = shimmer_host_core_logandstream_config_new_from_device(p);
    let null_p: *mut ShimmerLogAndStream = std::ptr::null_mut();
    let null_c: *mut ShimmerLogAndStreamConfiguration = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_logandstream_config_apply_firmware_rules(null_p, c),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_config_apply_firmware_rules(p, null_c),
        SHIMMER_ERROR_ARGUMENT
    );
    let key = |k: &str| CString::new(k).unwrap();
    let get = |c: *mut ShimmerLogAndStreamConfiguration, k: &str| {
        let mut value = 0;
        let rc =
            unsafe { shimmer_host_core_logandstream_config_get(c, key(k).as_ptr(), &mut value) };
        assert_eq!(rc, SHIMMER_OK, "{}", k);
        value
    };
    unsafe {
        // The device's own configuration needs no correcting twice.
        shimmer_host_core_logandstream_config_apply_firmware_rules(p, c);
        assert_eq!(
            shimmer_host_core_logandstream_config_apply_firmware_rules(p, c),
            0
        );
        // Every press recorded and an undock start: a press cannot start logging, so the
        // firmware holds Start Logging On Button Press off, and the check does it first.
        for (k, v) in [("button_mode", 5), ("log_triggers", 1), ("button_start", 1)] {
            assert_eq!(
                shimmer_host_core_logandstream_config_set(c, key(k).as_ptr(), v),
                SHIMMER_OK,
                "{}",
                k
            );
        }
        assert_eq!(
            shimmer_host_core_logandstream_config_apply_firmware_rules(p, c),
            1
        );
        assert_eq!(get(c, "button_start"), 0);
        assert_eq!(get(c, "button_mode"), 5);
        assert_eq!(
            shimmer_host_core_logandstream_config_apply_firmware_rules(p, c),
            0
        );

        // A protocol that has read no device: only the TCXO rule, whatever the bytes hold.
        let mut len = 0;
        let bytes = shimmer_host_core_logandstream_config_bytes(c, &mut len);
        let mut bytes = std::slice::from_raw_parts(bytes, len as usize).to_vec();
        bytes[218] |= 0x10;
        bytes[232] = 0xFF;
        bytes[233] = 0xFF;
        let other =
            shimmer_host_core_logandstream_config_new(10, 1, 1, 25, 48, 8, 1, bytes.as_ptr(), len);
        let fresh = shimmer_host_core_logandstream_new();
        assert_eq!(
            shimmer_host_core_logandstream_config_apply_firmware_rules(fresh, other),
            1
        );
        let after = shimmer_host_core_logandstream_config_bytes(other, &mut len);
        let after = std::slice::from_raw_parts(after, len as usize);
        assert_eq!((after[218] & 0x10, after[232], after[233]), (0, 0xFF, 0xFF));
        shimmer_host_core_logandstream_free(fresh);
        shimmer_host_core_logandstream_config_free(other);
        shimmer_host_core_logandstream_config_free(c);
        shimmer_host_core_logandstream_free(p);
    }
}

/// Modes 2 and 3 keep raw audio, whatever else the byte holds; a value that is not a byte is an
/// argument error.
#[test]
fn the_modes_that_record_speech_are_told_through_the_abi() {
    for value in 0..=255u32 {
        assert_eq!(
            shimmer_host_core_logandstream_audio_mode_records_speech(value),
            i32::from((value & 3) >= 2),
            "0x{:02X}",
            value
        );
    }
    assert_eq!(
        shimmer_host_core_logandstream_audio_mode_records_speech(256),
        SHIMMER_ERROR_ARGUMENT
    );
}

/// The kinds of file written beside a data file, their extensions, and the paths either way, as
/// `sd_transfer` gives them.
#[test]
fn a_host_pairs_the_files_written_beside_a_data_file() {
    use shimmer_host_core::logandstream::sd_transfer::{
        companion_path, data_path_for_companion, COMPANION_KINDS,
    };
    assert_eq!(
        shimmer_host_core_logandstream_sd_companion_kind_count(),
        COMPANION_KINDS.len() as u32
    );
    let mut listed = Vec::new();
    for kind in 0..shimmer_host_core_logandstream_sd_companion_kind_count() {
        let extensions: Vec<String> = (0
            ..shimmer_host_core_logandstream_sd_companion_extension_count(kind))
            .map(|i| {
                text(shimmer_host_core_logandstream_sd_companion_extension(
                    kind, i,
                ))
            })
            .collect();
        listed.push((
            text(shimmer_host_core_logandstream_sd_companion_kind_name(kind)),
            extensions,
        ));
    }
    assert_eq!(
        listed,
        [
            ("events".to_string(), vec![]),
            (
                "audio".to_string(),
                vec![".WAV".to_string(), ".AFP".to_string()]
            )
        ]
    );
    assert!(shimmer_host_core_logandstream_sd_companion_kind_name(2).is_null());
    assert_eq!(
        shimmer_host_core_logandstream_sd_companion_extension_count(2),
        0
    );
    assert!(shimmer_host_core_logandstream_sd_companion_extension(0, 0).is_null());
    assert!(shimmer_host_core_logandstream_sd_companion_extension(1, 2).is_null());
    assert!(shimmer_host_core_logandstream_sd_companion_extension(2, 0).is_null());

    let p = shimmer_host_core_logandstream_new();
    let companion = |data: &str, kind: u32, extension: i32| -> Option<String> {
        let data = CString::new(data).unwrap();
        let path = unsafe {
            shimmer_host_core_logandstream_sd_companion_path(p, data.as_ptr(), kind, extension)
        };
        (!path.is_null()).then(|| text(path))
    };
    let back = |path: &str| -> Option<String> {
        let path = CString::new(path).unwrap();
        let data =
            unsafe { shimmer_host_core_logandstream_sd_data_path_for_companion(p, path.as_ptr()) };
        (!data.is_null()).then(|| text(data))
    };
    let none = SHIMMER_LOGANDSTREAM_SD_COMPANION_NO_EXTENSION;
    for data in [
        "data/T_1/S-000/001",
        "data/T_1/S-000",
        "data",
        "/DATA/T_1",
        "other/T_1",
        "",
    ] {
        for (k, kind) in COMPANION_KINDS.iter().enumerate() {
            assert_eq!(
                companion(data, k as u32, none),
                companion_path(data, kind, ""),
                "{} {}",
                data,
                kind.root
            );
            for (e, extension) in kind.extensions.iter().enumerate() {
                assert_eq!(
                    companion(data, k as u32, e as i32),
                    companion_path(data, kind, extension),
                    "{} {}",
                    data,
                    extension
                );
            }
        }
    }
    assert_eq!(
        companion("data/T_1/S-000/001", 0, none).as_deref(),
        Some("events/T_1/S-000/001")
    );
    assert_eq!(
        companion("data/T_1/S-000/001", 1, 0).as_deref(),
        Some("audio/T_1/S-000/001.WAV")
    );
    assert_eq!(
        companion("data/T_1/S-000/001", 1, 1).as_deref(),
        Some("audio/T_1/S-000/001.AFP")
    );
    assert_eq!(
        companion("data/T_1/S-000", 1, none).as_deref(),
        Some("audio/T_1/S-000")
    );
    // An extension the kind has not, a kind there is not, a path outside `data`.
    assert_eq!(companion("data/T_1/S-000/001", 0, 0), None);
    assert_eq!(companion("data/T_1/S-000/001", 1, 2), None);
    assert_eq!(companion("data/T_1/S-000/001", 1, -2), None);
    assert_eq!(companion("data/T_1/S-000/001", 2, none), None);
    assert_eq!(companion("events/T_1/S-000/001", 0, none), None);

    for path in [
        "events/T_1/S-000/001",
        "audio/T_1/S-000/001.WAV",
        "AUDIO/T_1/S-000/001.afp",
        "audio/T_1/S-000",
        "data/T_1/S-000/001",
        "audiox/T_1",
        "",
    ] {
        assert_eq!(
            back(path),
            data_path_for_companion(path, COMPANION_KINDS),
            "{}",
            path
        );
    }
    assert_eq!(
        back("audio/T_1/S-000/001.AFP").as_deref(),
        Some("data/T_1/S-000/001")
    );
    assert_eq!(back("data/T_1/S-000/001"), None);

    unsafe {
        let data = CString::new("data/T_1").unwrap();
        let null = std::ptr::null_mut();
        assert!(
            shimmer_host_core_logandstream_sd_companion_path(p, std::ptr::null(), 0, none)
                .is_null()
        );
        assert!(
            shimmer_host_core_logandstream_sd_companion_path(null, data.as_ptr(), 0, none)
                .is_null()
        );
        assert!(
            shimmer_host_core_logandstream_sd_data_path_for_companion(p, std::ptr::null())
                .is_null()
        );
        assert!(
            shimmer_host_core_logandstream_sd_data_path_for_companion(null, data.as_ptr())
                .is_null()
        );
        shimmer_host_core_logandstream_free(p);
    }
}

/// An SD header's bytes 225 and 226, from a file's reader and from a session's: -1 before the
/// header is read, and byte 226 only from a Shimmer3R.
#[test]
fn a_host_reads_an_sd_headers_button_log_mode_and_audio_mode() {
    let read = |path: &str| fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path));
    for (path, shimmer3r) in [
        ("tests/data/sd/shimmer3r_bmp390_gsr.bin", true),
        ("tests/data/sd/shimmer3_gsr_ppg.bin", false),
    ] {
        let bytes = read(path).unwrap();
        let audio = if shimmer3r { i32::from(bytes[226]) } else { -1 };
        let f = shimmer_host_core_logandstream_sd_data_file_new();
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_button_log_mode(f),
            -1
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_audio_mode(f),
            -1
        );
        let s = shimmer_host_core_logandstream_sd_session_new();
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_button_log_mode(s),
            -1
        );
        assert_eq!(shimmer_host_core_logandstream_sd_session_audio_mode(s), -1);
        let name = CString::new("000").unwrap();
        unsafe {
            shimmer_host_core_logandstream_sd_data_file_receive(
                f,
                bytes.as_ptr(),
                bytes.len() as u32,
            );
            shimmer_host_core_logandstream_sd_session_start_file(s, name.as_ptr());
            shimmer_host_core_logandstream_sd_session_receive(
                s,
                bytes.as_ptr(),
                bytes.len() as u32,
            );
        }
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_button_log_mode(f),
            i32::from(bytes[225]),
            "{}",
            path
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_data_file_audio_mode(f),
            audio,
            "{}",
            path
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_button_log_mode(s),
            i32::from(bytes[225]),
            "{}",
            path
        );
        assert_eq!(
            shimmer_host_core_logandstream_sd_session_audio_mode(s),
            audio,
            "{}",
            path
        );
        unsafe {
            shimmer_host_core_logandstream_sd_data_file_free(f);
            shimmer_host_core_logandstream_sd_session_free(s);
        }
    }
    let (file, session) = (std::ptr::null_mut(), std::ptr::null_mut());
    assert_eq!(
        shimmer_host_core_logandstream_sd_data_file_button_log_mode(file),
        -1
    );
    assert_eq!(
        shimmer_host_core_logandstream_sd_data_file_audio_mode(file),
        -1
    );
    assert_eq!(
        shimmer_host_core_logandstream_sd_session_button_log_mode(session),
        -1
    );
    assert_eq!(
        shimmer_host_core_logandstream_sd_session_audio_mode(session),
        -1
    );
}

/// What is out of range is null, NaN or 0; a null pointer with a length reads no file; a file
/// that does not read has no records and says why; and null handles are refused.
#[test]
fn the_files_beside_a_data_file_refuse_what_they_cannot_read() {
    unsafe {
        assert!(shimmer_host_core_logandstream_event_file_parse(std::ptr::null(), 4).is_null());
        assert!(
            shimmer_host_core_logandstream_audio_wav_header_parse(std::ptr::null(), 4, 0).is_null()
        );
        assert!(
            shimmer_host_core_logandstream_audio_fingerprint_file_parse(std::ptr::null(), 4)
                .is_null()
        );

        let r = shimmer_host_core_logandstream_event_file_parse(std::ptr::null(), 0);
        assert!(!r.is_null(), "no bytes are a file that does not read");
        assert_eq!(
            text(shimmer_host_core_file_records_refusal(r)),
            "too short to be an event file"
        );
        assert_eq!(shimmer_host_core_file_records_record_count(r), 0);
        assert_eq!(shimmer_host_core_file_records_field_count(r, 0), 0);
        assert!(shimmer_host_core_file_records_field_key(r, 0, 0).is_null());
        assert!(shimmer_host_core_file_records_field_number(r, 0, 0).is_nan());
        assert!(shimmer_host_core_file_records_field_text(r, 0, 0).is_null());
        shimmer_host_core_file_records_free(r);

        // A header and one record: record 0 and record 1, and nothing beyond either.
        let mut file = [0u8; 64 + 16];
        file[..8].copy_from_slice(b"SEVT\x01\x40\x10\x0A");
        file[64] = 3;
        file[65] = 0x80;
        file[76] = 0xFF;
        let r = shimmer_host_core_logandstream_event_file_parse(file.as_ptr(), file.len() as u32);
        assert!(shimmer_host_core_file_records_refusal(r).is_null());
        assert_eq!(shimmer_host_core_file_records_record_count(r), 2);
        let fields = shimmer_host_core_file_records_field_count(r, 1);
        assert_eq!(fields, 8);
        assert_eq!(
            text(shimmer_host_core_file_records_field_key(r, 1, 7)),
            "describe"
        );
        assert_eq!(
            text(shimmer_host_core_file_records_field_text(r, 1, 7)),
            "End of file"
        );
        assert!(shimmer_host_core_file_records_field_number(r, 1, 7).is_nan());
        assert_eq!(shimmer_host_core_file_records_field_number(r, 1, 0), 3.0);
        assert!(shimmer_host_core_file_records_field_text(r, 1, 0).is_null());
        assert!(shimmer_host_core_file_records_field_key(r, 1, fields).is_null());
        assert_eq!(shimmer_host_core_file_records_field_count(r, 2), 0);
        assert!(shimmer_host_core_file_records_field_key(r, 2, 0).is_null());
        shimmer_host_core_file_records_free(r);

        let null = std::ptr::null_mut();
        assert!(shimmer_host_core_file_records_refusal(null).is_null());
        assert_eq!(shimmer_host_core_file_records_record_count(null), 0);
        assert_eq!(shimmer_host_core_file_records_field_count(null, 0), 0);
        assert!(shimmer_host_core_file_records_field_key(null, 0, 0).is_null());
        assert!(shimmer_host_core_file_records_field_number(null, 0, 0).is_nan());
        assert!(shimmer_host_core_file_records_field_text(null, 0, 0).is_null());
        shimmer_host_core_file_records_free(null);
    }
}

/// The five calls refuse a null handle, and the two queries answer -1 for one; a call out of
/// place fails the protocol as the library does, with no error code.
#[test]
fn the_event_channel_and_audio_calls_refuse_a_null_handle() {
    let null = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_logandstream_probe_event_channel(null, 1, 2),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_set_event_stream(null, 1, 1, 2),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_read_event_channel_status(null, 1, 2),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_probe_audio(null, 1, 2),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_read_audio_status(null, 1, 2),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(shimmer_host_core_logandstream_event_channel(null), -1);
    assert_eq!(shimmer_host_core_logandstream_audio(null), -1);

    // Before the link is open: not known, and a probe is refused unsent (DEV-1694).
    let p = shimmer_host_core_logandstream_new();
    assert_eq!(shimmer_host_core_logandstream_event_channel(p), -1);
    assert_eq!(shimmer_host_core_logandstream_audio(p), -1);
    assert_eq!(
        shimmer_host_core_logandstream_probe_audio(p, 1, 2),
        SHIMMER_OK
    );
    let lines = drain(p);
    assert!(
        lines.contains(
            &"event\tdiscarded\tprobe_audio() not sent; called in state Disconnected".to_string()
        ),
        "{:?}",
        lines
    );
    assert_eq!(
        shimmer_host_core_logandstream_state(p),
        0,
        "still DISCONNECTED"
    );
    unsafe { shimmer_host_core_logandstream_free(p) };
}

/// Every code the header gives the ABI 23 calls is the library's, and so are the folders' names.
#[test]
fn the_header_gives_the_abi_23_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let defined = |name: &str| -> String {
        let line = header
            .lines()
            .find(|l| l.split_whitespace().nth(1) == Some(name) && l.starts_with("#define"))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        line.split_whitespace().nth(2).unwrap().to_string()
    };
    let number = |name: &str| -> i64 {
        let value = defined(name);
        let value = value.trim_matches(|c| c == '(' || c == ')');
        match value.strip_prefix("0x") {
            Some(hex) => i64::from_str_radix(hex, 16).unwrap(),
            None => value.trim_end_matches('u').parse().unwrap(),
        }
    };
    let codes: [(&str, i64); 40] = [
        ("SHIMMER_EVENT_VERISENSE_CALIBRATION", SHIMMER_EVENT_VERISENSE_CALIBRATION.into()),
        (
            "SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED",
            SHIMMER_EVENT_VERISENSE_PPG_LED_TEST_FAILED.into(),
        ),
        ("SHIMMER_EVENT_VERISENSE_DEBUG_REPLY", SHIMMER_EVENT_VERISENSE_DEBUG_REPLY.into()),
        (
            "SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS",
            SHIMMER_EVENT_VERISENSE_PAYLOAD_CRC_ERRORS.into(),
        ),
        (
            "SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT",
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT_TEXT.into(),
        ),
        (
            "SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT",
            SHIMMER_EVENT_VERISENSE_FACTORY_TEST_REPORT.into(),
        ),
        (
            "SHIMMER_EVENT_VERISENSE_OPERATION_RESULT",
            SHIMMER_EVENT_VERISENSE_OPERATION_RESULT.into(),
        ),
        (
            "SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION",
            SHIMMER_VERISENSE_OPERATION_READ_CALIBRATION.into(),
        ),
        (
            "SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION",
            SHIMMER_VERISENSE_OPERATION_WRITE_CALIBRATION.into(),
        ),
        (
            "SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST",
            SHIMMER_VERISENSE_OPERATION_START_PPG_LED_TEST.into(),
        ),
        (
            "SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST",
            SHIMMER_VERISENSE_OPERATION_STOP_PPG_LED_TEST.into(),
        ),
        (
            "SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND",
            SHIMMER_VERISENSE_OPERATION_DEBUG_COMMAND.into(),
        ),
        (
            "SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT",
            SHIMMER_VERISENSE_OPERATION_FACTORY_TEST_REPORT.into(),
        ),
        (
            "SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS",
            SHIMMER_VERISENSE_PPG_LED_TEST_PPG_COMMS.into(),
        ),
        (
            "SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED",
            SHIMMER_VERISENSE_PPG_LED_TEST_NOT_SUPPORTED.into(),
        ),
        (
            "SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE",
            SHIMMER_VERISENSE_PPG_LED_TEST_NO_RESPONSE.into(),
        ),
        (
            "SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN",
            SHIMMER_VERISENSE_PPG_LED_TEST_UNKNOWN.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE",
            SHIMMER_VERISENSE_DEBUG_ERASE_FLASH_LOOKUP_TABLE.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH",
            SHIMMER_VERISENSE_DEBUG_ERASE_LONG_TERM_FLASH.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1",
            SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_1.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2",
            SHIMMER_VERISENSE_DEBUG_ERASE_SHORT_TERM_FLASH_2.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE",
            SHIMMER_VERISENSE_DEBUG_LOAD_TEST_LOOKUP_TABLE.into(),
        ),
        ("SHIMMER_VERISENSE_DEBUG_LED_TEST", SHIMMER_VERISENSE_DEBUG_LED_TEST.into()),
        (
            "SHIMMER_VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS",
            SHIMMER_VERISENSE_DEBUG_CHECK_PAYLOAD_CRC_ERRORS.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_POWER_PROFILER",
            SHIMMER_VERISENSE_DEBUG_POWER_PROFILER.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET",
            SHIMMER_VERISENSE_DEBUG_SYSTEM_RESET.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST",
            SHIMMER_VERISENSE_DEBUG_IC_POWER_CONSUMPTION_TEST.into(),
        ),
        (
            "SHIMMER_VERISENSE_DEBUG_DELETE_ALL_BONDS",
            SHIMMER_VERISENSE_DEBUG_DELETE_ALL_BONDS.into(),
        ),
        (
            "SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST",
            SHIMMER_VERISENSE_PAYLOAD_CRC_CHECK_MOST.into(),
        ),
        (
            "SHIMMER_VERISENSE_REPORT_QUIET_MS",
            SHIMMER_VERISENSE_REPORT_QUIET_MS as i64,
        ),
        (
            "SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS",
            SHIMMER_VERISENSE_REPORT_QUIET_MIN_MS as i64,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_AS_BEFORE",
            SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_AS_BEFORE.into(),
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_NONE",
            SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_NONE.into(),
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_SINGLE_PRESS",
            SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_SINGLE_PRESS.into(),
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DOUBLE_PRESS",
            SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DOUBLE_PRESS.into(),
        ),
        ("SHIMMER_LOGANDSTREAM_BUTTON_MODE_LEGACY", 0),
        ("SHIMMER_LOGANDSTREAM_BUTTON_MODE_DOUBLE_RECORDED", 4),
        ("SHIMMER_LOGANDSTREAM_BUTTON_MODE_RECORDED", 5),
        ("SHIMMER_FACTORY_TEST_LINK_LOST", 4),
        ("SHIMMER_HOST_CORE_ABI_VERSION", ABI_VERSION.into()),
    ];
    for (name, code) in codes {
        assert_eq!(number(name), code, "{}", name);
    }
    for (name, folder) in [
        (
            "SHIMMER_VERISENSE_BINARY_FILES_FOLDER",
            SHIMMER_VERISENSE_BINARY_FILES_FOLDER,
        ),
        (
            "SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER",
            SHIMMER_VERISENSE_CALIBRATION_PARAMETERS_FOLDER,
        ),
        (
            "SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER",
            SHIMMER_VERISENSE_SENSOR_CALIBRATION_FOLDER,
        ),
    ] {
        assert_eq!(defined(name), format!("\"{}\"", folder), "{}", name);
    }
}

// --- The calibration dump and the rewritten bytes (ABI 34) ------------------------------------

#[test]
fn the_calibration_dump_and_rewritten_range_calls_refuse_bad_arguments() {
    let p = shimmer_host_core_logandstream_new();
    let mut len = 7u32;
    unsafe {
        assert!(shimmer_host_core_logandstream_calibration_dump(p, &mut len).is_null());
        assert_eq!(len, 0, "none before the handshake");
        assert!(shimmer_host_core_logandstream_calibration_dump(p, std::ptr::null_mut()).is_null());
        assert!(
            shimmer_host_core_logandstream_calibration_dump(std::ptr::null_mut(), &mut len)
                .is_null()
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_rewritten_range_count(p),
            0
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_rewritten_range_count(std::ptr::null_mut()),
            0
        );
        for f in [
            shimmer_host_core_logandstream_config_rewritten_range_start,
            shimmer_host_core_logandstream_config_rewritten_range_length,
            shimmer_host_core_logandstream_config_rewritten_range_mask,
        ] {
            assert_eq!(f(p, 0), -1, "out of range before the handshake");
            assert_eq!(f(std::ptr::null_mut(), 0), -1);
        }
        // A dump with no bytes behind its pointer; before READY the call is refused, as any call
        // in the wrong state is, and sends nothing (DEV-1694).
        assert_eq!(
            shimmer_host_core_logandstream_write_calibration_dump(p, std::ptr::null(), 4, 1, 2),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_write_calibration_dump(
                p,
                std::ptr::null(),
                0,
                1000,
                2000
            ),
            SHIMMER_OK
        );
    }
    let lines = drain(p);
    assert!(
        lines.contains(
            &"event	discarded	write_calibration_dump() not sent; called in state Disconnected"
                .to_string()
        ),
        "{:?}",
        lines
    );
    unsafe { shimmer_host_core_logandstream_free(p) };
}

// --- The host views (ABI 34) -------------------------------------------

#[test]
fn the_host_view_calls_refuse_bad_arguments() {
    // A configuration of the recorded unit (a GSR+ Shimmer3R) and the calls that take its handle.
    let held = unhex(&repo_first_config_hex());
    let c = unsafe {
        shimmer_host_core_logandstream_config_new(
            10,
            1,
            1,
            16,
            48,
            8,
            1,
            held.as_ptr(),
            held.len() as u32,
        )
    };
    assert!(!c.is_null());
    let key = |k: &str| CString::new(k).unwrap();
    unsafe {
        let why = shimmer_host_core_logandstream_config_sensor_unavailable(c, key("ecg").as_ptr());
        assert!(text(why).contains("GSR+ (SR48)"));
        assert!(
            shimmer_host_core_logandstream_config_sensor_unavailable(c, key("gsr").as_ptr())
                .is_null()
        );
        assert!(
            shimmer_host_core_logandstream_config_sensor_unavailable(c, std::ptr::null()).is_null()
        );
        assert!(shimmer_host_core_logandstream_config_sensor_unavailable(
            std::ptr::null_mut(),
            key("ecg").as_ptr()
        )
        .is_null());

        assert_eq!(shimmer_host_core_logandstream_config_exg_mode_count(c), 0);
        assert_eq!(shimmer_host_core_logandstream_config_exg_mode(c), -1);
        assert!(shimmer_host_core_logandstream_config_exg_mode_label(c, 0).is_null());
        assert!(shimmer_host_core_logandstream_config_exg_mode_sensor(c, 0).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_config_set_exg_mode(c, 0),
            SHIMMER_ERROR_REFUSED
        );
        assert!(text(shimmer_host_core_logandstream_config_message(c)).contains("no ExG mode 0"));
        assert_eq!(
            shimmer_host_core_logandstream_config_set_exg_mode(c, -1),
            SHIMMER_OK,
            "off is always allowed"
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_exg_mode(c, -2),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_exg_mode(std::ptr::null_mut(), 0),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_exg_mode_count(std::ptr::null_mut()),
            0
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_exg_mode(std::ptr::null_mut()),
            -1
        );

        let (mut sensor, mut hz, mut covers) = (std::ptr::null(), 0.0, 0);
        let rows = shimmer_host_core_logandstream_config_rate_row_count(c);
        assert!(rows >= 1);
        assert_eq!(
            shimmer_host_core_logandstream_config_rate_row(c, 0, &mut sensor, &mut hz, &mut covers),
            SHIMMER_OK
        );
        assert_eq!((text(sensor), hz, covers), ("gyro".to_string(), 60.0, 1));
        for bad in [
            shimmer_host_core_logandstream_config_rate_row(
                c,
                rows,
                &mut sensor,
                &mut hz,
                &mut covers,
            ),
            shimmer_host_core_logandstream_config_rate_row(
                c,
                0,
                std::ptr::null_mut(),
                &mut hz,
                &mut covers,
            ),
            shimmer_host_core_logandstream_config_rate_row(
                c,
                0,
                &mut sensor,
                std::ptr::null_mut(),
                &mut covers,
            ),
            shimmer_host_core_logandstream_config_rate_row(
                c,
                0,
                &mut sensor,
                &mut hz,
                std::ptr::null_mut(),
            ),
            shimmer_host_core_logandstream_config_rate_row(
                std::ptr::null_mut(),
                0,
                &mut sensor,
                &mut hz,
                &mut covers,
            ),
        ] {
            assert_eq!(bad, SHIMMER_ERROR_ARGUMENT);
        }
        assert_eq!(
            shimmer_host_core_logandstream_config_rate_row_count(std::ptr::null_mut()),
            0
        );

        assert!(text(shimmer_host_core_logandstream_config_setting_gate(
            c,
            key("tcxo").as_ptr()
        ))
        .contains("firmware clears"));
        assert!(
            shimmer_host_core_logandstream_config_setting_gate(c, key("gyro_range").as_ptr())
                .is_null()
        );
        assert!(shimmer_host_core_logandstream_config_setting_gate(c, std::ptr::null()).is_null());
        assert!(shimmer_host_core_logandstream_config_setting_gate(
            std::ptr::null_mut(),
            key("tcxo").as_ptr()
        )
        .is_null());
        shimmer_host_core_logandstream_config_free(c);

        // An ExG board (SR47): exercise config_exg_mode_sensor and config_set_exg_mode.
        let exg = shimmer_host_core_logandstream_config_new(
            10,
            1,
            1,
            16,
            47,
            8,
            1,
            held.as_ptr(),
            held.len() as u32,
        );
        assert!(!exg.is_null());
        let modes = shimmer_host_core_logandstream_config_exg_mode_count(exg);
        assert!(modes > 0);
        for i in 0..modes {
            let s = shimmer_host_core_logandstream_config_exg_mode_sensor(exg, i);
            assert!(!s.is_null());
            assert_eq!(
                shimmer_host_core_logandstream_config_set_exg_mode(exg, i as i32),
                SHIMMER_OK
            );
            assert_eq!(
                shimmer_host_core_logandstream_config_exg_mode(exg),
                i as i32
            );
        }
        assert!(shimmer_host_core_logandstream_config_exg_mode_sensor(exg, modes).is_null());
        shimmer_host_core_logandstream_config_free(exg);
    }
}

/// The recorded Shimmer3R's configuration bytes, as its handshake trace reads them.
fn repo_first_config_hex() -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/config_host_views_gsr.trace")).unwrap();
    let line = trace
        .lines()
        .find(|l| l.starts_with("exgmodes	"))
        .expect("the exgmodes answer");
    line.rsplit('\t').next().unwrap().to_string()
}

#[test]
fn the_read_again_calls_refuse_a_null_handle_and_outside_ready() {
    {
        assert_eq!(
            shimmer_host_core_logandstream_read_configuration(std::ptr::null_mut(), 1, 2),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_read_calibration_dump(std::ptr::null_mut(), 1, 2),
            SHIMMER_ERROR_ARGUMENT
        );
    }
    for call in ["read_configuration", "read_calibration_dump"] {
        let p = shimmer_host_core_logandstream_new();
        if call == "read_configuration" {
            shimmer_host_core_logandstream_read_configuration(p, 1000, 2000);
        } else {
            shimmer_host_core_logandstream_read_calibration_dump(p, 1000, 2000);
        }
        let lines = drain(p);
        assert!(
            lines.contains(&format!(
                "event	discarded	{}() not sent; called in state Disconnected",
                call
            )),
            "{:?}",
            lines
        );
        unsafe { shimmer_host_core_logandstream_free(p) };
    }
}

/// The bytes the protocol last read (C ABI 26): each query refuses a null handle or `len` and gives
/// none before anything is read, and status_pushed -1; write_calibration_dump refuses a null handle
/// and a null pointer with a length, sends nothing, and is refused outside READY as the library's
/// call is (DEV-1694).
#[test]
fn the_abi_26_queries_give_none_before_a_read_and_the_dump_write_refuses_null() {
    type Query = unsafe extern "C" fn(*mut ShimmerLogAndStream, *mut u32) -> *const u8;
    let queries: [(&str, Query); 4] = [
        (
            "calibration_dump",
            shimmer_host_core_logandstream_calibration_dump,
        ),
        (
            "inquiry_response",
            shimmer_host_core_logandstream_inquiry_response,
        ),
        (
            "inquiry_channel_ids",
            shimmer_host_core_logandstream_inquiry_channel_ids,
        ),
        ("status_bytes", shimmer_host_core_logandstream_status_bytes),
    ];
    let null = std::ptr::null_mut();
    let p = shimmer_host_core_logandstream_new();
    for (name, query) in queries {
        let mut len = 7;
        assert!(unsafe { query(null, &mut len) }.is_null(), "{}", name);
        assert_eq!(len, 0, "{}", name);
        assert!(
            unsafe { query(p, std::ptr::null_mut()) }.is_null(),
            "{}",
            name
        );
        let mut len = 7;
        assert!(unsafe { query(p, &mut len) }.is_null(), "{}", name);
        assert_eq!(len, 0, "{}", name);
    }
    assert_eq!(shimmer_host_core_logandstream_status_pushed(null), -1);
    assert_eq!(shimmer_host_core_logandstream_status_pushed(p), -1);

    let dump = [0x02, 0x00, 0xAA, 0xBB];
    unsafe {
        assert_eq!(
            shimmer_host_core_logandstream_write_calibration_dump(
                null,
                dump.as_ptr(),
                4,
                1000,
                2000
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_write_calibration_dump(
                p,
                std::ptr::null(),
                4,
                1000,
                2000
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        let mut len = 0;
        assert!(shimmer_host_core_logandstream_next_write(p, &mut len).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_state(p),
            0,
            "still DISCONNECTED"
        );
        assert_eq!(
            shimmer_host_core_logandstream_write_calibration_dump(p, dump.as_ptr(), 4, 1000, 2000),
            SHIMMER_OK
        );
        assert!(shimmer_host_core_logandstream_next_write(p, &mut len).is_null());
        assert_eq!(
            shimmer_host_core_logandstream_state(p),
            0,
            "still DISCONNECTED: refused, called in state Disconnected"
        );
        shimmer_host_core_logandstream_free(p);
    }
}

/// status_bytes and status_pushed give the latest status the core has received, as of the last
/// call that gave it input, not the STATUS event being handled: a GET_STATUS reply and a status
/// the firmware pushed, in one notification, are two STATUS events from one receive, and while the
/// first is handled both queries already give the second's.
#[test]
fn the_status_bytes_are_the_latest_received_not_the_status_event_being_handled() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/config_bytes_unchanged.trace")).unwrap();
    let p = shimmer_host_core_logandstream_new();
    let mut at = (0, 0);
    for line in trace.lines().filter(|l| l.starts_with("call\t")) {
        let call: Vec<&str> = line.split('\t').collect();
        if call[1] == "writeconfig" {
            break;
        }
        assert_eq!(make_call(p, &call), SHIMMER_OK);
        drain(p);
        at = (
            call[2].parse::<u64>().unwrap(),
            call[3].parse::<u64>().unwrap(),
        );
    }
    assert_eq!(
        STATES[shimmer_host_core_logandstream_state(p) as usize],
        "READY"
    );
    let (t, wall) = (at.0 + 100, at.1 + 100);
    assert_eq!(
        shimmer_host_core_logandstream_read_status(p, t, wall),
        SHIMMER_OK
    );
    assert_eq!(drain(p)[0], "write\t72", "GET_STATUS");

    // The read's reply (docked), then a push (undocked), each framed with its checksum.
    let framed = |first: u8| {
        let mut f = vec![0xFF, 0x8A, 0x71, first, 0x00];
        f.push(shimmer_host_core::common::crc::crc(&f)[0]);
        f
    };
    let both = [framed(0x25), framed(0x24)].concat();
    let status = |p| unsafe {
        let mut len = 0;
        let bytes = shimmer_host_core_logandstream_status_bytes(p, &mut len);
        let bytes = std::slice::from_raw_parts(bytes, len as usize).to_vec();
        (bytes, shimmer_host_core_logandstream_status_pushed(p))
    };
    unsafe {
        let len = both.len() as u32;
        assert_eq!(
            shimmer_host_core_logandstream_receive(p, both.as_ptr(), len, t + 40, wall + 40),
            SHIMMER_OK
        );
    }
    assert_eq!(
        shimmer_host_core_logandstream_next_event(p),
        SHIMMER_EVENT_LOGANDSTREAM_STATUS
    );
    assert_eq!(
        status(p),
        (vec![0x24, 0x00], 1),
        "the push's, handling the reply's event"
    );
    assert_eq!(
        shimmer_host_core_logandstream_next_event(p),
        SHIMMER_EVENT_LOGANDSTREAM_STATUS
    );
    assert_eq!(status(p), (vec![0x24, 0x00], 1));
    assert_eq!(
        shimmer_host_core_logandstream_next_event(p),
        SHIMMER_EVENT_NONE
    );
    unsafe { shimmer_host_core_logandstream_free(p) };
}

// --- The NeuroLynQ Span (ABI 41) ---------------------------------------------------------------

unsafe fn span_values(s: *mut ShimmerNeuroLynqSpan) -> Vec<f64> {
    let mut count = 0;
    let values = shimmer_host_core_neurolynq_span_event_values(s, &mut count);
    if values.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(values, count as usize).to_vec()
}

unsafe fn span_bytes(s: *mut ShimmerNeuroLynqSpan) -> String {
    let mut len = 0;
    let data = shimmer_host_core_neurolynq_span_event_bytes(s, &mut len);
    if data.is_null() {
        return String::new();
    }
    hex(std::slice::from_raw_parts(data, len as usize))
}

/// Everything one Span call produced, in the trace's form: writes, events, the next deadline.
fn span_drain(s: *mut ShimmerNeuroLynqSpan) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            let mut len = 0;
            let w = shimmer_host_core_neurolynq_span_next_write(s, &mut len);
            if w.is_null() {
                break;
            }
            lines.push(format!(
                "write\t{}",
                hex(std::slice::from_raw_parts(w, len as usize))
            ));
        }
        loop {
            let kind = shimmer_host_core_neurolynq_span_next_event(s);
            let event_text = || text(shimmer_host_core_neurolynq_span_event_text(s));
            lines.push(match kind {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_STATE_CHANGED => {
                    let state = shimmer_host_core_neurolynq_span_event_state(s);
                    format!("event\tstate\t{}", STATES[state as usize])
                }
                SHIMMER_EVENT_INITIALISED => format!("event\tinitialised\t{}", event_text()),
                SHIMMER_EVENT_ERROR => format!("event\terror\t{}", event_text()),
                SHIMMER_EVENT_DISCARDED => format!("event\tdiscarded\t{}", event_text()),
                SHIMMER_EVENT_LINK_LOST => format!("event\tlinklost\t{}", event_text()),
                SHIMMER_EVENT_NEUROLYNQ_SPAN_SETTINGS => {
                    format!("event\tspansettings\t{}", bits(&span_values(s)))
                }
                SHIMMER_EVENT_NEUROLYNQ_SPECTRUM => format!("event\tspectrum\t{}", bits(&span_values(s))),
                SHIMMER_EVENT_NEUROLYNQ_NODE_DATA => {
                    format!(
                        "event\tnodedata\t{}\t{}",
                        bits(&span_values(s)),
                        span_bytes(s)
                    )
                }
                SHIMMER_EVENT_NEUROLYNQ_NODE_STATUS => {
                    format!(
                        "event\tnodestatus\t{}\t{}",
                        bits(&span_values(s)),
                        span_bytes(s)
                    )
                }
                SHIMMER_EVENT_NEUROLYNQ_RADIO_FRAME => {
                    format!(
                        "event\tradioframe\t{}\t{}",
                        bits(&span_values(s)),
                        span_bytes(s)
                    )
                }
                SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET => "event\tpoweronreset".to_string(),
                SHIMMER_EVENT_NEUROLYNQ_SPAN_RESULT => format!(
                    "event\tspanresult\t{}\t{}",
                    bits(&span_values(s)),
                    event_text()
                ),
                other => panic!("a Span has no event kind {}", other),
            });
        }
        lines.push(match shimmer_host_core_neurolynq_span_next_deadline(s) {
            -1 => "deadline\tnone".to_string(),
            t => format!("deadline\t{}", t),
        });
    }
    lines
}

/// Makes one Span call through the ABI; a query makes none.
unsafe fn span_call(s: *mut ShimmerNeuroLynqSpan, call: &[&str]) -> i32 {
    let (mono, wall): (u64, u64) = (call[2].parse().unwrap(), call[3].parse().unwrap());
    let n = |i: usize| -> u32 { call[i].parse().unwrap() };
    match call[1] {
        "connect" => shimmer_host_core_neurolynq_span_connect(s, mono, wall),
        "receive" => {
            let data = unhex(call[4]);
            shimmer_host_core_neurolynq_span_receive(s, data.as_ptr(), data.len() as u32, mono, wall)
        }
        "tick" => shimmer_host_core_neurolynq_span_tick(s, mono, wall),
        "linklost" => {
            let reason = CString::new(call[4]).unwrap();
            shimmer_host_core_neurolynq_span_link_lost(s, reason.as_ptr(), mono, wall)
        }
        "readsettings" => shimmer_host_core_neurolynq_span_read_settings(s, mono, wall),
        "writesettings" => {
            shimmer_host_core_neurolynq_span_write_settings(s, n(4), n(5), n(6), n(7), mono, wall)
        }
        "spectrumscan" => shimmer_host_core_neurolynq_span_spectrum_scan(s, mono, wall),
        "send" => {
            let payload = unhex(call[5]);
            let len = payload.len() as u32;
            shimmer_host_core_neurolynq_span_send(s, n(4), payload.as_ptr(), len, mono, wall)
        }
        "requestdata" => shimmer_host_core_neurolynq_span_request_data(s, n(4), mono, wall),
        "requeststatus" => shimmer_host_core_neurolynq_span_request_status(s, n(4), mono, wall),
        "startrecording" => shimmer_host_core_neurolynq_span_start_recording(s, n(4), n(5), mono, wall),
        "stoprecording" => shimmer_host_core_neurolynq_span_stop_recording(s, n(4), mono, wall),
        "stopall" => shimmer_host_core_neurolynq_span_stop_all(s, n(4), mono, wall),
        "testcommand" => shimmer_host_core_neurolynq_span_test_command(s, n(4), n(5), n(6), mono, wall),
        "sync" => shimmer_host_core_neurolynq_span_sync(s, n(4), mono, wall),
        "sweep" => shimmer_host_core_neurolynq_span_set_sweep(s, n(4), n(5)),
        "span" => SHIMMER_OK,
        other => panic!("unknown Span call {}", other),
    }
}

/// Replays one Span trace through a Span handle.
fn span_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], SPAN_TRACE_HEADER, "{}", name);
    let s = shimmer_host_core_neurolynq_span_new();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let got = unsafe {
            let rc = span_call(s, &call);
            assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
            let mut got = Vec::new();
            if call[1] == "span" {
                let version: Vec<String> = (1..=5)
                    .map(|item| shimmer_host_core_neurolynq_span_version(s, item).to_string())
                    .collect();
                let version = if version[0] == "-1" {
                    "none".to_string()
                } else {
                    version.join("\t")
                };
                let settings: Vec<String> = (0..4)
                    .map(|item| shimmer_host_core_neurolynq_span_settings(s, item).to_string())
                    .collect();
                let settings = if settings[0] == "-1" {
                    "none".to_string()
                } else {
                    settings.join("\t")
                };
                got.push(format!("span\t{}\t{}", version, settings));
            }
            got.extend(span_drain(s));
            got
        };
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
    unsafe { shimmer_host_core_neurolynq_span_free(s) };
}

#[test]
fn the_span_refuses_values_that_do_not_fit() {
    let null: *mut ShimmerNeuroLynqSpan = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_neurolynq_span_connect(null, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(shimmer_host_core_neurolynq_span_state(null), SHIMMER_ERROR_ARGUMENT);
    assert_eq!(shimmer_host_core_neurolynq_span_next_deadline(null), -1);
    assert_eq!(shimmer_host_core_neurolynq_span_version(null, 1), -1);
    assert_eq!(shimmer_host_core_neurolynq_span_next_event(null), SHIMMER_EVENT_NONE);
    let s = shimmer_host_core_neurolynq_span_new();
    assert_eq!(shimmer_host_core_neurolynq_span_state(s), 0);
    assert_eq!(
        shimmer_host_core_neurolynq_span_write_settings(s, 256, 0, 0, 0, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_span_write_settings(s, 20, 0x10000, 0, 0, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_span_request_data(s, 0x10000, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_span_start_recording(s, 1, 0x10000, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_span_test_command(s, 1, 256, 0, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_span_set_sweep(s, 0x10000, 1),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        unsafe { shimmer_host_core_neurolynq_span_send(s, 1, std::ptr::null(), 2, 0, 0) },
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        unsafe { shimmer_host_core_neurolynq_span_receive(s, std::ptr::null(), 1, 0, 0) },
        SHIMMER_ERROR_ARGUMENT
    );
    // None of them produced anything.
    assert_eq!(span_drain(s), ["deadline\tnone"]);
    assert_eq!(shimmer_host_core_neurolynq_span_settings(s, 0), -1);
    unsafe { shimmer_host_core_neurolynq_span_free(s) };
    unsafe { shimmer_host_core_neurolynq_span_free(std::ptr::null_mut()) };
}

// --- A NeuroLynQ node over its own link (ABI 42) ------------------------------------------------

unsafe fn node_values(n: *mut ShimmerNeuroLynqNode) -> Vec<f64> {
    let mut count = 0;
    let values = shimmer_host_core_neurolynq_node_event_values(n, &mut count);
    if values.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(values, count as usize).to_vec()
}

unsafe fn node_bytes(n: *mut ShimmerNeuroLynqNode) -> String {
    let mut len = 0;
    let data = shimmer_host_core_neurolynq_node_event_bytes(n, &mut len);
    if data.is_null() {
        return String::new();
    }
    hex(std::slice::from_raw_parts(data, len as usize))
}

/// Everything one node call produced, in the trace's form: writes, events, the next deadline.
fn node_drain(n: *mut ShimmerNeuroLynqNode) -> Vec<String> {
    let mut lines = Vec::new();
    unsafe {
        loop {
            let mut len = 0;
            let w = shimmer_host_core_neurolynq_node_next_write(n, &mut len);
            if w.is_null() {
                break;
            }
            lines.push(format!(
                "write\t{}",
                hex(std::slice::from_raw_parts(w, len as usize))
            ));
        }
        loop {
            let kind = shimmer_host_core_neurolynq_node_next_event(n);
            let event_text = || text(shimmer_host_core_neurolynq_node_event_text(n));
            lines.push(match kind {
                SHIMMER_EVENT_NONE => break,
                SHIMMER_EVENT_STATE_CHANGED => {
                    let state = shimmer_host_core_neurolynq_node_event_state(n);
                    format!("event\tstate\t{}", STATES[state as usize])
                }
                SHIMMER_EVENT_INITIALISED => format!("event\tinitialised\t{}", event_text()),
                SHIMMER_EVENT_ERROR => format!("event\terror\t{}", event_text()),
                SHIMMER_EVENT_DISCARDED => format!("event\tdiscarded\t{}", event_text()),
                SHIMMER_EVENT_LINK_LOST => format!("event\tlinklost\t{}", event_text()),
                SHIMMER_EVENT_BATTERY => format!(
                    "event\tbattery\t{}\t{}",
                    bits(&node_values(n)),
                    event_text()
                ),
                SHIMMER_EVENT_REAL_TIME_CLOCK => {
                    format!("event\tclock\t{}", bits(&node_values(n)))
                }
                SHIMMER_EVENT_NEUROLYNQ_NODE_INFOMEM => format!(
                    "event\tnodeinfomem\t{}\t{}",
                    bits(&node_values(n)),
                    node_bytes(n)
                ),
                SHIMMER_EVENT_NEUROLYNQ_NODE_RADIO_SETTINGS => {
                    format!("event\tnoderadiosettings\t{}", bits(&node_values(n)))
                }
                SHIMMER_EVENT_NEUROLYNQ_POWER_ON_RESET => "event\tpoweronreset".to_string(),
                SHIMMER_EVENT_NEUROLYNQ_NODE_RESULT => format!(
                    "event\tnoderesult\t{}\t{}",
                    bits(&node_values(n)),
                    event_text()
                ),
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_INFO => {
                    format!("event\tnodestorageinfo\t{}", bits(&node_values(n)))
                }
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_SESSION => format!(
                    "event\tnodestoragesession\t{}\t{}",
                    bits(&node_values(n)),
                    event_text()
                ),
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILES => {
                    format!("event\tnodestoragefiles\t{}", bits(&node_values(n)))
                }
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_WINDOW => format!(
                    "event\tnodestoragewindow\t{}\t{}",
                    bits(&node_values(n)),
                    node_bytes(n)
                ),
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PROGRESS => {
                    format!("event\tnodestorageprogress\t{}", bits(&node_values(n)))
                }
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_PLAN => format!(
                    "event\tnodestorageplan\t{}\t{}",
                    bits(&node_values(n)),
                    event_text()
                ),
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_DATA => format!(
                    "event\tnodestoragedata\t{}\t{}",
                    bits(&node_values(n)),
                    node_bytes(n)
                ),
                SHIMMER_EVENT_NEUROLYNQ_NODE_STORAGE_FILE => format!(
                    "event\tnodestoragefile\t{}\t{}\t{}",
                    bits(&node_values(n)),
                    event_text(),
                    node_bytes(n)
                ),
                other => panic!("a node has no event kind {}", other),
            });
        }
        lines.push(match shimmer_host_core_neurolynq_node_next_deadline(n) {
            -1 => "deadline\tnone".to_string(),
            t => format!("deadline\t{}", t),
        });
    }
    lines
}

/// Makes one node call through the ABI; a query makes none.
unsafe fn node_call(n: *mut ShimmerNeuroLynqNode, call: &[&str]) -> i32 {
    let (mono, wall): (u64, u64) = (call[2].parse().unwrap(), call[3].parse().unwrap());
    let u = |i: usize| -> u32 { call[i].parse().unwrap() };
    match call[1] {
        "connect" => shimmer_host_core_neurolynq_node_connect(n, mono, wall),
        "receive" => {
            let data = unhex(call[4]);
            shimmer_host_core_neurolynq_node_receive(n, data.as_ptr(), data.len() as u32, mono, wall)
        }
        "tick" => shimmer_host_core_neurolynq_node_tick(n, mono, wall),
        "linklost" => {
            let reason = CString::new(call[4]).unwrap();
            shimmer_host_core_neurolynq_node_link_lost(n, reason.as_ptr(), mono, wall)
        }
        "readbattery" => shimmer_host_core_neurolynq_node_read_battery(n, mono, wall),
        "readclock" => shimmer_host_core_neurolynq_node_read_real_time_clock(n, mono, wall),
        "setclock" => shimmer_host_core_neurolynq_node_set_real_time_clock(n, mono, wall),
        "readclocksettime" => shimmer_host_core_neurolynq_node_read_clock_set_time(n, mono, wall),
        "readinfomem" => shimmer_host_core_neurolynq_node_read_infomem(n, u(4), u(5), mono, wall),
        "writeinfomem" => {
            let data = unhex(call[5]);
            let len = data.len() as u32;
            shimmer_host_core_neurolynq_node_write_infomem(n, u(4), data.as_ptr(), len, mono, wall)
        }
        "readradiosettings" => shimmer_host_core_neurolynq_node_read_radio_settings(n, mono, wall),
        "readliveradiosettings" => shimmer_host_core_neurolynq_node_read_live_radio_settings(n, mono, wall),
        "writeradiosettings" => {
            shimmer_host_core_neurolynq_node_write_radio_settings(n, u(4), u(5), u(6), u(7), mono, wall)
        }
        "setled" => shimmer_host_core_neurolynq_node_set_led(n, u(4), mono, wall),
        "enterbootloader" => shimmer_host_core_neurolynq_node_enter_bootloader(n, u(4), mono, wall),
        "readstorageinfo" => shimmer_host_core_neurolynq_node_read_storage_info(n, mono, wall),
        "readstoragesession" => shimmer_host_core_neurolynq_node_read_storage_session(n, u(4), mono, wall),
        "readstoragefiles" => shimmer_host_core_neurolynq_node_read_storage_files(n, u(4), mono, wall),
        "liststorage" => shimmer_host_core_neurolynq_node_list_storage(n, mono, wall),
        "readstoragewindow" => {
            shimmer_host_core_neurolynq_node_read_storage_window(n, u(4), u(5), u(6), u(7), mono, wall)
        }
        "readstoragefile" => {
            shimmer_host_core_neurolynq_node_read_storage_file(n, u(4), u(5), u(6), mono, wall)
        }
        "downloadstorage" => {
            let stamp = CString::new(call[4]).unwrap();
            shimmer_host_core_neurolynq_node_download_storage(n, stamp.as_ptr(), mono, wall)
        }
        "erasestorage" => shimmer_host_core_neurolynq_node_erase_storage(n, u(4), u(5), mono, wall),
        "formatstorage" => shimmer_host_core_neurolynq_node_format_storage(n, u(4), mono, wall),
        "node" => SHIMMER_OK,
        other => panic!("unknown node call {}", other),
    }
}

/// What a host reads of the node through its queries, as a trace's `node` line.
unsafe fn node_query(n: *mut ShimmerNeuroLynqNode) -> String {
    let none_or = |v: Vec<i64>| {
        if v[0] == -1 {
            "none".to_string()
        } else {
            v.iter().map(i64::to_string).collect::<Vec<_>>().join("\t")
        }
    };
    let kind = none_or(vec![i64::from(shimmer_host_core_neurolynq_node_kind(n))]);
    let version = none_or(
        (1..=5)
            .map(|item| i64::from(shimmer_host_core_neurolynq_node_version(n, item)))
            .collect(),
    );
    let mac = shimmer_host_core_neurolynq_node_mac(n);
    let mac = if mac.is_null() {
        "none".to_string()
    } else {
        text(mac)
    };
    let board = none_or(
        (0..3)
            .map(|item| i64::from(shimmer_host_core_neurolynq_node_board(n, item)))
            .collect(),
    );
    let settings = none_or(
        (0..4)
            .map(|item| i64::from(shimmer_host_core_neurolynq_node_stored_settings(n, item)))
            .collect(),
    );
    let clock = none_or(vec![shimmer_host_core_neurolynq_node_clock_set_time(n)]);
    format!(
        "node\t{}\t{}\t{}\t{}\t{}\t{}",
        kind, version, mac, board, settings, clock
    )
}

/// Replays one node trace through a node handle.
fn node_replay(name: &str, trace: &str) {
    let lines: Vec<&str> = trace.lines().collect();
    assert_eq!(lines[0], NODE_TRACE_HEADER, "{}", name);
    let n = shimmer_host_core_neurolynq_node_new();
    let mut i = 1;
    while i < lines.len() {
        let call: Vec<&str> = lines[i].split('\t').collect();
        assert_eq!(call[0], "call", "{} line {}", name, i + 1);
        let end = (i + 1..lines.len())
            .find(|&j| lines[j].starts_with("call\t"))
            .unwrap_or(lines.len());
        let got = unsafe {
            let rc = node_call(n, &call);
            assert_eq!(rc, SHIMMER_OK, "{} line {}", name, i + 1);
            let mut got = Vec::new();
            if call[1] == "node" {
                got.push(node_query(n));
            }
            got.extend(node_drain(n));
            got
        };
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
    unsafe { shimmer_host_core_neurolynq_node_free(n) };
}

/// The node's staged traces (conformance/README.md, "Node traces"), in their own folder, which the
/// bindings without the node yet do not list.
#[test]
fn every_node_trace_replays_identically_through_the_c_abi() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/staged-traces/node");
    let mut nodes = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "trace") {
            let trace = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let name = path.file_name().unwrap().to_str().unwrap();
            node_replay(name, &trace);
            nodes += 1;
        }
    }
    assert!(nodes >= 10, "{} node traces", nodes);
}

#[test]
fn the_node_refuses_values_that_do_not_fit() {
    let null: *mut ShimmerNeuroLynqNode = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_neurolynq_node_connect(null, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(shimmer_host_core_neurolynq_node_state(null), SHIMMER_ERROR_ARGUMENT);
    assert_eq!(shimmer_host_core_neurolynq_node_next_deadline(null), -1);
    assert_eq!(shimmer_host_core_neurolynq_node_kind(null), -1);
    assert_eq!(shimmer_host_core_neurolynq_node_version(null, 1), -1);
    assert!(shimmer_host_core_neurolynq_node_mac(null).is_null());
    assert_eq!(shimmer_host_core_neurolynq_node_clock_set_time(null), -1);
    assert_eq!(shimmer_host_core_neurolynq_node_next_event(null), SHIMMER_EVENT_NONE);
    let n = shimmer_host_core_neurolynq_node_new();
    assert_eq!(shimmer_host_core_neurolynq_node_state(n), 0);
    assert_eq!(
        shimmer_host_core_neurolynq_node_write_radio_settings(n, 256, 0, 1, 0, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_write_radio_settings(n, 20, 0x10000, 1, 0, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_read_infomem(n, 0x10000, 1, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_set_led(n, 256, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_neurolynq_node_enter_bootloader(n, 256, 0, 0),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        unsafe { shimmer_host_core_neurolynq_node_write_infomem(n, 0, std::ptr::null(), 2, 0, 0) },
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        unsafe { shimmer_host_core_neurolynq_node_receive(n, std::ptr::null(), 1, 0, 0) },
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(shimmer_host_core_neurolynq_node_board(n, 0), -1);
    assert_eq!(shimmer_host_core_neurolynq_node_stored_settings(n, 0), -1);
    unsafe { shimmer_host_core_neurolynq_node_free(n) };
}

/// ABI 45: what a configuration's device does with bytes 232 and 233, its default names and
/// whether its bytes were ever written, through the C ABI as the library works them out: the board
/// support on an ordinary board and on a Shimmer3R's SR48-6-0, byte 232's behaviour for every value
/// with Start Logging On Button Press on and off, the sound-level read-back, the names a host shows
/// as placeholders, blank bytes, and a null handle.
#[test]
fn a_host_asks_what_a_configurations_device_does_with_it() {
    use shimmer_host_core::logandstream::event_channel::{self, BoardSupport};

    let p = after_trace("logandstream/event_channel_probe_answered.trace");
    let c = shimmer_host_core_logandstream_config_new_from_device(p);
    assert!(!c.is_null());
    let device = |item| shimmer_host_core_logandstream_device(p, item) as u32;
    let hardware = device(SHIMMER_DEVICE_HARDWARE_VERSION);
    let mut len = 0;
    let bytes = unsafe {
        let at = shimmer_host_core_logandstream_config_bytes(c, &mut len);
        std::slice::from_raw_parts(at, len as usize).to_vec()
    };
    let on_board = |hardware: u32, board: [u32; 3], bytes: &[u8]| unsafe {
        shimmer_host_core_logandstream_config_new(
            hardware,
            device(SHIMMER_DEVICE_FIRMWARE_MAJOR),
            device(SHIMMER_DEVICE_FIRMWARE_MINOR),
            device(SHIMMER_DEVICE_FIRMWARE_INTERNAL),
            board[0],
            board[1],
            board[2],
            bytes.as_ptr(),
            bytes.len() as u32,
        )
    };

    // The board: both inputs on this device's, neither on a Shimmer3R's SR48-6-0, both on a
    // Shimmer3's board of that number.
    let both = SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES | SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT;
    assert_eq!(shimmer_host_core_logandstream_config_board_support(c), both);
    let sr48 = on_board(10, [48, 6, 0], &bytes);
    assert!(!sr48.is_null());
    assert_eq!(shimmer_host_core_logandstream_config_board_support(sr48), 0);
    let shimmer3 = on_board(3, [48, 6, 0], &bytes);
    assert!(!shimmer3.is_null());
    assert_eq!(
        shimmer_host_core_logandstream_config_board_support(shimmer3),
        both
    );

    // Byte 232's behaviour: none without the event channel; with it, for every value and with
    // byte 217's Start Logging On Button Press either way, the flags of the library's own reading
    // of the bytes, on each board.
    assert_eq!(
        shimmer_host_core_logandstream_config_button_log_mode_behaviour(sr48),
        -1
    );
    let flags = |b: event_channel::ButtonLogModeBehaviour| {
        [
            (
                b.press_toggles_logging,
                SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING,
            ),
            (b.double_press, SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS),
            (
                b.records_presses,
                SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES,
            ),
            (
                b.undock_starts_logging,
                SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING,
            ),
            (
                b.logging_disabled,
                SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED,
            ),
            (b.button_disabled, SHIMMER_LOGANDSTREAM_BUTTON_DISABLED),
        ]
        .iter()
        .filter(|(holds, _)| *holds)
        .fold(0, |all, (_, flag)| all | flag)
    };
    let mut seen = std::collections::HashSet::new();
    for (board, hw, id) in [
        (
            BoardSupport::default(),
            hardware,
            [
                device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID),
                device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION),
                device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL),
            ],
        ),
        (BoardSupport::of(10, Some([48, 6, 0])), 10, [48, 6, 0]),
    ] {
        for button_start in [false, true] {
            for raw in 0..=255u8 {
                let mut edited = bytes.clone();
                edited[event_channel::BUTTON_LOG_MODE_BYTE] = raw;
                edited[217] = if button_start {
                    edited[217] | 0x20
                } else {
                    edited[217] & !0x20
                };
                let e = on_board(hw, id, &edited);
                assert!(!e.is_null());
                assert_eq!(
                    shimmer_host_core_logandstream_config_set_event_channel(e, 1),
                    SHIMMER_OK
                );
                let expected = flags(event_channel::describe_bytes(&edited, board).unwrap());
                let got = shimmer_host_core_logandstream_config_button_log_mode_behaviour(e);
                assert_eq!(
                    got, expected,
                    "byte 232 0x{:02x}, button start {}",
                    raw, button_start
                );
                seen.insert(got);
                unsafe { shimmer_host_core_logandstream_config_free(e) };
            }
        }
    }
    for flag in [
        SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING,
        SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS,
        SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES,
        SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING,
        SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED,
        SHIMMER_LOGANDSTREAM_BUTTON_DISABLED,
    ] {
        assert!(
            seen.iter().any(|s| s & flag != 0),
            "flag {} is given somewhere",
            flag
        );
    }

    // The sound level read back: bit 4 kept, cleared, or never asked.
    for (written, read_back, answer) in [
        (0x10, 0x10, 1),
        (0x13, 0x13, 1),
        (0x10, 0x00, 0),
        (0x11, 0x01, 0),
        (0x00, 0x10, -1),
        (0x01, 0x01, -1),
        (256, 0x10, -1),
        (0x10, 256, -1),
    ] {
        assert_eq!(
            shimmer_host_core_logandstream_sound_level_supported_by_readback(written, read_back),
            answer,
            "written 0x{:x}, read back 0x{:x}",
            written,
            read_back
        );
    }

    // The default names, as the bytes' MAC address makes them, and what an empty name is set to.
    let key = |k: &str| CString::new(k).unwrap();
    let default = |c, k: &str| unsafe {
        let t = shimmer_host_core_logandstream_config_default_text(c, key(k).as_ptr());
        (!t.is_null()).then(|| text(t))
    };
    let mac = &bytes[224..230];
    let device_name = format!("Shimmer_{:02X}{:02X}", mac[4], mac[5]);
    assert_eq!(
        default(c, "device_name").as_deref(),
        Some(device_name.as_str())
    );
    assert_eq!(default(c, "trial_name").as_deref(), Some("DefaultTrial"));
    assert_eq!(default(c, "gsr_range"), None, "a number setting");
    assert_eq!(default(c, "no_such_setting"), None);
    unsafe {
        assert_eq!(
            shimmer_host_core_logandstream_config_set_text(
                c,
                key("device_name").as_ptr(),
                key("").as_ptr()
            ),
            SHIMMER_OK
        );
        let set = shimmer_host_core_logandstream_config_get_text(c, key("device_name").as_ptr());
        assert_eq!(
            text(set),
            device_name,
            "an empty name is set to the default"
        );
        assert!(shimmer_host_core_logandstream_config_default_text(c, std::ptr::null()).is_null());
    }

    // Blank bytes: never written, as erased memory reads; the device's own were written.
    assert_eq!(shimmer_host_core_logandstream_config_blank(c), 0);
    let mut erased = bytes.clone();
    erased[..6].fill(0xFF);
    let blank = on_board(
        hardware,
        [
            device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_ID),
            device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_REVISION),
            device(SHIMMER_LOGANDSTREAM_DEVICE_EXPANSION_BOARD_SPECIAL),
        ],
        &erased,
    );
    assert!(!blank.is_null());
    assert_eq!(shimmer_host_core_logandstream_config_blank(blank), 1);

    let null: *mut ShimmerLogAndStreamConfiguration = std::ptr::null_mut();
    assert_eq!(
        shimmer_host_core_logandstream_config_board_support(null),
        SHIMMER_ERROR_ARGUMENT
    );
    assert_eq!(
        shimmer_host_core_logandstream_config_button_log_mode_behaviour(null),
        -1
    );
    assert_eq!(
        shimmer_host_core_logandstream_config_blank(null),
        SHIMMER_ERROR_ARGUMENT
    );
    assert!(unsafe {
        shimmer_host_core_logandstream_config_default_text(null, key("trial_name").as_ptr())
    }
    .is_null());
    unsafe {
        for h in [blank, shimmer3, sr48, c] {
            shimmer_host_core_logandstream_config_free(h);
        }
        shimmer_host_core_logandstream_free(p);
    }
}

/// ABI 45's codes a binding takes from the header are the library's.
#[test]
fn the_header_gives_the_abi_45_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let number = |name: &str| -> i64 {
        let line = header
            .lines()
            .find(|l| l.starts_with("#define") && l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    for (name, code) in [
        (
            "SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES",
            SHIMMER_LOGANDSTREAM_BOARD_RECORDS_PRESSES,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT",
            SHIMMER_LOGANDSTREAM_BOARD_TTL_INPUT,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING",
            SHIMMER_LOGANDSTREAM_BUTTON_PRESS_TOGGLES_LOGGING,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS",
            SHIMMER_LOGANDSTREAM_BUTTON_DOUBLE_PRESS,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES",
            SHIMMER_LOGANDSTREAM_BUTTON_RECORDS_PRESSES,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING",
            SHIMMER_LOGANDSTREAM_BUTTON_UNDOCK_STARTS_LOGGING,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED",
            SHIMMER_LOGANDSTREAM_BUTTON_LOGGING_DISABLED,
        ),
        (
            "SHIMMER_LOGANDSTREAM_BUTTON_DISABLED",
            SHIMMER_LOGANDSTREAM_BUTTON_DISABLED,
        ),
    ] {
        assert_eq!(number(name), i64::from(code), "{}", name);
    }
}

/// ABI 46's codes a binding takes from the header are the library's.
#[test]
fn the_header_gives_the_abi_46_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let number = |name: &str| -> i64 {
        let line = header
            .lines()
            .find(|l| l.starts_with("#define") && l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    for (name, code) in [
        ("SHIMMER_LOGANDSTREAM_IMU_SHIMMER3", SHIMMER_LOGANDSTREAM_IMU_SHIMMER3),
        (
            "SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU",
            SHIMMER_LOGANDSTREAM_IMU_SHIMMER3_NEW_IMU,
        ),
        ("SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R", SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R),
    ] {
        assert_eq!(number(name), i64::from(code), "{}", name);
    }
}

/// ABI 47's codes a binding takes from the header are the library's.
#[test]
fn the_header_gives_the_abi_47_codes_the_library_uses() {
    let header = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/shimmer_host_core.h"),
    )
    .unwrap();
    let number = |name: &str| -> i64 {
        let line = header
            .lines()
            .find(|l| l.starts_with("#define") && l.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("the header does not define {}", name));
        line.split_whitespace().nth(2).unwrap().parse().unwrap()
    };
    for (name, code) in [
        ("SHIMMER_IF820_REASON_NONE", SHIMMER_IF820_REASON_NONE),
        ("SHIMMER_IF820_REASON_UNKNOWN", SHIMMER_IF820_REASON_UNKNOWN),
        ("SHIMMER_IF820_REASON_NOT_SHIMMER3R", SHIMMER_IF820_REASON_NOT_SHIMMER3R),
        ("SHIMMER_IF820_REASON_NOT_LOGANDSTREAM", SHIMMER_IF820_REASON_NOT_LOGANDSTREAM),
        ("SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD", SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD),
        ("SHIMMER_IF820_REASON_BUILD_NOT_REPORTED", SHIMMER_IF820_REASON_BUILD_NOT_REPORTED),
        (
            "SHIMMER_LOGANDSTREAM_NAME_PLATFORM_UNKNOWN",
            SHIMMER_LOGANDSTREAM_NAME_PLATFORM_UNKNOWN,
        ),
        (
            "SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3",
            SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3,
        ),
        (
            "SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R",
            SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R,
        ),
        (
            "SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER4_SDK",
            SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER4_SDK,
        ),
    ] {
        assert_eq!(number(name), i64::from(code), "{}", name);
    }
    assert_eq!(number("SHIMMER_HOST_CORE_ABI_VERSION"), 51);
}

/// A host replaces an ExG register bank in the configuration handle it is editing, which keeps
/// the handle: ten bytes for chip 0 or 1, anything else refused with the bytes unchanged.
#[test]
fn a_host_replaces_an_exg_bank_in_the_handle_it_edits() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/dock_connect_shimmer3r.trace")).unwrap();
    let d = shimmer_host_core_logandstream_dock_new();
    unsafe {
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            assert_eq!(dock_call(d, &call), SHIMMER_OK);
            dock_drain(d);
        }
        let c = shimmer_host_core_logandstream_config_new_from_dock(d);
        assert!(!c.is_null());
        let held = |c| {
            let mut len = 0;
            let bytes = shimmer_host_core_logandstream_config_bytes(c, &mut len);
            std::slice::from_raw_parts(bytes, len as usize).to_vec()
        };
        let before = held(c);
        let bank: [u8; 10] = [0x02, 0xA0, 0x10, 0x40, 0x40, 0x2D, 0x00, 0x00, 0x02, 0x03];
        let set = |chip, len| {
            shimmer_host_core_logandstream_config_set_exg_registers(c, chip, bank.as_ptr(), len)
        };
        assert_eq!(set(2, 10), SHIMMER_ERROR_REFUSED);
        assert!(text(shimmer_host_core_logandstream_config_message(c)).contains("no ExG chip 2"));
        assert_eq!(set(0, 9), SHIMMER_ERROR_REFUSED);
        assert!(text(shimmer_host_core_logandstream_config_message(c)).contains("10 bytes, not 9"));
        assert_eq!(held(c), before, "a refusal changes nothing");
        assert_eq!(
            shimmer_host_core_logandstream_config_set_exg_registers(c, 0, std::ptr::null(), 10),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_set_exg_registers(
                std::ptr::null_mut(),
                0,
                bank.as_ptr(),
                10
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(set(1, 10), SHIMMER_OK);
        let after = held(c);
        assert_eq!(&after[20..30], &bank);
        assert_eq!(&after[..20], &before[..20]);
        assert_eq!(&after[30..], &before[30..]);
        assert_eq!(set(0, 10), SHIMMER_OK);
        assert_eq!(&held(c)[10..20], &bank);
        shimmer_host_core_logandstream_config_free(c);
        shimmer_host_core_logandstream_dock_free(d);
    }
}

/// ABI 49: a host gives a docked unit's configuration the card's calibration file, types a
/// calibration for a range not in use, and takes the dump to write back. No dump before the file
/// is given; a refusal says why and changes nothing; null pointers are SHIMMER_ERROR_ARGUMENT.
#[test]
fn a_host_gives_a_docked_configuration_the_cards_calibration_file() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/dock_connect_shimmer3.trace")).unwrap();
    let file = {
        let trace = fs::read_to_string(
            dir.join("logandstream/dock_range_change_with_the_cards_calibration_file.trace"),
        )
        .unwrap();
        let line = trace
            .lines()
            .find(|l| l.starts_with("call\thostcalibrations") && !l.contains("\t-\t"))
            .unwrap();
        unhex(line.split('\t').nth(4).unwrap())
    };
    let d = shimmer_host_core_logandstream_dock_new();
    unsafe {
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            assert_eq!(dock_call(d, &call), SHIMMER_OK);
            dock_drain(d);
        }
        let c = shimmer_host_core_logandstream_config_new_from_dock(d);
        assert!(!c.is_null());
        let held = |c| {
            let mut len = 0;
            let bytes = shimmer_host_core_logandstream_config_bytes(c, &mut len);
            std::slice::from_raw_parts(bytes, len as usize).to_vec()
        };
        let dump = |c| {
            let mut len = 7;
            let bytes = shimmer_host_core_logandstream_config_calibration_dump(c, &mut len);
            (!bytes.is_null()).then(|| std::slice::from_raw_parts(bytes, len as usize).to_vec())
        };
        let before = held(c);
        assert_eq!(dump(c), None, "no file given");
        let (offset, sensitivity) = ([1.0, -2.0, 3.0], [14.5; 3]);
        let alignment = [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0];
        let set = |range, time| {
            shimmer_host_core_logandstream_config_set_calibration_for_range(
                c,
                30, // the MPU9X50 gyro
                range,
                offset.as_ptr(),
                sensitivity.as_ptr(),
                alignment.as_ptr(),
                time,
            )
        };
        assert_eq!(set(99, 0), SHIMMER_ERROR_REFUSED);
        assert!(text(shimmer_host_core_logandstream_config_message(c)).contains("at range 99"));
        assert_eq!(set(0, -1), SHIMMER_ERROR_REFUSED);
        assert!(text(shimmer_host_core_logandstream_config_message(c)).contains("before 1970"));
        assert_eq!(held(c), before, "a refusal changes nothing");
        assert_eq!(
            shimmer_host_core_logandstream_config_set_calibration_for_range(
                c,
                30, // the MPU9X50 gyro
                0,
                std::ptr::null(),
                sensitivity.as_ptr(),
                alignment.as_ptr(),
                0
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_apply_calibration_dump(c, std::ptr::null(), 4),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_config_apply_calibration_dump(c, std::ptr::null(), 0),
            0
        );
        assert_eq!(dump(c), None, "nothing taken");

        let key = CString::new("gyro_range").unwrap();
        let mut in_use = 0i64;
        assert_eq!(shimmer_host_core_logandstream_config_get(c, key.as_ptr(), &mut in_use), SHIMMER_OK);
        let other = if in_use == 0 { 1 } else { 0 };
        assert_eq!(set(other as u32, 1797000000000), SHIMMER_OK);
        assert_eq!(held(c), before, "a range not in use: no byte changes");
        let taken = shimmer_host_core_logandstream_config_apply_calibration_dump(
            c,
            file.as_ptr(),
            file.len() as u32,
        );
        assert!(taken >= 8, "{} records", taken);
        assert_eq!(held(c), before, "the file changes no byte");
        let written = dump(c).expect("a dump once the file is given");
        assert_eq!(&written[2..4], &[3, 0], "a Shimmer3's");
        assert_eq!(shimmer_host_core_logandstream_config_set(c, key.as_ptr(), other), SHIMMER_OK);
        assert_eq!(&held(c)[55..61], &[0, 1, 0xFF, 0xFE, 0, 3], "the typed offsets");
        assert_eq!(
            shimmer_host_core_logandstream_config_apply_calibration_dump(
                std::ptr::null_mut(),
                file.as_ptr(),
                file.len() as u32
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        let mut len = 0;
        assert!(shimmer_host_core_logandstream_config_calibration_dump(c, std::ptr::null_mut())
            .is_null());
        assert!(
            shimmer_host_core_logandstream_config_calibration_dump(std::ptr::null_mut(), &mut len)
                .is_null()
        );
        shimmer_host_core_logandstream_config_free(c);
        shimmer_host_core_logandstream_dock_free(d);
    }
}

/// A host reads which platform wrote a name record: none before a record is read, then the
/// record's own, which a record built for this device stamps with the device's platform.
#[test]
fn a_host_reads_the_platform_that_wrote_a_name_record() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    let trace = fs::read_to_string(dir.join("logandstream/dock_connect_shimmer3r.trace")).unwrap();
    let d = shimmer_host_core_logandstream_dock_new();
    unsafe {
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            assert_eq!(dock_call(d, &call), SHIMMER_OK);
            dock_drain(d);
        }
        assert_eq!(shimmer_host_core_logandstream_dock_names_platform(d), -1);
        let name = CString::new("Acme").unwrap();
        let mut len = 0;
        let record = shimmer_host_core_logandstream_dock_build_names(
            d,
            name.as_ptr(),
            name.as_ptr(),
            name.as_ptr(),
            name.as_ptr(),
            &mut len,
        );
        assert_eq!(len, 80);
        let mut record = std::slice::from_raw_parts(record, len as usize).to_vec();
        assert_eq!(
            shimmer_host_core_logandstream_dock_read_names(d, record.as_ptr(), 80),
            1
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_names_platform(d),
            SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3R
        );
        // The flags' bits 1-2, read whether the record is valid or not: a Shimmer3's, its CRC now
        // wrong.
        record[3] = 1 << 1;
        assert_eq!(
            shimmer_host_core_logandstream_dock_read_names(d, record.as_ptr(), 80),
            0
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_names_platform(d),
            SHIMMER_LOGANDSTREAM_NAME_PLATFORM_SHIMMER3
        );
        assert_eq!(
            shimmer_host_core_logandstream_dock_names_platform(std::ptr::null_mut()),
            -1
        );
        shimmer_host_core_logandstream_dock_free(d);

        let p = shimmer_host_core_logandstream_new();
        assert_eq!(shimmer_host_core_logandstream_names_platform(p), -1);
        assert_eq!(
            shimmer_host_core_logandstream_names_platform(std::ptr::null_mut()),
            -1
        );
        shimmer_host_core_logandstream_free(p);
    }
}

/// A host checks an image against the CRC its source gives, and reads why a module may not be
/// updated as a code: each device the traces connect, by the trace's own check.
#[test]
fn a_host_checks_an_image_and_reads_why_a_module_is_not_updated_as_a_code() {
    unsafe {
        let check = b"123456789";
        assert_eq!(shimmer_host_core_if820_crc32(check.as_ptr(), 9), 0xCBF4_3926);
        assert_eq!(shimmer_host_core_if820_crc32(check.as_ptr(), 0), 0);
        assert_eq!(shimmer_host_core_if820_crc32(std::ptr::null(), 9), 0);

        let p = shimmer_host_core_logandstream_new();
        assert_eq!(
            shimmer_host_core_if820_unsupported_reason(p),
            SHIMMER_IF820_REASON_UNKNOWN
        );
        shimmer_host_core_logandstream_free(p);
        assert_eq!(
            shimmer_host_core_if820_unsupported_reason(std::ptr::null_mut()),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_if820_unsupported_reason_for(std::ptr::null_mut(), 1),
            SHIMMER_ERROR_ARGUMENT
        );
    }
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces");
    for (name, reason) in [
        ("if820_shimmer3r_v1_01_022", SHIMMER_IF820_REASON_NONE),
        ("if820_refused_on_shimmer3", SHIMMER_IF820_REASON_NOT_SHIMMER3R),
        ("if820_refused_before_v1_01_022", SHIMMER_IF820_REASON_FIRMWARE_TOO_OLD),
    ] {
        let trace = fs::read_to_string(dir.join(format!("logandstream/{}.trace", name))).unwrap();
        let p = shimmer_host_core_logandstream_new();
        let mut asked = false;
        for line in trace.lines().filter(|l| l.starts_with("call\t")) {
            let call: Vec<&str> = line.split('\t').collect();
            if call[1] == "if820unsupported" {
                asked = true;
                assert_eq!(shimmer_host_core_if820_unsupported_reason(p), reason, "{}", name);
                let why = shimmer_host_core_if820_unsupported(p);
                assert_eq!(why.is_null(), reason == SHIMMER_IF820_REASON_NONE, "{}", name);
                // A public release's image: as above. A test build's needs v1.01.027, which the
                // v1.01.022 unit is not on.
                assert_eq!(shimmer_host_core_if820_unsupported_reason_for(p, 0), reason, "{}", name);
                let for_build = match reason {
                    SHIMMER_IF820_REASON_NONE => SHIMMER_IF820_REASON_BUILD_NOT_REPORTED,
                    other => other,
                };
                assert_eq!(shimmer_host_core_if820_unsupported_reason_for(p, 1), for_build, "{}", name);
                assert_eq!(shimmer_host_core_if820_unsupported_for(p, 0).is_null(), why.is_null());
                if reason == SHIMMER_IF820_REASON_NONE {
                    assert_eq!(
                        text(shimmer_host_core_if820_unsupported_for(p, 1)),
                        "the module update needs LogAndStream v1.01.027 or later on the sensor, \
                         the first that names the module's test build"
                    );
                }
                break;
            }
            assert_eq!(make_call(p, &call), SHIMMER_OK, "{}", name);
            drain(p);
        }
        assert!(asked, "{} asks whether the module may be updated", name);
        unsafe { shimmer_host_core_logandstream_free(p) };
    }
}

unsafe fn codec_bytes(p: *const u8, len: u32) -> Vec<u8> {
    if p.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(p, len as usize).to_vec()
}

unsafe fn codec_doubles(p: *const f64, count: u32) -> Vec<f64> {
    if p.is_null() {
        return Vec::new();
    }
    std::slice::from_raw_parts(p, count as usize).to_vec()
}

/// A host builds a calibration dump record by record, reads it back, and reads and writes the
/// records inside, with no device.
#[test]
fn a_host_builds_and_reads_a_calibration_dump_apart_from_a_device() {
    unsafe {
        let c = shimmer_host_core_logandstream_calibration_codec_new();
        let mut len = 0u32;
        let mut count = 0u32;
        // An empty codec holds a dump of no version and no records: its length counts the version.
        let p = shimmer_host_core_logandstream_calibration_codec_dump(c, &mut len);
        assert_eq!(codec_bytes(p, len), [8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

        assert_eq!(
            shimmer_host_core_logandstream_calibration_codec_start_dump(c, 10, 3, 1, 0, 22),
            SHIMMER_OK
        );
        let offset = [2047.0, 2047.0, 2047.0];
        let sensitivity = [83.0, 83.0, 83.0];
        let alignment = [0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0];
        let p = shimmer_host_core_logandstream_calibration_codec_record(
            c,
            offset.as_ptr(),
            sensitivity.as_ptr(),
            alignment.as_ptr(),
            1.0,
            &mut len,
        );
        let record = codec_bytes(p, len);
        assert_eq!(
            record,
            [7, 0xFF, 7, 0xFF, 7, 0xFF, 0, 83, 0, 83, 0, 83, 0, 0x9C, 0, 0x9C, 0, 0, 0, 0, 0x9C]
        );
        let undated = [0u8; 8];
        let dated = [1u8, 2, 3, 4, 5, 6, 7, 8];
        for (sensor, range, time) in [(0x0100u32, 0u32, &undated), (0x0200, 2, &dated)] {
            assert_eq!(
                shimmer_host_core_logandstream_calibration_codec_add_record(
                    c,
                    sensor,
                    range,
                    time.as_ptr(),
                    8,
                    record.as_ptr(),
                    21
                ),
                SHIMMER_OK
            );
        }
        let dump = codec_bytes(
            shimmer_host_core_logandstream_calibration_codec_dump(c, &mut len),
            len,
        );
        assert_eq!(dump.len(), 10 + 2 * 33);

        // Read back on a second handle.
        let d = shimmer_host_core_logandstream_calibration_codec_new();
        assert_eq!(
            shimmer_host_core_logandstream_calibration_codec_parse_dump(
                d,
                dump.as_ptr(),
                dump.len() as u32
            ),
            SHIMMER_OK
        );
        let header = codec_doubles(
            shimmer_host_core_logandstream_calibration_codec_dump_header(d, &mut count),
            count,
        );
        assert_eq!(header, [74.0, 10.0, 3.0, 1.0, 0.0, 22.0]);
        assert_eq!(shimmer_host_core_logandstream_calibration_codec_record_count(d), 2);
        assert_eq!(shimmer_host_core_logandstream_calibration_codec_record_sensor_id(d, 1), 0x0200);
        assert_eq!(shimmer_host_core_logandstream_calibration_codec_record_range(d, 1), 2);
        assert_eq!(shimmer_host_core_logandstream_calibration_codec_record_range(d, 2), -1);
        let time = shimmer_host_core_logandstream_calibration_codec_record_time(d, 1, &mut len);
        assert_eq!(codec_bytes(time, len), dated);
        let time = shimmer_host_core_logandstream_calibration_codec_record_time(d, 0, &mut len);
        assert_eq!(codec_bytes(time, len), undated);
        let inside = shimmer_host_core_logandstream_calibration_codec_record_bytes(d, 1, &mut len);
        assert_eq!(codec_bytes(inside, len), record);
        let out = shimmer_host_core_logandstream_calibration_codec_record_bytes(d, 2, &mut len);
        assert!(out.is_null() && len == 0);
        let again = shimmer_host_core_logandstream_calibration_codec_dump(d, &mut len);
        assert_eq!(codec_bytes(again, len), dump);

        // The record inside reads back as the calibration written.
        let values = codec_doubles(
            shimmer_host_core_logandstream_calibration_codec_parse_record(
                d,
                record.as_ptr(),
                21,
                1.0,
                &mut count,
            ),
            count,
        );
        assert_eq!(values[..3], offset);
        assert_eq!(values[3..6], sensitivity);
        assert_eq!(values[6..], alignment);
        // A blank record holds none.
        let blank = [0xFFu8; 21];
        let none = shimmer_host_core_logandstream_calibration_codec_parse_record(
            d,
            blank.as_ptr(),
            21,
            1.0,
            &mut count,
        );
        assert!(none.is_null() && count == 0);

        // What is refused.
        assert_eq!(
            shimmer_host_core_logandstream_calibration_codec_add_record(
                c,
                37,
                0,
                dated.as_ptr(),
                7,
                record.as_ptr(),
                21
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        let long = [1u8; 256];
        assert_eq!(
            shimmer_host_core_logandstream_calibration_codec_add_record(
                c,
                37,
                0,
                dated.as_ptr(),
                8,
                long.as_ptr(),
                256
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_calibration_codec_add_record(
                c,
                0x10000,
                0,
                dated.as_ptr(),
                8,
                record.as_ptr(),
                21
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(
            shimmer_host_core_logandstream_calibration_codec_start_dump(c, 10, 3, 1, 256, 0),
            SHIMMER_ERROR_ARGUMENT
        );
        let none = shimmer_host_core_logandstream_calibration_codec_record(
            c,
            offset.as_ptr(),
            sensitivity.as_ptr(),
            alignment.as_ptr(),
            0.0,
            &mut len,
        );
        assert!(none.is_null() && len == 0);
        assert_eq!(
            shimmer_host_core_logandstream_calibration_codec_parse_dump(
                c,
                std::ptr::null(),
                4
            ),
            SHIMMER_ERROR_ARGUMENT
        );
        assert_eq!(shimmer_host_core_logandstream_calibration_codec_record_count(c), 2);

        shimmer_host_core_logandstream_calibration_codec_free(c);
        shimmer_host_core_logandstream_calibration_codec_free(d);
        shimmer_host_core_logandstream_calibration_codec_free(std::ptr::null_mut());
    }
}

/// A host asks for each sensor's defaults by IMU, sensor ID and range, with no device.
#[test]
fn a_host_reads_each_sensors_default_calibration_apart_from_a_device() {
    unsafe {
        let c = shimmer_host_core_logandstream_calibration_codec_new();
        let mut count = 0u32;
        let shimmer3 = SHIMMER_LOGANDSTREAM_IMU_SHIMMER3;
        let shimmer3r = SHIMMER_LOGANDSTREAM_IMU_SHIMMER3R;
        // A Shimmer3's LSM303DLHC mag: ranges 1 to 7, range 0 falling back to range 1.
        assert_eq!(
            shimmer_host_core_logandstream_default_calibration_ranges(shimmer3, 32),
            0b1111_1110
        );
        assert_eq!(shimmer_host_core_logandstream_default_calibration_range(shimmer3, 32, 0), 1);
        assert_eq!(shimmer_host_core_logandstream_default_calibration_range(shimmer3, 32, 4), 4);
        let mag = codec_doubles(
            shimmer_host_core_logandstream_calibration_codec_default(c, shimmer3, 32, 0, &mut count),
            count,
        );
        assert_eq!(
            mag,
            [
                0.0, 0.0, 0.0, 1100.0, 1100.0, 980.0, -1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
                -1.0
            ]
        );
        // A Shimmer3R's gyro: six ranges, sensitivities scaled by 100 in a record.
        assert_eq!(
            shimmer_host_core_logandstream_default_calibration_ranges(shimmer3r, 38),
            0b11_1111
        );
        let gyro = codec_doubles(
            shimmer_host_core_logandstream_calibration_codec_default(c, shimmer3r, 38, 5, &mut count),
            count,
        );
        assert_eq!(gyro[3..6], [7.0, 7.0, 7.0]);
        assert_eq!(shimmer_host_core_logandstream_calibration_sensitivity_scale(38), 100);
        assert_eq!(shimmer_host_core_logandstream_calibration_sensitivity_scale(37), 1);
        assert_eq!(shimmer_host_core_logandstream_calibration_sensitivity_scale(43), -1);
        assert_eq!(text(shimmer_host_core_logandstream_calibration_unit(38)), "deg/s");
        assert_eq!(text(shimmer_host_core_logandstream_calibration_unit(2)), "m/(s^2)");
        assert_eq!(text(shimmer_host_core_logandstream_calibration_unit(41)), "local_flux");
        assert!(shimmer_host_core_logandstream_calibration_unit(43).is_null());
        // A sensor an IMU does not have, and an unknown IMU.
        assert_eq!(shimmer_host_core_logandstream_default_calibration_ranges(shimmer3, 40), 0);
        assert_eq!(shimmer_host_core_logandstream_default_calibration_range(shimmer3, 40, 0), -1);
        let none =
            shimmer_host_core_logandstream_calibration_codec_default(c, shimmer3, 40, 0, &mut count);
        assert!(none.is_null() && count == 0);
        assert_eq!(shimmer_host_core_logandstream_default_calibration_ranges(9, 38), 0);
        shimmer_host_core_logandstream_calibration_codec_free(c);
    }
}

/// Every call of a recorded trace, as a host makes them, and nothing checked: a connected device
/// to ask about.
fn connected_from(name: &str) -> *mut ShimmerLogAndStream {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("conformance/traces/logandstream/{name}.trace"));
    replay_calls(&std::fs::read_to_string(path).unwrap())
}

/// The calls of a trace's text, made to a new protocol and nothing checked.
fn replay_calls(trace: &str) -> *mut ShimmerLogAndStream {
    let p = shimmer_host_core_logandstream_new();
    for line in trace.lines().filter(|l| l.starts_with("call\t")) {
        let call: Vec<&str> = line.split('\t').collect();
        assert_eq!(make_call(p, &call), SHIMMER_OK, "{line}");
        drain(p);
    }
    p
}

/// a host asks the library for the LSL stream of a device it has connected, and for the
/// clock that stamps it.
#[test]
fn a_host_describes_the_lsl_stream_of_a_connected_device() {
    let fresh = shimmer_host_core_logandstream_new();
    assert!(unsafe {
        shimmer_host_core_logandstream_stream_describe(fresh, std::ptr::null(), std::ptr::null())
    }
    .is_null());
    assert!(unsafe {
        shimmer_host_core_logandstream_stream_describe(std::ptr::null_mut(), std::ptr::null(), std::ptr::null())
    }
    .is_null());
    unsafe { shimmer_host_core_logandstream_free(fresh) };

    let p = connected_from("shimmer3r_session");
    let d = unsafe { shimmer_host_core_logandstream_stream_describe(p, std::ptr::null(), std::ptr::null()) };
    assert!(!d.is_null());
    assert_eq!(
        text(shimmer_host_core_stream_description_name(d)),
        "Shimmer_2F31"
    );
    assert_eq!(
        text(shimmer_host_core_stream_description_type(d)),
        "Sensor_Data"
    );
    assert_eq!(
        text(shimmer_host_core_stream_description_source_id(d)),
        "E747AA7D2F31"
    );
    assert_eq!(shimmer_host_core_stream_description_nominal_rate(d), 51.2);
    let channels: Vec<(i32, String, String, String)> = (0
        ..shimmer_host_core_stream_description_channel_count(d))
        .map(|i| {
            (
                shimmer_host_core_stream_description_channel_index(d, i),
                text(shimmer_host_core_stream_description_channel_label(d, i)),
                text(shimmer_host_core_stream_description_channel_unit(d, i)),
                text(shimmer_host_core_stream_description_channel_type(d, i)),
            )
        })
        .collect();
    let want = [
        ("Clock 3_LSB", "Ticks", "Timestamp"),
        ("Accel_LN_X", "m/(s^2)", "Low-Noise Accelerometer"),
        ("Accel_LN_Y", "m/(s^2)", "Low-Noise Accelerometer"),
        ("Accel_LN_Z", "m/(s^2)", "Low-Noise Accelerometer"),
        ("Gyro_X", "deg/s", "Gyroscope"),
        ("Gyro_Y", "deg/s", "Gyroscope"),
        ("Gyro_Z", "deg/s", "Gyroscope"),
        ("Mag_X", "local_flux", "Magnetometer"),
        ("Mag_Y", "local_flux", "Magnetometer"),
        ("Mag_Z", "local_flux", "Magnetometer"),
        ("Battery", "mV", "Battery Voltage"),
        ("Batt_Percentage", "%", "Battery Voltage"),
    ];
    assert_eq!(channels.len(), want.len(), "{channels:?}");
    for ((index, label, unit, kind), (w_label, w_unit, w_kind)) in channels.iter().zip(want) {
        assert_eq!(
            (label.as_str(), unit.as_str(), kind.as_str()),
            (w_label, w_unit, w_kind)
        );
        // The stream's channel is the protocol's calibrated column of that name.
        assert_eq!(
            text(shimmer_host_core_logandstream_channel_name(p, *index as u32)),
            w_label
        );
        assert_eq!(shimmer_host_core_logandstream_channel_format(p, *index as u32), 0);
    }
    let acquisition: Vec<(String, String)> = (0
        ..shimmer_host_core_stream_description_acquisition_count(d))
        .map(|i| {
            (
                text(shimmer_host_core_stream_description_acquisition_key(d, i)),
                text(shimmer_host_core_stream_description_acquisition_value(d, i)),
            )
        })
        .collect();
    assert_eq!(
        acquisition,
        [
            ("manufacturer".to_string(), "Shimmer".to_string()),
            ("model".to_string(), "Shimmer3R GSR+ (SR48-8-1)".to_string()),
            ("serial_number".to_string(), "E747AA7D2F31".to_string()),
            ("firmware".to_string(), "LogAndStream v1.01.016".to_string()),
        ]
    );
    assert!(shimmer_host_core_stream_description_channel_label(d, 99).is_null());
    assert_eq!(
        shimmer_host_core_stream_description_channel_index(d, 99),
        -1
    );
    assert!(shimmer_host_core_stream_description_acquisition_key(d, 99).is_null());
    unsafe { shimmer_host_core_stream_description_free(d) };

    // A name or type that is not UTF-8 is refused, not taken for "not given".
    let bad = CString::new(vec![0xffu8, 0xfe]).unwrap();
    assert!(unsafe {
        shimmer_host_core_logandstream_stream_describe(p, bad.as_ptr(), std::ptr::null())
    }
    .is_null());
    assert!(unsafe {
        shimmer_host_core_logandstream_stream_describe(p, std::ptr::null(), bad.as_ptr())
    }
    .is_null());
    let (name, kind) = (CString::new("Lab").unwrap(), CString::new("EEG").unwrap());
    let d = unsafe { shimmer_host_core_logandstream_stream_describe(p, name.as_ptr(), kind.as_ptr()) };
    assert_eq!(text(shimmer_host_core_stream_description_name(d)), "Lab");
    assert_eq!(text(shimmer_host_core_stream_description_type(d)), "EEG");
    assert_eq!(
        text(shimmer_host_core_stream_description_source_id(d)),
        "E747AA7D2F31"
    );
    unsafe { shimmer_host_core_stream_description_free(d) };
    unsafe { shimmer_host_core_logandstream_free(p) };

    // A Shimmer3 too.
    let p = connected_from("shimmer3_session");
    let d = unsafe { shimmer_host_core_logandstream_stream_describe(p, std::ptr::null(), std::ptr::null()) };
    assert!(!d.is_null());
    assert!(
        text(shimmer_host_core_stream_description_acquisition_value(d, 1)).starts_with("Shimmer3 ")
    );
    unsafe { shimmer_host_core_stream_description_free(d) };
    unsafe { shimmer_host_core_logandstream_free(p) };
}

/// a unit whose configuration holds no MAC address (all zero, or blank: all ones) has no stream
/// until the host names it, because its stream could not be told from another such unit's.
#[test]
fn a_host_must_name_the_stream_of_a_device_with_no_mac() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("conformance/traces/logandstream/shimmer3r_session.trace");
    let trace = std::fs::read_to_string(path).unwrap();
    assert_eq!(trace.matches("e747aa7d2f31").count(), 1);
    for blank in ["000000000000", "ffffffffffff"] {
        let p = replay_calls(&trace.replace("e747aa7d2f31", blank));
        // The channel list is read, so only the MAC is missing.
        assert!(shimmer_host_core_logandstream_channel_count(p) > 0, "{blank}");
        assert!(
            unsafe {
                shimmer_host_core_logandstream_stream_describe(p, std::ptr::null(), std::ptr::null())
            }
            .is_null(),
            "{blank}"
        );
        let empty = CString::new("").unwrap();
        assert!(unsafe {
            shimmer_host_core_logandstream_stream_describe(p, empty.as_ptr(), std::ptr::null())
        }
        .is_null());
        let lab = CString::new("Lab").unwrap();
        let d = unsafe {
            shimmer_host_core_logandstream_stream_describe(p, lab.as_ptr(), std::ptr::null())
        };
        assert!(!d.is_null(), "{blank}");
        assert_eq!(text(shimmer_host_core_stream_description_name(d)), "Lab");
        assert_eq!(
            text(shimmer_host_core_stream_description_source_id(d)),
            "Lab"
        );
        unsafe { shimmer_host_core_stream_description_free(d) };
        unsafe { shimmer_host_core_logandstream_free(p) };
    }
}

/// the outlet's calls exist in every build; they open a stream only in one built with the
/// `lsl-outlet` feature (`cargo test --release --features lsl-outlet`).
#[test]
fn a_host_opens_an_lsl_outlet_for_a_described_stream_where_the_build_has_one() {
    let p = connected_from("shimmer3r_session");
    let d = unsafe { shimmer_host_core_logandstream_stream_describe(p, std::ptr::null(), std::ptr::null()) };
    assert!(!d.is_null());
    let channels = shimmer_host_core_stream_description_channel_count(d) as usize;
    let values = vec![1.5f64; channels];

    // None of these needs an outlet.
    assert!(unsafe { shimmer_host_core_lsl_outlet_open(std::ptr::null_mut()) }.is_null());
    assert_eq!(
        shimmer_host_core_lsl_outlet_has_consumers(std::ptr::null_mut()),
        0
    );
    assert_eq!(
        unsafe {
            shimmer_host_core_lsl_outlet_push(
                std::ptr::null_mut(),
                values.as_ptr(),
                channels as u32,
                0.0,
            )
        },
        -1
    );
    unsafe { shimmer_host_core_lsl_outlet_free(std::ptr::null_mut()) };

    // A name of its own, so no other run's outlet is mistaken for this one.
    let name = CString::new(format!("AbiOutlet_{}", std::process::id())).unwrap();
    let d2 = unsafe { shimmer_host_core_logandstream_stream_describe(p, name.as_ptr(), std::ptr::null()) };
    let o = unsafe { shimmer_host_core_lsl_outlet_open(d2) };
    if shimmer_host_core_lsl_outlet_available() == 0 {
        assert!(o.is_null());
        assert!(shimmer_host_core_lsl_local_clock().is_nan());
    } else {
        assert!(!o.is_null());
        assert!(shimmer_host_core_lsl_local_clock() > 0.0);
        assert_eq!(shimmer_host_core_lsl_outlet_has_consumers(o), 0);
        let now = shimmer_host_core_lsl_local_clock();
        assert_eq!(
            unsafe { shimmer_host_core_lsl_outlet_push(o, values.as_ptr(), channels as u32, now) },
            0
        );
        assert_eq!(
            unsafe {
                shimmer_host_core_lsl_outlet_push(o, values.as_ptr(), channels as u32 - 1, now)
            },
            -2
        );
        assert_eq!(
            unsafe { shimmer_host_core_lsl_outlet_push(o, std::ptr::null(), channels as u32, now) },
            -1
        );
        // A timestamp that is not finite is not a time, and neither is -1, which liblsl would replace
        // with one deduced from the last sample: refused, and nothing is published.
        for t in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            let pushed = unsafe { shimmer_host_core_lsl_outlet_push(o, values.as_ptr(), channels as u32, t) };
            assert_eq!(pushed, -1);
        }
        unsafe { shimmer_host_core_lsl_outlet_free(o) };
    }
    // The description is not consumed by opening.
    assert_eq!(
        text(shimmer_host_core_stream_description_type(d2)),
        "Sensor_Data"
    );
    unsafe {
        shimmer_host_core_stream_description_free(d2);
        shimmer_host_core_stream_description_free(d);
        shimmer_host_core_logandstream_free(p);
    }
}

/// the stream clock trace (`conformance/library-traces/lsl_stream_clock.trace`) replayed
/// through the C ABI as a binding replays it: every stamp, offset and drift to the last bit.
#[test]
fn the_stream_clock_trace_replays_through_the_c_abi() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("conformance/library-traces/lsl_stream_clock.trace");
    let text = std::fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("shimmer-host-core-stream-clock-trace	1"));
    let f = |h: &str| f64::from_bits(u64::from_str_radix(h, 16).unwrap());
    let bits = |v: f64| format!("{:016x}", v.to_bits());
    let mut clock = std::ptr::null_mut();
    let mut calls = 0;
    while let Some(line) = lines.next() {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields[0], "call", "{line}");
        calls += 1;
        match fields[1] {
            "new" | "newparams" => {
                unsafe { shimmer_host_core_stream_clock_free(clock) };
                clock = if fields[1] == "new" {
                    shimmer_host_core_stream_clock_new()
                } else {
                    let p: Vec<f64> = fields[2..9].iter().map(|h| f(h)).collect();
                    shimmer_host_core_stream_clock_new_with_params(p[0], p[1], p[2], p[3], p[4], p[5], p[6])
                };
                assert!(!clock.is_null());
            }
            "stamp" => {
                let got = shimmer_host_core_stream_clock_stamp(clock, f(fields[2]), f(fields[3]));
                let want: Vec<&str> = lines.next().unwrap().split('\t').collect();
                assert_eq!(want[0], "stamp");
                assert_eq!(bits(got), want[1], "stamp, call {calls}");
                assert_eq!(bits(shimmer_host_core_stream_clock_offset(clock)), want[2], "offset, call {calls}");
                assert_eq!(bits(shimmer_host_core_stream_clock_drift_ppm(clock)), want[3], "drift, call {calls}");
                assert_eq!(shimmer_host_core_stream_clock_warmed_up(clock).to_string(), want[4], "warmed up, call {calls}");
            }
            "latency" => {
                // A binding takes milliseconds, and the ABI seconds.
                assert_eq!(shimmer_host_core_stream_clock_set_latency(clock, f(fields[2]) / 1000.0), 0);
                let want: Vec<&str> = lines.next().unwrap().split('\t').collect();
                assert_eq!(want[0], "latency");
                assert_eq!(bits(shimmer_host_core_stream_clock_latency(clock) * 1000.0), want[1], "latency, call {calls}");
            }
            "reset" => {
                shimmer_host_core_stream_clock_reset(clock);
                let want: Vec<&str> = lines.next().unwrap().split('\t').collect();
                assert_eq!(want[0], "reset");
                assert_eq!(bits(shimmer_host_core_stream_clock_offset(clock)), want[1]);
                assert_eq!(bits(shimmer_host_core_stream_clock_drift_ppm(clock)), want[2]);
                assert_eq!(shimmer_host_core_stream_clock_warmed_up(clock).to_string(), want[3]);
            }
            other => panic!("unknown call {other}"),
        }
    }
    unsafe { shimmer_host_core_stream_clock_free(clock) };
    assert!(calls > 1000, "{calls}");
}

#[test]
fn a_host_stamps_samples_through_the_c_abi_as_the_core_does() {
    use shimmer_host_core::common::lsl::StreamClock;
    let c = shimmer_host_core_stream_clock_new();
    let mut want = StreamClock::default();
    assert!(shimmer_host_core_stream_clock_offset(c).is_nan());
    for k in 0..4000 {
        // 128 Hz in bursts of 4, 25 ms late and a little jittery.
        let device = 12.5 + f64::from(k) / 128.0;
        let arrival =
            5000.0 + f64::from(k - k % 4) / 128.0 + 0.025 + f64::from((k * 37) % 11) * 0.002;
        let got = shimmer_host_core_stream_clock_stamp(c, device, arrival);
        assert_eq!(got.to_bits(), want.stamp(device, arrival).to_bits(), "{k}");
        assert!(got <= arrival);
    }
    assert_eq!(
        shimmer_host_core_stream_clock_drift_ppm(c).to_bits(),
        want.drift_ppm().to_bits()
    );
    assert_eq!(
        shimmer_host_core_stream_clock_offset(c).to_bits(),
        want.offset().unwrap().to_bits()
    );
    shimmer_host_core_stream_clock_reset(c);
    assert!(shimmer_host_core_stream_clock_offset(c).is_nan());
    assert_eq!(shimmer_host_core_stream_clock_drift_ppm(c), 0.0);
    // A time that is not a number teaches it nothing.
    assert!(shimmer_host_core_stream_clock_stamp(c, f64::NAN, 1.0).is_nan());
    assert!(shimmer_host_core_stream_clock_stamp(c, 1.0, f64::INFINITY).is_nan());
    assert!(shimmer_host_core_stream_clock_offset(c).is_nan());
    unsafe { shimmer_host_core_stream_clock_free(c) };

    assert!(
        shimmer_host_core_stream_clock_new_with_params(0.0, 1.0, 10.0, 30.0, 5e-4, 1e-3, 1.0).is_null()
    );
    assert!(
        shimmer_host_core_stream_clock_new_with_params(60.0, f64::NAN, 10.0, 30.0, 5e-4, 1e-3, 1.0)
            .is_null()
    );
    assert!(
        shimmer_host_core_stream_clock_new_with_params(60.0, 1.0, 10.0, 30.0, -1.0, 1e-3, 1.0).is_null()
    );
    let c = shimmer_host_core_stream_clock_new_with_params(60.0, 1.0, 10.0, 30.0, 0.0, 0.0, 0.0);
    assert!(!c.is_null());
    assert_eq!(shimmer_host_core_stream_clock_warmed_up(c), 1); // no warm-up: always
    assert!(
        shimmer_host_core_stream_clock_new_with_params(60.0, 1.0, 10.0, 30.0, 0.0, 0.0, -1.0)
            .is_null()
    );
    unsafe { shimmer_host_core_stream_clock_free(c) };
    // Settings that cannot fit are refused: a span longer than the window, a baseline longer than the
    // span, a block longer than the window, too many blocks in it, a drift of 1 or more.
    for p in [
        [60.0, 1.0, 10.0, 90.0, 5e-4, 1e-3, 1.0],
        [60.0, 1.0, 40.0, 30.0, 5e-4, 1e-3, 1.0],
        [60.0, 90.0, 10.0, 30.0, 5e-4, 1e-3, 1.0],
        [60.0, 1e-6, 10.0, 30.0, 5e-4, 1e-3, 1.0],
        [60.0, 1.0, 10.0, 30.0, 1.0, 1e-3, 1.0],
    ] {
        assert!(
            shimmer_host_core_stream_clock_new_with_params(p[0], p[1], p[2], p[3], p[4], p[5], p[6])
                .is_null(),
            "{p:?}"
        );
    }

    // Null handles are refused, not dereferenced.
    assert!(shimmer_host_core_stream_clock_stamp(std::ptr::null_mut(), 1.0, 2.0).is_nan());
    assert!(shimmer_host_core_stream_clock_drift_ppm(std::ptr::null_mut()).is_nan());
    assert_eq!(shimmer_host_core_stream_clock_warmed_up(std::ptr::null_mut()), -1);
    shimmer_host_core_stream_clock_reset(std::ptr::null_mut());
    unsafe { shimmer_host_core_stream_clock_free(std::ptr::null_mut()) };
    assert_eq!(
        shimmer_host_core_stream_description_channel_count(std::ptr::null_mut()),
        0
    );
}

#[test]
fn the_clock_offset_is_set_on_the_clock_and_refused_when_wrong() {
    let c = shimmer_host_core_stream_clock_new();
    assert_eq!(shimmer_host_core_stream_clock_latency(c), 0.0);
    assert_eq!(shimmer_host_core_stream_clock_set_latency(c, 0.0169), 0);
    assert_eq!(shimmer_host_core_stream_clock_latency(c), 0.0169);
    for bad in [-0.5, f64::NAN, f64::INFINITY, 11.0] {
        assert_eq!(
            shimmer_host_core_stream_clock_set_latency(c, bad),
            -2,
            "{bad}"
        );
    }
    assert_eq!(
        shimmer_host_core_stream_clock_latency(c),
        0.0169,
        "a refused offset changes nothing"
    );
    let stamp = shimmer_host_core_stream_clock_stamp(c, 100.0, 100.04);
    assert!((stamp - (100.04 - 0.0169)).abs() < 1e-12, "{stamp}");
    assert!((shimmer_host_core_stream_clock_offset(c) - (0.04 - 0.0169)).abs() < 1e-12);
    shimmer_host_core_stream_clock_reset(c);
    assert_eq!(
        shimmer_host_core_stream_clock_latency(c),
        0.0169,
        "a reset keeps it"
    );
    unsafe { shimmer_host_core_stream_clock_free(c) };

    assert_eq!(
        shimmer_host_core_stream_clock_set_latency(std::ptr::null_mut(), 0.001),
        -1
    );
    assert!(shimmer_host_core_stream_clock_latency(std::ptr::null_mut()).is_nan());
}
