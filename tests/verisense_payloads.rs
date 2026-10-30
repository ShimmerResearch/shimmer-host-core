//! The payloads a host reads from a Verisense (DEV-1381): the status, the production
//! configuration, the time, the pending events, and the debug reads (the record buffers, the RWC
//! schedule, the event log, the flash lookup table, the payloads with CRC errors).
//!
//! Checked against the Java driver to the last bit: tests/data/java_verisense_messages.txt, from
//! tools/java-reference/VerisenseMessageReference.java (each payload class of
//! com.shimmerresearch.verisense.communication.payloads parsing crafted, recorded and other hosts'
//! payloads: every field it takes, or the exception it throws). The Java driver's own test,
//! API_00003_VerisenseProtocolByteCommunicationTest, and other hosts' cases follow, against the
//! Java's rules.

mod common;

use std::collections::BTreeMap;

use common::{java_double, repo_text, same};
use shimmer_logandstream::verisense::message::{MessageAssembler, Received};
use shimmer_logandstream::verisense::payloads::*;
use shimmer_logandstream::verisense::{FirmwareVersion, HardwareVersion};

const REFERENCE: &str = "tests/data/java_verisense_messages.txt";
const EVENT_LOG_MESSAGE: &str = "tests/data/verisense_event_log_message.txt";
const LOOKUP_TABLE_MESSAGE: &str = "tests/data/verisense_memory_lookup_table_message.txt";

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// A whole message from one of the copied test resources: its payload.
fn message_payload(path: &str) -> Vec<u8> {
    let text: String = repo_text(path)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .collect();
    unhex(&text.trim().to_lowercase())[3..].to_vec()
}

fn lines(kind: &str) -> Vec<Vec<String>> {
    let found: Vec<Vec<String>> = repo_text(REFERENCE)
        .lines()
        .filter(|l| l.split(' ').next() == Some(kind))
        .map(|l| l.split(' ').skip(1).map(str::to_string).collect())
        .collect();
    assert!(!found.is_empty(), "no {} lines", kind);
    found
}

/// The `key=value` fields after an OK, by key.
fn fields(f: &[String]) -> BTreeMap<String, String> {
    f.iter()
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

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

fn assert_double(java: &str, ours: f64, what: &str) {
    assert!(
        same(java_double(java), ours),
        "{}: Java {}, ours {}",
        what,
        java,
        ours
    );
}

fn hardware(text: &str) -> Option<HardwareVersion> {
    let (major, minor) = text.split_once('.')?;
    Some(HardwareVersion {
        major: major.parse().unwrap(),
        minor: minor.parse().unwrap(),
    })
}

#[test]
fn the_status_is_read_as_the_java_driver_reads_it() {
    let mut read = 0;
    for f in lines("STATUS") {
        let what = format!("{} {} {}", f[0], f[1], f[2]);
        let payload = unhex(&f[2]);
        let ours = StatusPayload::parse(&payload, hardware(&f[1]));
        if f[3] == "ERROR" {
            assert!(ours.is_err(), "{}: the Java throws {}", what, f[4]);
            continue;
        }
        let s = ours.unwrap_or_else(|e| panic!("{}: {}", what, e));
        read += 1;
        let java = fields(&f[4..]);
        let flags = s.flags;
        let flag = |get: fn(&StatusFlags) -> bool| flags.as_ref().is_some_and(get) as u8;
        let or_never = |v: Option<f64>| v.unwrap_or(-1.0);
        let next_never = if payload.len() > 34 { -1.0 } else { 0.0 };
        let ours: BTreeMap<String, String> = [
            ("id", s.verisense_id.clone()),
            ("mv", format!("{:?}", s.battery_level_millivolts as f64)),
            ("pct", format!("{:?}", s.battery_percentage as f64)),
            (
                "nextmin",
                s.next_sync_attempt_minutes.unwrap_or(0).to_string(),
            ),
            (
                "fall",
                s.battery_voltage_fall_counter
                    .map_or(-1, i64::from)
                    .to_string(),
            ),
            ("flags", flags.map_or(-1, |f| f.value as i64).to_string()),
            (
                "flagsreversed",
                flags.map_or(0, |f| f.value as i64).to_string(),
            ),
            ("usb", flag(|f| f.usb_powered).to_string()),
            ("paused", flag(|f| f.recording_paused).to_string()),
            ("full", flag(|f| f.flash_is_full).to_string()),
            ("good", flag(|f| f.power_is_good).to_string()),
            (
                "adaptive",
                flag(|f| f.adaptive_scheduler_enabled).to_string(),
            ),
            ("dfu", flag(|f| f.dfu_service_on).to_string()),
            ("firstboot", flag(|f| f.first_boot).to_string()),
            ("secondary", flag(|f| f.secondary_status_msg).to_string()),
            (
                "shorttry",
                flags
                    .map_or(-1, |f| f.flash_write_retry_counter_short_try as i64)
                    .to_string(),
            ),
            (
                "longtry",
                flags
                    .map_or(-1, |f| f.flash_write_retry_counter_long_try as i64)
                    .to_string(),
            ),
            (
                "writefail",
                flags.map_or(0, |f| f.flash_write_fail_counter).to_string(),
            ),
            (
                "blefail",
                flags
                    .map_or(0, |f| f.failed_ble_connection_attempt_count)
                    .to_string(),
            ),
            ("freekb", s.storage_free_kb.to_string()),
            (
                "fullkb",
                s.storage_full_kb.map_or(-1, i64::from).to_string(),
            ),
            (
                "todelkb",
                s.storage_to_del_kb.map_or(-1, i64::from).to_string(),
            ),
            ("badkb", s.storage_bad_kb.map_or(-1, i64::from).to_string()),
            (
                "otherkb",
                s.storage_other_kb.map_or(-1, i64::from).to_string(),
            ),
            ("capacitykb", s.storage_capacity_kb.to_string()),
            // The charger's byte comes only in payloads the Java cannot read.
            ("charger", "0".to_string()),
            ("chargervalue", "-1".to_string()),
            ("chargerstatus", "-".to_string()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .chain(
            ["ts", "ok", "fail", "next"]
                .into_iter()
                .map(|k| (k.to_string(), java[k].clone())),
        )
        .collect();
        assert_eq!(ours, java, "{}", what);
        assert_double(&java["ts"], s.status_timestamp_ms, &what);
        assert_double(
            &java["ok"],
            or_never(s.last_transfer_success_timestamp_ms),
            &what,
        );
        assert_double(
            &java["fail"],
            or_never(s.last_transfer_fail_timestamp_ms),
            &what,
        );
        assert_double(
            &java["next"],
            s.next_sync_attempt_timestamp_ms.unwrap_or(next_never),
            &what,
        );
    }
    assert!(read > 100, "only {} statuses read", read);
}

#[test]
fn the_production_configuration_is_read_and_made_as_the_java_driver_does() {
    for f in lines("PRODCONFIG") {
        let what = format!("{} {}", f[0], f[1]);
        let ours = ProductionConfig::parse(&unhex(&f[1]));
        if f[2] != "OK" {
            // FALSE (not 0x5A) or ERROR.
            assert!(ours.is_err(), "{}: the Java gives {}", what, f[2]);
            continue;
        }
        let c = ours.unwrap_or_else(|e| panic!("{}: {}", what, e));
        let java = fields(&f[3..]);
        // The Java takes the versions' bytes as signed.
        let ours: BTreeMap<String, String> = [
            ("id", c.verisense_id()),
            ("mo", c.manufacturing_order_number.clone()),
            ("mac", c.mac_id_short.clone()),
            (
                "hw",
                format!("{}.{}.0", c.hardware.major as i8, c.hardware.minor as i8),
            ),
            (
                "fw",
                format!(
                    "{}.{}.{}",
                    c.firmware.major as i8, c.firmware.minor as i8, c.firmware.internal
                ),
            ),
            (
                "generated",
                c.bytes()
                    .unwrap()
                    .iter()
                    .map(|b| format!("{:02x}", b))
                    .collect(),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(ours, java, "{}", what);
    }
    for f in lines("PRODNEW") {
        let n = |i: usize| f[i].parse::<u16>().unwrap();
        let c = ProductionConfig::new(
            &f[0],
            &f[1],
            HardwareVersion {
                major: n(2) as u8,
                minor: n(3) as u8,
            },
            FirmwareVersion {
                major: n(4) as u8,
                minor: n(5) as u8,
                internal: n(6),
            },
        );
        assert_eq!(c.bytes().unwrap().to_vec(), unhex(&f[7]), "{:?}", f);
    }
}

#[test]
fn the_time_is_read_and_written_as_the_java_driver_does() {
    for f in lines("TIME") {
        let ours = TimePayload::parse(&unhex(&f[0]));
        if f[1] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        let t = ours.unwrap();
        let java = fields(&f[2..]);
        assert_eq!(t.minutes.to_string(), java["minutes"], "{}", f[0]);
        assert_eq!(t.ticks.to_string(), java["ticks"], "{}", f[0]);
        assert_double(&java["ms"], t.ms(), &f[0]);
    }
    for f in lines("SETTIME") {
        let t = TimePayload::from_ms(java_double(&f[0]));
        let java = fields(&f[1..]);
        assert_eq!(t.minutes.to_string(), java["minutes"], "{}", f[0]);
        assert_eq!(t.ticks.to_string(), java["ticks"], "{}", f[0]);
        assert_eq!(t.bytes().to_vec(), unhex(&java["payload"]), "{}", f[0]);
        assert_eq!(t.bytes().to_vec(), unhex(&java["same"]), "{}", f[0]);
    }
}

#[test]
fn the_pending_events_are_read_as_the_java_driver_reads_them() {
    for f in lines("PENDING") {
        let p = PendingEvents::parse(&unhex(&f[0]));
        let ours = format!(
            "status={} data={} time={}",
            p.status as u8, p.data as u8, p.time_sync as u8
        );
        assert_eq!(ours, f[1..].join(" "), "{}", f[0]);
    }
}

#[test]
fn the_record_buffers_are_read_as_the_java_driver_reads_them() {
    for f in lines("RECORDBUF") {
        let ours = RecordBufferDetails::parse(&unhex(&f[1]));
        if f[2] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        let buffers = ours.unwrap_or_else(|e| panic!("{}: {}", f[0], e));
        let mut text = vec![buffers.len().to_string()];
        for d in &buffers {
            let (uc_minutes, uc_ticks) = d.data_ts_uc_clock.unwrap_or((0, 0));
            text.push(format!(
                "{},{},{},{},{},{},{},{},{},{},{}",
                d.buffer_index,
                d.buffer_state,
                d.packaged_payload_index,
                d.current_byte_index_for_sensor_data,
                d.used_buffer_length,
                d.fifo_ticks,
                d.data_ts_rwc_minutes,
                d.data_ts_rwc_ticks,
                d.temperature_data,
                uc_minutes,
                uc_ticks
            ));
        }
        assert_eq!(text.join(" "), f[3..].join(" "), "{}", f[0]);
    }
}

#[test]
fn the_rwc_schedule_is_read_as_the_java_driver_reads_it() {
    for f in lines("RWC") {
        let ours = RwcSchedule::parse(&unhex(&f[1]));
        if f[2] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        let r = ours.unwrap_or_else(|e| panic!("{}: {}", f[0], e));
        let java = fields(&f[3..]);
        let counter = match r.ble_control_counter {
            Some(BleControlCounter::DataTransfer) => "Data_Transfer",
            Some(BleControlCounter::Status) => "Status",
            Some(BleControlCounter::RtcSync) => "RTC_Sync",
            Some(BleControlCounter::Never) => "Never",
            None => "-",
        };
        let adaptive = r.adaptive_scheduler;
        let flash = r.flash_write_retry;
        let ours: BTreeMap<String, String> = [
            ("now", java["now"].clone()),
            ("counter", counter.to_string()),
            (
                "datatransfer",
                r.ble_next_alarm_time_minutes_data_transfer.to_string(),
            ),
            ("status", r.ble_next_alarm_time_minutes_status.to_string()),
            (
                "rtcsync",
                r.ble_next_alarm_time_minutes_rtc_sync.to_string(),
            ),
            ("retry", r.ble_next_alarm_time_minutes_retry.to_string()),
            ("retrycount", r.retry_count.to_string()),
            (
                "retryoperation",
                if r.retry_operation_ble_on {
                    "BLE_ON"
                } else {
                    "BLE_OFF"
                }
                .to_string(),
            ),
            (
                "adaptive",
                adaptive
                    .map_or(0, |a| a.next_alarm_time_minutes)
                    .to_string(),
            ),
            (
                "adaptivescheduler",
                adaptive
                    .map_or("null", |a| if a.on { "On" } else { "Off" })
                    .to_string(),
            ),
            (
                "syncfail",
                adaptive.map_or(0, |a| a.sync_fail_counter).to_string(),
            ),
            (
                "flashwriteretry",
                flash.map_or(0, |w| w.next_alarm_time_minutes).to_string(),
            ),
            (
                "operation",
                flash
                    .and_then(|w| w.current_operation)
                    .map_or("null".to_string(), java_name),
            ),
            (
                "failshort",
                flash.map_or(0, |w| w.fail_counter_short).to_string(),
            ),
            (
                "faillong",
                flash.map_or(0, |w| w.fail_counter_long).to_string(),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        assert_eq!(ours, java, "{}", f[0]);
        assert_double(&java["now"], r.current_time_ms, &f[0]);
    }
}

#[test]
fn the_event_log_is_read_as_the_java_driver_reads_it() {
    for f in lines("EVENTLOG") {
        let payload = match f[0].as_str() {
            "java_resource" => message_payload(EVENT_LOG_MESSAGE),
            "fake_radio" => {
                let mut p = unhex(f[1].trim_end_matches("+7976zeros"));
                p.resize(8000, 0);
                p
            }
            _ => unhex(&f[1]),
        };
        let ours = parse_event_log(&payload);
        if f[2] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        let entries = ours.unwrap_or_else(|e| panic!("{}: {}", f[0], e));
        // The Java's parse returns false even so (EventLogPayload.parsePayloadContents).
        assert_eq!(f[2..5].join(" "), "OK returned=false success=true");
        let java = &f[6..];
        assert_eq!(entries.len().to_string(), f[5], "{}", f[0]);
        for (entry, java) in entries.iter().zip(java) {
            let j: Vec<&str> = java.split(',').collect();
            let (event, time_ms, millivolts) = match *entry {
                EventLogEntry::Event { event, time_ms } => (event, time_ms, 0),
                EventLogEntry::BatteryVoltage { millivolts } => {
                    (LogEvent::BatteryVoltage.code(), 0.0, millivolts)
                }
            };
            assert_eq!(event.to_string(), j[0], "{}: {}", f[0], java);
            assert_double(j[1], time_ms, java);
            assert_eq!(millivolts.to_string(), j[2], "{}: {}", f[0], java);
            let name = LogEvent::from_code(event).map_or(event.to_string(), java_name);
            assert_eq!(name, j[3], "{}: {}", f[0], java);
        }
    }
}

#[test]
fn the_flash_lookup_table_is_read_as_the_java_driver_reads_it() {
    for f in lines("LOOKUP") {
        let payload = match f[0].as_str() {
            "java_resource" => message_payload(LOOKUP_TABLE_MESSAGE),
            "java_resource_with_a_byte_more" => {
                let mut p = message_payload(LOOKUP_TABLE_MESSAGE);
                p.push(0);
                p
            }
            _ => unhex(&f[1]),
        };
        let ours = MemoryLookupTable::parse(&payload);
        if f[2] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        let t = ours.unwrap_or_else(|e| panic!("{}: {}", f[0], e));
        let (tail, head) = t.tail_and_head.unwrap_or((0, 0));
        let banks: String = t
            .banks
            .iter()
            .map(|b| format!("{:02x}{:04x}", b.status_byte, b.payload_index))
            .collect();
        let ours = format!(
            "OK headtail={} tail={} head={} {} {}",
            t.tail_and_head.is_some() as u8,
            tail,
            head,
            t.banks.len(),
            if banks.is_empty() { "-" } else { &banks }
        );
        assert_eq!(ours, f[2..].join(" "), "{}", f[0]);
    }
}

#[test]
fn the_payloads_with_crc_errors_are_read_as_the_java_driver_reads_them() {
    for f in lines("CRCERRORS") {
        let ours = payload_crc_error_bank_indexes(&unhex(&f[0]));
        if f[1] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        let ours: Vec<String> = ours.unwrap().iter().map(u16::to_string).collect();
        assert_eq!(ours, f[2..], "{}", f[0]);
    }
}

// The Java driver's own test, API_00003_VerisenseProtocolByteCommunicationTest.

#[test]
fn a_status_is_read_from_a_56_byte_payload() {
    let payload = &unhex(concat!(
        "313800985801260918010000005705",
        "64ffffffffffffffff000107000049",
        "00000000000000659118ffffffffff",
        "ff0000000000fc00000000000300"
    ))[3..];
    let s = StatusPayload::parse(payload, None).unwrap();
    assert_eq!(s.verisense_id, "180926015898");
    assert_eq!(s.battery_level_millivolts, 1367);
    assert_eq!(s.battery_percentage, 100);
    assert_eq!(s.status_timestamp_ms, 109135.89477539062);
    assert_eq!(s.last_transfer_success_timestamp_ms, None);
    assert_eq!(s.last_transfer_fail_timestamp_ms, None);
    assert_eq!(s.next_sync_attempt_timestamp_ms, Some(0.0));
    assert_eq!(s.battery_voltage_fall_counter, Some(0));
    let flags = s.flags.unwrap();
    assert!(flags.usb_powered);
    assert!(!flags.recording_paused);
    assert!(!flags.flash_is_full);
    assert!(flags.power_is_good);
    assert!(!flags.adaptive_scheduler_enabled);
    assert!(!flags.dfu_service_on);
    assert_eq!(s.storage_free_kb, 459008);
    assert_eq!(s.storage_full_kb, Some(64512));
    assert_eq!(s.storage_to_del_kb, Some(0));
    assert_eq!(s.storage_bad_kb, Some(768));
    assert_eq!(flags.failed_ble_connection_attempt_count, 0);
    assert_eq!(flags.flash_write_fail_counter, 0);
    assert_eq!(s.next_sync_attempt_minutes, Some(0));
}

const PRODUCTION_CONFIG_MESSAGE: &str = "330D005A985801260918400101025B00";

#[test]
fn a_production_configuration_is_read_and_made_again() {
    let payload = &unhex(&PRODUCTION_CONFIG_MESSAGE.to_lowercase())[3..];
    let c = ProductionConfig::parse(payload).unwrap();
    assert_eq!(c.verisense_id(), "180926015898");
    assert_eq!(c.manufacturing_order_number, "18092601");
    assert_eq!(c.mac_id_short, "5898");
    assert_eq!(
        c.hardware,
        HardwareVersion {
            major: 64,
            minor: 1
        }
    );
    assert_eq!(
        c.firmware,
        FirmwareVersion {
            major: 1,
            minor: 2,
            internal: 91
        }
    );
    assert_eq!(c.bytes().unwrap().to_vec(), payload);
}

#[test]
fn a_time_is_read() {
    let t = TimePayload::parse(&[0x02, 0x00, 0x00, 0x00, 0x3D, 0xD5, 0x15]).unwrap();
    assert_eq!(t.minutes, 2);
    assert_eq!(t.ticks, 1430845);
    assert_eq!(t.ms(), 163665.92407226562);
}

#[test]
fn pending_events_name_the_status_the_time_and_the_data() {
    let p = PendingEvents::parse(&[0x01, 0x05, 0x02]);
    assert!(p.status && p.time_sync && p.data);
}

const RWC_SCHEDULE: &str = concat!(
    "0da29e01ef8b12009ca59e01000000009ca59e01000000009ca59e0100000000000000000000000000",
    "01000000000000000000010000000000000000000000"
);

#[test]
fn an_rwc_schedule_is_read() {
    let r = RwcSchedule::parse(&unhex(RWC_SCHEDULE)).unwrap();
    assert_eq!(r.ble_control_counter, Some(BleControlCounter::DataTransfer));
    assert_eq!(r.ble_next_alarm_time_minutes_data_transfer, 27174300);
    assert!(r.retry_operation_ble_on);
    assert!(r.adaptive_scheduler.is_some());
    assert!(r.flash_write_retry.is_some());
}

#[test]
fn the_record_buffers_are_read() {
    let payload = unhex(concat!(
        "0001ffff5c6100007e0000000000000000000000000000000000",
        "0100ffff20000000000000000000000000000000000000000000"
    ));
    let b = RecordBufferDetails::parse(&payload).unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(
        (
            b[0].buffer_index,
            b[0].buffer_state,
            b[0].packaged_payload_index
        ),
        (0, 1, 65535)
    );
    assert_eq!(
        (
            b[0].current_byte_index_for_sensor_data,
            b[0].used_buffer_length,
            b[0].fifo_ticks
        ),
        (24924, 0, 126)
    );
    assert_eq!(
        (
            b[0].data_ts_rwc_minutes,
            b[0].data_ts_rwc_ticks,
            b[0].temperature_data
        ),
        (0, 0, 0)
    );
    assert_eq!(b[0].data_ts_uc_clock, Some((0, 0)));
    assert_eq!(
        (
            b[1].buffer_index,
            b[1].buffer_state,
            b[1].packaged_payload_index
        ),
        (1, 0, 65535)
    );
    assert_eq!(
        (
            b[1].current_byte_index_for_sensor_data,
            b[1].used_buffer_length,
            b[1].fifo_ticks
        ),
        (32, 0, 0)
    );
    assert_eq!(b[1].data_ts_uc_clock, Some((0, 0)));
}

#[test]
fn a_recorded_event_log_is_read() {
    let entries = parse_event_log(&message_payload(EVENT_LOG_MESSAGE)).unwrap();
    assert_eq!(entries.len(), 1000);
    assert_eq!(
        entries[0],
        EventLogEntry::BatteryVoltage { millivolts: 1374 }
    );
    assert!(matches!(entries[1], EventLogEntry::Event { event: 3, .. }));
}

#[test]
fn a_recorded_flash_lookup_table_is_read() {
    let t = MemoryLookupTable::parse(&message_payload(LOOKUP_TABLE_MESSAGE)).unwrap();
    assert_eq!(t.tail_and_head, Some((0, 2930)));
    assert_eq!(t.banks.len(), 16896);
    assert_eq!(t.banks[1].bank_status(), Some(BankStatus::Full));
    assert_eq!(t.banks[1].payload_index, 1);
}

// Other hosts' cases. A fake radio's replies first: each is the whole message, header and all.

fn received(message: &[u8]) -> Vec<u8> {
    match MessageAssembler::new().push(message, 0) {
        Received::Complete(m) => m.payload,
        other => panic!("{:?}", other),
    }
}

#[test]
fn a_production_configuration_gives_the_firmware_version() {
    let payload = received(&[51, 13, 0, 90, 215, 74, 1, 2, 4, 25, 1, 0, 1, 2, 87, 0]);
    let c = ProductionConfig::parse(&payload).unwrap();
    assert_eq!((c.firmware.major, c.firmware.minor), (1, 2));
    // Board 1, corrected to the IMU board's SR61.
    assert_eq!(
        c.hardware,
        HardwareVersion {
            major: 61,
            minor: 0
        }
    );
}

#[test]
fn a_status_gives_the_storage_banks() {
    let payload = received(&[
        49, 56, 0, 187, 162, 1, 37, 9, 25, 198, 229, 157, 1, 0, 0, 0, 255, 255, 255, 255, 255, 255,
        255, 255, 32, 222, 7, 7, 0, 9, 0, 0, 0, 0, 0, 0, 1, 250, 9, 42, 255, 255, 255, 255, 255,
        255, 43, 233, 157, 1, 192, 25, 0, 32, 5, 0, 0, 3, 0,
    ]);
    let s = StatusPayload::parse(&payload, None).unwrap();
    assert_eq!(s.storage_to_del_kb, Some(1312));
    assert_eq!(s.storage_bad_kb, Some(768));
}

#[test]
fn an_event_log_in_34_notifications_gives_its_events() {
    let mut first = vec![0u8; 244];
    first[..24].copy_from_slice(&[
        128, 147, 167, 1, 1, 105, 27, 27, 128, 147, 167, 1, 3, 105, 27, 24, 128, 147, 167, 1, 160,
        61, 28, 26,
    ]);
    let mut notifications = vec![vec![57, 64, 31], first];
    notifications.extend(std::iter::repeat_n(vec![0u8; 244], 31));
    notifications.push(vec![0u8; 192]);
    let mut a = MessageAssembler::new();
    let mut log = None;
    for n in &notifications {
        if let Received::Complete(m) = a.push(n, 0) {
            log = Some(m);
        }
    }
    let entries = parse_event_log(&log.unwrap().payload).unwrap();
    let event = |e: &EventLogEntry| match e {
        EventLogEntry::Event { event, .. } => LogEvent::from_code(*event),
        EventLogEntry::BatteryVoltage { .. } => Some(LogEvent::BatteryVoltage),
    };
    assert_eq!(event(&entries[0]), Some(LogEvent::BleDisconnected));
    assert_eq!(event(&entries[2]), Some(LogEvent::BleConnected));
}

#[test]
fn a_time_gives_its_ticks() {
    let payload = received(&[53, 7, 0, 194, 232, 157, 1, 254, 36, 20]);
    assert_eq!(TimePayload::parse(&payload).unwrap().ticks, 1320190);
}

#[test]
fn pending_events_give_the_data_event() {
    assert!(PendingEvents::parse(&received(&[55, 1, 0, 2])).data);
}

/// A status of 65 bytes, as firmware from v1.02.102 sends it, with the charger's byte last.
const STATUS_65: [u8; 68] = [
    49, 65, 0, 69, 55, 1, 39, 8, 33, 0, 0, 0, 0, 1, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255,
    0, 253, 7, 0, 0, 73, 0, 0, 0, 0, 0, 0, 0, 190, 6, 3, 255, 255, 255, 255, 255, 255, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0,
];

#[test]
fn a_status_of_65_bytes_is_refused_as_the_java_driver_refuses_it() {
    // Other hosts read the storage's 32-bit sizes (bytes 57-63) and the charger (64) from these:
    // the Java throws on any status of 64 bytes or more, before it reaches them.
    let base = received(&STATUS_65);
    assert_eq!(base.len(), 65);
    let variants: [&[(usize, u8)]; 9] = [
        &[(47, 0x12), (48, 0), (49, 0), (58, 0x11)],
        &[(50, 0x12), (51, 0), (52, 0), (59, 0x11)],
        &[(53, 0x12), (54, 0), (55, 0), (56, 0x11)],
        &[(21, 0x12), (22, 0), (23, 0), (57, 0x11)],
        &[(60, 0x12), (61, 0), (62, 0), (63, 0x11)],
        &[(64, 0x00)],
        &[(64, 0x01)],
        &[(64, 0x02)],
        &[(64, 0x06)],
    ];
    for variant in variants {
        let mut p = base.clone();
        for &(at, v) in variant {
            p[at] = v;
        }
        for hardware in [None, hardware("62.0"), hardware("68.9")] {
            assert!(StatusPayload::parse(&p, hardware).is_err(), "{:?}", variant);
        }
    }
    // The same fields' 24-bit parts, in the 56 bytes the Java reads.
    let s = StatusPayload::parse(&base[..56], None).unwrap();
    assert_eq!(s.storage_free_kb, 0x07FD00);
    assert_eq!(s.storage_bad_kb, Some(0x000300));
}

#[test]
fn pending_events_are_read_from_the_property_bytes() {
    let p = PendingEvents::parse(&[0x01, 0x02, 0x05]);
    assert_eq!(
        p,
        PendingEvents {
            status: true,
            data: true,
            time_sync: true
        }
    );
}

#[test]
fn a_time_written_reads_back_within_a_tick() {
    let ms = 1_716_800_000_250.0;
    let t = TimePayload::parse(&TimePayload::from_ms(ms).bytes()).unwrap();
    assert!((t.ms() - ms).abs() < 1000.0 / TICKS_PER_SECOND);
}

#[test]
fn an_alarm_of_eight_bytes_is_read_as_minutes() {
    let mut payload = vec![0u8; 42];
    payload[8..12].copy_from_slice(&12345u32.to_le_bytes());
    let r = RwcSchedule::parse(&payload).unwrap();
    assert_eq!(r.ble_next_alarm_time_minutes_data_transfer, 12345);
}

#[test]
fn a_status_with_the_charger_byte_is_refused_as_the_java_driver_refuses_it() {
    let mut p = vec![0u8; 65];
    p[..6].copy_from_slice(&[0x29, 0xEF, 0x01, 0x14, 0x01, 0x26]);
    p[6] = 0x0A;
    p[10..13].copy_from_slice(&[0xE4, 0x0C, 95]);
    p[21..24].copy_from_slice(&[0x34, 0x12, 0x00]);
    p[24] = 0x02;
    p[26] = 0x2D;
    p[60..64].copy_from_slice(&[0x00, 0x20, 0x00, 0x00]);
    p[64] = 0x09;
    assert!(StatusPayload::parse(&p, None).is_err());
    // Its first 56 bytes, as the Java reads them.
    let s = StatusPayload::parse(&p[..56], None).unwrap();
    assert_eq!(s.verisense_id, "26011401EF29");
    assert_eq!(s.battery_level_millivolts, 3300);
    assert_eq!(s.battery_percentage, 95);
    assert_eq!(s.storage_free_kb, 0x1234);
    assert_eq!(s.battery_voltage_fall_counter, Some(2));
    let flags = s.flags.unwrap();
    assert!(flags.usb_powered && !flags.recording_paused && flags.flash_is_full);
}

#[test]
fn the_payloads_with_crc_errors_are_bank_indexes() {
    assert_eq!(
        payload_crc_error_bank_indexes(&[0x01, 0x00, 0x34, 0x12]).unwrap(),
        [1, 0x1234]
    );
}

#[test]
fn an_event_log_entry_holds_a_time_or_the_battery_voltage() {
    let mut payload = TimePayload::from_ms(1_716_800_000_000.0).bytes().to_vec();
    payload.push(LogEvent::BleConnected.code());
    payload.extend_from_slice(&[0xE4, 0x0C, 0x00, 0, 0, 0, 0, 20]);
    let entries = parse_event_log(&payload).unwrap();
    assert_eq!(entries.len(), 2);
    let EventLogEntry::Event { event, time_ms } = entries[0] else {
        panic!("{:?}", entries[0]);
    };
    assert_eq!(LogEvent::from_code(event), Some(LogEvent::BleConnected));
    assert!(time_ms > 0.0);
    assert_eq!(
        entries[1],
        EventLogEntry::BatteryVoltage { millivolts: 3300 }
    );
}

const RECORD_BUFFER_ROW: [u8; 26] = [
    1, 2, 0x34, 0x12, 0x78, 0x56, 0x9A, 0xBC, 0x11, 0x22, 0x01, 0x00, 0x00, 0x00, 0x03, 0x02, 0x01,
    0x10, 0x00, 0x04, 0x00, 0x00, 0x00, 0x06, 0x05, 0x04,
];

#[test]
fn record_buffers_of_26_bytes_come_in_pairs() {
    // The Java takes a payload as two buffers, as the firmware sends them (NUM_REC_BUFFERS): one
    // 26-byte buffer alone is two of 13, too short, and refused.
    assert!(RecordBufferDetails::parse(&RECORD_BUFFER_ROW).is_err());
    let pair = [RECORD_BUFFER_ROW, RECORD_BUFFER_ROW].concat();
    let b = RecordBufferDetails::parse(&pair).unwrap();
    assert_eq!(b[0].buffer_index, 1);
    assert_eq!(b[0].packaged_payload_index, 0x1234);
    assert_eq!(b[0].data_ts_uc_clock, Some((4, 0x040506)));
}

#[test]
fn a_scheduler_debug_payload_is_read() {
    let block = |minutes: u32| {
        let mut b = minutes.to_le_bytes().to_vec();
        b.extend_from_slice(&[0, 0, 0, 0]);
        b
    };
    let mut p = TimePayload::from_ms(1_716_800_000_000.0).bytes().to_vec();
    p.push(0x01);
    for m in 10..=13 {
        p.extend(block(m));
    }
    p.extend_from_slice(&[3, 1]);
    p.extend(block(14));
    p.extend_from_slice(&[1, 5]);
    p.extend(block(15));
    p.extend_from_slice(&[2, 6, 7]);
    let r = RwcSchedule::parse(&p).unwrap();
    assert_eq!(r.ble_control_counter, Some(BleControlCounter::Status));
    assert_eq!(r.retry_count, 3);
    assert!(r.retry_operation_ble_on);
    assert!(r.adaptive_scheduler.unwrap().on);
    assert_eq!(
        r.flash_write_retry.unwrap().current_operation,
        Some(FlashWriteRetryOperation::AttemptFlashWrite)
    );
}

#[test]
fn a_short_lookup_table_has_no_tail_or_head() {
    // Only a whole table (50692 bytes) carries them: the Java reads these ten bytes as three banks.
    let t = MemoryLookupTable::parse(&[0x34, 0x12, 0x78, 0x56, 0x81, 0x01, 0x00, 0x03, 0x2A, 0x00])
        .unwrap();
    assert_eq!(t.tail_and_head, None);
    assert_eq!(t.banks.len(), 3);
    assert_eq!(
        t.banks[0],
        MemoryBank {
            status_byte: 0x34,
            payload_index: 0x7812
        }
    );
}

#[test]
fn the_clock_is_written_as_whole_minutes_and_ticks() {
    for ms in [
        1_790_960_000_000.0,
        1_790_960_012_345.0,
        1_790_960_059_999.0,
        1_761_782_400_017.0,
    ] {
        let t = TimePayload::from_ms(ms);
        let minutes = ms / 1000.0 / 60.0;
        let written = t.minutes as f64 + t.ticks as f64 / 60.0 / TICKS_PER_SECOND;
        assert!((written - minutes).abs() < 0.00001, "{}", ms);
        // Truncated, not rounded: never later than the time given.
        assert!(written <= minutes);
    }
}
