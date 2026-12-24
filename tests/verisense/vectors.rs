//! The Verisense vectors (conformance/verisense/, see conformance/README.md): inputs to each
//! Verisense call of the C ABI and what the core gives for each, which `tests/ffi/abi.rs`,
//! `conformance/run_traces.mjs` and every binding replay and must reproduce exactly. Written here
//! from the Rust API, as the traces are; with SHIMMER_UPDATE_TRACES set they are rewritten,
//! otherwise these tests fail if a file differs.
//!
//! The inputs are the Java driver's reference data (tests/data/java_verisense_messages.txt,
//! tests/data/verisense_operational_config_devices.txt, tests/data/java_verisense_data.txt), ASM_PC's
//! (tests/data/java_verisense_files.txt) and the cases of the Verisense tests (tests/verisense/*.rs),
//! where the firmware decides.

use crate::common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use common::trace::{bits, check_file, hex};
use common::{java_double, repo_text};
use shimmer_host_core::common::record::{Record, Value};
use shimmer_host_core::verisense::calibration::{
    self as vc, CalibrationBlob, CalibrationBlock, ImuCalibration, FORMAT_VERSION,
};
use shimmer_host_core::verisense::data_block::{decode_stream_payload, DataBlock, DataState};
use shimmer_host_core::verisense::data_file::{
    read_data_file, read_data_file_calibrated, recover_rtc, DataFile,
};
use shimmer_host_core::verisense::dfu;
use shimmer_host_core::verisense::fields::{self, Columns, PayloadKind};
use shimmer_host_core::verisense::message::{
    self as vm, Command, Message, MessageAssembler, Property, Received,
};
use shimmer_host_core::verisense::operational_config::OperationalConfig;
use shimmer_host_core::verisense::payloads::{LogEvent, ProductionConfig, TimePayload};
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

const VECTORS_HEADER: &str = "shimmer-host-core-verisense-vectors\t1";

const REFERENCE: &str = "tests/data/java_verisense_messages.txt";
const DEVICES: &str = "tests/data/verisense_operational_config_devices.txt";
const EVENT_LOG_MESSAGE: &str = "tests/data/verisense_event_log_message.txt";
const DATA: &str = "tests/data/java_verisense_data.txt";
const FILES: &str = "tests/data/java_verisense_files.txt";

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("conformance")
        .join("verisense")
        .join(format!("{}.vectors", name))
}

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// The reference's lines of one kind, split at the spaces, without the kind.
fn reference(kind: &str) -> Vec<Vec<String>> {
    let found: Vec<Vec<String>> = repo_text(REFERENCE)
        .lines()
        .filter(|l| l.split(' ').next() == Some(kind))
        .map(|l| l.split(' ').skip(1).map(str::to_string).collect())
        .collect();
    assert!(!found.is_empty(), "no {} lines", kind);
    found
}

/// The devices file's lines of one kind, split at the tabs.
fn devices(kind: &str) -> Vec<Vec<String>> {
    repo_text(DEVICES)
        .lines()
        .filter(|l| l.split('\t').next() == Some(kind))
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

/// Text as the C ABI gives it (a NUL is a space), which a vector line can hold.
fn text(t: &str) -> String {
    let t = t.replace('\0', " ");
    assert!(!t.contains(['\t', '\n', '\r']), "{:?}", t);
    t
}

fn hw(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

fn fw(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

/// A file's lines, each call and what it gave; compared with the file when dropped.
struct Vectors {
    name: &'static str,
    lines: Vec<String>,
}

impl Vectors {
    fn new(name: &'static str) -> Self {
        Vectors {
            name,
            lines: Vec::new(),
        }
    }

    fn push(&mut self, line: String) {
        self.lines.push(line);
    }
}

impl Drop for Vectors {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            check_file(&path(self.name), VECTORS_HEADER, &self.lines);
        }
    }
}

// --- Requests ------------------------------------------------------------------------------------

type Build = fn() -> Vec<u8>;

/// The requests that take nothing, by the names the vectors give them.
const PLAIN: [(&str, Build); 20] = [
    ("read_status", vm::read_status),
    ("read_status2", vm::read_status2),
    ("read_pending_events", vm::read_pending_events),
    ("start_streaming", vm::start_streaming),
    ("stop_streaming", vm::stop_streaming),
    ("read_time", vm::read_time),
    ("read_logged_data", vm::read_logged_data),
    ("write_logged_data_ack", vm::write_logged_data_ack),
    ("write_logged_data_nack", vm::write_logged_data_nack),
    ("read_production_config", vm::read_production_config),
    ("read_operational_config", vm::read_operational_config),
    (
        "write_disconnect_device_side",
        vm::write_disconnect_device_side,
    ),
    ("read_rwc_schedule", vm::read_rwc_schedule),
    ("read_flash_lookup_table", vm::read_flash_lookup_table),
    ("read_sensor_event_log", vm::read_sensor_event_log),
    ("read_record_buffer_details", vm::read_record_buffer_details),
    (
        "write_erase_production_configuration",
        vm::write_erase_production_configuration,
    ),
    (
        "write_erase_operational_configuration",
        vm::write_erase_operational_configuration,
    ),
    ("write_clear_pending_events", vm::write_clear_pending_events),
    ("write_erase_logged_data", vm::write_erase_logged_data),
];

impl Vectors {
    fn request(&mut self, name: &str, time_ms: i64, data: &[u8], built: Result<Vec<u8>, String>) {
        self.push(format!(
            "call\trequest\t{}\t{}\t{}",
            name,
            time_ms,
            hex(data)
        ));
        self.push(match built {
            Ok(bytes) => format!("request\t{}", hex(&bytes)),
            Err(why) => format!("refused\t{}", text(&why)),
        });
    }
}

/// A production configuration of 13 bytes for this board and firmware, as
/// `ProductionConfig::new` makes it.
fn production_config(hardware: HardwareVersion, firmware: FirmwareVersion) -> Vec<u8> {
    ProductionConfig::new("ef29", "26011401", hardware, firmware)
        .bytes()
        .unwrap()
}

/// The production configurations of the reference, as the device sent them.
fn reference_production_configs() -> Vec<Vec<u8>> {
    let mut seen = BTreeSet::new();
    reference("PRODCONFIG")
        .iter()
        .map(|f| unhex(&f[1]))
        .chain(reference("PRODNEW").iter().map(|f| unhex(&f[7])))
        .filter(|p| seen.insert(p.clone()))
        .collect()
}

#[test]
fn every_request_and_its_refusals_are_written_as_vectors() {
    let mut v = Vectors::new("requests");
    for (name, build) in PLAIN {
        v.request(name, 0, &[], Ok(build()));
    }
    // The arguments a request does not take are ignored.
    v.request("read_status", 123, &[1, 2, 3], Ok(vm::read_status()));

    // The time: the reference's whole milliseconds, and the firmware's limits.
    let mut times: Vec<i64> = reference("SETTIME")
        .iter()
        .map(|f| java_double(&f[0]))
        .filter(|ms| ms.fract() == 0.0 && ms.abs() < 9e15)
        .map(|ms| ms as i64)
        .collect();
    // The earliest time an int64_t holds, which a double holds exactly too (a TypeScript host passes
    // the time as one); no double holds the latest.
    times.extend([0, 999, 1_790_960_012_345, -1, -60_001, i64::MIN]);
    for ms in times {
        v.request("write_time", ms, &[], vm::write_time(ms));
    }

    // The configurations: the reference's, and lengths each side of the firmware's.
    let productions = reference_production_configs();
    for p in &productions {
        v.request(
            "write_production_config",
            0,
            p,
            vm::write_production_config(p),
        );
    }
    for len in [0, 1, 10, 11, 12, 13, 55, 56, 57, 100] {
        let p = vec![0x5A; len];
        v.request(
            "write_production_config",
            0,
            &p,
            vm::write_production_config(&p),
        );
    }
    for f in devices("CONFIG") {
        let c = unhex(&f[2]);
        v.request(
            "write_operational_config",
            0,
            &c,
            vm::write_operational_config(&c),
        );
    }
    for len in [0, 13, 49, 50, 72, 92, 120] {
        let c = vec![0x5A; len];
        v.request(
            "write_operational_config",
            0,
            &c,
            vm::write_operational_config(&c),
        );
    }

    // The BLE link's, by the firmware of the production configuration passed: the reference's,
    // each side of v1.04.023, an erased major, and none.
    let mut configs = productions.clone();
    for firmware in [
        fw(1, 4, 23),
        fw(1, 5, 0),
        fw(2, 0, 0),
        fw(2, 1, 3),
        fw(1, 4, 22),
        fw(1, 3, 99),
        fw(0, 9, 0),
        fw(0, 0, 0),
        fw(0xFF, 0xFF, 0xFFFF),
        fw(0xFF, 0, 0),
    ] {
        configs.push(production_config(hw(61, 5), firmware));
    }
    configs.extend([Vec::new(), vec![0xFF; 56], vec![0x5A; 10]]);
    for p in &configs {
        let firmware = ProductionConfig::parse(p).ok().map(|c| c.firmware);
        v.request(
            "read_ble_link_parameters",
            0,
            p,
            vm::read_ble_link_parameters(firmware),
        );
        v.request(
            "write_ble_link_optimisation",
            0,
            p,
            vm::write_ble_link_optimisation(firmware),
        );
    }
}

// --- What is received ----------------------------------------------------------------------------

impl Vectors {
    fn receive(&mut self, a: &mut MessageAssembler, notification: &[u8]) {
        self.push(format!("call\treceive\t{}", hex(notification)));
        for r in a.push(notification) {
            self.push(match r {
                Received::Message(m) => format!("message\t{:02x}\t{}", m.header, hex(&m.payload)),
                Received::Dropped(n) => format!("dropped\t{}", n),
            });
        }
    }

    fn reset(&mut self, a: &mut MessageAssembler) {
        a.reset();
        self.push("call\treset".to_string());
    }
}

/// A stream message holding these samples, with their CRC.
fn stream_message(samples: &[u8]) -> Vec<u8> {
    let mut payload = samples.to_vec();
    payload.extend_from_slice(&vm::crc16_ccitt(samples).to_le_bytes());
    vm::encode(0x3A, &payload)
}

#[test]
fn notifications_joined_and_dropped_are_written_as_vectors() {
    let mut v = Vectors::new("received");
    let mut a = MessageAssembler::new();
    // The reference's scenarios, each from a reset.
    let mut scenario = String::new();
    for f in reference("STEP") {
        if f[0] != scenario {
            scenario = f[0].clone();
            v.reset(&mut a);
        }
        v.receive(&mut a, &unhex(&f[3]));
    }

    // The firmware's framing (tests/verisense/message.rs): a stream message whole, cut short, in
    // 5-byte notifications, back to back, after garbage and after leading zeros, corrupted and
    // then a good one; a large one in 244-byte notifications; a reply with a payload byte equal to
    // its header; a status cut short, kept across an ACK until the reset.
    let sample = stream_message(&[0x06, 0x10, 0x20, 0x30, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);
    let other = stream_message(&[0x06, 0x12, 0x22, 0x92, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06]);
    let mut corrupted = sample.clone();
    corrupted[6] ^= 0x01;
    let long = stream_message(&(0..2000).map(|i| (i * 7) as u8).collect::<Vec<u8>>());
    let status = vm::encode(0x31, &[0x11; 69]);
    v.reset(&mut a);
    v.receive(&mut a, &sample);
    v.receive(&mut a, &sample[..8]);
    v.receive(&mut a, &sample[8..]);
    v.receive(&mut a, &sample[..2]);
    v.receive(&mut a, &sample[2..]);
    for chunk in sample.chunks(5) {
        v.receive(&mut a, chunk);
    }
    v.receive(&mut a, &[sample.clone(), other.clone()].concat());
    v.receive(
        &mut a,
        &[&[0x01, 0x02, 0x03, 0x04, 0x05][..], &sample].concat(),
    );
    v.receive(
        &mut a,
        &[&[0x00, 0x00, 0x00][..], &[0x31, 0x02, 0x00, 0xAA, 0xBB]].concat(),
    );
    v.receive(&mut a, &[corrupted.clone(), other.clone()].concat());
    for chunk in long.chunks(244) {
        v.receive(&mut a, chunk);
    }
    v.receive(&mut a, &[0x31, 0x03, 0x00, 0x31, 0x31, 0x31]);
    v.receive(&mut a, &status[..43]);
    v.receive(&mut a, &[0x44, 0x00, 0x00]);
    v.reset(&mut a);
    v.receive(&mut a, &[0x44, 0x00, 0x00]);
    v.receive(&mut a, &[0x31, 0x45]);
    v.reset(&mut a);
    v.receive(&mut a, &vm::encode(0x35, &[1; 7]));
    v.receive(&mut a, &[]);
    // The firmware's NACKs and newer properties, and the host's own requests, which it never
    // sends.
    v.receive(
        &mut a,
        &[0x50, 0x00, 0x00, 0x7C, 0x00, 0x00, 0x3D, 0x01, 0x00, 0x01],
    );
    v.receive(
        &mut a,
        &[0x51, 0x00, 0x00, 0x7E, 0x01, 0x00, 0x01, 0x6C, 0x00, 0x00],
    );
    v.receive(
        &mut a,
        &[0x11, 0x00, 0x00, 0x24, 0x00, 0x00, 0x8A, 0x00, 0x00],
    );

    // The CRC check of data payloads: the reference's.
    for f in reference("CRCCHECK") {
        let p = unhex(&f[0]);
        v.push(format!("call\tcrccheck\t{}", hex(&p)));
        v.push(format!("crccheck\t{}", u8::from(vm::crc_check(&p))));
    }
}

// --- Payloads ------------------------------------------------------------------------------------

/// The name the vectors give a payload kind.
fn kind_name(kind: PayloadKind) -> &'static str {
    match kind {
        PayloadKind::Status => "status",
        PayloadKind::ProductionConfig => "production_config",
        PayloadKind::Time => "time",
        PayloadKind::PendingEvents => "pending_events",
        PayloadKind::RwcSchedule => "rwc_schedule",
        PayloadKind::RecordBufferDetails => "record_buffer_details",
        PayloadKind::EventLog => "event_log",
        PayloadKind::FlashLookupTable => "flash_lookup_table",
        PayloadKind::CrcErrorBankIndexes => "crc_error_bank_indexes",
        PayloadKind::BleLinkParameters => "ble_link_parameters",
    }
}

impl Vectors {
    /// A record's fields, in order: a number's bits, or text.
    fn fields(&mut self, record: &Record) {
        for (key, value) in record {
            self.push(match value {
                Value::Number(n) => format!("number\t{}\t{}", key, bits(&[*n])),
                Value::Text(t) => format!("text\t{}\t{}", key, text(t)),
            });
        }
    }

    fn payload(&mut self, kind: PayloadKind, payload: &[u8]) {
        self.push(format!(
            "call\tpayload\t{}\t{}",
            kind_name(kind),
            hex(payload)
        ));
        match fields::read(kind, payload) {
            Err(why) => self.push(format!("refused\t{}", text(&why))),
            Ok(records) => {
                for (i, record) in records.iter().enumerate() {
                    self.push(format!("record\t{}", i));
                    self.fields(record);
                }
            }
        }
    }
}

/// A status of 66 bytes, as the firmware builds it, each field distinct
/// (tests/verisense/payloads.rs's `status_66`).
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

/// A production configuration of 56 bytes (tests/verisense/payloads.rs's
/// `production_config_56`).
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

/// Every distinct payload of the reference's lines of one kind, the payload in field `at`.
fn reference_payloads(kind: &str, at: usize) -> Vec<Vec<u8>> {
    let mut seen = BTreeSet::new();
    reference(kind)
        .iter()
        .map(|f| unhex(&f[at]))
        .filter(|p| seen.insert(p.clone()))
        .collect()
}

#[test]
fn every_payload_kind_is_written_as_vectors_at_each_length_the_firmware_sends() {
    let mut v = Vectors::new("payloads");
    for kind in PayloadKind::ALL {
        v.payload(kind, &[]);
    }

    // The status: the reference's, and every length from 23 to 66 bytes; each charger status.
    for p in reference_payloads("STATUS", 2) {
        v.payload(PayloadKind::Status, &p);
    }
    let full = status_66();
    for len in 23..=66 {
        v.payload(PayloadKind::Status, &full[..len]);
    }
    let mut p = full.clone();
    for value in 0..8u8 {
        p[64] = 0x01 | value << 1;
        v.payload(PayloadKind::Status, &p);
        p[64] = value << 1;
        v.payload(PayloadKind::Status, &p);
    }

    // The production configuration: the reference's, every length to 56, the optional fields,
    // each board's charger chip, the DFU flag.
    for p in reference_production_configs() {
        v.payload(PayloadKind::ProductionConfig, &p);
    }
    let set = production_config_56(b"Trial-", *b"01", *b"123456", 0x01);
    for len in 10..=56 {
        v.payload(PayloadKind::ProductionConfig, &set[..len]);
    }
    for p in [
        production_config_56(b"Trial-", *b"01", [0; 6], 0x01),
        production_config_56(&[], [0xFF; 2], [0xFF; 6], 0xFF),
        production_config_56(&[], [0xFF; 2], [0xFF; 6], 0x00),
        production_config_56(&[0x41; 32], *b"07", [0xFF; 6], 0x01),
        vec![0xFF; 56],
    ] {
        v.payload(PayloadKind::ProductionConfig, &p);
    }
    for (major, minor, internal) in [
        (62, 0, 0),
        (68, 7, 0),
        (68, 7, 1),
        (68, 8, 0),
        (68, 9, 0),
        (61, 4, 0),
        (61, 6, 0),
        (63, 3, 0),
        (64, 1, 0),
        (1, 0, 0),
        (0, 0, 0),
    ] {
        let mut p = production_config_56(&[], [0xFF; 2], [0xFF; 6], 0x01);
        p[7] = major;
        p[8] = minor;
        p[13..15].copy_from_slice(&(internal as u16).to_le_bytes());
        v.payload(PayloadKind::ProductionConfig, &p);
    }

    // The time, the pending events, the record buffers and the RWC schedule: the reference's.
    for p in reference_payloads("TIME", 0) {
        v.payload(PayloadKind::Time, &p);
    }
    let written = TimePayload::from_ms(1_790_960_012_345.0).bytes();
    v.payload(PayloadKind::Time, &written);
    v.payload(PayloadKind::Time, &[written.to_vec(), vec![0]].concat());
    for p in reference_payloads("PENDING", 0) {
        v.payload(PayloadKind::PendingEvents, &p);
    }
    v.payload(PayloadKind::PendingEvents, &[0x11, 0x0C, 0x25, 0xFF]);
    for p in reference_payloads("RECORDBUF", 1) {
        v.payload(PayloadKind::RecordBufferDetails, &p);
    }
    for p in reference_payloads("RWC", 1) {
        v.payload(PayloadKind::RwcSchedule, &p);
    }
    let mut rwc: Vec<u8> = (0..95).map(|i| i as u8).collect();
    for len in [41, 42, 51, 52, 62, 63, 70, 71, 79, 87, 95] {
        for (counter, operation) in [(0xFF, 4), (3, 9)] {
            rwc[7] = counter;
            rwc[60] = operation;
            v.payload(PayloadKind::RwcSchedule, &rwc[..len]);
        }
    }

    // The event log: the reference's, the recorded one among them, and every event the firmware
    // names.
    for f in reference("EVENTLOG") {
        let p = match f[0].as_str() {
            "java_resource" => {
                let line: String = repo_text(EVENT_LOG_MESSAGE)
                    .lines()
                    .filter(|l| !l.starts_with('#'))
                    .collect();
                unhex(&line.trim().to_lowercase())[3..].to_vec()
            }
            "fake_radio" => {
                let mut p = unhex(f[1].trim_end_matches("+7976zeros"));
                p.resize(8000, 0);
                p
            }
            _ => unhex(&f[1]),
        };
        v.payload(PayloadKind::EventLog, &p);
    }
    let mut every = Vec::new();
    for code in 0..=LogEvent::ALL.len() as u8 {
        every.extend_from_slice(&TimePayload::from_ms(1_716_800_000_000.0 + code as f64).bytes());
        every.push(code);
    }
    v.payload(PayloadKind::EventLog, &every);

    // The flash lookup table: the reference's but its 50,692-byte table; the CRC-error banks; the
    // BLE link.
    for f in reference("LOOKUP") {
        if !f[0].starts_with("java_resource") {
            v.payload(PayloadKind::FlashLookupTable, &unhex(&f[1]));
        }
    }
    let banks: Vec<u8> = (0..8u8).flat_map(|s| [s | (s & 1) << 7, s, 0]).collect();
    v.payload(PayloadKind::FlashLookupTable, &banks);
    v.payload(
        PayloadKind::FlashLookupTable,
        &[&[0x34, 0x12, 0x78, 0x56][..], &banks].concat(),
    );
    for p in reference_payloads("CRCERRORS", 0) {
        v.payload(PayloadKind::CrcErrorBankIndexes, &p);
    }
    let link = [0xF7, 0x00, 0xFB, 0x00, 0x0C, 0x00, 0x02, 0x02, 0x07, 0x01];
    for p in [
        link.to_vec(),
        link[..9].to_vec(),
        [&link[..9], &[0x00]].concat(),
        [&link[..9], &[0xFF], &[0xAA]].concat(),
        [0, 0, 0, 0, 0, 0, 1, 1, 0x80, 1].to_vec(),
        [0, 0, 0, 0, 0, 0, 1, 1, 0x02, 1].to_vec(),
    ] {
        v.payload(PayloadKind::BleLinkParameters, &p);
    }
}

// --- Operational configurations --------------------------------------------------------------------

impl Vectors {
    /// A configuration made, and all it holds: its bytes, each setting with its label, value and
    /// options, and each sensor on or off.
    fn config(
        &mut self,
        hardware: (u32, u32),
        firmware: (u32, u32, u32),
        bytes: &[u8],
    ) -> Option<OperationalConfig> {
        self.push(format!(
            "call\tconfig\t{}\t{}\t{}\t{}\t{}\t{}",
            hardware.0,
            hardware.1,
            firmware.0,
            firmware.1,
            firmware.2,
            hex(bytes)
        ));
        let small = |v: u32| u8::try_from(v).ok();
        let config = (|| {
            let hw = hw(small(hardware.0)?, small(hardware.1)?);
            let fw = fw(
                small(firmware.0)?,
                small(firmware.1)?,
                u16::try_from(firmware.2).ok()?,
            );
            let mut c = OperationalConfig::new(hw, fw, bytes)?;
            c.pad();
            Some(c)
        })();
        let Some(c) = config else {
            self.push("config\tnone".to_string());
            return None;
        };
        self.push(format!("bytes\t{}", hex(c.bytes())));
        for s in c.settings() {
            self.push(format!(
                "setting\t{}\t{}\t{}",
                s.key,
                text(s.label),
                c.get(s.key).unwrap()
            ));
            for (value, label) in s.options {
                self.push(format!("option\t{}\t{}", value, text(label)));
            }
        }
        for key in c.sensors() {
            let on = c.sensor_enabled(key).unwrap();
            self.push(format!("sensor\t{}\t{}", key, u8::from(on)));
        }
        Some(c)
    }

    /// A change's outcome: ok and its notes, or why it was refused; then the bytes.
    fn changed(&mut self, c: &OperationalConfig, result: Result<Vec<String>, String>) {
        match result {
            Ok(notes) => {
                self.push("ok".to_string());
                for n in notes {
                    self.push(format!("note\t{}", text(&n)));
                }
            }
            Err(why) => self.push(format!("refused\t{}", text(&why))),
        }
        self.push(format!("bytes\t{}", hex(c.bytes())));
    }

    fn set(&mut self, c: &mut OperationalConfig, key: &str, value: i64) {
        self.push(format!("call\tset\t{}\t{}", key, value));
        let result = c.set(key, value);
        self.changed(c, result);
    }

    fn get(&mut self, c: &OperationalConfig, key: &str) {
        self.push(format!("call\tget\t{}", key));
        self.push(match c.get(key) {
            Some(value) => format!("value\t{}", value),
            // The C ABI's refusal for a setting the configuration does not have.
            None => format!("refused\tno setting {}", key),
        });
    }

    fn sensor(&mut self, c: &mut OperationalConfig, key: &str, on: bool) {
        self.push(format!("call\tsensor\t{}\t{}", key, u8::from(on)));
        let result = c.set_sensor_enabled(key, on);
        self.changed(c, result);
    }

    /// Every sensor the board has turned on, then off.
    fn every_sensor(&mut self, c: &mut OperationalConfig) {
        for key in c.sensors() {
            self.sensor(c, key, true);
        }
        for key in c.sensors() {
            self.sensor(c, key, false);
        }
    }

    /// Whether the board and firmware need the algorithm hub for the PPG (ABI 29).
    fn ppg_needs_hub(&mut self, c: &OperationalConfig) {
        self.push("call\tppgneedshub".to_string());
        self.push(format!(
            "ppgneedshub\t{}",
            u8::from(c.ppg_needs_algorithm_hub())
        ));
    }

    /// The algorithm hub's issues in the bytes as they are (ABI 29): their count, then each one's
    /// key and message.
    fn hub_issues(&mut self, c: &OperationalConfig) {
        self.push("call\thubissues".to_string());
        let issues = c.algorithm_hub_issues();
        self.push(format!("issues\t{}", issues.len()));
        for issue in issues {
            self.push(format!(
                "issue\t{}\t{}",
                issue.key(),
                text(issue.message())
            ));
        }
    }

    /// Every setting set to the last of its options, or for a number past its field, and read
    /// back.
    fn every_setting(&mut self, c: &mut OperationalConfig) {
        for s in c.settings() {
            let value = s.options.last().map_or(1 << 40, |o| o.0);
            self.set(c, s.key, value);
            self.get(c, s.key);
        }
    }
}

/// The Java driver's default configuration with Bluetooth, USB, the device and recording on,
/// every sensor and rate off (tests/verisense/operational_config_edits.rs's `defaults`).
fn defaults() -> Vec<u8> {
    let mut bytes = unhex(
        "5a000000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
         183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001",
    );
    bytes[1] = 0x1B;
    bytes
}

#[test]
fn operational_configurations_and_their_edits_are_written_as_vectors() {
    let mut v = Vectors::new("operational_config");
    let n = |f: &[String], i: usize| f[i].parse::<u32>().unwrap();

    // The reference's devices: each configuration on its board and firmware, its sensors on,
    // then every sensor on and off.
    let configs = devices("CONFIG");
    for f in devices("DEVICE") {
        let bytes = configs
            .iter()
            .find(|c| c[1] == f[7])
            .map(|c| unhex(&c[2]))
            .unwrap();
        let Some(mut c) = v.config((n(&f, 2), n(&f, 3)), (n(&f, 4), n(&f, 5), n(&f, 6)), &bytes)
        else {
            panic!("{}", f[1]);
        };
        if f[8] != "-" {
            for key in f[8].split(',') {
                v.sensor(&mut c, key, true);
            }
        }
        v.every_sensor(&mut c);
    }

    // Each board on the latest firmware, and each firmware where a field or rule arrives on a
    // board that shows it: every sensor on and off.
    let boards = [
        (61, 1),
        (61, 4),
        (61, 5),
        (61, 6),
        (62, 7),
        (63, 0),
        (63, 1),
        (64, 0),
        (64, 1),
        (68, 4),
        (68, 7),
        (68, 8),
        (68, 9),
        (68, 10),
    ];
    let branches = [
        ((61, 1), (1, 2, 70)),
        ((61, 1), (1, 2, 87)),
        ((61, 1), (1, 2, 93)),
        ((61, 1), (1, 2, 99)),
        ((62, 7), (1, 2, 100)),
        ((61, 1), (1, 2, 106)),
        ((68, 8), (1, 2, 118)),
        ((68, 8), (1, 2, 119)),
        ((62, 7), (1, 4, 4)),
        ((62, 7), (1, 4, 5)),
        ((61, 5), (1, 4, 12)),
        ((61, 5), (1, 4, 13)),
        ((61, 5), (1, 4, 16)),
        ((61, 5), (1, 4, 23)),
        ((68, 9), (1, 4, 23)),
        ((68, 9), (2, 0, 4)),
        ((61, 1), (2, 0, 6)),
        ((61, 1), (2, 0, 7)),
        ((61, 1), (2, 0, 15)),
        ((61, 1), (2, 1, 2)),
        ((61, 1), (255, 255, 65535)),
        ((61, 1), (0, 0, 0)),
    ];
    let bytes = defaults();
    let latest = (2, 1, 3);
    for (board, firmware) in boards
        .iter()
        .map(|&b| (b, latest))
        .chain(branches.iter().copied())
    {
        let mut c = v.config(board, firmware, &bytes).unwrap();
        v.every_sensor(&mut c);
    }

    // Every setting written, on a first-generation board, the second generation's two, and the
    // passkey's firmware.
    for (board, firmware) in [
        ((61, 1), latest),
        ((68, 9), latest),
        ((61, 5), latest),
        ((62, 7), (1, 2, 95)),
    ] {
        let mut c = v.config(board, firmware, &bytes).unwrap();
        v.every_setting(&mut c);
    }

    // Bluetooth and USB as the firmware keeps them (tests/verisense/operational_config_edits.rs):
    // never both off, and Bluetooth on before v2.01.003 or on no known version.
    for (gen_cfg_0, firmware, key, value) in [
        (0x88u8, (2, 1, 2), "device_enabled", 1),
        (0x80, (2, 1, 3), "device_enabled", 1),
        (0x90, (2, 1, 2), "bluetooth_enabled", 0),
        (0x88, (2, 1, 3), "device_enabled", 1),
        (0x90, (2, 1, 3), "bluetooth_enabled", 0),
        (0x90, (255, 0, 0), "bluetooth_enabled", 0),
        (0x90, (0, 0, 0), "bluetooth_enabled", 0),
        (0x88, (2, 1, 3), "usb_enabled", 0),
    ] {
        let mut b = defaults();
        b[1] = gen_cfg_0;
        let mut c = v.config((61, 1), firmware, &b).unwrap();
        v.set(&mut c, key, value);
    }
    let mut b = defaults();
    b[1] = 0x88;
    b[5] = 0x40;
    let mut c = v.config((61, 1), (2, 1, 2), &b).unwrap();
    v.sensor(&mut c, "accel1", true);

    // Values held to their fields, the codes the firmware reserves, and what has no such setting
    // or sensor.
    let mut c = v.config((61, 1), latest, &bytes).unwrap();
    for (key, value) in [
        ("accel1_rate", 99),
        ("accel1_rate", -1),
        ("recording_start_time", 1 << 40),
        ("data_compression_mode", 3),
        ("data_compression_mode", 2),
        ("no_such_setting", 1),
        ("gsr_range", 1),
    ] {
        v.set(&mut c, key, value);
        v.get(&c, key);
    }
    v.sensor(&mut c, "gsr", true);
    v.sensor(&mut c, "no_such_sensor", false);

    // Lengths: from the 50 bytes the firmware takes, padded; past 92, kept. Bytes that are no
    // Verisense's configuration, and versions out of range.
    let mut long = bytes.clone();
    long.resize(93, 0x55);
    for b in [
        &bytes[..50],
        &bytes[..51],
        &bytes[..72],
        &long[..86],
        &long[..92],
        &long[..],
    ] {
        v.config((68, 9), latest, b);
    }
    let mut erased = bytes.clone();
    erased[0] = 0xFF;
    for (board, firmware, b) in [
        ((61, 1), latest, &bytes[..49]),
        ((61, 1), latest, &erased[..]),
        ((65, 1), latest, &bytes[..]),
        ((1, 0), latest, &bytes[..]),
        ((0, 0), latest, &bytes[..]),
        ((317, 1), latest, &bytes[..]),
        ((61, 1), (256, 1, 3), &bytes[..]),
        ((61, 1), (2, 1, 65536), &bytes[..]),
    ] {
        v.config(board, firmware, b);
    }

    // The algorithm hub (ABI 29): on a Pulse+ from revision 9 on v2.01.005, the last release before
    // the firmware's fix, and of no known version, the PPG alone, then with the hub, its report
    // mode and its automatic exposure control turned off in turn, and the hub off again; the boards
    // without the hub, whose PPG needs none.
    let defaults = defaults();
    for (board, firmware) in [((68, 10), (2, 1, 5)), ((68, 9), (255, 255, 65535))] {
        let mut c = v.config(board, firmware, &defaults).unwrap();
        v.ppg_needs_hub(&c);
        v.hub_issues(&c);
        v.sensor(&mut c, "ppg_green", true);
        v.hub_issues(&c);
        v.sensor(&mut c, "algo_hub", true);
        v.hub_issues(&c);
        v.set(&mut c, "algo_report_mode", 0);
        v.hub_issues(&c);
        v.set(&mut c, "algo_afe_enabled", 0);
        v.hub_issues(&c);
        v.set(&mut c, "algo_report_mode", 3);
        v.sensor(&mut c, "algo_hub", false);
        v.hub_issues(&c);
    }
    for board in [(68, 8), (61, 5)] {
        let mut c = v.config(board, (2, 1, 5), &defaults).unwrap();
        v.ppg_needs_hub(&c);
        if c.sensors().contains(&"ppg_green") {
            v.sensor(&mut c, "ppg_green", true);
        }
        v.hub_issues(&c);
    }

    // The firmware's own PPG (tests/verisense/algorithm_hub.rs, ppg_fw_control_*): from v2.02.000
    // on a Pulse+ from revision 9, GEN_CFG_3's bit 7. Byte 4 0x82 read as it and LED mode 2, the
    // bit cleared and set again with the rest of the byte kept; the PPG with it needs no hub, until
    // the hub is on and its algorithm runs instead. On v2.01.005, which ignores the bit, no such
    // setting.
    let mut gen_cfg_3 = defaults.clone();
    gen_cfg_3[4] = 0x82;
    let mut c = v.config((68, 10), (2, 2, 0), &gen_cfg_3).unwrap();
    v.get(&c, "ppg_fw_control");
    v.get(&c, "led_mode");
    v.set(&mut c, "ppg_fw_control", 0);
    v.set(&mut c, "ppg_fw_control", 1);
    v.sensor(&mut c, "ppg_green", true);
    v.hub_issues(&c);
    v.sensor(&mut c, "algo_hub", true);
    v.hub_issues(&c);
    let mut c = v.config((68, 10), (2, 1, 5), &gen_cfg_3).unwrap();
    v.get(&c, "ppg_fw_control");
    v.set(&mut c, "ppg_fw_control", 1);
    v.sensor(&mut c, "ppg_green", true);
    v.hub_issues(&c);

    // Both photodiodes of each PPG colour (tests/verisense/algorithm_hub.rs, ppg_both_pds_*): from
    // v2.02.000 on a Pulse+ from revision 9, GEN_CFG_3's bit 6. Byte 4 0x62 read as it, the hub on
    // and LED mode 2, the bit cleared and set again with the rest of the byte kept. On v2.01.005,
    // which ignores the bit, no such setting.
    let mut both_pds = defaults.clone();
    both_pds[4] = 0x62;
    let mut c = v.config((68, 10), (2, 2, 0), &both_pds).unwrap();
    v.get(&c, "ppg_both_pds");
    v.get(&c, "led_mode");
    v.set(&mut c, "ppg_both_pds", 0);
    v.set(&mut c, "ppg_both_pds", 1);
    let mut c = v.config((68, 10), (2, 1, 5), &both_pds).unwrap();
    v.get(&c, "ppg_both_pds");
    v.set(&mut c, "ppg_both_pds", 1);
}

// --- The sensors' data -------------------------------------------------------------------------------

/// A stream as the C ABI makes one: from an operational configuration, padded, and a state of its
/// own.
struct Stream {
    config: OperationalConfig,
    state: DataState,
}

impl Vectors {
    /// A block: its fields, then its channels, every sample's time, and every channel's calibrated
    /// and raw values, channel by channel (`fields::Columns`).
    fn block(&mut self, record: &Record, block: &DataBlock) {
        self.fields(record);
        let columns = Columns::of(block);
        for c in &columns.channels {
            self.push(format!(
                "channel\t{}\t{}\t{}",
                text(c.name),
                text(c.units),
                u8::from(c.raw)
            ));
        }
        self.push(format!("times\t{}", bits(&columns.times)));
        self.push(format!("calibrated\t{}", bits(&columns.calibrated)));
        self.push(format!("raw\t{}", bits(&columns.raw)));
    }

    fn stream(
        &mut self,
        hardware: HardwareVersion,
        firmware: FirmwareVersion,
        bytes: &[u8],
    ) -> Stream {
        self.push(format!(
            "call\tstream\t{}\t{}\t{}\t{}\t{}\t{}",
            hardware.major,
            hardware.minor,
            firmware.major,
            firmware.minor,
            firmware.internal,
            hex(bytes)
        ));
        let mut config =
            OperationalConfig::new(hardware, firmware, bytes).expect("a configuration");
        config.pad();
        Stream {
            config,
            state: DataState::new(),
        }
    }

    fn decode(&mut self, s: &mut Stream, payload: &[u8]) {
        self.push(format!("call\tdecode\t{}", hex(payload)));
        match decode_stream_payload(&s.config, payload, &mut s.state) {
            Ok(b) => self.block(&fields::data_block(&b), &b),
            Err(why) => self.push(format!("refused\t{}", text(&why))),
        }
    }

    /// A file as read: each payload's fields and its blocks, then each problem's fields.
    fn file(&mut self, i: usize, file: &DataFile) {
        self.push(format!("file\t{}", i));
        for (p, payload) in file.payloads.iter().enumerate() {
            self.push(format!("payload\t{}", p));
            self.fields(&fields::logged_payload(payload));
            for (b, block) in payload.blocks.iter().enumerate() {
                self.push(format!("block\t{}", b));
                self.block(&fields::logged_block(block), &block.block);
            }
        }
        for (k, problem) in file.problems.iter().enumerate() {
            self.push(format!("problem\t{}", k));
            self.fields(&fields::problem(problem));
        }
    }

    /// A files handle, and the bytes of each file it has read.
    fn files(&mut self) -> Vec<Vec<u8>> {
        self.push("call\tfiles".to_string());
        Vec::new()
    }

    fn read(&mut self, files: &mut Vec<Vec<u8>>, bytes: &[u8]) {
        self.push(format!("call\tread\t{}", hex(bytes)));
        files.push(bytes.to_vec());
        self.file(files.len() - 1, &read_data_file(bytes));
    }

    fn recover(&mut self, files: &[Vec<u8>]) {
        self.push("call\trecover".to_string());
        let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
        for (i, file) in recover_rtc(&files).iter().enumerate() {
            self.file(i, file);
        }
    }
}

/// A case of the Java driver's data reference: its board, firmware and operational
/// configuration, and its stream payloads in order.
struct DataCase {
    name: String,
    hardware: HardwareVersion,
    firmware: FirmwareVersion,
    config: Vec<u8>,
    payloads: Vec<Vec<u8>>,
}

fn data_case(name: &str) -> DataCase {
    let mut case: Option<DataCase> = None;
    for f in repo_text(DATA)
        .lines()
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| f.len() > 3 && f[1] == name)
    {
        let n = |i: usize| f[i].parse::<u16>().unwrap();
        match f[0] {
            "CASE" => {
                case = Some(DataCase {
                    name: name.to_string(),
                    hardware: hw(n(2) as u8, n(3) as u8),
                    firmware: fw(n(4) as u8, n(5) as u8, n(6)),
                    config: unhex(f[8]),
                    payloads: Vec::new(),
                })
            }
            "BLOCK" => case.as_mut().unwrap().payloads.push(unhex(f[3])),
            _ => {}
        }
    }
    case.unwrap_or_else(|| panic!("no case {}", name))
}

/// A file of ASM_PC's reference, by its case's name.
fn data_file(name: &str) -> Vec<u8> {
    repo_text(FILES)
        .lines()
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .find(|f| f[0] == "FILE" && f[1] == name)
        .map(|f| unhex(f[2]))
        .unwrap_or_else(|| panic!("no file {}", name))
}

/// Streamed data payloads decoded, each case's in turn through one stream
/// (tests/verisense/data_block*.rs): each sensor, front end and board from the Java driver's
/// reference, the second generation's LSM6DSV with its mag among them; the blocks the core refuses,
/// and two too short for their header; and ten blocks whose ticks wrap twice, the minutes counted
/// across them.
#[test]
fn streamed_data_payloads_are_written_as_vectors() {
    let mut v = Vectors::new("data_blocks");
    for name in [
        // The LIS2DW12 and the LSM6DS3, on first-generation boards.
        "lis2dw12_range0",
        "lsm6ds3_range1_1",
        // The GSR on the GSR+ (with the battery's charge, carried from block to block), the first
        // generation's Pulse+ and the second generation's; the battery behind the second
        // generation's divider; the charging voltage.
        "gsr_sr62_range4",
        "gsr_sr68_range1",
        "gsr_sr68_9_auto",
        "battery_sr68_10",
        "vprog_sr68_8",
        // The MAX86916 with all four channels and its LED currents; on the dev board; the second
        // generation's PPG through the algorithm hub.
        "ppg_channels3",
        "ppg_adc_range1",
        "ppg_hub_sr68_9",
        // The LSM6DSV with its accel, gyro and mag, on both second-generation boards; the ambient
        // light, with its dark channel; the skin temperature.
        "lsm6dsv_0",
        "lsm6dsv_3",
        "light_0",
        "light_5",
        "skin_temperature_0",
        // Refused: sensor IDs without a decoder, the second generation's on a first-generation
        // board, a sensor off, a sample cut short, an LSM6DSV entry count past its bytes, a rate
        // that is off, a PPG on a board without one; and decoded, half a FIFO and none.
        "refused",
        "refused_lsm6dsv",
        "lis2dw12_lp0",
        "hosts_ppg",
    ] {
        let case = data_case(name);
        let mut s = v.stream(case.hardware, case.firmware, &case.config);
        for p in &case.payloads {
            v.decode(&mut s, p);
        }
        // A payload too short for a block's header, and a PPG payload too short for its LED
        // currents: the reference's first, cut short.
        match case.name.as_str() {
            "refused" => v.decode(&mut s, &case.payloads[0][..5]),
            "ppg_channels3" => v.decode(&mut s, &case.payloads[0][..21]),
            _ => {}
        }
    }

    // The ticks wrapping twice (tests/verisense/data_block_cases.rs,
    // the_streamed_ticks_count_the_minutes_from_the_first_block): a LIS2DW12 at 25 Hz, ±8 g.
    let mut op = vec![0u8; 72];
    op[0] = 0x5A;
    op[1] = 0x98;
    op[5] = 0x30;
    op[6] = 0x20;
    let mut s = v.stream(hw(61, 4), fw(1, 2, 110), &op);
    for ticks in [
        1551929u32, 1594006, 1636085, 1930631, 6628, 48704, 1437284, 1942215, 18213, 60292,
    ] {
        let mut p = vec![0x02];
        p.extend_from_slice(&ticks.to_le_bytes()[..3]);
        p.resize(4 + 192 + 2, 0);
        v.decode(&mut s, &p);
    }

    // The second generation's PPG through the hub from firmware v2.02.000
    // (tests/verisense/data_block_cases.rs, the_hub_ppg_block_from_v2_02_000_*): its count, then
    // the green, IR and red channels GEN_CFG_1 has on, at 25 Hz, or 200 Hz from PPG_SR's code 2,
    // each value signed. Green and red, two samples: full scale, the least and -1;
    // refused, a count its bytes are not and a block with no count. IR alone at 200 Hz, three
    // samples. All three on an SR68-10 with PPG_SR at 100 Hz, which is 25 Hz here, one sample. Then
    // firmware v2.01.005, which ignores PPG_SR: the same one-sample block refused, and two samples
    // of all three with no count, unsigned, the last the overflow code 0xB7FFFF.
    let hub_op = |enables: u8, sample_rate: u8| {
        let mut op = vec![0u8; 92];
        op[0] = 0x5A;
        op[1] = 0x18;
        op[2] = enables;
        op[9] = 9;
        op[60] = sample_rate << 2;
        op
    };
    let hub_payload = |ticks: u32, data: &[u8]| {
        let mut p = vec![0x04];
        p.extend_from_slice(&ticks.to_le_bytes()[..3]);
        p.extend_from_slice(data);
        p.extend_from_slice(&[0, 0]);
        p
    };
    let mut s = v.stream(hw(68, 9), fw(2, 2, 0), &hub_op(0x40 | 0x20, 0));
    v.decode(
        &mut s,
        &hub_payload(
            100_000,
            &[
                2, 0xFF, 0xFF, 0x07, 0x00, 0x00, 0xF8, 0xFF, 0xFF, 0xFF, 0x14, 0x15, 0x06,
            ],
        ),
    );
    v.decode(&mut s, &hub_payload(102_000, &[2, 1, 2, 3, 4, 5, 6]));
    v.decode(&mut s, &hub_payload(104_000, &[]));
    let mut s = v.stream(hw(68, 9), fw(2, 2, 0), &hub_op(0x10, 2));
    v.decode(
        &mut s,
        &hub_payload(200_000, &[3, 1, 0, 0, 2, 0, 0, 3, 0, 0]),
    );
    let all_three = [1, 0x21, 0x22, 0x23, 0x31, 0x32, 0x33, 0x41, 0x42, 0x13];
    let mut s = v.stream(hw(68, 10), fw(2, 2, 0), &hub_op(0x70, 1));
    v.decode(&mut s, &hub_payload(300_000, &all_three));
    let mut s = v.stream(hw(68, 9), fw(2, 1, 5), &hub_op(0x70, 2));
    v.decode(&mut s, &hub_payload(400_000, &all_three));
    v.decode(
        &mut s,
        &hub_payload(
            401_000,
            &[
                1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0, 5, 0, 0, 0xFF, 0xFF, 0xB7,
            ],
        ),
    );

    // The firmware's own PPG (tests/verisense/algorithm_hub.rs,
    // the_firmwares_own_ppg_runs_at_ppg_sr_over_smp_ave_200_hz_at_most and
    // a_stream_of_the_firmwares_own_ppg_is_timed_at_the_rate_it_runs): GEN_CFG_3's bit 7 on
    // v2.02.000, all three channels, three samples a block, at PPG_SR's rate over SMP_AVE's
    // samples, PPG_SR stepped down as the firmware steps it, for the shared vectors V7-V15 (PPG_SR
    // and SMP_AVE codes): 25, 50, 200, 200 (400 Hz stepped to 200), 200 (1000 / 4 stepped to
    // 800 / 4), 125, 31.25, 1.5625 and 12.5 Hz. Then with ALGO_HUB_EN set as well the hub's
    // algorithm runs it, at 200 Hz from PPG_SR's code 2.
    let three_samples: Vec<u8> = std::iter::once(3)
        .chain((0..27).map(|i| 0x21 + i as u8))
        .collect();
    for (gen_cfg_3, sample_rate, average) in [
        (0x80u8, 0u8, 1u8),
        (0x80, 0, 0),
        (0x80, 2, 0),
        (0x80, 3, 0),
        (0x80, 5, 2),
        (0x80, 5, 3),
        (0x80, 5, 5),
        (0x80, 0, 7),
        (0x80, 0, 2),
        (0xA0, 2, 0),
    ] {
        let mut op = hub_op(0x70, sample_rate);
        op[4] = gen_cfg_3;
        op[59] = average << 5;
        let mut s = v.stream(hw(68, 10), fw(2, 2, 0), &op);
        v.decode(&mut s, &hub_payload(500_000, &three_samples));
    }

    // The algorithm hub (tests/verisense/data_block_cases.rs,
    // the_algorithm_hubs_block_holds_the_heart_rate_and_spo2): GEN_CFG_3's bit 5 on v2.02.000, two
    // samples: 72.3 bpm at 95 % and 98.4 % at 88 %, on the skin, then no reading, off it; then,
    // after the 40 ms its next sample is due in, one more; and, refused, a count its bytes are not
    // and a block with no count.
    let mut op = hub_op(0, 0);
    op[4] = 0x20;
    let mut s = v.stream(hw(68, 10), fw(2, 2, 0), &op);
    let reading = [100, 0, 0x38, 0xFF, 0x2C, 1, 0xD3, 2, 95, 0xD8, 3, 88, 1, 3];
    let none = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let hub_block = |ticks: u32, data: &[u8]| {
        let mut p = hub_payload(ticks, data);
        p[0] = 0x08;
        p
    };
    v.decode(
        &mut s,
        &hub_block(550_000, &[&[2][..], &reading, &none].concat()),
    );
    v.decode(&mut s, &hub_block(551_311, &[&[1][..], &reading].concat()));
    v.decode(&mut s, &hub_block(552_622, &[&[2][..], &reading].concat()));
    v.decode(&mut s, &hub_block(553_933, &[]));

    // Both photodiodes of each PPG colour (tests/verisense/data_block_cases.rs,
    // a_hub_ppg_block_with_both_photodiodes_holds_two_values_for_each_channel_on): GEN_CFG_3's
    // bit 6 on v2.02.000. The firmware change's V1, all three channels in one sample, the six FIFO
    // words, with the hub at 25 and at 200 Hz and with the firmware's own PPG, at 200 Hz; its V2, IR
    // and red in two samples with their second photodiodes at full scale; and on v2.01.005, which
    // ignores the bit, all three columns of a sample with no count.
    let six = [
        1, 0xB0, 0x2A, 0x02, 0xA0, 0x55, 0x02, 0x10, 0x6E, 0x06, 0xC8, 0xF1, 0x06, 0x40, 0x3A, 0x06,
        0xF0, 0xD2, 0x06,
    ];
    for (gen_cfg_3, sample_rate) in [(0x60u8, 0u8), (0x60, 2), (0xC0, 2)] {
        let mut op = hub_op(0x70, sample_rate);
        op[4] = gen_cfg_3;
        let mut s = v.stream(hw(68, 10), fw(2, 2, 0), &op);
        v.decode(&mut s, &hub_payload(600_000, &six));
    }
    let mut op = hub_op(0x10 | 0x20, 0);
    op[4] = 0x40;
    let mut s = v.stream(hw(68, 9), fw(2, 2, 0), &op);
    v.decode(
        &mut s,
        &hub_payload(
            700_000,
            &[
                2, 0x10, 0x6E, 0x06, 0xFF, 0xFF, 0x07, 0x40, 0x3A, 0x06, 0xFF, 0xFF, 0x07, 0x11,
                0x6E, 0x06, 0xFF, 0xFF, 0x07, 0x41, 0x3A, 0x06, 0xFF, 0xFF, 0x07,
            ],
        ),
    );
    let mut op = hub_op(0x70, 0);
    op[4] = 0x40;
    let mut s = v.stream(hw(68, 10), fw(2, 1, 5), &op);
    v.decode(&mut s, &hub_payload(800_000, &six[1..10]));
}

/// One payload of a Pulse+ (SR68-9), as the firmware packages it (recordBuffers.c,
/// PayloadPackaging; tests/verisense/data_file_cases.rs's `Device`): the channels on (header byte
/// 17), the PPG_SR code run (byte 21) and SMP_AVE (byte 22), the LED bytes (23-27) and GEN_CFG_3
/// (29); a PPG block of two samples of green, IR and red, each followed by its second photodiode
/// where GEN_CFG_3's bit 6 (PPG_BOTH_PDS) is set (before v2.02.000, the hub's 32 samples of all
/// three with no count), or none with no channel on; the clock never set.
fn fw_control_file(
    firmware: (u8, u8, u16),
    channels: u8,
    gen_cfg_3: u8,
    leds: [u8; 5],
    (sample_rate, average): (u8, u8),
) -> Vec<u8> {
    const TICKS_PER_MINUTE: u64 = 60 * 32768;
    let mut body = vec![0u8; 32];
    body[0] = 0x10;
    body[2] = firmware.0;
    body[3] = firmware.1;
    body[4..6].copy_from_slice(&firmware.2.to_le_bytes());
    body[6] = 0xFF;
    body[11] = 68;
    body[12] = 9;
    body[13] = channels;
    body[17] = sample_rate << 2;
    body[18] = average << 5;
    body[19..24].copy_from_slice(&leds);
    body[25] = gen_cfg_3;
    if channels != 0 {
        let end: u32 = 100_000;
        body.push(0x04);
        body.extend_from_slice(&end.to_le_bytes()[..3]);
        if firmware >= (2, 2, 0) {
            body.push(2);
            body.extend(1..=if gen_cfg_3 & 0x40 != 0 { 36u8 } else { 18 });
        } else {
            body.extend((0..32 * 9).map(|i| i as u8));
        }
    }
    let packaged: u64 = 100_200;
    body.extend_from_slice(&[0; 7]);
    body.extend_from_slice(&92u16.to_le_bytes());
    body.extend_from_slice(&3900u16.to_le_bytes());
    body.extend_from_slice(&((packaged / TICKS_PER_MINUTE) as u32).to_le_bytes());
    body.extend_from_slice(&(packaged % TICKS_PER_MINUTE).to_le_bytes()[..3]);
    let mut p = vec![0, 0];
    p.extend_from_slice(&(body.len() as u16).to_le_bytes());
    p.extend_from_slice(&body);
    let crc = vm::crc16_ccitt(&p);
    p.extend_from_slice(&crc.to_le_bytes());
    p
}

/// Logged files read (tests/verisense/data_file*.rs), from ASM_PC's reference: several payloads,
/// each sensor and board's blocks, payload designs v8 to v14; each restart, run start and split;
/// each problem; then RTC recovery over a boot's files, and within one.
#[test]
fn logged_files_and_their_rtc_recovery_are_written_as_vectors() {
    let mut v = Vectors::new("data_files");
    let mut files = v.files();
    for name in [
        // A GSR+'s LIS2DW12, GSR and battery over three payloads; the first generation's PPG; the
        // second generation's LSM6DSV, ambient light and skin temperature; its PPG through the hub
        // before firmware v2.02.000, with no count.
        "lis2dw12_gsr_sr62",
        "ppg_sr63",
        "gen2_lsm6dsv_light_skin_sr68_9",
        "gen2_ppg_hub_sr68_9",
        // Payload designs v8, before the footer's ticks, and v11, the real-world clock's offset.
        "design_v8",
        "design_v11",
        // Restarts at a configuration change and a reset, and at midday between payloads; a run
        // started at midday between blocks; a block split at midnight.
        "config_change_and_reset",
        "midday_between_payloads",
        "midday_between_blocks",
        "midnight_inside_a_payload",
        // The problems: a payload whose CRC fails, with the run after it a gap; a file cut short;
        // an erased bank; a payload before design v8; one whose blocks cannot be walked; the
        // ambient light's rate field reserved. Among them the algorithm hub's block, which the
        // parser has no decoder for.
        "bad_crc",
        "cut_short",
        "erased_bank",
        "design_v7",
        "unknown_block",
        "algo_hub_block",
        "light_rate_reserved",
        // The hub's PPG from firmware v2.02.000, each block counted: green and red at 25 Hz; IR
        // alone at 200 Hz, the battery's block found after it; all three, blue's bit ignored.
        "gen2_ppg_hub_counted_sr68_9",
        "gen2_ppg_hub_ir_200hz_sr68_10",
        "gen2_ppg_hub_all_sr68_9",
    ] {
        v.read(&mut files, &data_file(name));
    }

    // The firmware's own PPG, its six vectors (tests/verisense/data_file_cases.rs,
    // a_payload_header_says_whether_the_firmware_ran_the_ppg_and_its_led_drive): on a Pulse+ with
    // green, IR and red on and PPG_SR at 200 Hz with SMP_AVE 1, header byte 29's bit 7 with the
    // LED drive of bytes 23-27, 10 mA each; green and red 40 mA, IR 0; 127.5 mA each (each of the
    // three at 200 Hz); with ALGO_HUB_EN, the algorithm's, at 200 Hz; on v2.01.005, which ignores
    // the bit; and with no channel on, no PPG block.
    for (firmware, channels, gen_cfg_3, leds) in [
        ((2, 2, 0), 0x70, 0x82, [0x50, 0x50, 0x50, 0, 0]),
        ((2, 2, 0), 0x70, 0x82, [0xA0, 0x00, 0xA0, 0, 0x11]),
        ((2, 2, 0), 0x70, 0x82, [0xFF, 0xFF, 0xFF, 0, 0x3F]),
        ((2, 2, 0), 0x70, 0xA2, [0; 5]),
        ((2, 1, 5), 0x70, 0x82, [0x50, 0x50, 0x50, 0, 0]),
        ((2, 2, 0), 0x00, 0x82, [0; 5]),
    ] {
        v.read(
            &mut files,
            &fw_control_file(firmware, channels, gen_cfg_3, leds, (2, 0)),
        );
    }

    // Its rate as a header records it (tests/verisense/data_file_cases.rs,
    // the_firmwares_own_ppg_is_timed_at_ppg_sr_over_smp_ave): the shared vectors V7-V15, header
    // byte 21 holding the PPG_SR code the firmware ran and byte 22 SMP_AVE, the rate the one over
    // the other: 25, 50, 200 (V9, and V10, whose 400 Hz ran at 200 and is recorded so), 200
    // (800 / 4), 125, 31.25, 1.5625 and 12.5 Hz.
    for codes in [
        (0, 1),
        (0, 0),
        (2, 0),
        (4, 2),
        (5, 3),
        (5, 5),
        (0, 7),
        (0, 2),
    ] {
        v.read(
            &mut files,
            &fw_control_file((2, 2, 0), 0x70, 0x82, [0x50, 0x50, 0x50, 0, 0], codes),
        );
    }

    // Both photodiodes of each PPG colour (tests/verisense/data_file_cases.rs,
    // a_payload_header_says_whether_its_ppg_holds_both_photodiodes): header byte 29's bit 6 with
    // the hub, with the firmware's own PPG, and on v2.01.005, which ignores the bit.
    for (firmware, gen_cfg_3, leds) in [
        ((2, 2, 0), 0x60, [0; 5]),
        ((2, 2, 0), 0xC0, [0x50, 0x50, 0x50, 0, 0]),
        ((2, 1, 5), 0x60, [0; 5]),
    ] {
        v.read(
            &mut files,
            &fw_control_file(firmware, 0x70, gen_cfg_3, leds, (2, 0)),
        );
    }

    // RTC recovery: a boot's payloads before its clock was set in a file of their own, the next
    // with it set in the next file, and another boot's never set; then the clock set part way
    // through a file.
    let mut files = v.files();
    for name in ["rtc_unset_file", "rtc_set_file", "rtc_other_boot_file"] {
        v.read(&mut files, &data_file(name));
    }
    v.recover(&files);
    let mut files = v.files();
    v.read(&mut files, &data_file("rtc_set_within_file"));
    v.recover(&files);
}

// --- The firmware update's way in (ABI 20) ---------------------------------------------------------

/// The DFU-mode request, and which replies to it over USB say the unit cannot take its update
/// there (tests/verisense/dfu.rs): a NACK of DFU_MODE, generic or of its property; not a NACK of
/// its command, which names no property, nor its ACK, nor a NACK of another property.
#[test]
fn the_dfu_mode_request_and_its_nack_over_usb_are_written_as_vectors() {
    let mut v = Vectors::new("firmware_update");
    v.request("write_dfu_mode", 0, &[], Ok(vm::write_dfu_mode()));
    for (command, property) in [
        (Command::NackGeneric, Property::DfuMode),
        (Command::NackBadHeaderProperty, Property::DfuMode),
        (Command::NackBadHeaderCommand, Property::DfuMode),
        (Command::Ack, Property::DfuMode),
        (Command::NackGeneric, Property::Status),
        (Command::Response, Property::DfuMode),
    ] {
        let header = command.mask() | property.mask();
        v.push(format!("call\tusbdfurefused\t{:02x}", header));
        let reply = Message {
            header,
            payload: Vec::new(),
        };
        v.push(format!(
            "usbdfurefused\t{}",
            u8::from(dfu::usb_dfu_refused(&reply))
        ));
    }
}

// --- The calibration blob (ABI 20) -----------------------------------------------------------------

impl Vectors {
    /// A blob as the C ABI gives it: its bytes, its header's values, then each block's values and
    /// data.
    fn blob(&mut self, blob: &CalibrationBlob) {
        self.push(format!("bytes\t{}", hex(&blob.bytes().unwrap())));
        let header = [
            blob.format_version as f64,
            blob.hardware.major as f64,
            blob.hardware.minor as f64,
            blob.firmware.major as f64,
            blob.firmware.minor as f64,
            blob.firmware.internal as f64,
            blob.reserved as f64,
        ];
        self.push(format!("header\t{}", bits(&header)));
        for (i, b) in blob.blocks.iter().enumerate() {
            let values = [
                b.sensor_id as f64,
                b.range as f64,
                b.quality as f64,
                b.time_s as f64,
            ];
            self.push(format!("block\t{}\t{}\t{}", i, bits(&values), hex(&b.data)));
        }
    }

    fn parse_calibration(&mut self, bytes: &[u8]) -> Option<CalibrationBlob> {
        self.push(format!("call\tparsecalibration\t{}", hex(bytes)));
        match CalibrationBlob::parse(bytes) {
            Ok(blob) => {
                self.blob(&blob);
                Some(blob)
            }
            Err(why) => {
                self.push(format!("refused\t{}", text(&why)));
                None
            }
        }
    }

    fn seed(&mut self, hardware: HardwareVersion, firmware: FirmwareVersion) -> CalibrationBlob {
        self.push(format!(
            "call\tseed\t{}\t{}\t{}\t{}\t{}",
            hardware.major, hardware.minor, firmware.major, firmware.minor, firmware.internal
        ));
        let blob = CalibrationBlob::seed(hardware, firmware);
        self.blob(&blob);
        blob
    }

    fn imu(&mut self, blob: &CalibrationBlob, sensor_id: u16, range: u8) {
        self.push(format!("call\timu\t{}\t{}", sensor_id, range));
        self.push(match blob.imu(sensor_id, range) {
            Some(c) => {
                let values: Vec<f64> = c
                    .bias
                    .iter()
                    .chain(&c.sensitivity)
                    .chain(c.alignment.iter().flatten())
                    .map(|&v| v as f64)
                    .collect();
                format!("imu\t{}", bits(&values))
            }
            None => "imu\tnone".to_string(),
        });
    }
}

fn imu(bias: [f32; 3], sensitivity: [f32; 3], alignment: [[f32; 3]; 3]) -> ImuCalibration {
    ImuCalibration {
        bias,
        sensitivity,
        alignment,
    }
}

const IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A blob of these blocks on an SR61-4 on v2.00.004.
fn blob_of(blocks: Vec<CalibrationBlock>) -> CalibrationBlob {
    CalibrationBlob {
        format_version: FORMAT_VERSION,
        hardware: hw(61, 4),
        firmware: fw(2, 0, 4),
        reserved: 0,
        blocks,
    }
}

/// Calibration blobs (tests/verisense/calibration.rs): one read back as it was written, its own
/// calibration dated and of good quality beside a default; each seed the firmware makes, on a
/// first-generation board and on both second-generation ones; the blobs the core refuses; the CRC,
/// the boards' calibration sensors and the firmware with the blob. Then a streamed LIS2DW12 block
/// decoded with a device's blob, with a blob lacking its range (the default kept), and with none;
/// and a logged file of the second generation's LSM6DSV read with a blob whose bias is not 0, and
/// without.
#[test]
fn calibration_blobs_and_samples_decoded_with_them_are_written_as_vectors() {
    let mut v = Vectors::new("calibration");
    v.push("call\tcalibration".to_string());
    // An SR68-8's blob of two LSM6DSV accel blocks, as tests/verisense/calibration.rs builds it:
    // a default at ±2 g and its own at ±16 g, with a quality and a time.
    let swap = [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let s2g = 1671.665922915_f64 as f32;
    let mut own = CalibrationBlock::new(
        vc::LSM6DSV_ACCEL,
        3,
        &imu([-1.5, 2.25, -3.75], [208.95; 3], swap),
    );
    own.time_s = u64::from_le_bytes([1, 2, 3, 4, 5, 6, 7, 8]);
    own.quality = 3;
    let two = CalibrationBlob {
        format_version: FORMAT_VERSION,
        hardware: hw(68, 8),
        firmware: fw(1, 2, 73),
        reserved: 0,
        blocks: vec![
            CalibrationBlock::new(vc::LSM6DSV_ACCEL, 0, &imu([0.0; 3], [s2g; 3], IDENTITY)),
            own,
        ],
    };
    let bytes = two.bytes().unwrap();
    let read = v.parse_calibration(&bytes).unwrap();
    assert_eq!(read, two);
    v.imu(&read, vc::LSM6DSV_ACCEL, 3);
    v.imu(&read, vc::LSM6DSV_ACCEL, 0);
    v.imu(&read, vc::LSM6DSV_ACCEL, 1);
    v.imu(&read, vc::LIS2DW12_ACCEL, 0);

    // The blobs the core refuses: shorter than its header, its length field not its length less 2,
    // a block past its end, bytes after its last block.
    v.parse_calibration(&bytes[..11]);
    let mut wrong_length = bytes.clone();
    wrong_length[0] ^= 1;
    v.parse_calibration(&wrong_length);
    let mut short = bytes[..bytes.len() - 10].to_vec();
    let n = (short.len() - 2) as u16;
    short[..2].copy_from_slice(&n.to_le_bytes());
    v.parse_calibration(&short);
    let mut long = bytes.clone();
    long.extend_from_slice(&[0, 0]);
    let n = (long.len() - 2) as u16;
    long[..2].copy_from_slice(&n.to_le_bytes());
    v.parse_calibration(&long);

    // Each seed: a first-generation board's, then both second-generation boards'.
    for hardware in [hw(61, 4), hw(68, 9), hw(61, 5)] {
        let seed = v.seed(hardware, fw(2, 0, 4));
        v.imu(&seed, vc::calibration_sensors(hardware)[0], 1);
    }

    for data in [bytes.clone(), Vec::new(), b"123456789".to_vec()] {
        v.push(format!("call\tcalibrationcrc\t{}", hex(&data)));
        v.push(format!("crc\t{}", vc::crc(&data)));
    }
    for hardware in [hw(61, 4), hw(68, 8), hw(68, 9), hw(61, 5), hw(64, 1)] {
        v.push(format!(
            "call\tcalibrationsensors\t{}\t{}",
            hardware.major, hardware.minor
        ));
        let ids: Vec<String> = vc::calibration_sensors(hardware)
            .iter()
            .map(u16::to_string)
            .collect();
        v.push(["sensors".to_string(), ids.join("\t")].join("\t"));
    }
    for firmware in [
        fw(1, 2, 110),
        fw(2, 0, 3),
        fw(2, 0, 4),
        fw(2, 1, 0),
        fw(3, 0, 0),
    ] {
        v.push(format!(
            "call\thasblob\t{}\t{}\t{}",
            firmware.major, firmware.minor, firmware.internal
        ));
        v.push(format!(
            "hasblob\t{}",
            u8::from(vc::firmware_has_blob(firmware))
        ));
    }

    // A streamed LIS2DW12 block at ±8 g (range 2), as tests/verisense/calibration.rs decodes it:
    // with the device's blob at its range, the identity; with a blob of ±16 g alone, the default;
    // with none, the default.
    let mut op = vec![0u8; 72];
    op[0] = 0x5A;
    op[1] = 0x98;
    op[5] = 0x30;
    op[6] = 0x20;
    let mut payload = vec![0x02, 100, 0, 0];
    for axis in [1000i16, -2000, 3000] {
        payload.extend_from_slice(&axis.to_le_bytes());
    }
    payload.extend_from_slice(&[0, 0]);
    let s8g = 417.916480729_f64 as f32;
    let at_its_range = blob_of(vec![CalibrationBlock::new(
        vc::LIS2DW12_ACCEL,
        2,
        &imu([0.0; 3], [s8g; 3], IDENTITY),
    )])
    .bytes()
    .unwrap();
    let other_range = blob_of(vec![CalibrationBlock::new(
        vc::LIS2DW12_ACCEL,
        3,
        &imu([0.0; 3], [1.0; 3], IDENTITY),
    )])
    .bytes()
    .unwrap();
    let mut s = v.stream(hw(61, 4), fw(1, 2, 110), &op);
    for (blob, on) in [
        (Some(&at_its_range), true),
        (Some(&other_range), true),
        (None, false),
    ] {
        if let Some(bytes) = blob {
            v.parse_calibration(bytes);
        }
        v.push(format!("call\tstreamcalibration\t{}", u8::from(on)));
        s.state.set_calibration(
            blob.filter(|_| on)
                .map(|b| CalibrationBlob::parse(b).unwrap()),
        );
        v.decode(&mut s, &payload);
    }

    // A logged file of the second generation's LSM6DSV, with the seed's blob given a bias, then
    // without a blob: each block the bias makes differ, and then the defaults.
    let mut biased = CalibrationBlob::seed(hw(68, 9), fw(2, 0, 4));
    for b in &mut biased.blocks {
        let mut c = b.imu().unwrap();
        c.bias = [10.0, -20.0, 30.0];
        b.data = c.bytes().to_vec();
    }
    let biased_bytes = biased.bytes().unwrap();
    let file = data_file("gen2_lsm6dsv_light_skin_sr68_9");
    let mut files = v.files();
    v.parse_calibration(&biased_bytes);
    v.push("call\tfilescalibration\t1".to_string());
    v.push(format!("call\tread\t{}", hex(&file)));
    files.push(file.clone());
    let calibrated = read_data_file_calibrated(&file, Some(&biased));
    assert_ne!(
        calibrated,
        read_data_file(&file),
        "the blob calibrates the file's samples"
    );
    v.file(0, &calibrated);
    v.push("call\tfilescalibration\t0".to_string());
    v.read(&mut files, &file);
}

// --- A host's utilities (ABI 23) -------------------------------------------------------------------

impl Vectors {
    /// A call and the one line it gave: the text, or `refused` and why.
    fn text(&mut self, call: String, what: &str, text: Result<String, String>) {
        self.push(call);
        self.push(match text {
            Ok(text) => format!("{}\t{}", what, text),
            Err(why) => format!("refused\t{}", why),
        });
    }

    /// A call and the one line it gave: the text, or `none`.
    fn maybe(&mut self, call: String, what: &str, text: Option<String>) {
        self.push(call);
        self.push(format!("{}\t{}", what, text.as_deref().unwrap_or("none")));
    }
}

/// What a host does around the link (`verisense::identity`, `verisense::file_names`,
/// `payloads::charger_status_text`, `FirmwareVersion`'s text), with the cases of
/// `tests/verisense/utilities.rs`.
#[test]
fn a_hosts_utilities_are_written_as_vectors() {
    use shimmer_host_core::verisense::file_names::*;
    use shimmer_host_core::verisense::identity::*;
    use shimmer_host_core::verisense::payloads::{charger_chip, charger_status_text};

    let mut v = Vectors::new("utilities");
    for id in [
        "2107150342A9",
        "21071503420C",
        "2209060241F3",
        " Verisense-2107150342A9 ",
        "verisense-2107150342a9",
        "21071503",
        "1B0D2F0342FF",
        "2107150",
        "2107150342AZ",
        "",
    ] {
        v.text(format!("call\tpairingpin\t{}", id), "pin", pairing_pin(id));
    }
    for id in ["01", " 01 ", "00", ""] {
        let passkey = default_passkey_for_id(id).map(str::to_string);
        v.maybe(format!("call\tdefaultpasskey\t{}", id), "passkey", passkey);
    }
    for name in [
        "Verisense-01-2107150342A9",
        "My-Trial-00-21071503ABCD",
        "Trial--01-2107150342A9",
        "no-tokens",
        "",
        "Verisense-2107150342A9",
        "Verisense--2107150342A9",
        "-01-2107150342A9",
    ] {
        let parts = AdvertisedName::parse(name)
            .map(|n| format!("{}\t{}\t{}", n.prefix, n.passkey_id, n.unique_id));
        v.maybe(format!("call\tparsename\t{}", name), "name", parts);
    }
    for (prefix, passkey_id, unique_id) in [
        ("Verisense", "01", "2107150342A9"),
        (" Verisense ", " 01", "2107150342A9 "),
        ("Verisense", "01", ""),
        ("", "", ""),
        ("Verisense", "  ", "2107150342A9"),
    ] {
        let name = AdvertisedName {
            prefix: prefix.to_string(),
            passkey_id: passkey_id.to_string(),
            unique_id: unique_id.to_string(),
        };
        let call = format!("call\tbuildname\t{}\t{}\t{}", prefix, passkey_id, unique_id);
        v.maybe(call, "name", name.build());
    }
    for name in [
        "Verisense-01-2107150342A9",
        "Verisense-01-2107150342a9",
        "Verisense-01-XYZ",
        "ABCD-01-XYZ",
        "",
        "42A9",
        "Verisense-DFU-42A9",
    ] {
        v.maybe(format!("call\tmacid\t{}", name), "macid", mac_id_from_name(name));
    }
    for id in [
        "2107150342A9",
        "Verisense-01-2107150342a9",
        "-",
        "",
        "A-B-C",
        "A-B-C-D",
    ] {
        let tag = device_file_tag(id);
        v.push(format!("call\tfiletag\t{}", id));
        v.push(format!("filetag\t{}", tag));
    }

    // 2018-06-25 23:45:16, 2019-07-18 15:34:55 and 2018-06-27 00:01:10, UTC; a leap day, 1970's
    // second before, and a year past 2099.
    let (t1, t2, t3) = (1_529_970_316_000, 1_563_464_095_000, 1_530_057_670_000);
    for (time_ms, index) in [
        (t1, 1),
        (t1 + 999, 65535),
        (951_825_600_000, 0),
        (-1, 0),
        (4_107_542_400_000, 0),
    ] {
        let name = upload_binary_file_name(time_ms, index);
        v.text(
            format!("call\tbinaryfilename\t{}\t{}", time_ms, index),
            "filename",
            Ok(name),
        );
    }
    for crc in [0x1A2B, 0, 0xABCD] {
        let name = calibration_file_name(t3, crc);
        v.text(
            format!("call\tcalibrationfilename\t{}\t{}", t3, crc),
            "filename",
            Ok(name),
        );
    }
    for (source, index) in [("Payload_Metadata", 0), (" Accel ", 42), ("", 0), ("  ", 0)] {
        let name = parsed_csv_file_name(t2, source, index);
        v.text(
            format!("call\tcsvfilename\t{}\t{}\t{}", t2, source, index),
            "filename",
            name,
        );
    }
    v.push("call\tfolders".to_string());
    v.push(format!(
        "folders\t{}\t{}\t{}",
        BINARY_FILES, CALIBRATION_PARAMETERS, SENSOR_CALIBRATION
    ));
    for (trial, participant, sensor) in [
        ("TRIAL1", "P001", "2107150342A9"),
        (" TRIAL1 ", "P001", "2107150342A9"),
        ("", "P001", "S"),
        ("T", " ", "S"),
        ("T", "P", ""),
        ("T", "a/b", "S"),
        ("T", "P", "a\\b"),
        ("..", "P", "S"),
        ("T", ".", "S"),
    ] {
        let segments = sensor_folder_segments(trial, participant, sensor).map(|s| s.join("\t"));
        v.text(
            format!("call\tsensorfolders\t{}\t{}\t{}", trial, participant, sensor),
            "segments",
            segments,
        );
    }
    for (name, n) in [
        ("a.csv", 2),
        ("a.b.csv", 3),
        ("a", 2),
        (".hidden", 2),
        ("a.csv", 1),
        ("a.csv", 0),
    ] {
        let named = apply_duplicate_suffix(name, n);
        v.text(format!("call\tduplicate\t{}\t{}", name, n), "filename", named);
    }
    for (name, existing) in [
        ("a.csv", &["a.csv", "a (2).csv", "a (3).csv"][..]),
        ("b.csv", &["a.csv", "a (2).csv", "a (3).csv"][..]),
        ("a.csv", &[][..]),
        ("a.csv", &["a.csv", "a (3).csv"][..]),
    ] {
        let mut call = format!("call\tnextavailable\t{}", name);
        for e in existing {
            call.push('\t');
            call.push_str(e);
        }
        let next = next_available_duplicate_file_name(name, existing);
        v.text(call, "filename", Ok(next));
    }

    // Each board's charger (the XC6803, the LTC4123, the LM3658D, and none), every status value.
    for (major, minor, internal) in [(68, 9, 0), (68, 7, 1), (62, 0, 0), (63, 0, 0)] {
        let chip = charger_chip(hw(major, minor), internal);
        for value in 0..=7 {
            v.push(format!(
                "call\tchargerstatus\t{}\t{}\t{}\t{}",
                major, minor, internal, value
            ));
            v.push(format!("charger\t{}", charger_status_text(chip, value)));
        }
    }
    for (major, minor, internal) in [(2, 1, 3), (1, 2, 102), (255, 255, 65535)] {
        let text = fw(major, minor, internal).to_string();
        v.text(
            format!("call\tfirmwaretext\t{}\t{}\t{}", major, minor, internal),
            "firmware",
            Ok(text),
        );
    }
}
