//! The Verisense BLE message (DEV-1381): the header's command and property, the messages a host
//! sends, the CRC-16/CCITT and the data response's CRC check, and the joining of a message split
//! across notifications.
//!
//! Checked against the Java driver: tests/data/java_verisense_messages.txt, from
//! tools/java-reference/VerisenseMessageReference.java (VerisenseMessage, CRC16CCITT, the bytes
//! each VerisenseProtocolByteCommunication call writes, and notifications passed through that
//! class's own listener). The cases after those come from other hosts' tests, run here against the
//! Java's rules.

mod common;

use std::collections::BTreeMap;

use common::repo_text;
use shimmer_logandstream::verisense::message::*;
use shimmer_logandstream::verisense::payloads::TimePayload;

const REFERENCE: &str = "tests/data/java_verisense_messages.txt";

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_string();
    }
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// The reference's lines of one kind, split on spaces, the kind dropped.
fn lines(kind: &str) -> Vec<Vec<String>> {
    let found: Vec<Vec<String>> = repo_text(REFERENCE)
        .lines()
        .filter(|l| l.split(' ').next() == Some(kind))
        .map(|l| l.split(' ').skip(1).map(str::to_string).collect())
        .collect();
    assert!(!found.is_empty(), "no {} lines", kind);
    found
}

/// A Rust name as the Java spells it: NackBadHeaderCommand is NACK_BAD_HEADER_COMMAND.
fn java_name<T: std::fmt::Debug>(value: T) -> String {
    let mut name = String::new();
    for (i, c) in format!("{:?}", value).chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            name.push('_');
        }
        name.push(c.to_ascii_uppercase());
    }
    name
}

fn byte(s: &str) -> u8 {
    u8::from_str_radix(s, 16).unwrap()
}

#[test]
fn the_commands_and_properties_are_the_java_drivers() {
    let commands = lines("COMMAND");
    assert_eq!(commands.len(), Command::ALL.len());
    for f in &commands {
        let c = Command::ALL
            .into_iter()
            .find(|c| java_name(*c) == f[0])
            .unwrap_or_else(|| panic!("no command {}", f[0]));
        assert_eq!(c.mask(), byte(&f[1]), "{}", f[0]);
    }
    let properties = lines("PROPERTY");
    assert_eq!(properties.len(), Property::ALL.len());
    for f in &properties {
        let p = Property::ALL
            .into_iter()
            .find(|p| java_name(*p) == f[0])
            .unwrap_or_else(|| panic!("no property {}", f[0]));
        assert_eq!(p.mask(), byte(&f[1]), "{}", f[0]);
        let expected: BTreeMap<&str, u8> = f[2..]
            .iter()
            .map(|kv| kv.split_once('=').unwrap())
            .map(|(k, v)| (k, byte(v)))
            .collect();
        let got: BTreeMap<&str, u8> = [
            ("read", header(Command::Read, p)),
            ("write", header(Command::Write, p)),
            ("response", header(Command::Response, p)),
            ("ack", header(Command::Ack, p)),
            ("nack", header(Command::NackGeneric, p)),
            ("acknextstage", header(Command::AckNextStage, p)),
        ]
        .into();
        assert_eq!(got, expected, "{}", f[0]);
    }
}

#[test]
fn a_header_names_the_command_and_property_the_java_driver_looks_up() {
    for f in lines("LOOKUPCOMMAND") {
        let nibble = byte(&f[0]);
        for other in 0..16 {
            let c = Command::of_header(nibble | other).map(java_name);
            assert_eq!(
                c.as_deref().unwrap_or("-"),
                f[1],
                "0x{:02x}",
                nibble | other
            );
        }
    }
    for f in lines("LOOKUPPROPERTY") {
        let nibble = byte(&f[0]);
        for other in 0..16 {
            let p = Property::of_header(other << 4 | nibble).map(java_name);
            assert_eq!(
                p.as_deref().unwrap_or("-"),
                f[1],
                "0x{:02x}",
                other << 4 | nibble
            );
        }
    }
}

#[test]
fn the_debug_modes_and_streaming_commands_are_the_java_drivers() {
    let ours = [
        (
            "FLASH_LOOKUP_TABLE_READ",
            debug_mode::FLASH_LOOKUP_TABLE_READ,
        ),
        ("RWC_SCHEDULE_READ", debug_mode::RWC_SCHEDULE_READ),
        (
            "ERASE_OPERATIONAL_CONFIG",
            debug_mode::ERASE_OPERATIONAL_CONFIG,
        ),
        (
            "ERASE_PRODUCTION_CONFIG",
            debug_mode::ERASE_PRODUCTION_CONFIG,
        ),
        ("CLEAR_PENDING_EVENTS", debug_mode::CLEAR_PENDING_EVENTS),
        ("ERASE_FLASH_AND_LOOKUP", debug_mode::ERASE_FLASH_AND_LOOKUP),
        ("TRANSFER_LOOP", debug_mode::TRANSFER_LOOP),
        ("MAX86XXX_LED_TEST", debug_mode::MAX86XXX_LED_TEST),
        (
            "CHECK_PAYLOADS_FOR_CRC_ERRORS",
            debug_mode::CHECK_PAYLOADS_FOR_CRC_ERRORS,
        ),
        ("EVENT_LOG", debug_mode::EVENT_LOG),
        ("RECORD_BUFFER_DETAILS", debug_mode::RECORD_BUFFER_DETAILS),
    ];
    let java: BTreeMap<String, u8> = lines("DEBUGMODE")
        .into_iter()
        .map(|f| (f[0].clone(), byte(&f[1])))
        .collect();
    let ours: BTreeMap<String, u8> = ours.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    assert_eq!(ours, java);

    let java: BTreeMap<String, u8> = lines("STREAMINGCOMMAND")
        .into_iter()
        .map(|f| (f[0].clone(), byte(&f[1])))
        .collect();
    let ours: BTreeMap<String, u8> = [
        ("STREAMING_START".to_string(), STREAMING_START),
        ("STREAMING_STOP".to_string(), STREAMING_STOP),
    ]
    .into();
    assert_eq!(ours, java);
}

#[test]
fn messages_are_built_as_the_java_driver_builds_them() {
    for f in lines("ENCODE") {
        assert_eq!(hex(&encode(byte(&f[0]), &unhex(&f[1]))), f[2], "{:?}", f);
    }
    // Long payloads: the length keeps its low 16 bits.
    for f in lines("ENCODEHEAD") {
        let n: usize = f[1].parse().unwrap();
        let payload: Vec<u8> = (0..n).map(|i| (i * 7) as u8).collect();
        let m = encode(byte(&f[0]), &payload);
        assert_eq!(hex(&m[..3]), f[2], "{:?}", f);
        assert_eq!(m.len().to_string(), f[3]);
        assert_eq!(&m[3..], &payload[..]);
    }
}

#[test]
fn every_request_is_the_bytes_the_java_driver_writes() {
    let production_config = &unhex("330d005a985801260918400101025b00")[3..];
    let operational_config = &unhex(
        "3448005a970002003020007f00000000000000800000000000000000000000000003f4183c000a0f00183c000a0f00183c000a0f0017ffffffff3c000e00006328cccc1e000a0000000001",
    )[3..];
    let ours: Vec<(&str, Vec<u8>)> = vec![
        ("readStatus", read_status()),
        ("readTime", read_time()),
        ("readLoggedData", read_logged_data()),
        ("writeLoggedDataAck", write_logged_data_ack()),
        ("writeLoggedDataNack", write_logged_data_nack()),
        (
            "writeProductionConfig",
            write_production_config(production_config),
        ),
        ("readProductionConfig", read_production_config()),
        ("readOperationalConfig", read_operational_config()),
        (
            "writeOperationalConfig",
            write_operational_config(operational_config),
        ),
        ("writeDisconnectDeviceSide", write_disconnect_device_side()),
        ("readRwcSchedule", read_rwc_schedule()),
        ("readFlashLookupTable", read_flash_lookup_table()),
        ("readSensorEventLog", read_sensor_event_log()),
        (
            "writeEraseProductionConfiguration",
            write_erase_production_configuration(),
        ),
        (
            "writeEraseOperationalConfiguration",
            write_erase_operational_configuration(),
        ),
        ("writeClearPendingEvents", write_clear_pending_events()),
        ("eraseDataTask", write_erase_logged_data()),
        ("writeEraseLoggedData", write_erase_logged_data()),
        ("readRecordBufferDetails", read_record_buffer_details()),
        ("startStreaming", start_streaming()),
        ("stopStreaming", stop_streaming()),
    ];
    let mut java: Vec<(String, String)> = Vec::new();
    for f in lines("REQUEST") {
        // "startStreaming stopStreaming": the two calls in turn, one line for each write.
        let calls = &f[..f.len() - 1];
        let call = if calls.len() == 1 {
            calls[0].clone()
        } else {
            let seen = java.iter().filter(|(c, _)| calls.contains(c)).count();
            calls[seen].clone()
        };
        java.push((call, f[f.len() - 1].clone()));
    }
    assert_eq!(java.len(), ours.len());
    for (call, bytes) in &java {
        let (_, mine) = ours
            .iter()
            .find(|(c, _)| c == call)
            .unwrap_or_else(|| panic!("no request for {}", call));
        assert_eq!(&hex(mine), bytes, "{}", call);
    }

    let f = &lines("REQUESTHEAD")[0];
    assert_eq!(f[0], "writeTime");
    let m = write_time(1_790_960_012_345);
    assert_eq!(hex(&m[..3]), f[1]);
    assert_eq!(m.len().to_string(), f[2]);
}

#[test]
fn write_time_writes_the_time_payload_the_java_driver_makes() {
    for f in lines("SETTIME") {
        let ms = common::java_double(&f[0]);
        let message = f[4].strip_prefix("message=").unwrap();
        // writeTime passes System.currentTimeMillis(), a whole number of milliseconds.
        if ms.fract() == 0.0 && ms.abs() < 9e15 {
            assert_eq!(hex(&write_time(ms as i64)), message, "{}", f[0]);
        }
        let payload = TimePayload::from_ms(ms).bytes();
        assert_eq!(hex(&encode(0x25, &payload)), message, "{}", f[0]);
    }
}

#[test]
fn the_crc_is_the_java_drivers() {
    for f in lines("CRC") {
        assert_eq!(
            format!("{:04x}", crc16_ccitt(&unhex(&f[0]))),
            f[1],
            "{}",
            f[0]
        );
    }
}

#[test]
fn a_data_payload_passes_the_crc_check_as_the_java_drivers() {
    for f in lines("CRCCHECK") {
        let expected = match f[1].as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None, // ERROR NegativeArraySizeException: under two bytes
        };
        assert_eq!(crc_check(&unhex(&f[0])), expected, "{}", f[0]);
    }
}

#[test]
fn a_data_response_has_the_payload_index_the_java_driver_takes() {
    for f in lines("PAYLOADINDEX") {
        let mut a = MessageAssembler::new();
        let mut last = Received::Incomplete;
        for notification in f[0].split(',') {
            last = a.push(&unhex(notification), 1000);
        }
        let Received::Complete(m) = last else {
            panic!("{} did not complete", f[0]);
        };
        let index = m.payload_index().map_or(-1, i64::from);
        assert_eq!(index.to_string(), f[1], "{}", f[0]);
    }
}

#[test]
fn a_message_expires_when_the_java_driver_lets_it() {
    // A fragment that cannot start a message: appended while the message is alive, dropped once
    // it has expired.
    for f in lines("EXPIRED") {
        let last: u64 = f[0].parse().unwrap();
        let now: u64 = f[1].parse().unwrap();
        let mut a = MessageAssembler::new();
        assert_eq!(
            a.push(&[0x31, 0x04, 0x00, 0x01], 1000),
            Received::Incomplete
        );
        if last == 2500 {
            assert_eq!(a.push(&[0x02], 2500), Received::Incomplete);
        }
        let before = a.in_progress().unwrap().2;
        let result = a.push(&[0x03], now);
        let expired = result == Received::Dropped;
        assert_eq!(expired.to_string(), f[2], "{:?}", f);
        let after = a.in_progress().unwrap().2;
        assert_eq!(after, if expired { before } else { before + 1 });
    }
}

#[test]
fn notifications_are_joined_as_the_java_listener_joins_them() {
    let mut scenarios: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    for f in lines("STEP") {
        match scenarios.last_mut() {
            Some((name, steps)) if *name == f[0] => steps.push(f),
            _ => scenarios.push((f[0].clone(), vec![f])),
        }
    }
    assert!(scenarios.len() > 20);
    for (name, steps) in scenarios {
        let mut a = MessageAssembler::new();
        let mut now = 1000;
        for f in steps {
            now += f[2].parse::<u64>().unwrap();
            let result = match a.push(&unhex(&f[3]), now) {
                Received::Complete(m) => format!("COMPLETE {:02x} {}", m.header, hex(&m.payload)),
                Received::Incomplete => "INCOMPLETE".to_string(),
                Received::Dropped => "DROPPED".to_string(),
            };
            let state = a.in_progress().map_or("-".to_string(), |(h, length, got)| {
                format!("{:02x}/{}/{}", h, length, got)
            });
            let java = f[4..].join(" ");
            assert_eq!(
                format!("{} {}", result, state),
                java,
                "{} step {}",
                name,
                f[1]
            );
        }
    }
}

// The cases from other hosts' tests, against the Java's rules.

#[test]
fn the_crc_of_123456789_is_0x29b1() {
    assert_eq!(crc16_ccitt(b"123456789"), 0x29B1);
}

#[test]
fn the_crc_of_no_bytes_is_the_initial_value() {
    assert_eq!(crc16_ccitt(&[]), 0xFFFF);
}

#[test]
fn payloads_one_bit_apart_have_different_crcs() {
    assert_ne!(
        crc16_ccitt(&[0x00, 0x01, 0x02]),
        crc16_ccitt(&[0x00, 0x01, 0x03])
    );
}

fn with_crc(data: &[u8]) -> Vec<u8> {
    let mut p = data.to_vec();
    p.extend_from_slice(&crc16_ccitt(data).to_le_bytes());
    p
}

#[test]
fn a_payload_with_its_crc_after_it_passes_the_check() {
    assert_eq!(
        crc_check(&with_crc(&[0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01])),
        Some(true)
    );
}

#[test]
fn a_corrupted_payload_fails_the_check() {
    let mut p = with_crc(&[0x01, 0x02, 0x03, 0x04]);
    p[1] ^= 0xFF;
    assert_eq!(crc_check(&p), Some(false));
}

#[test]
fn a_header_holds_the_command_and_the_property() {
    let h = header(Command::Write, Property::FwDebug);
    assert_eq!(h, 0x29);
    assert_eq!(Command::of_header(h), Some(Command::Write));
    assert_eq!(Property::of_header(h), Some(Property::FwDebug));
}

#[test]
fn acks_and_nacks_are_each_their_own_command() {
    // The Java driver groups no commands: a reply waited for must have the command expected,
    // ACK (0x40) for a write. ACK_NEXT_STAGE is the host's reply to a data response, not an ACK.
    assert_eq!(Command::of_header(0x45), Some(Command::Ack));
    assert_eq!(Command::of_header(0x82), Some(Command::AckNextStage));
    assert_ne!(Command::AckNextStage, Command::Ack);
    assert_eq!(Command::of_header(0x75), Some(Command::NackGeneric));
    assert_eq!(
        Command::of_header(0x55),
        Some(Command::NackBadHeaderCommand)
    );
    assert_eq!(
        Command::of_header(0x65),
        Some(Command::NackBadHeaderProperty)
    );
    assert_eq!(Command::of_header(0x35), Some(Command::Response));
}

#[test]
fn a_message_with_a_payload_is_built_and_received() {
    let m = encode(
        header(Command::Write, Property::FwDebug),
        &[debug_mode::CLEAR_PENDING_EVENTS],
    );
    assert_eq!(m, [0x29, 0x01, 0x00, 0x09]);
    assert_eq!(m, write_clear_pending_events());
    let Received::Complete(received) = MessageAssembler::new().push(&m, 0) else {
        panic!("not complete");
    };
    assert_eq!(received.command(), Some(Command::Write));
    assert_eq!(received.property(), Some(Property::FwDebug));
    assert_eq!(received.payload, [0x09]);
}

#[test]
fn a_message_without_a_payload_is_its_header_and_a_zero_length() {
    assert_eq!(
        encode(header(Command::Read, Property::Data), &[]),
        [0x12, 0x00, 0x00]
    );
    assert_eq!(read_logged_data(), [0x12, 0x00, 0x00]);
}

#[test]
fn a_message_shorter_than_its_length_waits_for_the_rest() {
    // The Java does not refuse it: the rest may come in the next notification.
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&[0x39, 0x02, 0x00, 0xAA], 0), Received::Incomplete);
    assert_eq!(a.in_progress(), Some((0x39, 2, 1)));
}

#[test]
fn a_stream_message_has_header_0x3a() {
    assert_eq!(header(Command::Response, Property::Streaming), 0x3A);
}

/// A stream message: sensor ID, three tick bytes, samples, then a CRC.
fn stream_message(samples: &[u8]) -> Vec<u8> {
    encode(0x3A, &with_crc(samples))
}

const SAMPLE: [u8; 10] = [0x06, 0x10, 0x20, 0x30, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06];

#[test]
fn a_stream_message_in_one_notification_is_complete() {
    let m = stream_message(&SAMPLE);
    let Received::Complete(received) = MessageAssembler::new().push(&m, 0) else {
        panic!("not complete");
    };
    // The payload is the sample with its CRC.
    assert_eq!(received.payload[0], 0x06);
    assert_eq!(received.payload.len(), SAMPLE.len() + 2);
}

#[test]
fn a_stream_message_without_its_end_is_incomplete_and_a_notification_under_three_bytes_is_dropped()
{
    let m = stream_message(&SAMPLE);
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&m[..m.len() - 1], 0), Received::Incomplete);
    // The Java cannot read the length from fewer than three bytes, and drops them.
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&[], 0), Received::Dropped);
    assert_eq!(a.push(&[0x3A, 0x06], 0), Received::Dropped);
    assert_eq!(a.in_progress(), None);
}

#[test]
fn a_message_with_no_property_is_not_a_stream_message_and_jams_the_receiver() {
    // Header 0x40: ACK with no property. The Java listener throws printing it, keeps it, and so
    // drops what follows until two seconds pass.
    let mut m = stream_message(&SAMPLE);
    m[0] = 0x40;
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&m, 0), Received::Dropped);
    assert_eq!(a.push(&stream_message(&SAMPLE), 100), Received::Dropped);
    assert_eq!(a.push(&stream_message(&SAMPLE), 2000), Received::Dropped);
    assert!(matches!(
        a.push(&stream_message(&SAMPLE), 4001),
        Received::Complete(_)
    ));
}

#[test]
fn a_large_stream_message_is_joined_from_244_byte_notifications() {
    let mut samples = vec![0u8; 1791];
    samples[0] = 0x06;
    for (i, b) in samples.iter_mut().enumerate().skip(1) {
        *b = (i * 7) as u8;
    }
    let m = stream_message(&samples);
    assert_eq!(m.len(), 3 + 1793);
    let mut a = MessageAssembler::new();
    let chunks: Vec<&[u8]> = m.chunks(244).collect();
    for chunk in &chunks[..chunks.len() - 1] {
        assert_eq!(a.push(chunk, 0), Received::Incomplete);
    }
    let Received::Complete(received) = a.push(chunks[chunks.len() - 1], 0) else {
        panic!("not complete");
    };
    assert_eq!(received.payload[0], 0x06);
    assert_eq!(received.payload, with_crc(&samples));
}

#[test]
fn payload_bytes_equal_to_the_header_are_payload() {
    let m = stream_message(&[0x06, 0x3A, 0x3A, 0x3A, 0x3A, 0x3A]);
    assert!(matches!(
        MessageAssembler::new().push(&m, 0),
        Received::Complete(_)
    ));
}

#[test]
fn back_to_back_stream_messages_are_joined_one_notification_each() {
    let first = stream_message(&[0x06, 0x01, 0x02, 0x03, 0xAA, 0xBB]);
    let second = stream_message(&[0x01, 0x04, 0x05, 0x06, 0xCC]);
    let mut a = MessageAssembler::new();
    let Received::Complete(one) = a.push(&first, 0) else {
        panic!("first not complete");
    };
    let Received::Complete(two) = a.push(&second, 0) else {
        panic!("second not complete");
    };
    assert_eq!((one.payload[0], two.payload[0]), (0x06, 0x01));
    // Both in one notification: the Java takes the first's length and drops the notification.
    let both = [first, second].concat();
    assert_eq!(MessageAssembler::new().push(&both, 0), Received::Dropped);
}

#[test]
fn a_message_cut_short_waits_for_the_rest() {
    let m = stream_message(&SAMPLE);
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&m[..m.len() - 3], 0), Received::Incomplete);
    let Received::Complete(received) = a.push(&m[m.len() - 3..], 10) else {
        panic!("not complete");
    };
    assert_eq!(received.payload[0], 0x06);
}

#[test]
fn a_reply_in_one_notification_is_received_whole() {
    let payload = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
    let m = encode(header(Command::Response, Property::Time), &payload);
    assert_eq!(
        MessageAssembler::new().push(&m, 0),
        Received::Complete(Message {
            header: 0x35,
            payload: payload.to_vec()
        })
    );
}

#[test]
fn a_reply_split_after_its_length_is_joined() {
    let payload = [0xDE, 0xAD, 0xBE, 0xEF];
    let m = encode(header(Command::Response, Property::Time), &payload);
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&m[..3], 0), Received::Incomplete);
    assert_eq!(
        a.push(&m[3..], 0),
        Received::Complete(Message {
            header: 0x35,
            payload: payload.to_vec()
        })
    );
}

#[test]
fn a_stream_message_in_5_byte_notifications_is_joined() {
    let m = unhex(concat!(
        "3ac60002b4001690ff60ff10f0a0ff60ffe0efb0ff90ffe0efb0ff80ff00f0d0ff70ff00f0d0ff80fff0efb0ff",
        "b0ff10f080ff80ffe0efb0ff70fff0efa0ff80ff00f0d0ff60fff0efa0ff60ff20f090ff60fff0efe0ff60ff10",
        "f0a0ff90ff10f0c0ff90ff00f0c0ff90ff10f0b0ff60ff00f0a0ff70fff0efe0ff70ff10f0a0ff60ff00f0b0ff",
        "a0ffd0efb0ff70ff00f0b0ff80ff20f0d0ff70ffd0efa0ff70fff0efa0ff70ff20f0a0ff70ff00f090ff70fff0",
        "efd0ffa0ff00f0a0ff50ff10f0b0ff90ff20f05cf1",
    ));
    let mut a = MessageAssembler::new();
    let mut received = Vec::new();
    for chunk in m.chunks(5) {
        if let Received::Complete(message) = a.push(chunk, 0) {
            received.push(message);
        }
    }
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].header, 0x3A);
    assert_eq!(received[0].payload, &m[3..]);
}

#[test]
fn the_requests_are_those_another_host_sends() {
    assert_eq!(read_status(), [0x11, 0x00, 0x00]);
    assert_eq!(read_logged_data(), [0x12, 0x00, 0x00]);
    assert_eq!(start_streaming(), [0x2A, 0x01, 0x00, 0x01]);
    assert_eq!(stop_streaming(), [0x2A, 0x01, 0x00, 0x02]);
    assert_eq!(read_production_config(), [0x13, 0x00, 0x00]);
    assert_eq!(read_operational_config(), [0x14, 0x00, 0x00]);
    assert_eq!(read_time(), [0x15, 0x00, 0x00]);
    assert_eq!(
        encode(header(Command::Read, Property::PendingEvents), &[]),
        [0x17, 0x00, 0x00]
    );
    assert_eq!(read_sensor_event_log(), [0x29, 0x01, 0x00, 0x10]);
}

#[test]
fn an_operational_configuration_reply_gives_its_bytes() {
    let config: [u8; 72] = [
        90, 151, 0, 0, 0, 48, 32, 0, 127, 0, 216, 15, 0, 0, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 3, 244, 24, 12, 3, 10, 15, 0, 24, 12, 3, 10, 15, 0, 24, 12, 3, 10, 15, 0, 255,
        255, 0, 0, 0, 0, 0, 0, 0, 0, 99, 40, 204, 204, 30, 0, 10, 0, 0, 0, 0, 1,
    ];
    let reply = [&[52, 72, 0][..], &config].concat();
    let Received::Complete(m) = MessageAssembler::new().push(&reply, 0) else {
        panic!("not complete");
    };
    assert_eq!(m.command(), Some(Command::Response));
    assert_eq!(m.property(), Some(Property::ConfigOper));
    assert_eq!(m.payload, config);
}

#[test]
fn the_first_two_bytes_of_a_data_response_are_its_payload_index() {
    let m = Message {
        header: header(Command::Response, Property::Data),
        payload: vec![0x34, 0x12],
    };
    assert_eq!(m.payload_index(), Some(0x1234));
}
