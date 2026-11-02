//! The Verisense BLE message (DEV-1381): the header's command and property, the messages a host
//! sends, the CRC-16/CCITT and the data response's CRC check, and the joining of the messages a
//! device sends from the notifications they arrive in.
//!
//! Checked against the Java driver: tests/data/java_verisense_messages.txt, from
//! tools/java-reference/VerisenseMessageReference.java (VerisenseMessage, CRC16CCITT, the bytes
//! each VerisenseProtocolByteCommunication call writes, and notifications passed through that
//! class's own listener). Where the Java is wrong or silent the library follows the Verisense
//! firmware (verisense-firmware at ac5274f0d: docs/VERISENSE_COMMUNICATION_PROTOCOL.md,
//! Includes/ASM_common_source/Data_payload_parse/asm_payload_parse.c and .h): each such departure
//! is asserted against the firmware, and the Java's own result is kept beside it. The cases after
//! those come from other hosts' tests.

mod common;

use std::collections::BTreeMap;

use common::repo_text;
use shimmer_logandstream::verisense::message::*;
use shimmer_logandstream::verisense::payloads::TimePayload;
use shimmer_logandstream::verisense::FirmwareVersion;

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

/// The messages a push gave.
fn messages(received: &[Received]) -> Vec<Message> {
    received
        .iter()
        .filter_map(|r| match r {
            Received::Message(m) => Some(m.clone()),
            Received::Dropped(_) => None,
        })
        .collect()
}

/// A push's result as the tests below write it: each message and each skip, then the message in
/// progress.
fn step(a: &MessageAssembler, received: &[Received]) -> String {
    let given: Vec<String> = received
        .iter()
        .map(|r| match r {
            Received::Message(m) => format!("MESSAGE {:02x} {}", m.header, hex(&m.payload)),
            Received::Dropped(n) => format!("DROPPED {}", n),
        })
        .collect();
    let state = a.in_progress().map_or("-".to_string(), |(h, length, got)| {
        format!("{:02x}/{}/{}", h, length, got)
    });
    let given = if given.is_empty() {
        "-".to_string()
    } else {
        given.join("; ")
    };
    format!("{} | {}", given, state)
}

#[test]
fn the_commands_and_properties_are_the_java_drivers_and_the_firmwares() {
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
    // The firmware's since (asm_payload_parse.h): CMD_AR_STATUS2, CMD_AR_CFG_CALIB, CMD_AR_CHARGE.
    let firmware_only = [
        (Property::Status2, 0x0C),
        (Property::Calibration, 0x0D),
        (Property::ChargeControl, 0x0E),
    ];
    assert_eq!(properties.len() + firmware_only.len(), Property::ALL.len());
    for (p, mask) in firmware_only {
        assert_eq!(p.mask(), mask);
        assert!(!properties.iter().any(|f| f[0] == java_name(p)));
    }
}

#[test]
fn a_header_names_the_command_and_property_the_firmware_has() {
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
        // The Java has no property for 0xC-0xE, which the firmware has added since.
        let expected = match nibble {
            0x0C => "STATUS2",
            0x0D => "CALIBRATION",
            0x0E => "CHARGE_CONTROL",
            _ => f[1].as_str(),
        };
        if (0x0C..=0x0E).contains(&nibble) {
            assert_eq!(f[1], "-", "the Java's for 0x{:x}", nibble);
        }
        for other in 0..16 {
            let p = Property::of_header(other << 4 | nibble).map(java_name);
            assert_eq!(
                p.as_deref().unwrap_or("-"),
                expected,
                "0x{:02x}",
                other << 4 | nibble
            );
        }
    }
}

#[test]
fn the_debug_modes_and_streaming_commands_are_the_java_drivers_and_the_firmwares() {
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
    // The firmware's BLE link reads (asm_payload_parse.h DEBUG_BLE_LINK_PARAMS_READ and
    // DEBUG_BLE_LINK_OPTIMIZE), which the Java has not.
    assert_eq!(debug_mode::BLE_LINK_PARAMS_READ, 0x16);
    assert_eq!(debug_mode::BLE_LINK_OPTIMIZE, 0x17);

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
            write_production_config(production_config).unwrap(),
        ),
        ("readProductionConfig", read_production_config()),
        ("readOperationalConfig", read_operational_config()),
        (
            "writeOperationalConfig",
            write_operational_config(operational_config).unwrap(),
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
    let m = write_time(1_790_960_012_345).unwrap();
    assert_eq!(hex(&m[..3]), f[1]);
    assert_eq!(m.len().to_string(), f[2]);
}

fn firmware(major: u8, minor: u8, internal: u16) -> Option<FirmwareVersion> {
    Some(FirmwareVersion {
        major,
        minor,
        internal,
    })
}

#[test]
fn the_firmwares_own_requests_are_as_its_protocol_gives_them() {
    // VERISENSE_COMMUNICATION_PROTOCOL.md 7.1, 7.2 and 7.10: requests the Java has not.
    assert_eq!(read_pending_events(), [0x17, 0x00, 0x00]);
    assert_eq!(read_status2(), [0x1C, 0x00, 0x00]);
    assert_eq!(
        read_ble_link_parameters(firmware(1, 4, 23)).unwrap(),
        [0x29, 0x01, 0x00, 0x16]
    );
    assert_eq!(
        write_ble_link_optimisation(firmware(2, 1, 3)).unwrap(),
        [0x29, 0x01, 0x00, 0x17]
    );
}

#[test]
fn the_ble_link_reads_are_refused_before_firmware_v1_04_023_or_when_it_is_not_known() {
    // VERISENSE_COMMUNICATION_PROTOCOL.md 7.10: "Minimum firmware support: v1.4.23"; firmware
    // answers a debug mode it does not know with NACK_GENERIC (asm_payload_parse.c).
    assert_eq!(BLE_LINK_MIN_FIRMWARE, firmware(1, 4, 23).unwrap());
    for known in [firmware(1, 4, 23), firmware(1, 5, 0), firmware(2, 0, 0)] {
        assert!(read_ble_link_parameters(known).is_ok(), "{:?}", known);
        assert!(write_ble_link_optimisation(known).is_ok(), "{:?}", known);
    }
    // Before it; the production configuration not read or erased (None, or major 0xFF); 0.0.0.
    for unknown in [
        firmware(1, 4, 22),
        firmware(1, 3, 99),
        firmware(0, 9, 0),
        None,
        firmware(0xFF, 0xFF, 0xFFFF),
        firmware(0xFF, 0, 0),
        firmware(0, 0, 0),
    ] {
        assert!(read_ble_link_parameters(unknown).is_err(), "{:?}", unknown);
        assert!(
            write_ble_link_optimisation(unknown).is_err(),
            "{:?}",
            unknown
        );
    }
}

#[test]
fn write_time_writes_the_time_payload_the_java_driver_makes_from_1970_on() {
    let mut refused = 0;
    for f in lines("SETTIME") {
        let ms = common::java_double(&f[0]);
        let message = f[4].strip_prefix("message=").unwrap();
        // writeTime passes System.currentTimeMillis(), a whole number of milliseconds.
        if ms.fract() == 0.0 && ms.abs() < 9e15 {
            match write_time(ms as i64) {
                Ok(m) => assert_eq!(hex(&m), message, "{}", f[0]),
                // The device keeps its minutes in a uint32_t (hal_rtc.c getRWCBytes): a time
                // before 1970 is refused, where the Java writes it near the end of the count.
                Err(_) => {
                    assert!(ms < 0.0, "{}", f[0]);
                    refused += 1;
                }
            }
        }
        let payload = TimePayload::from_ms(ms).bytes();
        assert_eq!(hex(&encode(0x25, &payload)), message, "{}", f[0]);
    }
    // -1 ms; -60000.5 is no whole number of milliseconds.
    assert_eq!(refused, 1);
}

#[test]
fn a_time_before_1970_is_refused() {
    assert!(write_time(-1).is_err());
    assert!(write_time(-60_001).is_err());
    assert!(write_time(i64::MIN).is_err());
    assert_eq!(
        write_time(0).unwrap(),
        [0x25, 0x07, 0x00, 0, 0, 0, 0, 0, 0, 0]
    );
    // 999 ms: 32735 ticks, truncated.
    assert_eq!(
        write_time(999).unwrap(),
        [0x25, 0x07, 0x00, 0, 0, 0, 0, 0xDF, 0x7F, 0x00]
    );
}

#[test]
fn a_configuration_the_firmware_would_refuse_is_not_written() {
    // asm_payload_parse.c, CMD_OP_WRITE: a production configuration of 11 to
    // PRODUCTION_CONFIG_SIZE (56) bytes, an operational one of OP_CONFIG_SIZE_BASIC (50) bytes or
    // more; anything else is answered with NACK_GENERIC.
    for len in [0, 1, 10, 57, 100] {
        assert!(
            write_production_config(&vec![0x5A; len]).is_err(),
            "{}",
            len
        );
    }
    for len in [11, 12, 13, 55, 56] {
        let m = write_production_config(&vec![0x5A; len]).unwrap();
        assert_eq!((m[0], m[1] as usize, m.len()), (0x23, len, 3 + len));
    }
    for len in [0, 13, 49] {
        assert!(
            write_operational_config(&vec![0x5A; len]).is_err(),
            "{}",
            len
        );
    }
    for len in [50, 72, 92, 120] {
        let m = write_operational_config(&vec![0x5A; len]).unwrap();
        assert_eq!((m[0], m[1] as usize, m.len()), (0x24, len, 3 + len));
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
    let mut departed = 0;
    for f in lines("CRCCHECK") {
        let p = unhex(&f[0]);
        match f[1].as_str() {
            "true" => assert!(crc_check(&p), "{}", f[0]),
            "false" => assert!(!crc_check(&p), "{}", f[0]),
            // The Java throws under two bytes, which hold no CRC: the check fails, and the host
            // refuses the payload as it refuses any other that fails.
            _ => {
                assert_eq!(f[1..].join(" "), "ERROR NegativeArraySizeException");
                assert!(p.len() < 2 && !crc_check(&p), "{}", f[0]);
                departed += 1;
            }
        }
    }
    assert_eq!(departed, 2);
}

#[test]
fn a_data_response_has_the_payload_index_the_java_driver_takes() {
    for f in lines("PAYLOADINDEX") {
        let bytes: Vec<u8> = f[0].split(',').flat_map(unhex).collect();
        let m = Message {
            header: bytes[0],
            payload: bytes[3..].to_vec(),
        };
        let index = m.payload_index().map_or(-1, i64::from);
        assert_eq!(index.to_string(), f[1], "{}", f[0]);
    }
}

#[test]
fn an_incomplete_message_is_kept_where_the_java_driver_lets_it_expire() {
    // The firmware's framing has no timeout: a byte after a gap continues the message, whatever
    // the gap. The Java gives the message up after two seconds (VerisenseMessage.isExpired).
    let mut expired = 0;
    for f in lines("EXPIRED") {
        let mut a = MessageAssembler::new();
        assert!(a.push(&[0x31, 0x04, 0x00, 0x01]).is_empty());
        if f[0] == "2500" {
            assert!(a.push(&[0x02]).is_empty());
        }
        let (_, _, before) = a.in_progress().unwrap();
        assert!(a.push(&[0x03]).is_empty(), "{:?}", f);
        assert_eq!(a.in_progress(), Some((0x31, 4, before + 1)), "{:?}", f);
        expired += (f[2] == "true") as usize;
    }
    assert_eq!(expired, 3);
}

#[test]
fn an_unfinished_message_is_kept_until_the_host_resets_the_assembler() {
    // A status cut short (40 of its 69 bytes), then an ACK: the ACK's bytes are taken as the
    // status's, as the framing gives them, however long after.
    let status = encode(0x31, &[0x11; 69]);
    let mut a = MessageAssembler::new();
    assert!(a.push(&status[..43]).is_empty());
    assert!(a.push(&[0x44, 0x00, 0x00]).is_empty());
    assert_eq!(a.in_progress(), Some((0x31, 69, 43)));
    // The host resets it as it writes its next request; the reply to that is received whole.
    a.reset();
    assert_eq!(a.in_progress(), None);
    assert_eq!(
        a.push(&[0x44, 0x00, 0x00]),
        [Received::Message(Message {
            header: 0x44,
            payload: vec![]
        })]
    );
    // A header cut short is dropped too, and nothing else.
    a.push(&[0x31, 0x45]);
    a.reset();
    assert_eq!(a.push(&encode(0x35, &[1; 7])).len(), 1);
    a.reset();
    assert!(a.push(&[]).is_empty());
}

/// Scenarios of the reference where the library departs from the Java, and what it gives at each
/// notification, from the firmware's framing (`MessageAssembler::push`).
const DEPARTURES: [(&str, &[&str]); 12] = [
    // A notification past the message's length: the rest starts the next message, and a byte no
    // message starts with is skipped. The Java drops the whole notification.
    (
        "notification_past_the_length",
        &[
            "- | 35/4/2",
            "MESSAGE 35 01020304; DROPPED 1 | -",
            "DROPPED 2 | -",
        ],
    ),
    (
        "notification_past_the_length_keeps_the_message_alive",
        &[
            "- | 35/4/2",
            "MESSAGE 35 01020304; DROPPED 1 | -",
            "DROPPED 2 | -",
        ],
    ),
    (
        "first_notification_past_the_length",
        &["MESSAGE 31 aa; DROPPED 1 | -", "MESSAGE 4a - | -"],
    ),
    // A header split across notifications waits for its length; 0x3A 0x06 0x3A is a stream
    // message of 14854 bytes as far as the framing can tell, so the ACK after it is taken as its
    // payload. The Java drops each short notification.
    (
        "notifications_shorter_than_a_header",
        &["- | -", "- | -", "- | 3a/14854/0", "- | 3a/14854/3"],
    ),
    // The framing has no timeout: after the gap, 03 04 finish the message; 05 06 07 start no
    // message. The Java gives the message up, drops 03 04, then takes 05 06 07 as a header.
    (
        "gap_past_the_limit_then_a_fragment",
        &[
            "- | 35/4/2",
            "MESSAGE 35 01020304 | -",
            "DROPPED 3 | -",
            "MESSAGE 4a - | -",
        ],
    ),
    (
        "stream_frames_back_to_back_in_one_notification",
        &["MESSAGE 3a 06102030010203040506913a; MESSAGE 3a 01040506cc3a28 | -"],
    ),
    // ACK with no property: no message the device sends. The Java keeps it, unhandled, and drops
    // what follows for two seconds.
    ("frame_with_an_ack_header", &["DROPPED 14 | -"]),
    // A stream message whose CRC fails is skipped a byte at a time; the Java does not check it.
    ("stream_frame_corrupted", &["DROPPED 14 | -"]),
    (
        "leading_bytes_before_a_frame",
        &["DROPPED 3; MESSAGE 31 aabb | -"],
    ),
    (
        "garbage_then_a_frame",
        &["DROPPED 5; MESSAGE 3a 06102030010203040506913a | -"],
    ),
    // A stream message's length below its sensor ID, tick bytes and CRC.
    ("short_length_stream_header", &["DROPPED 3 | -"]),
    // After the gap the header's bytes are the message's: 31 01 finish it, and 00 7f start no
    // message. The Java gives the message up and takes 31 as a new header.
    (
        "gap_past_the_limit_then_a_header",
        &["- | 35/4/2", "MESSAGE 35 01023101; DROPPED 2 | -"],
    ),
];

#[test]
fn notifications_are_joined_as_the_java_listener_joins_them_or_as_the_firmware_frames_them() {
    let mut scenarios: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    for f in lines("STEP") {
        match scenarios.last_mut() {
            Some((name, steps)) if *name == f[0] => steps.push(f),
            _ => scenarios.push((f[0].clone(), vec![f])),
        }
    }
    assert!(scenarios.len() > 20);
    let mut departed = 0;
    for (name, steps) in scenarios {
        let departure = DEPARTURES.iter().find(|(n, _)| *n == name);
        let mut a = MessageAssembler::new();
        let mut differs = false;
        for (i, f) in steps.iter().enumerate() {
            // The gap before the notification (f[2]) does not matter to the framing.
            let received = a.push(&unhex(&f[3]));
            let ours = step(&a, &received);
            // The Java: COMPLETE header payload, INCOMPLETE or DROPPED, then its message in
            // progress.
            let java_messages: Vec<String> = match f[4].as_str() {
                "COMPLETE" => vec![format!("{} {}", f[5], f[6])],
                _ => Vec::new(),
            };
            let java_state = f.last().unwrap();
            let our_messages: Vec<String> = messages(&received)
                .iter()
                .map(|m| format!("{:02x} {}", m.header, hex(&m.payload)))
                .collect();
            let our_state = a.in_progress().map_or("-".to_string(), |(h, length, got)| {
                format!("{:02x}/{}/{}", h, length, got)
            });
            let agrees = our_messages == java_messages && &our_state == java_state;
            match departure {
                Some((_, expected)) => {
                    assert_eq!(ours, expected[i], "{} step {}", name, i);
                    differs |= !agrees;
                }
                None => assert!(
                    agrees,
                    "{} step {}: ours {}, the Java's {:?}",
                    name, i, ours, f
                ),
            }
        }
        if departure.is_some() {
            departed += 1;
            assert!(differs, "{} agrees with the Java", name);
        }
    }
    assert_eq!(departed, DEPARTURES.len());
}

// The firmware's framing, beyond what the Java's tests reach (VERISENSE_COMMUNICATION_PROTOCOL.md
// sections 2 and 3; asm_payload_parse.c).

#[test]
fn a_nack_for_a_bad_command_is_received_though_it_names_no_property() {
    // sendNackBadHeaderCmd sends 0x50 alone. The Java jams on it.
    let mut a = MessageAssembler::new();
    assert_eq!(
        a.push(&[0x50, 0x00, 0x00]),
        [Received::Message(Message {
            header: 0x50,
            payload: vec![]
        })]
    );
    assert_eq!(
        messages(&a.push(&[0x31, 0x01, 0x00, 0x07])),
        [Message {
            header: 0x31,
            payload: vec![0x07]
        }]
    );
    // It never names a property, so 0x5X with one is no header the device sends.
    assert_eq!(
        MessageAssembler::new().push(&[0x51, 0x00, 0x00]),
        [Received::Dropped(3)]
    );
}

#[test]
fn a_nack_with_a_payload_is_no_message() {
    // Every NACK the firmware sends has a zero length.
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&[0x71, 0x01, 0x00, 0x00]), [Received::Dropped(4)]);
    assert_eq!(a.push(&[0x63, 0x02, 0x00]), [Received::Dropped(3)]);
}

#[test]
fn the_hosts_own_requests_are_no_message_from_the_device() {
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&read_status()), [Received::Dropped(3)]);
    assert_eq!(
        a.push(&write_clear_pending_events()),
        [Received::Dropped(4)]
    );
}

#[test]
fn a_header_split_across_notifications_is_joined() {
    let reply = encode(0x35, &[1, 2, 3, 4, 5, 6, 7]);
    let mut a = MessageAssembler::new();
    assert!(a.push(&reply[..1]).is_empty());
    assert!(a.push(&reply[1..2]).is_empty());
    assert_eq!(a.in_progress(), None);
    assert_eq!(
        messages(&a.push(&reply[2..])),
        [Message {
            header: 0x35,
            payload: vec![1, 2, 3, 4, 5, 6, 7]
        }]
    );
}

#[test]
fn messages_of_the_firmwares_newer_properties_are_received() {
    for h in [0x3C, 0x3D, 0x3E, 0x4D, 0x7E] {
        let m = if h == 0x7E {
            encode(h, &[])
        } else {
            encode(h, &[0x01])
        };
        assert_eq!(
            messages(&MessageAssembler::new().push(&m)).len(),
            1,
            "0x{:02x}",
            h
        );
    }
}

#[test]
fn a_stream_message_is_held_to_its_length_bounds() {
    // At least the sensor ID, three tick bytes and the CRC: an empty sample list passes.
    let least = stream_message(&[0x06, 0x10, 0x20, 0x30]);
    assert_eq!(least.len(), 3 + MIN_STREAM_PAYLOAD);
    assert_eq!(messages(&MessageAssembler::new().push(&least)).len(), 1);
    let short = encode(0x3A, &[0x06, 0x10, 0x20, 0x30, 0x00]);
    assert!(messages(&MessageAssembler::new().push(&short)).is_empty());
    // At most the transmit buffer: one byte over is refused at once, without waiting for it.
    let over = (MAX_STREAM_PAYLOAD + 1) as u16;
    let [lo, hi] = over.to_le_bytes();
    let mut a = MessageAssembler::new();
    // 0x3A, then its length's bytes, 0x02 and 0x80, which start no message either.
    assert_eq!(a.push(&[0x3A, lo, hi]), [Received::Dropped(3)]);
    let [lo, hi] = (MAX_STREAM_PAYLOAD as u16).to_le_bytes();
    assert!(a.push(&[0x3A, lo, hi]).is_empty());
    assert_eq!(a.in_progress(), Some((0x3A, MAX_STREAM_PAYLOAD, 0)));
}

#[test]
fn a_corrupted_stream_message_is_skipped_and_the_next_received() {
    let good = stream_message(&CLEAN);
    let mut corrupt = good.clone();
    corrupt[5] ^= 0xFF;
    let next = stream_message(&OTHER);
    let received = MessageAssembler::new().push(&[corrupt, next.clone()].concat());
    assert_eq!(
        messages(&received),
        [Message {
            header: 0x3A,
            payload: next[3..].to_vec()
        }]
    );
    assert_eq!(received[0], Received::Dropped(good.len()));
}

#[test]
fn a_data_response_is_received_whatever_its_crc() {
    // The host answers a failed CRC with a NACK, and the device sends it again
    // (VERISENSE_COMMUNICATION_PROTOCOL.md 7.4): the data response is delivered.
    let mut payload = with_crc(&[0x34, 0x12, 0x05, 0x06]);
    payload[2] ^= 0xFF;
    let m = encode(0x32, &payload);
    let got = messages(&MessageAssembler::new().push(&m));
    assert_eq!(got.len(), 1);
    assert!(!crc_check(&got[0].payload));
}

// The cases from other hosts' tests.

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
    assert!(crc_check(&with_crc(&[0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01])));
}

#[test]
fn a_corrupted_payload_fails_the_check() {
    let mut p = with_crc(&[0x01, 0x02, 0x03, 0x04]);
    p[1] ^= 0xFF;
    assert!(!crc_check(&p));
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
    // A reply waited for must have the command expected, ACK (0x40) for a write. ACK_NEXT_STAGE
    // is the host's reply to a data response, not an ACK.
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
fn a_message_with_a_payload_is_built_and_read() {
    let m = encode(
        header(Command::Write, Property::FwDebug),
        &[debug_mode::CLEAR_PENDING_EVENTS],
    );
    assert_eq!(m, [0x29, 0x01, 0x00, 0x09]);
    assert_eq!(m, write_clear_pending_events());
    // A WRITE is the host's, which the device never sends: read as a message, not received.
    let read = Message {
        header: m[0],
        payload: m[3..].to_vec(),
    };
    assert_eq!(read.command(), Some(Command::Write));
    assert_eq!(read.property(), Some(Property::FwDebug));
    assert_eq!(read.payload, [0x09]);
    // The device's reply to it, received.
    let reply = encode(header(Command::Ack, Property::FwDebug), &[]);
    assert_eq!(
        messages(&MessageAssembler::new().push(&reply))[0].command(),
        Some(Command::Ack)
    );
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
    let mut a = MessageAssembler::new();
    assert!(a.push(&[0x39, 0x02, 0x00, 0xAA]).is_empty());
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
/// Stream samples none of whose bytes, length or CRC can start a message.
const CLEAN: [u8; 10] = [0x06, 0x10, 0x20, 0x90, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06];
const OTHER: [u8; 10] = [0x06, 0x12, 0x22, 0x92, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06];

#[test]
fn a_stream_message_in_one_notification_is_received_whole() {
    let m = stream_message(&SAMPLE);
    let got = messages(&MessageAssembler::new().push(&m));
    // The payload is the sample with its CRC.
    assert_eq!(got[0].payload[0], 0x06);
    assert_eq!(got[0].payload.len(), SAMPLE.len() + 2);
}

#[test]
fn a_stream_message_without_its_end_waits_and_so_does_a_header_cut_short() {
    let m = stream_message(&SAMPLE);
    let mut a = MessageAssembler::new();
    assert!(a.push(&m[..m.len() - 1]).is_empty());
    let mut a = MessageAssembler::new();
    assert!(a.push(&[]).is_empty());
    assert!(a.push(&[0x3A, 0x0C]).is_empty());
    assert_eq!(messages(&a.push(&m[2..])).len(), 1);
}

#[test]
fn a_frame_with_an_ack_header_is_skipped_and_what_follows_received() {
    let mut m = stream_message(&CLEAN);
    m[0] = 0x40;
    let mut a = MessageAssembler::new();
    assert_eq!(a.push(&m), [Received::Dropped(m.len())]);
    assert_eq!(messages(&a.push(&stream_message(&OTHER))).len(), 1);
}

#[test]
fn a_stray_stream_header_is_read_past_once_its_crc_fails() {
    // The framing cannot tell a stray 0x3A from a stream message until its length has arrived and
    // its CRC fails; its bytes are then read again, and the messages among them received.
    let first = stream_message(&CLEAN);
    let second = stream_message(&OTHER);
    let mut a = MessageAssembler::new();
    assert!(a.push(&[0x3A, 0x10, 0x00]).is_empty());
    assert!(a.push(&first).is_empty());
    let received = a.push(&second);
    assert_eq!(received[0], Received::Dropped(3));
    assert_eq!(messages(&received).len(), 2);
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
        assert!(a.push(chunk).is_empty());
    }
    let got = messages(&a.push(chunks[chunks.len() - 1]));
    assert_eq!(got[0].payload[0], 0x06);
    assert_eq!(got[0].payload, with_crc(&samples));
}

#[test]
fn payload_bytes_equal_to_the_header_are_payload() {
    let m = stream_message(&[0x06, 0x3A, 0x3A, 0x3A, 0x3A, 0x3A]);
    assert_eq!(messages(&MessageAssembler::new().push(&m)).len(), 1);
}

#[test]
fn back_to_back_stream_messages_are_both_received() {
    let first = stream_message(&[0x06, 0x01, 0x02, 0x03, 0xAA, 0xBB]);
    let second = stream_message(&[0x01, 0x04, 0x05, 0x06, 0xCC]);
    let mut a = MessageAssembler::new();
    let got = messages(&a.push(&[first.clone(), second.clone()].concat()));
    assert_eq!(
        got.iter().map(|m| m.payload[0]).collect::<Vec<_>>(),
        [0x06, 0x01]
    );
    let got = [messages(&a.push(&first)), messages(&a.push(&second))].concat();
    assert_eq!(got.len(), 2);
}

#[test]
fn garbage_before_a_stream_message_is_skipped() {
    let good = stream_message(&SAMPLE);
    // Ordinary bytes, and a false header whose length is past the bound.
    let received =
        MessageAssembler::new().push(&[&[0xAA, 0xBB, 0x3A, 0xFF, 0xFF], &good[..]].concat());
    assert_eq!(received[0], Received::Dropped(5));
    assert_eq!(messages(&received)[0].payload[0], 0x06);
}

#[test]
fn leading_zero_bytes_before_a_reply_are_skipped() {
    let reply = encode(0x31, &[0xAA, 0xBB]);
    let received = MessageAssembler::new().push(&[&[0x00, 0x00, 0x00], &reply[..]].concat());
    assert_eq!(received[0], Received::Dropped(3));
    assert_eq!(messages(&received)[0].payload, [0xAA, 0xBB]);
}

#[test]
fn a_message_cut_short_waits_for_the_rest() {
    let m = stream_message(&SAMPLE);
    let mut a = MessageAssembler::new();
    assert!(a.push(&m[..m.len() - 3]).is_empty());
    let got = messages(&a.push(&m[m.len() - 3..]));
    assert_eq!(got[0].payload[0], 0x06);
}

#[test]
fn a_reply_in_one_notification_is_received_whole() {
    let payload = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
    let m = encode(header(Command::Response, Property::Time), &payload);
    assert_eq!(
        MessageAssembler::new().push(&m),
        [Received::Message(Message {
            header: 0x35,
            payload: payload.to_vec()
        })]
    );
}

#[test]
fn a_reply_split_after_its_length_is_joined() {
    let payload = [0xDE, 0xAD, 0xBE, 0xEF];
    let m = encode(header(Command::Response, Property::Time), &payload);
    let mut a = MessageAssembler::new();
    assert!(a.push(&m[..3]).is_empty());
    assert_eq!(
        a.push(&m[3..]),
        [Received::Message(Message {
            header: 0x35,
            payload: payload.to_vec()
        })]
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
        received.extend(messages(&a.push(chunk)));
    }
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].header, 0x3A);
    assert_eq!(received[0].payload, &m[3..]);
}

#[test]
fn an_operational_configuration_reply_gives_its_bytes() {
    let config: [u8; 72] = [
        90, 151, 0, 0, 0, 48, 32, 0, 127, 0, 216, 15, 0, 0, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 3, 244, 24, 12, 3, 10, 15, 0, 24, 12, 3, 10, 15, 0, 24, 12, 3, 10, 15, 0, 255,
        255, 0, 0, 0, 0, 0, 0, 0, 0, 99, 40, 204, 204, 30, 0, 10, 0, 0, 0, 0, 1,
    ];
    let reply = [&[52, 72, 0][..], &config].concat();
    let got = messages(&MessageAssembler::new().push(&reply));
    assert_eq!(got[0].command(), Some(Command::Response));
    assert_eq!(got[0].property(), Some(Property::ConfigOper));
    assert_eq!(got[0].payload, config);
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
    assert_eq!(read_pending_events(), [0x17, 0x00, 0x00]);
    assert_eq!(read_sensor_event_log(), [0x29, 0x01, 0x00, 0x10]);
}

#[test]
fn the_first_two_bytes_of_a_data_response_are_its_payload_index() {
    let m = Message {
        header: header(Command::Response, Property::Data),
        payload: vec![0x34, 0x12],
    };
    assert_eq!(m.payload_index(), Some(0x1234));
}
