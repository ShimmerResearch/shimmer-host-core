//! A Verisense session's requests for production and service (`src/verisense/session.rs`): the
//! production configuration written, a hardware test, DFU mode, the link's throughput
//! (`throughput_test`), the algorithm hub's firmware (`hub_firmware`), a factory test report
//! stopped, and the debug commands and debug reads beside those of `session_operations` and
//! `session_queries`.
//!
//! The sensor is scripted after the firmware's handlers (asm_payload_parse.c, and main.c
//! taskDebugMode): the production configuration's write ACKed, its own firmware version kept and
//! the passkey masked in the next read; the erases ACKed once they are done; the test mode ACKed
//! for a test that passes and NACKed for one that fails; DFU mode ACKed, or NACKed over USB where
//! the bootloader takes no update there; the transfer loop ACKed, then 244-byte packets of no
//! message; and the hub's upload as hubFwUpload.c runs it, each page taken only with its chunks in
//! order.
//!
//! The last tests write the traces every binding replays.

use crate::common;

use std::collections::HashSet;

use common::trace::TracedVerisenseSession;

use shimmer_host_core::common::factory_test::FactoryTestOutcome;
use shimmer_host_core::verisense::hub_firmware::{self, HubImage};
use shimmer_host_core::verisense::message::{
    debug_mode, encode, header, Command, HardwareTest, Property,
};
use shimmer_host_core::verisense::operational_config::bluetooth_enabled;
use shimmer_host_core::verisense::payloads::{
    parse_event_log, MemoryLookupTable, PendingEvents, ProductionConfig, RecordBufferDetails,
    RwcSchedule,
};
use shimmer_host_core::verisense::session::*;
use shimmer_host_core::verisense::throughput_test::{self, Throughput};
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

const START: u64 = 1000;

fn fw(major: u8, minor: u8, internal: u16) -> FirmwareVersion {
    FirmwareVersion {
        major,
        minor,
        internal,
    }
}

fn hw(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

/// A Pulse+ with the algorithm hub, and the firmware that takes its upload over either link.
const PULSE_PLUS: HardwareVersion = HardwareVersion {
    major: 68,
    minor: 10,
};
const CURRENT: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 2,
    internal: 1,
};

/// The driver's default operational configuration.
fn operational() -> Vec<u8> {
    let hex = "5a1b0000000020007f00000000000000800000000000000000000000000003f4183c000a0f00\
               183c000a0f00183c000a0f0000ffffffff3c000e00006328cccc1e000a0000000001";
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// A hub image of so many pages, its bytes a pattern that differs from page to page.
fn hub_image(pages: u16) -> Vec<u8> {
    let mut image = vec![0u8; hub_firmware::HEADER_BYTES];
    image[..4].copy_from_slice(b"msbl");
    image[8..16].copy_from_slice(b"MAX32670");
    image[0x44..0x46].copy_from_slice(&pages.to_le_bytes());
    for page in 0..pages as usize {
        image.extend((0..hub_firmware::PAGE_BYTES).map(|i| (i * 7 + page * 31) as u8));
    }
    image
}

/// The upload as the firmware keeps it (hubFwUpload.c): the page awaited and how far it has come.
#[derive(Default)]
struct Hub {
    begun: bool,
    pages: u16,
    page: u16,
    offset: usize,
    /// What the hub's flash holds of the image.
    flashed: Vec<u8>,
    staged: Vec<u8>,
    /// Refuse this page's last chunk so many more times.
    fail_page: Option<(u16, u32)>,
    /// Lose this page's answer so many more times.
    lose_answer: Option<(u16, u32)>,
    begin_refused: bool,
    end_refused: bool,
    aborted: bool,
    silent_stages: HashSet<u8>,
}

/// A Verisense, scripted after the firmware's handlers. An answer is a list of chunks, each given
/// so many milliseconds after the last.
struct Sensor {
    firmware: FirmwareVersion,
    production: Vec<u8>,
    operational: Vec<u8>,
    /// The hardware tests that fail.
    failing: HashSet<u8>,
    /// Its bootloader takes updates over USB.
    usb_dfu: bool,
    link: Link,
    pending_events: Vec<u8>,
    hub: Hub,
    /// Requests (by header, or a debug write's mode) never answered, and NACKed.
    silent: HashSet<u8>,
    refused: HashSet<u8>,
    /// How long an erase of the logged data takes.
    erase_ms: u64,
    /// A throughput test: how many packets, and how far apart.
    packets: u32,
    packet_ms: u64,
    writes: Vec<Write>,
}

impl Sensor {
    fn new(hardware: HardwareVersion, firmware: FirmwareVersion) -> Self {
        Sensor {
            firmware,
            production: ProductionConfig::new("2F31", "E1234567", hardware, firmware)
                .bytes()
                .unwrap(),
            operational: operational(),
            failing: HashSet::new(),
            usb_dfu: true,
            link: Link::Ble,
            pending_events: vec![0x01, 0x05],
            hub: Hub::default(),
            silent: HashSet::new(),
            refused: HashSet::new(),
            erase_ms: 9000,
            packets: 40,
            packet_ms: 50,
            writes: Vec::new(),
        }
    }

    fn message(command: Command, property: Property, payload: &[u8]) -> Vec<(u64, Vec<u8>)> {
        vec![(20, encode(header(command, property), payload))]
    }

    fn debug(command: Command, payload: &[u8]) -> Vec<(u64, Vec<u8>)> {
        Self::message(command, Property::FwDebug, payload)
    }

    /// The production configuration as a read gives it: a passkey that is set masked.
    fn production_read(&self) -> Vec<u8> {
        let mut p = self.production.clone();
        if p.len() >= 23 && p[17] != 0xFF {
            p[17..23].fill(0);
        }
        p
    }

    fn hub_answer(&mut self, w: &Write) -> Vec<(u64, Vec<u8>)> {
        assert!(w.with_response, "the hub's writes are made with response");
        let (stage, args) = (w.bytes[4], &w.bytes[5..]);
        let hub = &mut self.hub;
        if hub.silent_stages.contains(&stage) {
            return Vec::new();
        }
        match stage {
            0 if hub.begin_refused => Self::debug(Command::NackGeneric, &[]),
            0 => {
                assert_eq!(args.len(), hub_firmware::HEADER_BYTES);
                hub.begun = true;
                hub.pages = u16::from_le_bytes([args[0x44], args[0x45]]);
                hub.page = 0;
                hub.offset = 0;
                hub.staged.clear();
                hub.flashed.clear();
                let mut ack = Self::debug(Command::Ack, &[]);
                ack[0].0 = 2400;
                ack
            }
            1 => {
                let page = u16::from_le_bytes([args[0], args[1]]);
                let offset = usize::from(u16::from_le_bytes([args[2], args[3]]));
                if offset == 0 && page == hub.page {
                    hub.staged.clear();
                    hub.offset = 0;
                }
                if !hub.begun || page != hub.page || offset != hub.offset {
                    return Self::debug(Command::NackGeneric, &[]);
                }
                hub.staged.extend_from_slice(&args[4..]);
                hub.offset += args.len() - 4;
                if hub.offset < hub_firmware::PAGE_BYTES {
                    return Vec::new();
                }
                if let Some((p, n)) = hub.fail_page.filter(|&(p, n)| p == page && n > 0) {
                    hub.fail_page = Some((p, n - 1));
                    hub.offset = 0;
                    return Self::debug(Command::NackGeneric, &[]);
                }
                let staged = std::mem::take(&mut hub.staged);
                hub.flashed.extend(staged);
                hub.page += 1;
                hub.offset = 0;
                if let Some((p, n)) = hub.lose_answer.filter(|&(p, n)| p == page && n > 0) {
                    hub.lose_answer = Some((p, n - 1));
                    // The page is asked for again, so the firmware is put back to it.
                    hub.page -= 1;
                    let kept = hub.flashed.len() - hub_firmware::PAGE_BYTES;
                    hub.flashed.truncate(kept);
                    return Vec::new();
                }
                let mut next = Self::debug(Command::AckNextStage, &[]);
                next[0].0 = 700;
                next
            }
            2 if hub.end_refused || hub.page != hub.pages => Self::debug(Command::NackGeneric, &[]),
            2 => Self::debug(Command::Ack, b"50.4.4\0"),
            3 => {
                hub.aborted = true;
                hub.begun = false;
                Self::debug(Command::Ack, &[])
            }
            _ => Self::debug(Command::NackGeneric, &[]),
        }
    }

    fn answer(&mut self, w: &Write) -> Vec<(u64, Vec<u8>)> {
        self.writes.push(w.clone());
        let h = w.bytes[0];
        let key = if h == 0x29 { w.bytes[3] } else { h };
        if self.silent.contains(&key) {
            return Vec::new();
        }
        if self.refused.contains(&key) {
            let property = Property::of_header(h).unwrap();
            return Self::message(Command::NackGeneric, property, &[]);
        }
        match (h, key) {
            (0x13, _) => Self::message(
                Command::Response,
                Property::ConfigProd,
                &self.production_read(),
            ),
            (0x23, _) => {
                self.production = w.bytes[3..].to_vec();
                // The device's own version, whatever was written.
                let v = self.firmware;
                self.production[9] = v.major;
                self.production[10] = v.minor;
                self.production[11..13].copy_from_slice(&v.internal.to_le_bytes());
                Self::message(Command::Ack, Property::ConfigProd, &[])
            }
            (0x14, _) => Self::message(
                Command::Response,
                Property::ConfigOper,
                &self.operational.clone(),
            ),
            (0x17, _) => Self::message(
                Command::Response,
                Property::PendingEvents,
                &self.pending_events.clone(),
            ),
            (0x28, _) => {
                let test = w.bytes[3];
                let command = if self.failing.contains(&test) {
                    Command::NackGeneric
                } else {
                    Command::Ack
                };
                let mut reply = Self::message(command, Property::FwTest, &[]);
                reply[0].0 = 1500;
                reply
            }
            (0x26, _) if self.link == Link::Usb && !self.usb_dfu => {
                Self::message(Command::NackGeneric, Property::DfuMode, &[])
            }
            (0x26, _) => Self::message(Command::Ack, Property::DfuMode, &[]),
            (0x29, debug_mode::ERASE_OPERATIONAL_CONFIG) => {
                self.operational = vec![0xFF; self.operational.len()];
                Self::debug(Command::Ack, &[])
            }
            (0x29, debug_mode::ERASE_PRODUCTION_CONFIG) => {
                self.production = vec![0xFF; self.production.len()];
                Self::debug(Command::Ack, &[])
            }
            (0x29, debug_mode::CLEAR_PENDING_EVENTS) => {
                self.pending_events.clear();
                Self::debug(Command::Ack, &[])
            }
            (0x29, debug_mode::RETIRE_FLASH_BLOCK) => {
                let bank = usize::from(u16::from_le_bytes([w.bytes[4], w.bytes[5]]));
                let command = match bank < BANKS {
                    true => Command::Ack,
                    false => Command::NackGeneric,
                };
                Self::debug(command, &[])
            }
            (0x29, debug_mode::ERASE_FLASH_AND_LOOKUP) => {
                let mut ack = Self::debug(Command::Ack, &[]);
                ack[0].0 = self.erase_ms;
                ack
            }
            (0x29, debug_mode::TRANSFER_LOOP) => {
                // The first packet in the bytes of the ACK, as a serial port can give them.
                let mut ack = Self::debug(Command::Ack, &[]);
                let packet = |i: u32| vec![0x40 | (i % 16) as u8; 244];
                if self.packets > 0 {
                    ack[0].1.extend(packet(0));
                }
                ack.extend((1..self.packets).map(|i| (self.packet_ms, packet(i))));
                ack
            }
            (0x29, debug_mode::HUB_FW_UPLOAD) => self.hub_answer(w),
            (0x29, debug_mode::EVENT_LOG) => Self::debug(Command::Response, &event_log()),
            (0x29, debug_mode::RECORD_BUFFER_DETAILS) => {
                Self::debug(Command::Response, &record_buffers())
            }
            (0x29, debug_mode::RWC_SCHEDULE_READ) => {
                Self::debug(Command::Response, &rwc_schedule())
            }
            (0x29, debug_mode::FLASH_LOOKUP_TABLE_READ) => {
                Self::debug(Command::Response, &lookup_table())
            }
            _ => Self::debug(Command::NackGeneric, &[]),
        }
    }
}

/// Two entries: Bluetooth connected, then the battery's voltage.
fn event_log() -> Vec<u8> {
    let mut p = vec![0x80, 0xF1, 0xB5, 0x01, 0x00, 0x00, 0x00, 9];
    p.extend_from_slice(&[0xE4, 0x0C, 0x00, 0, 0, 0, 0, 20]);
    p
}

/// Both of the firmware's buffers, the first recording.
fn record_buffers() -> Vec<u8> {
    let mut p = vec![0u8; 52];
    p[..6].copy_from_slice(&[0x00, 0x01, 0xFF, 0xFF, 0x5C, 0x61]);
    p[26..32].copy_from_slice(&[0x01, 0x00, 0xFF, 0xFF, 0x20, 0x00]);
    p
}

fn rwc_schedule() -> Vec<u8> {
    let mut p = vec![0u8; 95];
    p[7] = 1;
    for (i, at) in [8, 16, 24, 32, 42, 52, 63, 71, 79, 87]
        .into_iter()
        .enumerate()
    {
        p[at..at + 4].copy_from_slice(&(27_174_300u32 + i as u32).to_le_bytes());
    }
    p
}

/// The banks of the flash `lookup_table` gives.
const BANKS: usize = 2;

/// The tail, the head and two banks, one full and one empty.
fn lookup_table() -> Vec<u8> {
    vec![0x34, 0x12, 0x78, 0x56, 0x81, 0x01, 0x00, 0x03, 0x2A, 0x00]
}

/// Everything a run produced, and when it ended.
#[derive(Default)]
struct Run {
    writes: Vec<Write>,
    events: Vec<Event>,
    operations: Vec<OperationEvent>,
    queries: Vec<QueryResult>,
    end: u64,
}

impl Run {
    fn add(&mut self, o: Output) {
        self.writes.extend(o.writes);
        self.events.extend(o.events);
        self.operations.extend(o.operations);
        self.queries.extend(o.queries);
    }

    /// The run's one result, which is its last operation event.
    fn result(&self) -> (Operation, bool, &str) {
        let results: Vec<_> = self
            .operations
            .iter()
            .filter_map(|e| match e {
                OperationEvent::Result {
                    operation,
                    complete,
                    message,
                } => Some((*operation, *complete, message.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(results.len(), 1, "one result: {:?}", self.operations);
        assert!(matches!(
            self.operations.last(),
            Some(OperationEvent::Result { .. })
        ));
        results[0]
    }

    fn progress(&self) -> Vec<(u16, u16)> {
        self.operations
            .iter()
            .filter_map(|e| match e {
                OperationEvent::HubFirmwareProgress { page, pages } => Some((*page, *pages)),
                _ => None,
            })
            .collect()
    }
}

/// Runs the session against the sensor from `out` until nothing is left to answer or wait for:
/// each write answered as the sensor times it, each deadline ticked. The link is lost at `lost`.
fn run_until(
    s: &mut TracedVerisenseSession,
    sensor: &mut Sensor,
    out: Output,
    start: u64,
    lost: Option<u64>,
) -> Run {
    // What the sensor has still to send, in time order, and what it is still to be given.
    let mut coming: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut all = Run::default();
    let mut t = start;
    let give = |out: &Output, t: u64, coming: &mut Vec<(u64, Vec<u8>)>, sensor: &mut Sensor| {
        for w in &out.writes {
            let mut at = t;
            for (after, bytes) in sensor.answer(w) {
                at += after;
                coming.push((at, bytes));
            }
        }
        coming.sort_by_key(|&(at, _)| at);
    };
    give(&out, t, &mut coming, sensor);
    all.add(out);
    loop {
        assert!(t < start + 400_000, "not finished: {:?}", all.operations);
        let next = coming.first().map(|&(at, _)| at);
        let deadline = s.next_deadline();
        if let Some(lost) =
            lost.filter(|&l| next.is_none_or(|n| n >= l) && deadline.is_none_or(|d| d >= l))
        {
            all.add(s.link_lost(lost));
            t = lost;
            break;
        }
        let o = match (next, deadline) {
            (Some(at), d) if d.is_none_or(|d| at <= d) => {
                t = t.max(at);
                let (_, bytes) = coming.remove(0);
                s.receive(&bytes, t)
            }
            (_, Some(d)) => {
                t = t.max(d);
                s.tick(t)
            }
            _ => break,
        };
        give(&o, t, &mut coming, sensor);
        all.add(o);
    }
    all.end = t;
    all
}

fn run(s: &mut TracedVerisenseSession, sensor: &mut Sensor, out: Output, start: u64) -> Run {
    run_until(s, sensor, out, start, None)
}

/// A session of this name connected to the sensor and READY, and when.
fn ready(name: &str, sensor: &mut Sensor) -> (TracedVerisenseSession, u64) {
    let mut s = TracedVerisenseSession::new(name);
    let out = s.connect(START);
    let r = run(&mut s, sensor, out, START);
    assert!(
        r.events.iter().any(|e| matches!(e, Event::Ready { .. })),
        "{:?}",
        r.events
    );
    (s, r.end)
}

fn current() -> Sensor {
    Sensor::new(PULSE_PLUS, CURRENT)
}

/// The production configuration of the sensor's own board, with a passkey and a name.
fn provisioned(passkey: &str) -> Vec<u8> {
    ProductionConfig::from_fields(
        "E12345672F31",
        PULSE_PLUS,
        1,
        fw(1, 0, 0),
        "01",
        passkey,
        "Trial",
        false,
    )
    .and_then(|c| c.bytes())
    .unwrap()
}

// --- The production configuration ----------------------------------------------------------------

/// Written as given, the device's own firmware version kept; the session then has what was written.
#[test]
fn the_production_configuration_is_written() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    let config = provisioned("123456");
    let out = s.write_production_config(&config, t);
    assert_eq!(out.writes.len(), 1);
    assert_eq!(&out.writes[0].bytes[..3], &[0x23, 56, 0]);
    assert_eq!(&out.writes[0].bytes[3..], &config[..]);
    assert_eq!(s.next_deadline(), Some(t + REQUEST_TIMEOUT_MS));
    let r = run(&mut s, &mut sensor, out, t);
    assert_eq!(
        r.result(),
        (
            Operation::WriteProductionConfig,
            true,
            "the production configuration written; the device resets when the link next closes"
        )
    );
    // The version is the device's, whatever was written.
    assert_eq!(s.firmware(), Some(CURRENT));
    let held = s.production().unwrap();
    assert_eq!(held.firmware, CURRENT);
    assert_eq!(held.verisense_id(), "E12345672F31");
    assert_eq!(
        held.advertised_name().as_deref(),
        Some("Trial-01-E12345672F31")
    );
    assert!(!held.dfu_enabled);
    assert_eq!(s.state(), State::Ready);
}

/// A configuration read back and written again would set the passkey to six zero bytes, which no
/// host can enter: it is not sent. Nor is one that is not a production configuration.
#[test]
fn a_production_configuration_that_would_break_the_device_is_not_sent() {
    let mut sensor = current();
    sensor.production = provisioned("123456");
    let read_back = sensor.production_read();
    let (mut s, t) = ready("", &mut sensor);
    let mut letters = provisioned("123456");
    letters[17..23].copy_from_slice(b"12345a");
    let mut erased = provisioned("123456");
    erased[0] = 0xFF;
    let too_long = [provisioned("123456"), vec![0]].concat();
    for (config, why) in [
        (
            &read_back[..],
            "not sent: its passkey is six zero bytes, which is how a read gives one that is set, \
             not the passkey itself; give the passkey, or none",
        ),
        (&letters[..], "not sent: its passkey is not six digits"),
        (
            &erased[..],
            "not sent: not a production configuration: byte 0 is 0xFF, not 0x5A",
        ),
        (&erased[..10], ""),
        (&too_long[..], ""),
        (&[], ""),
    ] {
        let out = s.write_production_config(config, t);
        assert!(out.writes.is_empty());
        let r = run(&mut s, &mut sensor, out, t);
        let (operation, complete, message) = r.result();
        assert_eq!(
            (operation, complete),
            (Operation::WriteProductionConfig, false)
        );
        assert!(message.starts_with("not sent: "), "{}", message);
        if !why.is_empty() {
            assert_eq!(message, why);
        }
        assert_eq!(s.state(), State::Ready);
    }
    // With none set, a configuration read is one that can be written.
    sensor.production = provisioned("");
    let config = sensor.production_read();
    let out = s.write_production_config(&config, t);
    assert!(run(&mut s, &mut sensor, out, t).result().1);
}

/// The 13 bytes the Java driver writes are taken, as the firmware takes them.
#[test]
fn a_short_production_configuration_is_written() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    let config = provisioned("")[..13].to_vec();
    let out = s.write_production_config(&config, t);
    let r = run(&mut s, &mut sensor, out, t);
    assert!(r.result().1, "{:?}", r.result());
    assert!(s.production().unwrap().dfu_enabled);
    assert!(s.production().unwrap().extension.is_none());
}

#[test]
fn a_production_configuration_not_acknowledged_or_refused_is_not_complete() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    let before = s.production().cloned();
    sensor.silent.insert(0x23);
    let out = s.write_production_config(&provisioned(""), t);
    let r = run(&mut s, &mut sensor, out, t);
    assert_eq!(
        r.result(),
        (
            Operation::WriteProductionConfig,
            false,
            "no ACK within 3000 ms; read the configuration again to see whether it was written"
        )
    );
    sensor.silent.clear();
    sensor.refused.insert(0x23);
    let out = s.write_production_config(&provisioned(""), r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert_eq!(
        r.result(),
        (
            Operation::WriteProductionConfig,
            false,
            "the device refused the production configuration"
        )
    );
    assert_eq!(s.production().cloned(), before);
}

/// Each field as a person gives it, and what does not fit its field refused.
#[test]
fn a_production_configuration_is_built_from_its_fields() {
    let build = |id: &str, passkey_id: &str, passkey: &str, prefix: &str| {
        ProductionConfig::from_fields(
            id, PULSE_PLUS, 3, CURRENT, passkey_id, passkey, prefix, true,
        )
    };
    let c = build("e12345672f31", "01", "123456", "Verisense").unwrap();
    let b = c.bytes().unwrap();
    assert_eq!(b.len(), 56);
    assert_eq!(&b[..7], &[0x5A, 0x31, 0x2F, 0x67, 0x45, 0x23, 0xE1]);
    assert_eq!(&b[7..15], &[68, 10, 2, 2, 1, 0, 3, 0]);
    assert_eq!(&b[15..23], b"01123456");
    assert_eq!(&b[23..32], b"Verisense");
    assert!(b[32..55].iter().all(|&x| x == 0xFF));
    assert_eq!(b[55], 1);
    assert_eq!(ProductionConfig::parse(&b).unwrap(), c);
    let none = build("E12345672F31", "", "", "").unwrap();
    assert!(none.bytes().unwrap()[15..55].iter().all(|&x| x == 0xFF));
    assert!(build("E12345672F31", "01", "", &"x".repeat(32)).is_ok());
    for (id, passkey_id, passkey, prefix, why) in [
        (
            "E1234567",
            "",
            "",
            "",
            "the ID \"E1234567\" is not 12 hex digits",
        ),
        ("E12345672F3G", "", "", "", "is not 12 hex digits"),
        ("", "", "", "", "is not 12 hex digits"),
        (
            "E12345672F31",
            "1",
            "",
            "",
            "the passkey ID \"1\" is not two characters",
        ),
        ("E12345672F31", "é", "", "", "is not two characters"),
        (
            "E12345672F31",
            "",
            "12345",
            "",
            "the passkey is not six digits",
        ),
        (
            "E12345672F31",
            "",
            "12345x",
            "",
            "the passkey is not six digits",
        ),
        (
            "E12345672F31",
            "",
            "",
            "Prüfung",
            "prefix is not up to 32 plain characters",
        ),
    ] {
        let refused = build(id, passkey_id, passkey, prefix).unwrap_err();
        assert!(refused.contains(why), "{}", refused);
    }
    assert!(build("E12345672F31", "", "", &"x".repeat(33)).is_err());
}

// --- The debug commands --------------------------------------------------------------------------

#[test]
fn the_erases_are_sent_and_what_is_erased_is_erased_here_too() {
    let mut sensor = current();
    let (mut s, mut t) = ready("", &mut sensor);
    assert!(s.operational().is_some());
    for (command, request, message) in [
        (
            DebugCommand::ClearPendingEvents,
            0x09,
            "the pending events cleared",
        ),
        (
            DebugCommand::EraseOperationalConfig,
            0x07,
            "the operational configuration erased",
        ),
        (
            DebugCommand::EraseProductionConfig,
            0x08,
            "the production configuration erased; the device resets when the link next closes",
        ),
    ] {
        let out = s.debug_command(command, t);
        assert_eq!(out.writes[0].bytes, [0x29, 0x01, 0x00, request]);
        assert_eq!(s.next_deadline(), Some(t + REQUEST_TIMEOUT_MS));
        let r = run(&mut s, &mut sensor, out, t);
        assert_eq!(r.result(), (Operation::Debug(command), true, message));
        t = r.end;
    }
    assert!(sensor.pending_events.is_empty());
    assert_eq!(s.operational(), None);
    assert!(s.production().is_none());
    // The firmware is the one it was: what decides by it still does.
    assert_eq!(s.firmware(), Some(CURRENT));
    let out = s.query(Query::BleLinkParameters, t);
    assert_eq!(out.writes.len(), 1);
}

/// Either configuration read again is the session's own from then on: as written, and as erased,
/// which is an answer and not a failure.
#[test]
fn the_configurations_are_read_again() {
    let mut sensor = current();
    let (mut s, mut t) = ready("", &mut sensor);
    let firmware = s.firmware();
    for (query, request) in [
        (Query::ProductionConfig, 0x13),
        (Query::OperationalConfig, 0x14),
    ] {
        let valid = match query {
            Query::ProductionConfig => sensor.production_read(),
            _ => sensor.operational.clone(),
        };
        let what = query.name().replace("_config", "");
        for (bytes, complete, message) in [
            (
                valid.clone(),
                true,
                format!("the {} configuration read", what),
            ),
            (
                vec![0xFF; valid.len()],
                true,
                format!("the device has no {} configuration: it is erased", what),
            ),
            (
                vec![0x00; valid.len()],
                false,
                "the reply could not be read: ".into(),
            ),
            (valid, true, format!("the {} configuration read", what)),
        ] {
            match query {
                Query::ProductionConfig => sensor.production.clone_from(&bytes),
                _ => sensor.operational.clone_from(&bytes),
            }
            let out = s.query(query, t);
            assert_eq!(out.writes[0].bytes, [request, 0, 0]);
            let r = run(&mut s, &mut sensor, out, t);
            let result = &r.queries[0];
            assert_eq!(result.complete, complete, "{}", result.message);
            assert!(result.message.starts_with(&message), "{}", result.message);
            assert_eq!(result.payload.as_deref(), Some(&bytes[..]));
            let held = match query {
                Query::ProductionConfig => s.production().is_some(),
                _ => s.operational() == Some(&bytes[..]),
            };
            assert_eq!(held, bytes[0] == 0x5A);
            assert_eq!(s.state(), State::Ready);
            // The device runs the firmware it ran, whatever its configuration says.
            assert_eq!(s.firmware(), firmware);
            t = r.end;
        }
    }
}

/// A block of the flash retired by a bank in it, and a bank the flash does not have refused.
#[test]
fn a_flash_block_is_retired_by_its_bank() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    let last = u16::try_from(BANKS - 1).unwrap();
    let retire = DebugCommand::RetireFlashBlock { bank_index: last };
    let out = s.debug_command(retire, t);
    let [b0, b1] = last.to_le_bytes();
    assert_eq!(out.writes[0].bytes, [0x29, 0x03, 0x00, 0x19, b0, b1]);
    let r = run(&mut s, &mut sensor, out, t);
    let done = "the flash block taken out of use, and what was logged in it erased";
    assert_eq!(r.result(), (Operation::Debug(retire), true, done));
    let beyond = DebugCommand::RetireFlashBlock {
        bank_index: last + 1,
    };
    let out = s.debug_command(beyond, r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert!(!r.result().1);
    assert!(r.result().2.contains("no such bank"), "{}", r.result().2);
}

/// The payload CRC check has the time to read a full flash back.
#[test]
fn the_payload_crc_check_is_waited_for_as_long_as_a_full_flash_takes() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    s.debug_command(DebugCommand::CheckPayloadCrcErrors, t);
    assert_eq!(s.next_deadline(), Some(t + PAYLOAD_CRC_CHECK_TIMEOUT_MS));
}

/// With the production configuration erased, a write of one that turns Bluetooth off is still
/// guarded by the firmware read before, with no second read of it: kept on for firmware that
/// cannot be reached once it is off, and written as given for the others.
#[test]
fn the_firmware_read_before_an_erase_still_guards_a_write() {
    let mut off = operational();
    off[1] &= !0x10;
    assert!(!bluetooth_enabled(&off));
    for (firmware, kept_on) in [(fw(2, 1, 1), true), (fw(2, 1, 3), false)] {
        let mut sensor = Sensor::new(PULSE_PLUS, firmware);
        let (mut s, t) = ready("", &mut sensor);
        let out = s.debug_command(DebugCommand::EraseProductionConfig, t);
        let t = run(&mut s, &mut sensor, out, t).end;
        let out = s.write_operational_config(&off, t);
        assert_eq!(out.writes.len(), 1);
        assert_eq!(out.writes[0].bytes[0], 0x24);
        assert_eq!(
            bluetooth_enabled(&out.writes[0].bytes[3..]),
            kept_on,
            "{:?}",
            firmware
        );
    }
}

/// The logged data's erase is ACKed once it is done, so it is waited for longer than a request.
#[test]
fn the_logged_data_is_erased_in_its_own_time() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    let out = s.debug_command(DebugCommand::EraseLoggedData, t);
    assert_eq!(out.writes[0].bytes, [0x29, 0x01, 0x00, 0x0A]);
    assert_eq!(s.next_deadline(), Some(t + ERASE_LOGGED_DATA_TIMEOUT_MS));
    let r = run(&mut s, &mut sensor, out, t);
    assert_eq!(
        r.result(),
        (
            Operation::Debug(DebugCommand::EraseLoggedData),
            true,
            "all the logged data erased"
        )
    );
    assert_eq!(r.end, t + sensor.erase_ms);
    sensor.silent.insert(debug_mode::ERASE_FLASH_AND_LOOKUP);
    let out = s.debug_command(DebugCommand::EraseLoggedData, r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert_eq!(r.result().2, "no ACK within 60000 ms");
}

// --- The debug reads -----------------------------------------------------------------------------

#[test]
fn the_debug_reads_are_queries() {
    let mut sensor = current();
    let (mut s, mut t) = ready("", &mut sensor);
    let mut payloads = Vec::new();
    for (query, request, timeout, message) in [
        (
            Query::PendingEvents,
            vec![0x17, 0x00, 0x00],
            REQUEST_TIMEOUT_MS,
            "pending: status, time",
        ),
        (
            Query::EventLog,
            vec![0x29, 0x01, 0x00, 0x10],
            REQUEST_TIMEOUT_MS,
            "the event log read, and emptied on the device: 2 entries",
        ),
        (
            Query::RecordBufferDetails,
            vec![0x29, 0x01, 0x00, 0x12],
            REQUEST_TIMEOUT_MS,
            "the record buffers read: 2",
        ),
        (
            Query::RwcSchedule,
            vec![0x29, 0x01, 0x00, 0x03],
            REQUEST_TIMEOUT_MS,
            "the wake-up schedule read",
        ),
        (
            Query::FlashLookupTable,
            vec![0x29, 0x01, 0x00, 0x01],
            LOOKUP_TABLE_TIMEOUT_MS,
            "the lookup table read: 2 banks",
        ),
    ] {
        let out = s.query(query, t);
        assert_eq!(out.writes.len(), 1);
        assert_eq!(out.writes[0].bytes, request, "{:?}", query);
        assert_eq!(s.next_deadline(), Some(t + timeout));
        let r = run(&mut s, &mut sensor, out, t);
        assert_eq!(r.queries.len(), 1);
        let q = r.queries[0].clone();
        assert_eq!(
            (q.query, q.complete, q.message.as_str()),
            (query, true, message)
        );
        payloads.push(q.payload.unwrap());
        t = r.end;
    }
    assert!(PendingEvents::parse(&payloads[0]).time_sync);
    assert_eq!(parse_event_log(&payloads[1]).unwrap().len(), 2);
    assert_eq!(RecordBufferDetails::parse(&payloads[2]).unwrap().len(), 2);
    assert!(RwcSchedule::parse(&payloads[3]).is_ok());
    assert_eq!(
        MemoryLookupTable::parse(&payloads[4]).unwrap().banks.len(),
        2
    );
    // Nothing pending is an empty reply, and a complete one.
    sensor.pending_events.clear();
    let out = s.query(Query::PendingEvents, t);
    let r = run(&mut s, &mut sensor, out, t);
    assert_eq!(
        (r.queries[0].complete, r.queries[0].message.as_str()),
        (true, "nothing is pending")
    );
    sensor.silent.insert(debug_mode::FLASH_LOOKUP_TABLE_READ);
    let out = s.query(Query::FlashLookupTable, r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert_eq!(
        (r.queries[0].complete, r.queries[0].message.as_str()),
        (false, "no reply within 30000 ms")
    );
}

// --- The hardware tests --------------------------------------------------------------------------

/// Each test by the firmware's number, with the board's version: complete if it passed.
#[test]
fn a_hardware_test_passes_or_fails() {
    let mut sensor = current();
    sensor.failing.insert(HardwareTest::UsbPower.id());
    let (mut s, mut t) = ready("", &mut sensor);
    for test in HardwareTest::EVERY {
        let out = s.run_hardware_test(test, PULSE_PLUS, 0x0102, t);
        assert_eq!(
            out.writes[0].bytes,
            [0x28, 0x05, 0x00, test.id(), 68, 10, 0x02, 0x01]
        );
        assert_eq!(s.next_deadline(), Some(t + HARDWARE_TEST_TIMEOUT_MS));
        let r = run(&mut s, &mut sensor, out, t);
        let (operation, complete, message) = r.result();
        assert_eq!(operation, Operation::HardwareTest(test));
        assert_eq!(complete, test != HardwareTest::UsbPower);
        if test == HardwareTest::UsbPower {
            assert_eq!(
                message,
                "the hardware test usb_power failed, or was refused: the firmware answers alike \
                 while a sensor is recording or streaming"
            );
        }
        t = r.end;
    }
    sensor.silent.insert(0x28);
    let out = s.run_hardware_test(HardwareTest::Ppg, PULSE_PLUS, 0, t);
    let r = run(&mut s, &mut sensor, out, t);
    assert_eq!(r.result().2, "no answer within 30000 ms");
    // The firmware answers these as passed, having tested nothing.
    for id in [0x00, 0x0A, 0x0C, 0x0D, 0xFE] {
        assert_eq!(HardwareTest::of_id(id), None);
    }
}

// --- DFU mode ------------------------------------------------------------------------------------

/// What an ACK means is the link's, and so is what a NACK does.
#[test]
fn dfu_mode_is_asked_for_over_each_link() {
    for (link, usb_dfu, refused, complete, message) in [
        (
            Link::Ble,
            false,
            false,
            true,
            "the device takes a firmware update from the next connection: its DFU service is on",
        ),
        (
            Link::Ble,
            true,
            true,
            false,
            "the device refused it: its bonds are to be deleted once this link closes",
        ),
        (
            Link::Usb,
            true,
            false,
            true,
            "the device restarts in its bootloader, as another USB device, to take a firmware \
             update",
        ),
        (
            Link::Usb,
            false,
            false,
            false,
            "the device refused it: its bootloader takes no update over USB; send it over \
             Bluetooth",
        ),
    ] {
        let mut sensor = current();
        sensor.link = link;
        sensor.usb_dfu = usb_dfu;
        if refused {
            sensor.refused.insert(0x26);
        }
        let (mut s, t) = ready("", &mut sensor);
        let out = s.enter_dfu_mode(link, t);
        assert_eq!(out.writes[0].bytes, [0x26, 0x00, 0x00]);
        let r = run(&mut s, &mut sensor, out, t);
        assert_eq!(r.result(), (Operation::EnterDfuMode, complete, message));
    }
}

// --- The throughput test -------------------------------------------------------------------------

/// Every byte after the ACK is counted, those that came with it too; the test ends once the link
/// is quiet, and the session takes requests again.
#[test]
fn the_throughput_is_what_arrives_after_the_ack() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    let out = s.run_throughput_test(2000, t);
    assert_eq!(out.writes[0].bytes, [0x29, 0x03, 0x00, 0x0B, 0xD0, 0x07]);
    let r = run(&mut s, &mut sensor, out, t);
    let counted = Throughput {
        bytes: 40 * 244,
        chunks: 40,
        elapsed_ms: 39 * 50,
    };
    assert_eq!(r.operations[0], OperationEvent::Throughput(counted));
    assert_eq!(
        r.result(),
        (
            Operation::ThroughputTest,
            true,
            "9760 bytes in 1950 ms: 5.0 KB/s"
        )
    );
    assert!((counted.bytes_per_second() - 5005.128).abs() < 0.001);
    // Quiet for a second after the 2000 ms asked for, which is later than the last packet.
    assert_eq!(r.end, t + 20 + 2000 + throughput_test::QUIET_MS);
    assert!(r.events.is_empty(), "{:?}", r.events);
    let out = s.query(Query::PendingEvents, r.end);
    assert!(run(&mut s, &mut sensor, out, r.end).queries[0].complete);
}

#[test]
fn a_throughput_test_ends_when_the_link_is_late_or_silent() {
    // What is still on its way when the time is over is counted too, up to a limit.
    let mut sensor = current();
    sensor.packets = 100;
    let (mut s, t) = ready("", &mut sensor);
    let out = s.run_throughput_test(2000, t);
    let r = run(&mut s, &mut sensor, out, t);
    assert!(matches!(
        r.operations[0],
        OperationEvent::Throughput(Throughput {
            chunks: 100,
            elapsed_ms: 4950,
            ..
        })
    ));
    assert_eq!(r.end, t + 20 + 4950 + throughput_test::QUIET_MS);
    sensor.packets = 1;
    let out = s.run_throughput_test(500, r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert_eq!(r.result().2, "244 bytes in 500 ms: 0.5 KB/s");
    sensor.packets = 0;
    let out = s.run_throughput_test(500, r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert_eq!(
        (r.operations.len(), r.result().1, r.result().2),
        (
            1,
            false,
            "the device took the test's start but sent nothing"
        )
    );
    sensor.silent.insert(debug_mode::TRANSFER_LOOP);
    let out = s.run_throughput_test(500, r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert_eq!(r.result().2, "no ACK within 3000 ms");
    sensor.silent.clear();
    sensor.refused.insert(debug_mode::TRANSFER_LOOP);
    let out = s.run_throughput_test(500, r.end);
    let r = run(&mut s, &mut sensor, out, r.end);
    assert_eq!(r.result().2, "the device refused it (firmware without it)");
    for duration in [0, 60_001] {
        let out = s.run_throughput_test(duration, r.end);
        assert!(out.writes.is_empty());
        let r = run(&mut s, &mut sensor, out, r.end);
        assert_eq!(
            r.result().2,
            format!(
                "not sent: a test runs for 1 to 60000 ms; this is {}",
                duration
            )
        );
    }
}

// --- The algorithm hub's firmware ----------------------------------------------------------------

/// The whole image, over either link: each page once, the version, and the hub holding what the
/// file did.
#[test]
fn the_hubs_firmware_is_sent() {
    for link in [Link::Ble, Link::Usb] {
        let mut sensor = current();
        let (mut s, t) = ready("", &mut sensor);
        let image = hub_image(3);
        let out = s.upload_hub_firmware(&image, link, t);
        assert_eq!(out.writes.len(), 1);
        assert_eq!(out.writes[0].bytes[..5], [0x29, 0x4E, 0x00, 0x18, 0x00]);
        assert_eq!(s.next_deadline(), Some(t + hub_firmware::BEGIN_TIMEOUT_MS));
        let r = run(&mut s, &mut sensor, out, t);
        assert_eq!(
            r.result(),
            (
                Operation::UploadHubFirmware,
                true,
                "the algorithm hub runs its new firmware, 50.4.4"
            )
        );
        assert_eq!(r.progress(), [(1, 3), (2, 3), (3, 3)]);
        assert!(r
            .operations
            .contains(&OperationEvent::HubFirmwareVersion("50.4.4".to_string())));
        assert_eq!(sensor.hub.flashed, image[hub_firmware::HEADER_BYTES..]);
        // A header, 129 chunks a page, and the end.
        assert_eq!(r.writes.len(), 1 + 3 * 129 + 1);
        assert!(r.writes.iter().all(|w| w.with_response));
        assert!(r.events.is_empty(), "{:?}", r.events);
        assert_eq!(s.state(), State::Ready);
    }
}

/// A page the hub refuses is sent again from its start once the device is quiet, and one whose
/// answer never comes is sent again after its wait.
#[test]
fn a_page_refused_or_not_answered_is_sent_again() {
    let mut sensor = current();
    sensor.hub.fail_page = Some((1, 2));
    let (mut s, t) = ready("", &mut sensor);
    let image = hub_image(3);
    let out = s.upload_hub_firmware(&image, Link::Ble, t);
    let r = run(&mut s, &mut sensor, out, t);
    assert!(r.result().1, "{:?}", r.result());
    assert_eq!(sensor.hub.flashed, image[hub_firmware::HEADER_BYTES..]);
    assert_eq!(r.writes.len(), 1 + 5 * 129 + 1);
    assert_eq!(r.progress(), [(1, 3), (2, 3), (3, 3)]);

    sensor.hub.lose_answer = Some((2, 1));
    let out = s.upload_hub_firmware(&image, Link::Ble, r.end);
    let started = r.end;
    let r = run(&mut s, &mut sensor, out, r.end);
    assert!(r.result().1, "{:?}", r.result());
    assert!(r.end > started + hub_firmware::PAGE_TIMEOUT_MS);
    assert_eq!(sensor.hub.flashed, image[hub_firmware::HEADER_BYTES..]);
}

/// A chunk lost on the way: every chunk after it is refused, and the page is sent again once.
#[test]
fn a_chunk_lost_on_the_way_costs_one_more_page() {
    let mut sensor = current();
    let (mut s, t) = ready("", &mut sensor);
    let image = hub_image(1);
    let out = s.upload_hub_firmware(&image, Link::Usb, t);
    assert_eq!(sensor.answer(&out.writes[0]).len(), 1);
    let mut out = s.receive(&encode(0x49, &[]), t + 2400);
    assert_eq!(out.writes.len(), 129);
    out.writes.remove(60);
    // 68 chunks refused, 20 ms after the page went: one more sending of it, not 68.
    let r = run(&mut s, &mut sensor, out, t + 2400);
    assert!(r.result().1, "{:?}", r.result());
    assert_eq!(r.writes.len(), 128 + 129 + 1);
    assert_eq!(sensor.hub.flashed, image[hub_firmware::HEADER_BYTES..]);
}

/// Given up after five sendings of one page: the device is told, and the result says how the hub
/// is left.
#[test]
fn an_upload_is_given_up_after_five_sendings_of_a_page() {
    let mut sensor = current();
    sensor.hub.fail_page = Some((1, 100));
    let (mut s, t) = ready("", &mut sensor);
    let out = s.upload_hub_firmware(&hub_image(2), Link::Ble, t);
    let r = run(&mut s, &mut sensor, out, t);
    assert_eq!(
        r.result(),
        (
            Operation::UploadHubFirmware,
            false,
            "not finished: page 2 of 2 was not taken in 5 attempts; the hub has no application, \
             so no PPG or heart rate, until an upload finishes"
        )
    );
    assert!(sensor.hub.aborted);
    assert_eq!(r.writes.len(), 1 + 129 + 5 * 129 + 1);
    assert_eq!(s.state(), State::Ready);
    assert_eq!(s.next_deadline(), None);
}

#[test]
fn an_upload_that_does_not_start_or_end_says_how_the_hub_is_left() {
    let image = hub_image(1);
    let upload = |sensor: &mut Sensor| {
        let (mut s, t) = ready("", sensor);
        let out = s.upload_hub_firmware(&image, Link::Ble, t);
        let r = run(&mut s, sensor, out, t);
        assert_eq!(s.state(), State::Ready);
        (r.result().1, r.result().2.to_string())
    };
    let mut sensor = current();
    sensor.hub.begin_refused = true;
    let (complete, why) = upload(&mut sensor);
    assert!(!complete);
    assert!(
        why.starts_with("the device refused the upload's start"),
        "{}",
        why
    );
    assert!(!sensor.hub.aborted);

    let mut sensor = current();
    sensor.hub.silent_stages.insert(0);
    let (_, why) = upload(&mut sensor);
    assert_eq!(
        why,
        "no ACK to the upload's start within 15000 ms; the hub has no application, so no PPG or \
         heart rate, until an upload finishes"
    );
    assert!(sensor.hub.aborted);

    let mut sensor = current();
    sensor.hub.end_refused = true;
    let (_, why) = upload(&mut sensor);
    assert_eq!(
        why,
        "every page was taken, but the hub did not start its new application; send it again"
    );

    let mut sensor = current();
    sensor.hub.silent_stages.insert(2);
    let (_, why) = upload(&mut sensor);
    assert_eq!(
        why,
        "every page was taken, but the device did not say within 8000 ms that the hub runs; send \
         it again if its PPG does not"
    );
}

/// The hub is erased before a page could show that the image is not its own, so nothing is sent
/// for one that is not, for a board without the hub, or over USB to firmware that loses it.
#[test]
fn an_upload_that_would_leave_the_hub_empty_is_not_sent() {
    let refused = |hardware, firmware, image: &[u8], link| {
        let mut sensor = Sensor::new(hardware, firmware);
        let (mut s, t) = ready("", &mut sensor);
        let out = s.upload_hub_firmware(image, link, t);
        assert!(out.writes.is_empty());
        let r = run(&mut s, &mut sensor, out, t);
        assert!(!r.result().1);
        let why = r.result().2;
        why.strip_prefix("not sent, the hub as it was: ")
            .unwrap_or_else(|| panic!("{}", why))
            .to_string()
    };
    let image = hub_image(2);
    assert_eq!(
        refused(hw(68, 8), CURRENT, &image, Link::Ble),
        "the board, SR68-8, has no algorithm hub"
    );
    assert_eq!(
        refused(hw(61, 5), CURRENT, &image, Link::Ble),
        "the board, SR61-5, has no algorithm hub"
    );
    assert_eq!(
        refused(PULSE_PLUS, fw(2, 2, 0), &image, Link::Usb),
        "the device reports v2.02.000; over USB the upload needs v2.02.001, as earlier firmware \
         loses part of it; send it over Bluetooth"
    );
    let mut other = image.clone();
    other[8..16].copy_from_slice(b"MAX32660");
    assert_eq!(
        refused(PULSE_PLUS, CURRENT, &other, Link::Ble),
        "the image is built for \"MAX32660\", not the algorithm hub's \"MAX32670\""
    );
    assert_eq!(
        refused(PULSE_PLUS, CURRENT, &image[..image.len() - 1], Link::Ble),
        "the image is cut short: its header counts 2 pages, 16492 bytes in all, and it holds 16491"
    );
    assert_eq!(
        refused(PULSE_PLUS, CURRENT, b"PK", Link::Ble),
        "not a .msbl image: 2 bytes, less than its 76-byte header"
    );
    let mut zip = image.clone();
    zip[..4].copy_from_slice(b"PK..");
    assert_eq!(
        refused(PULSE_PLUS, CURRENT, &zip, Link::Ble),
        "not a .msbl image: it starts \"PK..\", not \"msbl\""
    );
    assert!(HubImage::parse(&hub_image(0)).is_err());
    // Bytes after the pages the header counts are not the hub's.
    let longer = [image.clone(), vec![0; 9]].concat();
    assert_eq!(HubImage::parse(&longer), HubImage::parse(&image));

    // A device never provisioned has no board to go by: the device refuses it if it must.
    let mut sensor = Sensor::new(PULSE_PLUS, CURRENT);
    sensor.production = vec![0xFF; 56];
    let (mut s, t) = ready("", &mut sensor);
    let out = s.upload_hub_firmware(&image, Link::Usb, t);
    assert_eq!(
        run(&mut s, &mut sensor, out, t).result().2,
        "not sent, the hub as it was: the device's firmware version is not known; over USB the \
         upload needs v2.02.001, as earlier firmware loses part of it; send it over Bluetooth"
    );
    let out = s.upload_hub_firmware(&image, Link::Ble, t);
    assert!(run(&mut s, &mut sensor, out, t).result().1);
}

// --- The link lost, and what may not run together ------------------------------------------------

#[test]
fn the_link_lost_ends_each_with_its_result() {
    type Call = fn(&mut TracedVerisenseSession, u64) -> Output;
    let cases: [(Call, u64, &str); 7] = [
        (
            |s, t| s.write_production_config(&provisioned(""), t),
            10,
            "the link was lost; read the configuration again to see whether it was written",
        ),
        (
            |s, t| s.run_hardware_test(HardwareTest::Ppg, PULSE_PLUS, 0, t),
            10,
            "the link was lost",
        ),
        (
            |s, t| s.enter_dfu_mode(Link::Ble, t),
            10,
            "the link was lost",
        ),
        (
            |s, t| s.run_throughput_test(2000, t),
            1000,
            "not finished: the link was lost",
        ),
        (
            |s, t| s.debug_command(DebugCommand::EraseLoggedData, t),
            1000,
            "the link was lost",
        ),
        (
            |s, t| s.upload_hub_firmware(&hub_image(4), Link::Ble, t),
            3500,
            "not finished: the link was lost; the hub has no application, so no PPG or heart \
             rate, until an upload finishes",
        ),
        (
            |s, t| s.upload_hub_firmware(&hub_image(1), Link::Ble, t),
            2400 + 700 + 10,
            "the link was lost once every page was taken; read the hub's PPG to see whether it \
             runs",
        ),
    ];
    for (call, after, message) in cases {
        let mut sensor = current();
        let (mut s, t) = ready("", &mut sensor);
        let out = call(&mut s, t);
        let r = run_until(&mut s, &mut sensor, out, t, Some(t + after));
        assert_eq!((r.result().1, r.result().2), (false, message));
        assert_eq!(s.state(), State::Disconnected);
        assert_eq!(s.next_deadline(), None);
    }
}

/// One request at a time, from READY, as every other call.
#[test]
fn each_is_refused_while_another_request_is_under_way() {
    type Call = fn(&mut TracedVerisenseSession, u64) -> Output;
    let calls: [(Call, &str); 5] = [
        (
            |s, t| s.write_production_config(&provisioned(""), t),
            "write_production_config",
        ),
        (
            |s, t| s.run_hardware_test(HardwareTest::Ppg, PULSE_PLUS, 0, t),
            "run_hardware_test",
        ),
        (|s, t| s.enter_dfu_mode(Link::Ble, t), "enter_dfu_mode"),
        (|s, t| s.run_throughput_test(500, t), "run_throughput_test"),
        (
            |s, t| s.upload_hub_firmware(&hub_image(1), Link::Ble, t),
            "upload_hub_firmware",
        ),
    ];
    for (call, name) in calls {
        let mut sensor = current();
        let (mut s, t) = ready("", &mut sensor);
        let _ = s.query(Query::PendingEvents, t);
        let out = call(&mut s, t);
        assert!(out.writes.is_empty());
        assert!(
            out.events
                .iter()
                .any(|e| matches!(e, Event::Error { message, .. } if message.contains(name))),
            "{:?}",
            out.events
        );
        assert_eq!(s.state(), State::Failed);
    }
}

// --- The factory test report stopped -------------------------------------------------------------

/// The report as far as it came, the device told to stop, and the session READY again; a stop with
/// none under way does nothing.
#[test]
fn a_factory_test_report_is_stopped() {
    let (mut s, t) = ready("", &mut current());
    let nothing = s.stop_factory_test_report(t);
    assert_eq!(nothing, Output::default());
    assert_eq!(s.state(), State::Ready);
    let r = report_stopped(&mut s, t);
    assert_eq!(
        r.result(),
        (
            Operation::FactoryTestReport,
            false,
            "not finished: stopped by the host"
        )
    );
    assert!(r.operations.iter().any(|e| matches!(
        e,
        OperationEvent::FactoryTestReport {
            outcome: FactoryTestOutcome::Incomplete,
            text
        } if text.contains("EEPROM")
    )));
    assert_eq!(s.state(), State::Ready);
    assert_eq!(s.next_deadline(), None);
}

/// A report started, two lines of it given, and stopped, then stopped again while the device is
/// still being told.
fn report_stopped(s: &mut TracedVerisenseSession, t: u64) -> Run {
    let mut r = Run::default();
    r.add(s.run_factory_test_report(PULSE_PLUS, 0, 0, 10_000, t));
    r.add(s.receive(&encode(0x48, &[]), t + 20));
    r.add(s.receive(b"\r\n//**** TEST START ****//\r\n", t + 40));
    r.add(s.receive(b"\r\nEEPROM\t- PASS\r\n", t + 300));
    let stopped = s.stop_factory_test_report(t + 400);
    // Told to stop, and asked for its clock, which it answers once it is free.
    assert_eq!(stopped.writes.len(), 2);
    r.add(stopped);
    let again = s.stop_factory_test_report(t + 410);
    assert_eq!(again, Output::default());
    r.add(again);
    r.add(s.receive(b"NAND\t- PASS\r\n", t + 420));
    r.add(s.receive(&encode(0x48, &[]), t + 440));
    r.add(s.receive(&encode(0x35, &[2, 0, 0, 0, 0, 0x46, 0x0F]), t + 30_000));
    while let Some(d) = s.next_deadline() {
        r.add(s.tick(d));
        r.end = d;
    }
    r
}

// --- The traces ----------------------------------------------------------------------------------

/// A production line's connection: a hardware test passed and one failed, the pending events and
/// logged data cleared, the configurations erased, and the production one written.
#[test]
fn provisioning_trace() {
    let mut sensor = current();
    sensor.failing.insert(HardwareTest::UsbPower.id());
    let (mut s, mut t) = ready("verisense_session_provisioning", &mut sensor);
    for test in [HardwareTest::Eeprom, HardwareTest::UsbPower] {
        let out = s.run_hardware_test(test, PULSE_PLUS, 1, t);
        t = run(&mut s, &mut sensor, out, t).end;
    }
    for command in [
        DebugCommand::ClearPendingEvents,
        DebugCommand::EraseLoggedData,
        DebugCommand::RetireFlashBlock { bank_index: 1 },
        DebugCommand::EraseOperationalConfig,
        DebugCommand::EraseProductionConfig,
    ] {
        let out = s.debug_command(command, t);
        t = run(&mut s, &mut sensor, out, t).end;
    }
    let both = [Query::ProductionConfig, Query::OperationalConfig];
    for query in both {
        let out = s.query(query, t);
        t = run(&mut s, &mut sensor, out, t).end;
    }
    let out = s.write_production_config(&provisioned("123456"), t);
    let mut r = run(&mut s, &mut sensor, out, t);
    assert!(r.result().1);
    for query in both {
        let out = s.query(query, r.end);
        let end = r.end;
        r = run(&mut s, &mut sensor, out, end);
    }
    // As it reads back, its passkey masked: not one to write.
    let read_back = sensor.production_read();
    let out = s.write_production_config(&read_back, r.end);
    assert!(!run(&mut s, &mut sensor, out, r.end).result().1);
}

#[test]
fn debug_reads_trace() {
    let mut sensor = current();
    let (mut s, mut t) = ready("verisense_session_debug_reads", &mut sensor);
    for query in [
        Query::PendingEvents,
        Query::EventLog,
        Query::RecordBufferDetails,
        Query::RwcSchedule,
        Query::FlashLookupTable,
    ] {
        let out = s.query(query, t);
        let r = run(&mut s, &mut sensor, out, t);
        assert!(r.queries[0].complete);
        t = r.end;
    }
    sensor.refused.insert(debug_mode::EVENT_LOG);
    let out = s.query(Query::EventLog, t);
    run(&mut s, &mut sensor, out, t);
}

#[test]
fn dfu_mode_trace() {
    let mut sensor = current();
    let (mut s, t) = ready("verisense_session_dfu_mode", &mut sensor);
    sensor.link = Link::Usb;
    sensor.usb_dfu = false;
    let out = s.enter_dfu_mode(Link::Usb, t);
    let t = run(&mut s, &mut sensor, out, t).end;
    sensor.link = Link::Ble;
    let out = s.enter_dfu_mode(Link::Ble, t);
    let t = run(&mut s, &mut sensor, out, t).end;
    s.link_lost(t + 100);
}

#[test]
fn throughput_test_trace() {
    let mut sensor = current();
    sensor.packets = 6;
    let (mut s, t) = ready("verisense_session_throughput_test", &mut sensor);
    let out = s.run_throughput_test(300, t);
    let t = run(&mut s, &mut sensor, out, t).end;
    let out = s.run_throughput_test(0, t);
    let t = run(&mut s, &mut sensor, out, t).end;
    sensor.packets = 0;
    let out = s.run_throughput_test(300, t);
    run(&mut s, &mut sensor, out, t);
}

#[test]
fn hub_firmware_trace() {
    let mut sensor = current();
    sensor.hub.fail_page = Some((1, 1));
    let (mut s, t) = ready("verisense_session_hub_firmware", &mut sensor);
    let out = s.upload_hub_firmware(&hub_image(2), Link::Usb, t);
    let r = run(&mut s, &mut sensor, out, t);
    assert!(r.result().1);
    let out = s.upload_hub_firmware(b"not an image", Link::Usb, r.end);
    run(&mut s, &mut sensor, out, r.end);
}

#[test]
fn factory_test_report_stopped_trace() {
    let mut sensor = current();
    let (mut s, t) = ready("verisense_session_factory_test_report_stopped", &mut sensor);
    let _ = s.stop_factory_test_report(t);
    report_stopped(&mut s, t);
}
