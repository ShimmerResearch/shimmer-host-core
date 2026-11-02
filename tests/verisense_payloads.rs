//! The payloads a host reads from a Verisense (DEV-1381): the status, the production
//! configuration, the time, the pending events, and the debug reads (the record buffers, the RWC
//! schedule, the event log, the flash lookup table, the payloads with CRC errors, the BLE link).
//!
//! Checked against the Java driver to the last bit: tests/data/java_verisense_messages.txt, from
//! tools/java-reference/VerisenseMessageReference.java (each payload class of
//! com.shimmerresearch.verisense.communication.payloads parsing crafted, recorded and other hosts'
//! payloads: every field it takes, or the exception it throws). Where the Java is wrong or silent
//! the library follows the Verisense firmware (verisense-firmware at ac5274f0d:
//! docs/VERISENSE_COMMUNICATION_PROTOCOL.md 7.2 and 7.10, docs/VERISENSE_PRODUCTION_CONFIGURATION.md,
//! and the source that builds each payload): there the expected values come from the firmware's
//! layout, and the Java's own, still in the data, is asserted beside them. The Java driver's own
//! test, API_00003_VerisenseProtocolByteCommunicationTest, and other hosts' cases follow.

mod common;

use std::collections::BTreeMap;

use common::{java_double, repo_text, same};
use shimmer_logandstream::verisense::message::{MessageAssembler, Received};
use shimmer_logandstream::verisense::operational_config;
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

/// `n` bytes at `at`, LSB first.
fn le(p: &[u8], at: usize, n: usize) -> u64 {
    p[at..at + n]
        .iter()
        .rev()
        .fold(0, |v, &b| v << 8 | b as u64)
}

/// The status as the firmware lays it out (VERISENSE_COMMUNICATION_PROTOCOL.md 7.2, and
/// asm_payload_parse.c, which builds it), each field where the payload holds it whole.
fn assert_firmware_status(s: &StatusPayload, p: &[u8], what: &str) {
    let len = p.len();
    let ticks = |at: usize| if len >= 47 { le(p, at, 3) } else { 0 };
    let time = |minutes: u64, ticks: u64| {
        (minutes != 0xFFFF_FFFF).then(|| rtc_ms(minutes as i64, ticks as i64))
    };
    let msb = |at: usize| if len >= 60 { (p[at] as u64) << 24 } else { 0 };
    let id: String = p[..6].iter().rev().map(|b| format!("{:02X}", b)).collect();
    assert_eq!(s.verisense_id, id, "{}", what);
    assert!(same(
        s.status_timestamp_ms,
        rtc_ms(le(p, 6, 4) as i64, ticks(34) as i64)
    ));
    assert_eq!(s.battery_level_millivolts as u64, le(p, 10, 2), "{}", what);
    assert_eq!(s.battery_percentage, p[12], "{}", what);
    let as_bits = |v: Option<f64>| v.map(f64::to_bits);
    assert_eq!(
        as_bits(s.last_transfer_success_timestamp_ms),
        as_bits(time(le(p, 13, 4), ticks(37))),
        "{}",
        what
    );
    assert_eq!(
        as_bits(s.last_transfer_fail_timestamp_ms),
        as_bits(time(le(p, 17, 4), ticks(40))),
        "{}",
        what
    );
    // The capacity only where the status gives it.
    let capacity = (len >= 64).then(|| le(p, 60, 4));
    assert_eq!(s.storage_capacity_kb.map(u64::from), capacity, "{}", what);
    let free = le(p, 21, 3) | msb(57);
    assert_eq!(s.storage_free_kb as u64, free, "{}", what);
    let banks = (len >= 56).then(|| {
        let bad = if len >= 57 {
            le(p, 53, 4)
        } else {
            le(p, 53, 3)
        };
        (le(p, 47, 3) | msb(58), le(p, 50, 3) | msb(59), bad)
    });
    assert_eq!(
        (s.storage_full_kb, s.storage_to_del_kb, s.storage_bad_kb),
        (
            banks.map(|b| b.0 as u32),
            banks.map(|b| b.1 as u32),
            banks.map(|b| b.2 as u32)
        ),
        "{}",
        what
    );
    assert_eq!(
        s.storage_other_kb,
        banks
            .zip(capacity)
            .map(|((f, t, b), c)| c as i64 - (free + f + t + b) as i64),
        "{}",
        what
    );
    assert_eq!(
        s.battery_voltage_fall_counter,
        (len >= 26).then(|| le(p, 24, 2) as u16),
        "{}",
        what
    );
    match s.flags {
        Some(f) => {
            assert!(len >= 34, "{}", what);
            assert_eq!(f.value, le(p, 26, 8), "{}", what);
            let bits = [
                f.usb_powered,
                f.recording_paused,
                f.flash_is_full,
                f.power_is_good,
                f.adaptive_scheduler_enabled,
                f.dfu_service_on,
                f.first_boot,
                f.repeated_battery_measurement,
            ];
            for (n, bit) in bits.into_iter().enumerate() {
                assert_eq!(bit, p[26] & (1 << n) != 0, "{} bit {}", what, n);
            }
            assert_eq!(
                (
                    f.flash_write_retry_counter_short_try as u64,
                    f.flash_write_retry_counter_long_try as u64,
                    f.flash_write_fail_counter as u64,
                    f.failed_ble_connection_attempt_count
                ),
                (le(p, 27, 2), le(p, 29, 2), le(p, 31, 2), p[33]),
                "{}",
                what
            );
        }
        None => assert!(len < 34, "{}", what),
    }
    assert_eq!(
        as_bits(s.next_sync_attempt_timestamp_ms),
        as_bits(if len >= 47 {
            time(le(p, 43, 4), 0)
        } else {
            None
        }),
        "{}",
        what
    );
    assert_eq!(
        s.next_sync_attempt_minutes,
        (len >= 56).then(|| le(p, 43, 4) as u32),
        "{}",
        what
    );
    let charger = (len >= 65).then(|| {
        let present = p[64] & 1 != 0;
        let value = (p[64] >> 1) & 7;
        // Bits 1-3 only with a charger (asm_payload_parse.c); 5 and 6 reserved, "unknown".
        let status = match value {
            _ if !present => ChargerStatus::NotRead,
            0 => ChargerStatus::BadBattery,
            1 => ChargerStatus::Charging,
            2 => ChargerStatus::ChargingComplete,
            3 => ChargerStatus::PowerDown,
            4 => ChargerStatus::TrickleCharging,
            7 => ChargerStatus::NotRead,
            _ => ChargerStatus::Unknown,
        };
        Charger {
            present,
            status_value: value,
            status,
        }
    });
    assert_eq!(s.charger, charger, "{}", what);
    assert_eq!(
        s.usb_dfu_bootloader,
        (len >= 66).then(|| p[65] & 1 != 0),
        "{}",
        what
    );
}

#[test]
fn the_status_is_read_as_the_firmware_lays_it_out_and_as_the_java_reads_it_where_it_can() {
    let (mut agreed, mut java_threw) = (0, 0);
    for f in lines("STATUS") {
        let what = format!("{} {} {}", f[0], f[1], f[2]);
        let p = unhex(&f[2]);
        let hw = hardware(&f[1]);
        let ours = StatusPayload::parse(&p);
        if p.len() < 24 {
            assert!(ours.is_err(), "{}", what);
            assert_eq!(f[3], "ERROR", "{}", what);
            continue;
        }
        let s = ours.unwrap_or_else(|e| panic!("{}: {}", what, e));
        assert_firmware_status(&s, &p, &what);
        if f[3] == "ERROR" {
            // The Java throws: on every status of 64 bytes or more (its split-storage buffer is
            // three bytes), on flags whose top bit is set (Long.parseLong), and between the
            // firmware's lengths.
            let top_bit = p.len() >= 34 && p[33] >= 0x80;
            let between = matches!(p.len(), 25 | 27..=33 | 35..=46);
            assert!(p.len() >= 64 || top_bit || between, "{}: {}", what, f[4]);
            java_threw += 1;
            continue;
        }
        agreed += 1;
        let java = fields(&f[4..]);
        let flags = s.flags;
        let flag = |get: fn(&StatusFlags) -> bool| flags.as_ref().is_some_and(get) as u8;
        // The Java's departures, each against its own rule: the percentage signed, and under 64
        // bytes the storage sizes read in 24 bits.
        let java_pct = (p[12] as i8) as f64;
        let u24 = |at: usize| le(&p, at, 3) as i64;
        let java_free = u24(21);
        let banks = p.len() >= 56;
        let java_bank = |at: usize| if banks { u24(at) } else { -1 };
        // A status the Java reads holds no capacity (under 64 bytes): ours gives none, where the
        // Java takes it from the board (updateStorageCapacitykBBasedOnHw).
        assert_eq!(
            (s.storage_capacity_kb, s.storage_other_kb),
            (None, None),
            "{}",
            what
        );
        let java_capacity: i64 = if hw.is_some_and(|h| h.major == 68 && h.minor == 8) {
            128 * 1024
        } else {
            512 * 1024
        };
        let java_other = if banks {
            java_capacity - (java_free + u24(47) + u24(50) + u24(53))
        } else {
            -1
        };
        let ours: BTreeMap<String, String> = [
            ("id", s.verisense_id.clone()),
            ("mv", format!("{:?}", s.battery_level_millivolts as f64)),
            ("pct", format!("{:?}", java_pct)),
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
            (
                "secondary",
                flag(|f| f.repeated_battery_measurement).to_string(),
            ),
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
            ("freekb", java_free.to_string()),
            ("fullkb", java_bank(47).to_string()),
            ("todelkb", java_bank(50).to_string()),
            ("badkb", java_bank(53).to_string()),
            ("otherkb", java_other.to_string()),
            ("capacitykb", java_capacity.to_string()),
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
        let or_never = |v: Option<f64>| v.unwrap_or(-1.0);
        let next_never = if p.len() > 34 { -1.0 } else { 0.0 };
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
    assert!(
        agreed > 100 && java_threw > 100,
        "{} {}",
        agreed,
        java_threw
    );
}

#[test]
fn the_production_configuration_is_read_and_made_as_the_java_driver_does_in_its_13_bytes() {
    let (mut board_0, mut twelve) = (0, 0);
    for f in lines("PRODCONFIG") {
        let what = format!("{} {}", f[0], f[1]);
        let p = unhex(&f[1]);
        let ours = ProductionConfig::parse(&p);
        if p.len() == 12 && f[2] == "ERROR" {
            // The Java throws on 12 bytes, which no firmware sends: the firmware's internal
            // version is then byte 11 alone.
            let c = ours.unwrap_or_else(|e| panic!("{}: {}", what, e));
            assert_eq!(c.firmware.internal, p[11] as u16, "{}", what);
            twelve += 1;
            continue;
        }
        if f[2] != "OK" {
            // FALSE (not 0x5A) or ERROR.
            assert!(ours.is_err(), "{}: the Java gives {}", what, f[2]);
            continue;
        }
        let c = ours.unwrap_or_else(|e| panic!("{}: {}", what, e));
        let java = fields(&f[3..]);
        let bytes = c.bytes().unwrap();
        // The Java writes the first 13 bytes; all 56 are written, the rest as they were read or,
        // where the configuration was shorter, the firmware's defaults (hardware internal 0, no
        // text fields, DFU on).
        assert_eq!(bytes.len(), 56, "{}", what);
        assert_eq!(c.extension.is_some(), p.len() >= 15, "{}", what);
        if p.len() >= 55 {
            assert_eq!(bytes[13..55], p[13..55], "{}", what);
        } else {
            assert_eq!(bytes[13..15], [0x00, 0x00], "{}", what);
            assert_eq!(bytes[15..55], [0xFF; 40], "{}", what);
        }
        assert_eq!(bytes[55], p.get(55).map_or(0x01, |b| b & 0x01), "{}", what);
        let generated = &bytes[..13];
        // The Java reads board 0 as the development board's 64; it stays 0, no board code.
        let java_major = if p[7] == 0 {
            assert_eq!(c.hardware.major, 0, "{}", what);
            board_0 += 1;
            64
        } else {
            c.hardware.major
        };
        // The Java takes the versions' bytes as signed.
        let ours: BTreeMap<String, String> = [
            ("id", c.verisense_id()),
            ("mo", c.manufacturing_order_number.clone()),
            ("mac", c.mac_id_short.clone()),
            (
                "hw",
                format!("{}.{}.0", java_major as i8, c.hardware.minor as i8),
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
                generated.iter().map(|b| format!("{:02x}", b)).collect(),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        // The 13 bytes the Java generates are the board as the Java corrected it.
        let java = java
            .into_iter()
            .map(|(k, v)| match (k.as_str(), p[7]) {
                ("generated", 0) => (k, format!("{}00{}", &v[..14], &v[16..])),
                _ => (k, v),
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(ours, java, "{}", what);
    }
    assert_eq!((board_0, twelve), (1, 1));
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
        // The Java's 13 bytes, then the firmware's defaults to 56, DFU on.
        let b = c.bytes().unwrap();
        assert_eq!(b[..13], unhex(&f[7]), "{:?}", f);
        assert_eq!(b[13..15], [0, 0]);
        assert_eq!(b[15..55], [0xFF; 40]);
        assert_eq!(b[55], 0x01);
    }
}

#[test]
fn the_time_is_read_and_written_as_the_java_driver_does() {
    let mut longer = 0;
    for f in lines("TIME") {
        let p = unhex(&f[0]);
        let ours = TimePayload::parse(&p);
        if f[1] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        // The firmware sends seven bytes (PLD_NUM_BYTES_TIME); the Java reads the first seven of
        // more, which are refused.
        if p.len() != 7 {
            assert!(p.len() > 7 && ours.is_err(), "{}", f[0]);
            longer += 1;
            continue;
        }
        let t = ours.unwrap();
        let java = fields(&f[2..]);
        assert_eq!(t.minutes.to_string(), java["minutes"], "{}", f[0]);
        assert_eq!(t.ticks.to_string(), java["ticks"], "{}", f[0]);
        assert_double(&java["ms"], t.ms(), &f[0]);
    }
    assert_eq!(longer, 1);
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
    let mut departed = 0;
    for f in lines("PENDING") {
        let bytes = unhex(&f[0]);
        let p = PendingEvents::parse(&bytes);
        let ours = format!(
            "status={} data={} time={}",
            p.status as u8, p.data as u8, p.time_sync as u8
        );
        // A byte names its property in its low nibble; the Java matches the whole byte.
        let has = |n: u8| bytes.iter().any(|&b| b & 0x0F == n) as u8;
        let nibbles = format!("status={} data={} time={}", has(1), has(2), has(5));
        assert_eq!(ours, nibbles, "{}", f[0]);
        departed += (ours != f[1..].join(" ")) as usize;
    }
    // 11 12 15.
    assert_eq!(departed, 1);
}

#[test]
fn the_record_buffers_are_read_in_the_firmwares_sizes_as_the_java_reads_them_there() {
    let mut departed = 0;
    for f in lines("RECORDBUF") {
        let p = unhex(&f[1]);
        let ours = RecordBufferDetails::parse(&p);
        // The firmware's buffers are 26 bytes, or 19 in the older layout.
        let size = match p.len() {
            0 => None,
            n if n % 26 == 0 => Some(26),
            n if n % 19 == 0 => Some(19),
            _ => None,
        };
        let Some(size) = size else {
            assert!(ours.is_err(), "{}", f[0]);
            departed += (f[2] == "OK") as usize;
            continue;
        };
        let buffers = ours.unwrap_or_else(|e| panic!("{}: {}", f[0], e));
        assert_eq!(buffers.len(), p.len() / size, "{}", f[0]);
        for (d, b) in buffers.iter().zip(p.chunks(size)) {
            assert_eq!((d.buffer_index, d.buffer_state), (b[0], b[1]), "{}", f[0]);
            assert_eq!(d.packaged_payload_index as u64, le(b, 2, 2));
            assert_eq!(d.temperature_data as u64, le(b, 17, 2));
            assert_eq!(
                d.data_ts_uc_clock,
                (size == 26).then(|| (le(b, 19, 4) as u32, le(b, 23, 3) as u32))
            );
        }
        if f[2] == "ERROR" {
            // One 26-byte buffer, which the Java halves.
            assert_eq!(p.len(), 26, "{}", f[0]);
            departed += 1;
            continue;
        }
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
    // The empty payload and 40, 48, 54 and 60 bytes, which the Java reads; and 26.
    assert_eq!(departed, 6);
}

#[test]
fn the_rwc_schedule_is_read_as_the_firmware_writes_it() {
    for f in lines("RWC") {
        let p = unhex(&f[1]);
        let ours = RwcSchedule::parse(&p);
        if f[2] == "ERROR" {
            assert!(ours.is_err(), "{}", f[0]);
            continue;
        }
        let r = ours.unwrap_or_else(|e| panic!("{}: {}", f[0], e));
        let java = fields(&f[3..]);
        // The control counter: the firmware's PENDING_EVENT index; the Java's labels, as its
        // own table gives them, kept beside.
        let firmware = match p[7] {
            0 => Some(BleControlCounter::Status),
            1 => Some(BleControlCounter::RtcSync),
            2 => Some(BleControlCounter::DataTransfer),
            3 => Some(BleControlCounter::Status2),
            0xFF => Some(BleControlCounter::Never),
            _ => None,
        };
        assert_eq!(r.ble_control_counter, firmware, "{}", f[0]);
        let java_counter = match p[7] {
            0 => "Data_Transfer",
            1 => "Status",
            2 => "RTC_Sync",
            0xFF => "Never",
            _ => "-",
        };
        assert_eq!(java["counter"], java_counter, "{}", f[0]);
        // The alarms: eight bytes of minutes; the Java reads the low four.
        let alarm = |at: usize, ours: u64, key: &str| {
            assert_eq!(ours, le(&p, at, 8), "{} {}", f[0], key);
            assert_eq!(java[key], le(&p, at, 4).to_string(), "{} {}", f[0], key);
        };
        alarm(
            8,
            r.ble_next_alarm_time_minutes_data_transfer,
            "datatransfer",
        );
        alarm(16, r.ble_next_alarm_time_minutes_status, "status");
        alarm(24, r.ble_next_alarm_time_minutes_rtc_sync, "rtcsync");
        alarm(32, r.ble_next_alarm_time_minutes_retry, "retry");
        match r.adaptive_scheduler {
            Some(a) => alarm(42, a.next_alarm_time_minutes, "adaptive"),
            None => assert_eq!(java["adaptive"], "0"),
        }
        match r.flash_write_retry {
            Some(w) => alarm(52, w.next_alarm_time_minutes, "flashwriteretry"),
            None => assert_eq!(java["flashwriteretry"], "0"),
        }
        let adaptive = r.adaptive_scheduler;
        let flash = r.flash_write_retry;
        let ours: BTreeMap<String, String> = [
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
        let java_rest: BTreeMap<String, String> = java
            .iter()
            .filter(|(k, _)| ours.contains_key(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert_eq!(ours, java_rest, "{}", f[0]);
        assert_double(&java["now"], r.current_time_ms, &f[0]);
        // The reference's payloads stop short of the later alarms.
        assert!(p.len() < 71 && r.ble_next_alarm_time_minutes_status2.is_none());
    }
}

#[test]
fn the_event_log_is_read_as_the_java_driver_reads_it_with_the_firmwares_newer_events_named() {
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
            match LogEvent::from_code(event) {
                // The firmware's events from 44 (eventLog.h), which the Java gives by number.
                Some(e) if event >= 44 => {
                    assert_eq!(j[3], event.to_string());
                    assert_ne!(java_name(e), j[3]);
                }
                // The firmware's names for 11 and 12, where the Java's drop "SOFT_DEVICE".
                Some(e) if event == 11 || event == 12 => {
                    assert_eq!(format!("{}_SOFT_DEVICE", j[3]), java_name(e));
                }
                Some(e) => assert_eq!(java_name(e), j[3], "{}: {}", f[0], java),
                None => assert_eq!(event.to_string(), j[3], "{}: {}", f[0], java),
            }
        }
    }
}

#[test]
fn the_flash_lookup_table_is_read_as_the_firmware_sends_it() {
    let mut departed = 0;
    for f in lines("LOOKUP") {
        let p = match f[0].as_str() {
            "java_resource" => message_payload(LOOKUP_TABLE_MESSAGE),
            "java_resource_with_a_byte_more" => {
                let mut p = message_payload(LOOKUP_TABLE_MESSAGE);
                p.push(0);
                p
            }
            _ => unhex(&f[1]),
        };
        let ours = MemoryLookupTable::parse(&p);
        // The firmware's: the tail and head, four bytes, then banks of three; or banks alone.
        let prefixed = match p.len() % 3 {
            0 => false,
            1 if p.len() >= 4 => true,
            _ => {
                assert!(ours.is_err(), "{}", f[0]);
                departed += (f[2] == "OK") as usize;
                continue;
            }
        };
        let t = ours.unwrap_or_else(|e| panic!("{}: {}", f[0], e));
        let start = if prefixed { 4 } else { 0 };
        assert_eq!(
            t.tail_and_head,
            prefixed.then(|| (le(&p, 0, 2) as u16, le(&p, 2, 2) as u16))
        );
        assert_eq!(t.banks.len(), (p.len() - start) / 3, "{}", f[0]);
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
        // The Java takes the tail and head only from 50692 bytes, and skips a last byte.
        if prefixed && p.len() != 50692 {
            assert_ne!(ours, f[2..].join(" "), "{}", f[0]);
            departed += 1;
        } else {
            assert_eq!(ours, f[2..].join(" "), "{}", f[0]);
        }
    }
    // The ten bytes, and 1, 4, 7 and 10.
    assert_eq!(departed, 5);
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

// The firmware's payloads where the Java is wrong or silent.

/// A status of 66 bytes, as the firmware builds it (asm_payload_parse.c), each field distinct.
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

#[test]
fn a_status_of_66_bytes_gives_every_field_the_firmware_sends() {
    let s = StatusPayload::parse(&status_66()).unwrap();
    assert_eq!(s.verisense_id, "26011401EF29");
    assert_eq!(s.status_timestamp_ms, 1000.0 * 60000.0 + 500.0);
    assert_eq!(s.battery_level_millivolts, 3300);
    assert_eq!(s.battery_percentage, 200);
    assert_eq!(s.last_transfer_success_timestamp_ms, None);
    assert_eq!(
        s.last_transfer_fail_timestamp_ms,
        Some(900.0 * 60000.0 + 1000.0)
    );
    assert_eq!(s.storage_free_kb, 0x0403_0201);
    assert_eq!(s.storage_full_kb, Some(0x0500_0010));
    assert_eq!(s.storage_to_del_kb, Some(0x0600_0020));
    assert_eq!(s.storage_bad_kb, Some(0x0100_0030));
    assert_eq!(s.storage_capacity_kb, Some(0x0080_0000));
    assert_eq!(
        s.storage_other_kb,
        Some(0x0080_0000 - (0x0403_0201i64 + 0x0500_0010 + 0x0600_0020 + 0x0100_0030))
    );
    assert_eq!(s.battery_voltage_fall_counter, Some(7));
    let flags = s.flags.unwrap();
    assert!(flags.usb_powered && flags.power_is_good && flags.repeated_battery_measurement);
    assert!(!flags.recording_paused && !flags.first_boot);
    assert_eq!(
        (
            flags.flash_write_retry_counter_short_try,
            flags.flash_write_retry_counter_long_try,
            flags.flash_write_fail_counter
        ),
        (2, 3, 4)
    );
    // 200 failed syncs: the Java refuses the status from 128.
    assert_eq!(flags.failed_ble_connection_attempt_count, 200);
    assert_eq!(s.next_sync_attempt_timestamp_ms, Some(1200.0 * 60000.0));
    assert_eq!(s.next_sync_attempt_minutes, Some(1200));
    assert_eq!(
        s.charger,
        Some(Charger {
            present: true,
            status_value: 4,
            status: ChargerStatus::TrickleCharging
        })
    );
    assert_eq!(s.usb_dfu_bootloader, Some(true));
}

#[test]
fn a_status_reads_each_field_the_firmware_sent_it_whole() {
    let full = status_66();
    for len in 24..=66 {
        let s = StatusPayload::parse(&full[..len]).unwrap();
        assert_firmware_status(&s, &full[..len], &len.to_string());
    }
    assert!(StatusPayload::parse(&full[..23]).is_err());
}

#[test]
fn a_status_gives_the_capacity_only_from_64_bytes() {
    let full = status_66();
    for len in [24, 47, 56, 60, 63] {
        let s = StatusPayload::parse(&full[..len]).unwrap();
        assert_eq!(
            (s.storage_capacity_kb, s.storage_other_kb),
            (None, None),
            "{}",
            len
        );
    }
    let s = StatusPayload::parse(&full[..64]).unwrap();
    assert_eq!(s.storage_capacity_kb, Some(0x0080_0000));
    assert!(s.storage_other_kb.is_some());
}

#[test]
fn the_charger_status_takes_the_firmwares_three_bits() {
    let mut p = status_66();
    // VERISENSE_COMMUNICATION_PROTOCOL.md 7.2: 5 and 6 are reserved, "to be treated as unknown
    // by hosts"; 7 is not read yet.
    for (value, status) in [
        (0, ChargerStatus::BadBattery),
        (1, ChargerStatus::Charging),
        (2, ChargerStatus::ChargingComplete),
        (3, ChargerStatus::PowerDown),
        (4, ChargerStatus::TrickleCharging),
        (5, ChargerStatus::Unknown),
        (6, ChargerStatus::Unknown),
        (7, ChargerStatus::NotRead),
    ] {
        p[64] = 0x01 | value << 1;
        let c = StatusPayload::parse(&p).unwrap().charger.unwrap();
        assert_eq!((c.present, c.status_value, c.status), (true, value, status));
        assert_eq!(ChargerStatus::from_value(value), status);
        // The firmware writes the status only with a charger, and the byte clear without one:
        // there is no charger to read, whatever bits 1-3 hold.
        p[64] = value << 1;
        let c = StatusPayload::parse(&p).unwrap().charger.unwrap();
        assert_eq!(
            (c.present, c.status_value, c.status),
            (false, value, ChargerStatus::NotRead)
        );
    }
}

#[test]
fn each_board_has_the_charger_chip_the_firmware_gives_it() {
    let hw = |major, minor| HardwareVersion { major, minor };
    for (board, internal, chip) in [
        (hw(62, 0), 0, Some(ChargerChip::Lm3658d)),
        (hw(62, 3), 0, Some(ChargerChip::Lm3658d)),
        (hw(68, 7), 0, None),
        (hw(68, 7), 1, Some(ChargerChip::Ltc4123)),
        (hw(68, 8), 0, Some(ChargerChip::Ltc4123)),
        (hw(68, 9), 0, Some(ChargerChip::Xc6803)),
        (hw(68, 10), 0, Some(ChargerChip::Xc6803)),
        (hw(61, 4), 0, None),
        (hw(61, 5), 0, Some(ChargerChip::Xc6803)),
        (hw(61, 6), 0, Some(ChargerChip::Xc6803)),
        (hw(63, 3), 0, None),
        (hw(64, 1), 0, None),
    ] {
        assert_eq!(
            charger_chip(board, internal),
            chip,
            "{:?} {}",
            board,
            internal
        );
    }
}

/// A production configuration of 56 bytes (docs/VERISENSE_PRODUCTION_CONFIGURATION.md 2).
fn production_config_56(
    prefix: &[u8],
    passkey_id: [u8; 2],
    passkey: [u8; 6],
    flags: u8,
) -> Vec<u8> {
    let mut p = vec![0x5A, 0x29, 0xEF, 0x01, 0x14, 0x01, 0x26, 61, 5, 2, 0, 19, 0];
    p.extend_from_slice(&0x0001u16.to_le_bytes());
    p.extend_from_slice(&passkey_id);
    p.extend_from_slice(&passkey);
    p.extend_from_slice(prefix);
    p.resize(55, 0xFF);
    p.push(flags);
    p
}

#[test]
fn a_production_configuration_of_56_bytes_gives_the_firmwares_fields_and_is_made_again() {
    let p = production_config_56(b"Trial-", *b"01", [0; 6], 0x01);
    let c = ProductionConfig::parse(&p).unwrap();
    assert_eq!(c.verisense_id(), "26011401EF29");
    assert_eq!(
        c.hardware,
        HardwareVersion {
            major: 61,
            minor: 5
        }
    );
    assert_eq!(
        c.firmware,
        FirmwareVersion {
            major: 2,
            minor: 0,
            internal: 19
        }
    );
    let e = c.extension.clone().unwrap();
    assert_eq!(e.hardware_internal, 1);
    assert_eq!(e.passkey_id, Some(*b"01"));
    // A passkey that is set reads back masked as zeros, and is written back as zeros.
    assert_eq!(e.passkey, Some([0; 6]));
    assert_eq!(e.advertising_name_prefix.as_deref(), Some(&b"Trial-"[..]));
    assert!(c.dfu_enabled);
    assert_eq!(c.bytes().unwrap(), p);
    assert_eq!(
        c.advertised_name().as_deref(),
        Some("Trial--01-26011401EF29")
    );
    assert_eq!(c.clinical_trial_passkey(), None);
}

#[test]
fn the_dfu_flag_is_written_clear_when_off_and_reads_on_under_56_bytes() {
    let p = production_config_56(&[], [0xFF; 2], [0xFF; 6], 0xFF);
    let mut c = ProductionConfig::parse(&p).unwrap();
    // An erased flags byte reads as on.
    assert!(c.dfu_enabled);
    c.dfu_enabled = false;
    let b = c.bytes().unwrap();
    assert_eq!((b.len(), b[55]), (56, 0x00));
    assert!(!ProductionConfig::parse(&b).unwrap().dfu_enabled);
    // Shorter, it has no flag; written so, the firmware turns DFU on (asm_payload_parse.c,
    // CMD_AR_CFG_PROD). Firmware from January 2022 to May 2026 sends 55 bytes.
    for len in [11, 12, 13, 15, 55] {
        let c = ProductionConfig::parse(&p[..len]).unwrap();
        assert!(c.dfu_enabled, "{}", len);
        // Written whole, the flag on.
        let b = c.bytes().unwrap();
        assert_eq!((b.len(), b[55]), (56, 0x01), "{}", len);
    }
    let mut p = p;
    p[55] = 0xFE;
    assert!(!ProductionConfig::parse(&p).unwrap().dfu_enabled);
}

#[test]
fn a_production_configuration_gives_each_field_it_holds_whole() {
    let p = production_config_56(b"Trial", *b"01", *b"123456", 0x01);
    // 11 and 13 bytes as firmware before ASM-1845 sends, 12 and 14 as none does.
    for len in [11, 12, 13, 14] {
        let c = ProductionConfig::parse(&p[..len]).unwrap();
        assert_eq!(c.extension, None, "{}", len);
        assert_eq!(c.advertised_name(), None, "{}", len);
    }
    // The firmware's internal version: none, byte 11 alone, then both.
    let internal = |len: usize| {
        ProductionConfig::parse(&p[..len])
            .unwrap()
            .firmware
            .internal
    };
    assert_eq!((internal(11), internal(12), internal(13)), (0, 19, 19));
    let mut q = p.clone();
    q[12] = 0x01;
    assert_eq!(
        ProductionConfig::parse(&q[..12]).unwrap().firmware.internal,
        19
    );
    assert_eq!(
        ProductionConfig::parse(&q[..13]).unwrap().firmware.internal,
        0x0113
    );
    // The hardware internal version from 15 bytes, the passkey ID from 17, the passkey from 23,
    // the prefix from 55.
    let e = |len: usize| {
        ProductionConfig::parse(&p[..len])
            .unwrap()
            .extension
            .unwrap()
    };
    assert_eq!(e(15).hardware_internal, 1);
    assert_eq!((e(16).passkey_id, e(17).passkey_id), (None, Some(*b"01")));
    assert_eq!((e(22).passkey, e(23).passkey), (None, Some(*b"123456")));
    assert_eq!(
        (e(54).advertising_name_prefix, e(55).advertising_name_prefix),
        (None, Some(b"Trial".to_vec()))
    );
    assert!(ProductionConfig::parse(&p[..10]).is_err());
}

#[test]
fn board_1_is_the_legacy_imu_board_and_0_no_board() {
    // shimmer_boards.h: ASM_HW_IMU_LEGACY_01 is 1, given an early SR61's sensors; no board is 0.
    let mut p = production_config_56(&[], [0xFF; 2], [0xFF; 6], 0x01);
    for (byte, major) in [(1, 61), (0, 0), (61, 61), (64, 64), (68, 68), (2, 2)] {
        p[7] = byte;
        let c = ProductionConfig::parse(&p).unwrap();
        assert_eq!(c.hardware.major, major, "{}", byte);
        assert_eq!(correct_hw_version(byte), major);
    }
}

#[test]
fn the_advertised_name_is_the_prefix_the_passkey_id_and_the_id() {
    let c = |prefix: &[u8], id: [u8; 2]| {
        ProductionConfig::parse(&production_config_56(prefix, id, [0xFF; 6], 1)).unwrap()
    };
    // No prefix: the firmware's own, "Verisense-", which carries its dash.
    assert_eq!(
        c(&[], [0xFF; 2]).advertised_name().as_deref(),
        Some("Verisense-26011401EF29")
    );
    assert_eq!(
        c(b"Verisense", *b"01").advertised_name().as_deref(),
        Some("Verisense-01-26011401EF29")
    );
    // A 13-byte configuration's firmware is too old for these rules.
    assert_eq!(
        ProductionConfig::parse(&production_config_56(&[], [0xFF; 2], [0xFF; 6], 1)[..13])
            .unwrap()
            .advertised_name(),
        None
    );
}

#[test]
fn a_device_with_no_passkey_set_pairs_with_the_clinical_trial_passkey() {
    for (id, passkey) in [
        ("1809260136F8", "896248"),
        ("180926013608", "896008"),
        ("19100501363F", "905063"),
    ] {
        let mut c = ProductionConfig::new(
            &id[8..],
            &id[..8],
            HardwareVersion {
                major: 61,
                minor: 1,
            },
            FirmwareVersion {
                major: 1,
                minor: 2,
                internal: 0,
            },
        );
        c.extension = Some(ProductionConfigExtension {
            hardware_internal: 0,
            passkey_id: None,
            passkey: None,
            advertising_name_prefix: None,
        });
        assert_eq!(
            c.clinical_trial_passkey().as_deref(),
            Some(passkey),
            "{}",
            id
        );
        // Any of the three set, and it pairs otherwise.
        c.extension.as_mut().unwrap().passkey_id = Some(*b"00");
        assert_eq!(c.clinical_trial_passkey(), None);
    }
}

#[test]
fn record_buffers_of_the_older_19_byte_layout_have_no_microcontroller_clock() {
    let p: Vec<u8> = (0..38).collect();
    let b = RecordBufferDetails::parse(&p).unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!((b[1].buffer_index, b[1].data_ts_uc_clock), (19, None));
    assert!(RecordBufferDetails::parse(&[]).is_err());
    assert!(RecordBufferDetails::parse(&p[..37]).is_err());
}

#[test]
fn the_rwc_schedule_reads_eight_byte_alarms_and_the_later_ones() {
    let mut p = vec![0u8; 95];
    p[7] = 3;
    for (i, at) in [8, 16, 24, 32, 42, 52, 63, 71, 79, 87]
        .into_iter()
        .enumerate()
    {
        p[at..at + 8].copy_from_slice(&(0x1_0000_0000u64 + i as u64).to_le_bytes());
    }
    p[41] = 1;
    let r = RwcSchedule::parse(&p).unwrap();
    assert_eq!(r.ble_control_counter, Some(BleControlCounter::Status2));
    assert_eq!(r.ble_next_alarm_time_minutes_data_transfer, 0x1_0000_0000);
    assert_eq!(r.ble_next_alarm_time_minutes_retry, 0x1_0000_0003);
    assert_eq!(
        r.adaptive_scheduler.unwrap().next_alarm_time_minutes,
        0x1_0000_0004
    );
    assert_eq!(
        r.flash_write_retry.unwrap().next_alarm_time_minutes,
        0x1_0000_0005
    );
    assert_eq!(
        (
            r.ble_next_alarm_time_minutes_status2,
            r.next_alarm_time_minutes_ppg_measurement,
            r.next_alarm_time_minutes_step_counter_reset,
            r.next_alarm_time_minutes_inactivity_detection
        ),
        (
            Some(0x1_0000_0006),
            Some(0x1_0000_0007),
            Some(0x1_0000_0008),
            Some(0x1_0000_0009)
        )
    );
    let r = RwcSchedule::parse(&p[..87]).unwrap();
    assert_eq!(
        r.next_alarm_time_minutes_step_counter_reset,
        Some(0x1_0000_0008)
    );
    assert_eq!(r.next_alarm_time_minutes_inactivity_detection, None);
}

#[test]
fn the_event_log_names_the_firmwares_later_events() {
    for (code, event) in [
        (11, LogEvent::UsbPluggedInSoftDevice),
        (12, LogEvent::UsbPluggedOutSoftDevice),
        (44, LogEvent::UsbPluggedInPinHandler),
        (49, LogEvent::BatteryChargerStatusPowerDown),
        (61, LogEvent::WriteToFlashFailReadBackVerify),
        (64, LogEvent::SlowSensorTempSampleFailStreak),
    ] {
        assert_eq!(LogEvent::from_code(code), Some(event));
        assert_eq!(event.code(), code);
    }
    assert_eq!(LogEvent::from_code(65), None);
}

#[test]
fn the_ble_link_parameters_are_read_as_the_firmware_sends_them() {
    let p = [0xF7, 0x00, 0xFB, 0x00, 0x0C, 0x00, 0x02, 0x02, 0x07, 0x01];
    let l = BleLinkParameters::parse(&p).unwrap();
    assert_eq!((l.att_mtu, l.max_data_length), (247, 251));
    assert_eq!(l.connection_interval_ms(), 15.0);
    assert_eq!((l.tx_phy, l.rx_phy, l.link_connected), (2, 2, true));
    assert!(l.phy_update_requested());
    assert!(l.connection_parameters_update_requested());
    assert!(l.data_length_update_requested());
    assert!(!l.not_connected());
    assert!(BleLinkParameters::parse(&p[..9]).is_err());
    // The firmware writes 1 or 0; anything but 0 reads as connected.
    for (byte, connected) in [(0x00, false), (0x01, true), (0x02, true), (0xFF, true)] {
        let mut q = p;
        q[9] = byte;
        assert_eq!(
            BleLinkParameters::parse(&q).unwrap().link_connected,
            connected
        );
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
    let s = StatusPayload::parse(payload).unwrap();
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
    let b = c.bytes().unwrap();
    assert_eq!(b[..13], *payload);
    assert_eq!(b.len(), 56);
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
    // Byte 7 is 0: the Status1 event's schedule, by the firmware's PENDING_EVENT.
    assert_eq!(r.ble_control_counter, Some(BleControlCounter::Status));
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
    match MessageAssembler::new().push(message).as_slice() {
        [Received::Message(m)] => m.payload.clone(),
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
    let s = StatusPayload::parse(&payload).unwrap();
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
        if let [Received::Message(m)] = a.push(n).as_slice() {
            log = Some(m.clone());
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
fn a_status_of_65_bytes_gives_the_storage_sizes_the_capacity_and_the_charger() {
    let base = received(&STATUS_65);
    assert_eq!(base.len(), 65);
    let with = |changes: &[(usize, u8)]| {
        let mut p = base.clone();
        for &(at, v) in changes {
            p[at] = v;
        }
        StatusPayload::parse(&p).unwrap()
    };
    // Each size's three low bytes and its fourth (57-59), or four together (bad, capacity).
    let n = 0x1100_0012;
    assert_eq!(
        with(&[(47, 0x12), (48, 0), (49, 0), (58, 0x11)]).storage_full_kb,
        Some(n)
    );
    assert_eq!(
        with(&[(50, 0x12), (51, 0), (52, 0), (59, 0x11)]).storage_to_del_kb,
        Some(n)
    );
    assert_eq!(
        with(&[(53, 0x12), (54, 0), (55, 0), (56, 0x11)]).storage_bad_kb,
        Some(n)
    );
    assert_eq!(
        with(&[(21, 0x12), (22, 0), (23, 0), (57, 0x11)]).storage_free_kb,
        n
    );
    assert_eq!(
        with(&[(60, 0x12), (61, 0), (62, 0), (63, 0x11)]).storage_capacity_kb,
        Some(n)
    );
    let charger = |b: u8| with(&[(64, b)]).charger.unwrap();
    assert!(!charger(0b0000_0000).present);
    assert!(charger(0b0000_0001).present);
    for (bits, status) in [
        (0b000, ChargerStatus::BadBattery),
        (0b010, ChargerStatus::Charging),
        (0b100, ChargerStatus::ChargingComplete),
        (0b110, ChargerStatus::PowerDown),
    ] {
        assert_eq!(charger(0x01 | bits).status, status);
    }
}

#[test]
fn pending_events_name_each_property_in_a_bytes_low_nibble() {
    // asm_payload_parse.c, CMD_AR_PEND_EVT writes the properties themselves.
    let p = PendingEvents::parse(&[0x11]);
    assert!(p.status && !p.data && !p.time_sync);
    assert!(PendingEvents::parse(&[0x15]).time_sync);
    let p = PendingEvents::parse(&[0x31, 0x32]);
    assert!(p.status && p.data && !p.time_sync);
    assert_eq!(
        PendingEvents::parse(&[0x0C, 0xF0]),
        PendingEvents::default()
    );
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
fn a_time_is_seven_bytes() {
    // PLD_NUM_BYTES_TIME (asm_payload_parse.h).
    let t = [0x02, 0x00, 0x00, 0x00, 0x3D, 0xD5, 0x15];
    assert!(TimePayload::parse(&t).is_ok());
    assert!(TimePayload::parse(&t[..6]).is_err());
    assert!(TimePayload::parse(&[&t[..], &[0x00]].concat()).is_err());
    assert!(TimePayload::parse(&[]).is_err());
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
fn a_status_of_65_and_66_bytes_gives_the_charger_and_the_dfu_bootloader() {
    let mut p = vec![0u8; 65];
    p[..6].copy_from_slice(&[0x29, 0xEF, 0x01, 0x14, 0x01, 0x26]);
    p[6] = 0x0A;
    p[10..13].copy_from_slice(&[0xE4, 0x0C, 95]);
    p[13] = 0x03;
    p[17] = 0x04;
    p[21..24].copy_from_slice(&[0x34, 0x12, 0x00]);
    p[24] = 0x02;
    p[26] = 0x2D;
    p[60..64].copy_from_slice(&[0x00, 0x20, 0x00, 0x00]);
    p[64] = 0x09;
    let s = StatusPayload::parse(&p).unwrap();
    assert_eq!(s.verisense_id, "26011401EF29");
    assert_eq!(s.battery_level_millivolts, 3300);
    assert_eq!(s.battery_percentage, 95);
    assert_eq!(s.storage_free_kb, 0x1234);
    assert_eq!(s.storage_capacity_kb, Some(8192));
    let flags = s.flags.unwrap();
    assert!(flags.usb_powered && !flags.recording_paused && flags.flash_is_full);
    assert_eq!(s.battery_voltage_fall_counter, Some(2));
    let charger = s.charger.unwrap();
    assert!(charger.present);
    assert_eq!(charger.status_value, 4);
    assert_eq!(charger.status, ChargerStatus::TrickleCharging);
    // 65 bytes predate the second flags byte.
    assert_eq!(s.usb_dfu_bootloader, None);
    p.push(0x01);
    assert_eq!(
        StatusPayload::parse(&p).unwrap().usb_dfu_bootloader,
        Some(true)
    );
    p[65] = 0x00;
    assert_eq!(
        StatusPayload::parse(&p).unwrap().usb_dfu_bootloader,
        Some(false)
    );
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
fn a_record_buffer_of_26_bytes_is_read() {
    let b = RecordBufferDetails::parse(&RECORD_BUFFER_ROW).unwrap();
    assert_eq!(b.len(), 1);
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
    // The firmware's PENDING_EVENT 1 is the RTC sync's.
    assert_eq!(r.ble_control_counter, Some(BleControlCounter::RtcSync));
    assert_eq!(r.ble_next_alarm_time_minutes_status, 11);
    assert_eq!(r.retry_count, 3);
    assert!(r.retry_operation_ble_on);
    assert!(r.adaptive_scheduler.unwrap().on);
    assert_eq!(
        r.flash_write_retry.unwrap().current_operation,
        Some(FlashWriteRetryOperation::AttemptFlashWrite)
    );
}

#[test]
fn a_lookup_table_of_ten_bytes_has_the_tail_and_head_then_two_banks() {
    let t = MemoryLookupTable::parse(&[0x34, 0x12, 0x78, 0x56, 0x81, 0x01, 0x00, 0x03, 0x2A, 0x00])
        .unwrap();
    assert_eq!(t.tail_and_head, Some((0x1234, 0x5678)));
    assert_eq!(t.banks.len(), 2);
    assert_eq!(t.banks[0].bank_status(), Some(BankStatus::Full));
    assert!(t.banks[0].is_waiting_to_be_written_to_flash());
    assert_eq!(t.banks[1].bank_status(), Some(BankStatus::Empty));
    assert_eq!(t.banks[1].payload_index, 42);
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

#[test]
fn the_ble_optimisation_result_names_what_was_asked_for() {
    let result = |mask: u8| BleLinkParameters::parse(&[0, 0, 0, 0, 0, 0, 1, 1, mask, 1]).unwrap();
    assert!(result(0x80).not_connected());
    assert!(!result(0x00).not_connected());
    let r = result(0x07);
    assert!(r.phy_update_requested() && r.connection_parameters_update_requested());
    assert!(r.data_length_update_requested() && !r.not_connected());
    let r = result(0x02);
    assert!(!r.phy_update_requested() && r.connection_parameters_update_requested());
    assert!(!r.data_length_update_requested());
}

#[test]
fn a_fixed_lipo_is_on_the_boards_the_firmware_gives_one() {
    let hw = |major, minor| HardwareVersion { major, minor };
    for (board, lipo) in [
        (hw(62, 0), true),
        (hw(62, 3), true),
        (hw(61, 4), false),
        (hw(61, 5), true),
        (hw(61, 6), true),
        (hw(68, 5), false),
        (hw(68, 8), false),
        (hw(68, 9), true),
        (hw(68, 10), true),
        (hw(63, 3), false),
        (hw(64, 0), false),
    ] {
        assert_eq!(is_lipo_present(board), lipo, "{:?}", board);
    }
}

#[test]
fn gsr_is_on_the_boards_the_firmware_gives_it() {
    // shimmer_boards.c ShimBrd_isGsrSupportedForHwVersion, as the operational configuration
    // offers it (VerisenseDevice.doesHwSupportGsr).
    let firmware = FirmwareVersion {
        major: 1,
        minor: 2,
        internal: 90,
    };
    for (major, minor, gsr) in [
        (62, 0, true),
        (62, 3, true),
        (61, 4, false),
        (61, 5, true),
        (61, 6, true),
        (68, 4, false),
        (68, 5, true),
        (68, 9, true),
        (63, 3, false),
        (64, 0, false),
    ] {
        let sensors = operational_config::sensors(HardwareVersion { major, minor }, firmware);
        assert_eq!(sensors.contains(&"gsr"), gsr, "SR{}-{}", major, minor);
    }
}

#[test]
fn a_production_configuration_holds_the_passkey_id_the_passkey_and_the_name_prefix() {
    // The settings another host writes, as the firmware lays them out: no passkey ("00"), the
    // default passkey ("01", "123456"), and none set at all (the clinical trial passkey).
    let c = |passkey_id, passkey, prefix: Option<&[u8]>| {
        let mut c = ProductionConfig::new(
            "A2BB",
            "19092501",
            HardwareVersion {
                major: 61,
                minor: 0,
            },
            FirmwareVersion {
                major: 1,
                minor: 2,
                internal: 99,
            },
        );
        c.extension = Some(ProductionConfigExtension {
            hardware_internal: 0,
            passkey_id,
            passkey,
            advertising_name_prefix: prefix.map(<[u8]>::to_vec),
        });
        c.bytes().unwrap()
    };
    let b = c(Some(*b"00"), None, Some(b"aaaaaaaa"));
    assert_eq!(&b[15..17], b"00");
    assert_eq!(b[17..23], [0xFF; 6]);
    assert_eq!(&b[23..31], b"aaaaaaaa");
    assert_eq!(b[31..55], [0xFF; 24]);
    let b = c(Some(*b"01"), Some(*b"123456"), Some(b"aaaaaaaa"));
    assert_eq!((&b[15..17], &b[17..23]), (&b"01"[..], &b"123456"[..]));
    let b = c(None, None, None);
    assert_eq!(b[15..55], [0xFF; 40]);
    // Read back: the prefix up to its first 0xFF, and nothing for a field not set.
    let mut p = b.clone();
    p[15..17].copy_from_slice(b"01");
    p[17..23].copy_from_slice(b"111111");
    p[23..27].copy_from_slice(b"TEST");
    let e = ProductionConfig::parse(&p).unwrap().extension.unwrap();
    assert_eq!(e.advertising_name_prefix.as_deref(), Some(&b"TEST"[..]));
    assert_eq!(e.passkey_id, Some(*b"01"));
    assert_eq!(e.passkey, Some(*b"111111"));
    let e = ProductionConfig::parse(&b).unwrap().extension.unwrap();
    assert_eq!(
        (e.passkey_id, e.passkey, e.advertising_name_prefix),
        (None, None, None)
    );
}

#[test]
fn a_production_configuration_with_the_optional_fields_is_made_and_read_back() {
    let mut c = ProductionConfig::new(
        "EF29",
        "26011401",
        HardwareVersion {
            major: 61,
            minor: 5,
        },
        FirmwareVersion {
            major: 0,
            minor: 19,
            internal: 2,
        },
    );
    c.extension = Some(ProductionConfigExtension {
        hardware_internal: 1,
        passkey_id: Some(*b"AB"),
        passkey: Some(*b"123456"),
        advertising_name_prefix: Some(b"Verisense-".to_vec()),
    });
    let b = c.bytes().unwrap();
    assert_eq!((b.len(), b[0]), (56, 0x5A));
    assert_eq!(ProductionConfig::parse(&b).unwrap(), c);
    c.dfu_enabled = false;
    let b = c.bytes().unwrap();
    assert_eq!(b[55], 0x00);
    assert!(!ProductionConfig::parse(&b).unwrap().dfu_enabled);
}

#[test]
fn a_production_configuration_is_always_written_whole() {
    // Without the optional fields: the first 13 bytes, a hardware internal version of 0, every
    // text field unset (0xFF), DFU on (0x01).
    let c = ProductionConfig::new(
        "B10F",
        "25112101",
        HardwareVersion {
            major: 68,
            minor: 9,
        },
        FirmwareVersion {
            major: 2,
            minor: 1,
            internal: 3,
        },
    );
    let b = c.bytes().unwrap();
    let expected = [
        unhex("5a0fb1012111254409020103000000"),
        vec![0xFF; 40],
        vec![0x01],
    ]
    .concat();
    assert_eq!(b, expected);
    // A cleared DFU flag: 0x00, not the 0xFF fill, which reads as on.
    let mut off = c.clone();
    off.dfu_enabled = false;
    assert_eq!(off.bytes().unwrap()[55], 0x00);
    // Read back, it is the same configuration with a hardware internal version of 0.
    let read = ProductionConfig::parse(&b).unwrap();
    assert_eq!(
        read.extension,
        Some(ProductionConfigExtension {
            hardware_internal: 0,
            passkey_id: None,
            passkey: None,
            advertising_name_prefix: None,
        })
    );
    assert_eq!((read.firmware, read.dfu_enabled), (c.firmware, true));
}
