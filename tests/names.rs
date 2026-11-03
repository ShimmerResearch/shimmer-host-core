//! The device's names (C ABI 15): the brand record read and written over Bluetooth, the stock
//! names restored, the reboot on disconnect armed, and what the library says of a name, as
//! log-and-stream-common's `docs/SHIMMER3_EEPROM_MEMORY_MAP.md` §5 and
//! `docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md` §7.10 and §7.12 specify them. The Java driver has
//! none of it; shimmer-web-sdk's `brandRecord.ts` is the other reference, and its fixtures are here.
//!
//! The device is a recorded unit after its handshake, checksums on (one byte), with an EEPROM
//! scripted after the firmware's handlers: GET_DAUGHTER_CARD_MEM answered from host offset + 16,
//! SET_DAUGHTER_CARD_MEM written and acknowledged (refused while it logs, and when out of range or
//! empty), SET_FEATURE's reboot on disconnect acknowledged, any other feature refused. Its EEPROM
//! holds the record its firmware seeds at boot.

mod common;

use std::collections::HashSet;

use common::*;
use shimmer_logandstream::crc::crc;
use shimmer_logandstream::model::{SHIMMER_3, SHIMMER_3R};
use shimmer_logandstream::names::{
    self, build_record, parse_record, stock_names, NameField, Names, GET_DAUGHTER_CARD_MEM_COMMAND,
    PLATFORM_SHIMMER3, PLATFORM_SHIMMER3R, PLATFORM_UNKNOWN, RECORD_HOST_OFFSET, RECORD_SIZE,
    SET_DAUGHTER_CARD_MEM_COMMAND, SET_FEATURE_COMMAND,
};
use shimmer_logandstream::protocol::{
    Event, Output, State, DEFAULT_TIMEOUT_MS, GET_STATUS_COMMAND, SET_RWC_COMMAND,
    START_LOGGING_ONLY_COMMAND,
};

const START_MS: u64 = 1790960000000;
const IDLE: u8 = 0x24;
const LOGGING: u8 = 0x0A;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

fn ack() -> Vec<u8> {
    framed(vec![0xFF])
}

fn nack() -> Vec<u8> {
    framed(vec![0xFE])
}

fn acme() -> Names {
    Names {
        bt_classic: "Acme".into(),
        ble: "AcmeBLE".into(),
        usb_product: "Acme".into(),
        usb_manufacturer: "Acme Health Ltd.".into(),
    }
}

/// A recorded unit after its handshake, with its EEPROM.
struct Device {
    hardware: u8,
    recorded: SessionResponder,
    eeprom: Vec<u8>,
    logging: bool,
    /// Writes acknowledged but not made.
    loses_writes: bool,
    /// The reboot on disconnect, as last set.
    reboot_armed: Option<bool>,
    /// SET_FEATURE refused, as by firmware without the feature.
    refuses_feature: bool,
    silent: HashSet<u8>,
}

impl Device {
    fn after(p: &Traced, session: &str) -> Self {
        let hardware = p.model().hardware_version;
        let mut eeprom = vec![0xFF; 2048];
        let seeded = build_record(&stock_names(hardware), names::platform_of(hardware)).unwrap();
        eeprom[1952..2032].copy_from_slice(&seeded);
        Device {
            hardware,
            recorded: SessionResponder::new(load_session(session)),
            eeprom,
            logging: false,
            loses_writes: false,
            reboot_armed: None,
            refuses_feature: false,
            silent: HashSet::new(),
        }
    }

    fn record(&self) -> &[u8] {
        &self.eeprom[1952..2032]
    }

    fn set_record(&mut self, bytes: &[u8]) {
        self.eeprom[1952..2032].copy_from_slice(bytes);
    }

    fn answer(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        if self.silent.contains(&w[0]) {
            return Vec::new();
        }
        match w[0] {
            GET_DAUGHTER_CARD_MEM_COMMAND => {
                let (len, offset) = (usize::from(w[1]), usize::from(u16::from_le_bytes([w[2], w[3]])));
                if len > 128 || offset > 2031 || len + offset > 2032 {
                    return vec![ack()];
                }
                let mut f = vec![0xFF, 0x68, len as u8];
                f.extend(&self.eeprom[offset + 16..offset + 16 + len]);
                vec![framed(f)]
            }
            SET_DAUGHTER_CARD_MEM_COMMAND => {
                let (len, offset) = (usize::from(w[1]), usize::from(u16::from_le_bytes([w[2], w[3]])));
                // Blocked while sensing (ShimBt_isCmdBlockedWhileSensing); out of range or empty,
                // NACKed by ShimEeprom_writeDaughterCardMem.
                if self.logging || len == 0 || len + offset >= 2032 {
                    return vec![nack()];
                }
                if !self.loses_writes {
                    self.eeprom[offset + 16..offset + 16 + len].copy_from_slice(&w[4..4 + len]);
                }
                vec![ack()]
            }
            SET_FEATURE_COMMAND if self.refuses_feature => vec![nack()],
            SET_FEATURE_COMMAND => match w[1] {
                0 => {
                    self.reboot_armed = Some(false);
                    vec![ack()]
                }
                names::FEATURE_REBOOT_ON_DISCONNECT => {
                    self.reboot_armed = Some(w[2] != 0);
                    vec![ack()]
                }
                _ => vec![nack()],
            },
            START_LOGGING_ONLY_COMMAND => {
                self.logging = true;
                vec![ack()]
            }
            SET_RWC_COMMAND => vec![ack()],
            GET_STATUS_COMMAND => {
                let mut f = vec![0xFF, 0x8A, 0x71, IDLE | if self.logging { LOGGING } else { 0 }];
                if self.hardware == SHIMMER_3R {
                    f.push(0x00);
                }
                vec![framed(f)]
            }
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }
}

/// Every write and event of a call, and when it ended.
struct Run {
    writes: Vec<Vec<u8>>,
    events: Vec<Event>,
    end: u64,
}

/// Runs the protocol against the device from `out` until `done` holds for an event and nothing is
/// left to answer: each write answered 20 ms after it, each deadline ticked.
fn run(p: &mut Traced, device: &mut Device, out: Output, start: u64, done: impl Fn(&Event) -> bool) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
        end: start,
    };
    let mut pending: Vec<(u64, Vec<u8>)> = out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !all.events.iter().any(&done) {
        assert!(t < start + 30_000, "the call did not finish: {:?}", all.events);
        let deadline = p.next_deadline();
        let o = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = t.max(when);
                let mut o = Output::default();
                for (i, chunk) in device.answer(&w).into_iter().enumerate() {
                    let r = p.receive(&chunk, t + i as u64);
                    o.writes.extend(r.writes);
                    o.events.extend(r.events);
                }
                o
            }
            _ => {
                t = t.max(deadline.expect("a deadline while the call is unfinished"));
                p.tick(t)
            }
        };
        pending.extend(o.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(o.writes);
        all.events.extend(o.events);
    }
    all.end = t;
    all
}

fn is_names_result(e: &Event) -> bool {
    matches!(e, Event::NamesResult { .. })
}

fn is_command_result(e: &Event) -> bool {
    matches!(e, Event::CommandResult { .. })
}

/// The one names result: its command, complete, valid and message.
fn names_result(events: &[Event]) -> (u8, bool, Option<bool>, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::NamesResult {
                command,
                complete,
                valid,
                message,
            } => Some((*command, *complete, *valid, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

fn command_result(events: &[Event]) -> (u8, bool, String) {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::CommandResult {
                command,
                complete,
                text,
            } => Some((*command, *complete, text.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

/// A recorded session's handshake, its firmware version replaced.
fn session_on(session: &str, version: (u8, u8, u8)) -> Vec<Entry> {
    let mut entries = load_session(session);
    let reply = entries
        .iter_mut()
        .find(|e| !e.tx && e.data.starts_with(&[0xFF, 0x2F]))
        .expect("the FW_VERSION reply");
    let (major, minor, internal) = version;
    reply.data = vec![0xFF, 0x2F, 0x03, 0x00, major, 0x00, minor, internal];
    entries
}

/// The recorded unit, READY: the protocol (traced as `name`, or not if empty), the time and the
/// device.
fn ready(name: &str, session: &str, version: Option<(u8, u8, u8)>) -> (Traced, u64, Device) {
    let mut p = if name.is_empty() {
        Traced::untraced()
    } else {
        Traced::new(name)
    };
    let t = match version {
        Some(v) => handshake_with(&mut p, session_on(session, v), START_MS),
        None => handshake(&mut p, session, START_MS),
    };
    let device = Device::after(&p, session);
    (p, t, device)
}

fn shimmer3r(name: &str) -> (Traced, u64, Device) {
    ready(name, SHIMMER3R_SESSION, None)
}

// --- Reading -------------------------------------------------------------------------------------

/// GET_DAUGHTER_CARD_MEM of the record's 80 bytes at host offset 1936: the stock record the
/// firmware seeds, read as the firmware reads it.
#[test]
fn the_names_are_read_from_the_record() {
    let (mut p, t, mut device) = shimmer3r("names_read");
    assert!(p.names(t + 5).is_none(), "none before a read");
    let out = p.read_names(t + 10);
    assert_eq!(out.writes, [vec![0x69, 80, 0x90, 0x07]]);
    let r = run(&mut p, &mut device, out, t + 10, is_names_result);
    let (command, complete, valid, message) = names_result(&r.events);
    assert_eq!((command, complete, valid), (GET_DAUGHTER_CARD_MEM_COMMAND, true, Some(true)));
    assert_eq!(
        message,
        "names read: Bluetooth Classic \"Shimmer3R\", BLE \"Shimmer3R\", USB product \"Shimmer\", USB \
         manufacturer \"Shimmer Research Ltd.\""
    );
    let record = p.names(r.end + 5).expect("the record read");
    assert_eq!(record.names, stock_names(SHIMMER_3R));
    assert_eq!(record.platform, PLATFORM_SHIMMER3R);
    assert_eq!(p.state(), State::Ready);
}

/// A record the firmware does not take: it uses its stock names, and the result says why.
#[test]
fn a_record_not_valid_is_read_and_says_why() {
    let (mut p, t, mut device) = shimmer3r("names_read_not_valid");
    device.set_record(&[0xFF; 80]);
    let out = p.read_names(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_names_result);
    let (_, complete, valid, message) = names_result(&r.events);
    assert!(complete);
    assert_eq!(valid, Some(false));
    assert_eq!(message, "names read: the record is blank (erased), so the device uses its stock names");

    let mut corrupt = build_record(&acme(), PLATFORM_SHIMMER3R).unwrap();
    corrupt[79] ^= 0xFF;
    device.set_record(&corrupt);
    let out = p.read_names(r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_names_result);
    let (_, _, valid, message) = names_result(&r.events);
    assert_eq!(valid, Some(false));
    assert_eq!(message, "names read: the record's CRC does not match, so the device uses its stock names");
    let record = p.names(r.end + 5).unwrap();
    assert_eq!(record.names, acme(), "its names read as far as they go");
    assert!(!record.valid);
}

/// Unanswered, a read fails the protocol, its result first.
#[test]
fn a_read_unanswered_fails_the_protocol() {
    let (mut p, t, mut device) = shimmer3r("names_read_unanswered");
    device.silent.insert(GET_DAUGHTER_CARD_MEM_COMMAND);
    let out = p.read_names(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_names_result);
    let why = format!("no ACK to GET_DAUGHTER_CARD_MEM within {} ms", DEFAULT_TIMEOUT_MS);
    let (_, complete, valid, message) = names_result(&r.events);
    assert!(!complete);
    assert_eq!(valid, None);
    assert_eq!(message, format!("names read: not finished; {}", why));
    let at = |f: &dyn Fn(&Event) -> bool| r.events.iter().position(f).unwrap();
    assert!(at(&is_names_result) < at(&|e| matches!(e, Event::Error(_))));
    assert_eq!(p.state(), State::Failed);
}

// --- Writing -------------------------------------------------------------------------------------

/// SET_DAUGHTER_CARD_MEM of the record built of the names, stamped with the device's platform,
/// then read back: the same, so complete.
#[test]
fn names_are_written_and_read_back() {
    let (mut p, t, mut device) = shimmer3r("names_written");
    let out = p.write_names(&acme(), t + 10);
    let record = build_record(&acme(), PLATFORM_SHIMMER3R).unwrap();
    let mut set = vec![0x67, 80, 0x90, 0x07];
    set.extend(&record);
    assert_eq!(out.writes, [set]);
    let r = run(&mut p, &mut device, out, t + 10, is_names_result);
    assert_eq!(r.writes[1], [0x69, 80, 0x90, 0x07], "read back");
    let (command, complete, valid, message) = names_result(&r.events);
    assert_eq!((command, complete, valid), (SET_DAUGHTER_CARD_MEM_COMMAND, true, Some(true)));
    assert_eq!(
        message,
        "names write: written and read back; the device takes them at its next Bluetooth start \
         (reboot it, or arm the reboot on disconnect)"
    );
    assert_eq!(device.record(), &record[..]);
    assert_eq!(p.names(r.end + 5).unwrap().names, acme());
    assert_eq!(p.state(), State::Ready);
}

/// The stock names written back: this hardware's.
#[test]
fn the_stock_names_are_restored() {
    let (mut p, t, mut device) = shimmer3r("names_restored");
    device.set_record(&build_record(&acme(), PLATFORM_UNKNOWN).unwrap());
    let out = p.restore_stock_names(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_names_result);
    let (_, complete, _, _) = names_result(&r.events);
    assert!(complete);
    assert_eq!(device.record(), &build_record(&stock_names(SHIMMER_3R), PLATFORM_SHIMMER3R).unwrap()[..]);
    assert_eq!(p.names(r.end + 5).unwrap().names, stock_names(SHIMMER_3R));
}

/// While it logs, the device refuses the write (a NACK): not complete, no read-back, READY.
#[test]
fn a_write_is_refused_while_logging() {
    let (mut p, t, mut device) = shimmer3r("names_write_refused_while_logging");
    let out = p.start_logging(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, |e| matches!(e, Event::LoggingResult { .. }));
    let before = device.record().to_vec();
    let out = p.write_names(&acme(), r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_names_result);
    let (_, complete, valid, message) = names_result(&r.events);
    assert!(!complete);
    assert_eq!(valid, None);
    assert_eq!(
        message,
        "names write: refused (NACK); the device does not write its EEPROM while it is sensing \
         (logging to its SD card), or the write failed"
    );
    assert!(!r.writes.iter().any(|w| w[0] == GET_DAUGHTER_CARD_MEM_COMMAND), "no read-back");
    assert_eq!(device.record(), &before[..]);
    assert_eq!(p.state(), State::Ready);
}

/// Acknowledged but not made: the read-back says so.
#[test]
fn a_write_not_read_back_is_not_complete() {
    let (mut p, t, mut device) = shimmer3r("names_write_not_read_back");
    device.loses_writes = true;
    let out = p.write_names(&acme(), t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_names_result);
    let (_, complete, valid, message) = names_result(&r.events);
    assert!(!complete);
    assert_eq!(valid, Some(true), "the record read back is the stock one, valid");
    assert_eq!(message, "names write: written, but the record read back differs");
    assert_eq!(p.names(r.end + 5).unwrap().names, stock_names(SHIMMER_3R));
}

/// The link lost with the write under way: one result, the write's.
#[test]
fn a_write_ends_when_the_link_is_lost() {
    let (mut p, t, mut device) = shimmer3r("names_write_link_lost");
    device.silent.insert(SET_DAUGHTER_CARD_MEM_COMMAND);
    p.write_names(&acme(), t + 10);
    let out = p.link_lost("the device went out of range", t + 100);
    let (command, complete, _, message) = names_result(&out.events);
    assert_eq!(command, SET_DAUGHTER_CARD_MEM_COMMAND);
    assert!(!complete);
    assert_eq!(message, "names write: not finished; the link was lost");
    let _ = device;
}

/// A name the device would not take is refused at once, and nothing is sent: empty, too long, not
/// printable ASCII, a comma; and on a Shimmer3, a BLE prefix over 8 characters.
#[test]
fn a_name_the_device_would_not_take_is_not_sent() {
    let (mut p, t, _) = shimmer3r("names_not_sent");
    let cases = [
        (NameField::BtClassic, "", "the Bluetooth Classic name is empty"),
        (
            NameField::BtClassic,
            "ABCDEFGHIJKLMNOPQ",
            "the Bluetooth Classic name is 17 characters; the device takes 16 at most",
        ),
        (NameField::Ble, "Café", "the BLE name has \"é\", which is not printable ASCII"),
        (NameField::UsbManufacturer, "Acme, Inc.", "the USB manufacturer has a comma, which the device does not take"),
        (NameField::Ble, "ABCDEFGHIJK", "the BLE name is 11 characters; the device takes 10 at most"),
    ];
    for (i, (field, text, why)) in cases.into_iter().enumerate() {
        let mut names = acme();
        names.set(field, text);
        let out = p.write_names(&names, t + 10 + i as u64);
        assert!(out.writes.is_empty(), "{:?}", field);
        let (command, complete, valid, message) = names_result(&out.events);
        assert_eq!((command, complete, valid), (SET_DAUGHTER_CARD_MEM_COMMAND, false, None));
        assert_eq!(message, format!("names write: not sent; {}", why));
    }
    assert_eq!(p.state(), State::Ready);

    let (mut p, t, _) = ready("names_not_sent_on_shimmer3", SHIMMER3_SESSION, Some((1, 1, 4)));
    let mut names = acme();
    names.ble = "Shimmer3R".into();
    let out = p.write_names(&names, t + 10);
    assert_eq!(
        names_result(&out.events).3,
        "names write: not sent; the BLE name is 9 characters; the device takes 8 at most"
    );
}

/// The record and the reboot came with Shimmer3R LogAndStream v1.01.009 and Shimmer3 v1.01.004:
/// refused unsent before them.
#[test]
fn only_firmware_with_the_record_is_asked() {
    let (mut p, t, _) = ready("names_refused_before_v1_01_009", SHIMMER3R_SESSION, Some((1, 1, 8)));
    let out = p.read_names(t + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        names_result(&out.events).3,
        "names read: not sent; LogAndStream v1.01.008 has no name record; it came with LogAndStream \
         v1.01.009 on a Shimmer3R"
    );
    let out = p.set_reboot_on_disconnect(true, t + 20);
    assert!(out.writes.is_empty());
    assert_eq!(
        command_result(&out.events).2,
        "reboot on disconnect: not sent; LogAndStream v1.01.008 has no name record; it came with \
         LogAndStream v1.01.009 on a Shimmer3R"
    );
    drop(p);

    let (mut p, t, _) = ready("names_refused_on_shimmer3_v1_01_003", SHIMMER3_SESSION, None);
    let out = p.write_names(&acme(), t + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        names_result(&out.events).3,
        "names write: not sent; LogAndStream v1.01.003 has no name record; it came with LogAndStream \
         v1.01.004 on a Shimmer3"
    );
    drop(p);

    let (mut p, t, mut device) = ready("", SHIMMER3_SESSION, Some((1, 1, 4)));
    let out = p.read_names(t + 10);
    let r = run(&mut p, &mut device, out, t + 10, is_names_result);
    assert_eq!(names_result(&r.events).2, Some(true));
    let record = p.names(r.end + 5).unwrap();
    assert_eq!(record.names, stock_names(SHIMMER_3));
    assert_eq!(record.platform, PLATFORM_SHIMMER3);
}

/// From READY only.
#[test]
fn the_names_are_reached_only_from_ready() {
    let (mut p, t, _) = shimmer3r("");
    p.start_streaming(t + 10);
    p.receive(&ack(), t + 30);
    let out = p.read_names(t + 40);
    assert!(out.writes.is_empty());
    assert!(out.events.contains(&Event::Error("read_names() called in state Streaming".into())));
    assert_eq!(p.state(), State::Failed);
}

// --- The reboot on disconnect ----------------------------------------------------------------------

/// SET_FEATURE with FEATURE_REBOOT_ON_DISCONNECT: armed, then disarmed; a firmware without the
/// feature refuses it (a NACK).
#[test]
fn the_reboot_on_disconnect_is_armed_and_disarmed() {
    let (mut p, t, mut device) = shimmer3r("reboot_on_disconnect_armed");
    let out = p.set_reboot_on_disconnect(true, t + 10);
    assert_eq!(out.writes, [vec![0xB7, 2, 1]]);
    let r = run(&mut p, &mut device, out, t + 10, is_command_result);
    let (command, complete, text) = command_result(&r.events);
    assert_eq!((command, complete), (SET_FEATURE_COMMAND, true));
    assert_eq!(
        text,
        "reboot on disconnect: armed; the device reboots when the link drops, and so takes the names \
         it holds, unless it is sensing then"
    );
    assert_eq!(device.reboot_armed, Some(true));

    let out = p.set_reboot_on_disconnect(false, r.end + 10);
    assert_eq!(out.writes, [vec![0xB7, 2, 0]]);
    let r = run(&mut p, &mut device, out, r.end + 10, is_command_result);
    assert_eq!(command_result(&r.events).2, "reboot on disconnect: disarmed");
    assert_eq!(device.reboot_armed, Some(false));
    assert_eq!(p.state(), State::Ready);

    // Refused: a NACK, the link kept READY.
    device.refuses_feature = true;
    let out = p.set_reboot_on_disconnect(true, r.end + 10);
    let r = run(&mut p, &mut device, out, r.end + 10, is_command_result);
    let (_, complete, text) = command_result(&r.events);
    assert!(!complete);
    assert_eq!(text, "reboot on disconnect: refused (NACK); the firmware does not have the feature");
    assert_eq!(p.state(), State::Ready);
}

// --- What the library says of a name ---------------------------------------------------------------

/// Each name's limit on this hardware, why a text cannot be it, the name it makes with this
/// device's MAC, and the stock name.
#[test]
fn a_name_is_checked_and_previewed_for_the_device() {
    let (mut p, t, _) = shimmer3r("names_checked");
    let mac = p.mac_address(t + 1).unwrap();
    let suffix = &mac[8..];
    assert_eq!(
        p.name_check(NameField::BtClassic, "Acme", t + 2),
        (16, None, format!("Acme-{}-BT", suffix), "Shimmer3R".into())
    );
    assert_eq!(
        p.name_check(NameField::Ble, "AcmeBLE", t + 3),
        (10, None, format!("AcmeBLE-{}-BLE", suffix), "Shimmer3R".into())
    );
    assert_eq!(
        p.name_check(NameField::UsbProduct, "Acme", t + 4),
        (16, None, format!("Acme {}", suffix), "Shimmer".into())
    );
    assert_eq!(
        p.name_check(NameField::UsbManufacturer, "Acme Health Ltd.", t + 5),
        (24, None, "Acme Health Ltd.".into(), "Shimmer Research Ltd.".into())
    );
    let (_, why, _, _) = p.name_check(NameField::BtClassic, "A,B", t + 6);
    assert_eq!(why.as_deref(), Some("the Bluetooth Classic name has a comma, which the device does not take"));
    drop(p);

    let (mut p, t, _) = ready("names_checked_on_shimmer3", SHIMMER3_SESSION, Some((1, 1, 4)));
    let mac = p.mac_address(t + 1).unwrap();
    let suffix = mac[8..].to_string();
    assert_eq!(
        p.name_check(NameField::Ble, "AcmeLong", t + 2),
        (8, None, format!("AcmeLong-{}", suffix), "S3BLE".into())
    );
    assert_eq!(
        p.name_check(NameField::BtClassic, "Acme", t + 3),
        (16, None, format!("Acme-{}", suffix), "Shimmer3".into())
    );
}

// --- The record, and shimmer-web-sdk's fixtures ----------------------------------------------------

/// shimmer-web-sdk's `tests/core/brandRecord.test.ts`: where the record is, a customer's round
/// trip, the stock Shimmer3 header byte for byte, a CRC flipped, a manufacturer longer than the old
/// shared field, a layout-1 record, a blank one, and the character rules.
#[test]
fn the_record_agrees_with_shimmer_web_sdks_fixtures() {
    assert_eq!(RECORD_HOST_OFFSET, 1936);
    assert_eq!(RECORD_SIZE, 80);

    let customer = Names {
        bt_classic: "Acme".into(),
        ble: "Acme".into(),
        usb_product: "Acme".into(),
        usb_manufacturer: "Acme Health Ltd.".into(),
    };
    let bytes = build_record(&customer, PLATFORM_UNKNOWN).unwrap();
    let record = parse_record(&bytes);
    assert!(record.valid);
    assert_eq!(record.problem, None);
    assert_eq!(record.names, customer);
    assert_eq!(record.platform, PLATFORM_UNKNOWN);

    let bytes = build_record(&stock_names(SHIMMER_3), PLATFORM_SHIMMER3).unwrap();
    assert_eq!(bytes[..8], [0x42, 0x53, 2, PLATFORM_SHIMMER3 << 1, 8, 5, 7, 21]);
    assert_eq!(&bytes[8..16], b"Shimmer3");
    assert_eq!(&bytes[24..29], b"S3BLE");
    assert_eq!(&bytes[34..41], b"Shimmer");
    assert_eq!(&bytes[50..71], b"Shimmer Research Ltd.");
    assert_eq!(bytes[74..78], [0, 0, 0, 0], "padding");

    let mut bytes = build_record(&stock_names(SHIMMER_3R), PLATFORM_SHIMMER3R).unwrap();
    bytes[78] ^= 0xFF;
    let record = parse_record(&bytes);
    assert!(!record.valid);
    assert_eq!(record.problem.as_deref(), Some("the record's CRC does not match"));
    assert_eq!(record.names.bt_classic, "Shimmer3R", "decoded for display");

    let long = Names {
        usb_manufacturer: "Shimmer Research Ltd.".into(),
        ..customer.clone()
    };
    assert!(parse_record(&build_record(&long, PLATFORM_UNKNOWN).unwrap()).valid);

    let mut v1 = build_record(&customer, PLATFORM_UNKNOWN).unwrap();
    v1[2] = 1;
    assert_eq!(parse_record(&v1).problem.as_deref(), Some("the record's layout is version 1, not 2"));
    assert_eq!(parse_record(&[0xFF; 80]).problem.as_deref(), Some("the record is blank (erased)"));

    let problem = |text: &str| names::name_problem(NameField::BtClassic, text, Some(SHIMMER_3R));
    assert_eq!(problem("Shimmer3"), None);
    assert!(problem("").unwrap().contains("empty"));
    assert!(problem("ABCDEFGHIJKLMNOPQ").unwrap().contains("16 at most"));
    assert!(problem("A,B").unwrap().contains("comma"));
    assert!(problem("Café").unwrap().contains("not printable ASCII"));
    let bad = Names {
        bt_classic: "A,B".into(),
        ..customer
    };
    assert!(build_record(&bad, PLATFORM_UNKNOWN).unwrap_err().contains("comma"));
}

// --- The Capture apps' names view ------------------------------------------------------------------

/// What the Capture apps do in their names view (bindings/CAPTURE.md), which their recorded sensor
/// answers: the names read; the Acme names written and read back; the reboot on disconnect armed;
/// the stock names restored and read back. The record is read three times, each answer in turn.
#[test]
fn the_capture_apps_read_write_and_restore_the_names() {
    let (mut p, mut t, mut device) = shimmer3r("names_view");
    let calls: [&dyn Fn(&mut Traced, u64) -> Output; 4] = [
        &|p, t| p.read_names(t),
        &|p, t| p.write_names(&acme(), t),
        &|p, t| p.set_reboot_on_disconnect(true, t),
        &|p, t| p.restore_stock_names(t),
    ];
    let mut results = Vec::new();
    for f in calls {
        let out = f(&mut p, t + 10);
        let r = run(&mut p, &mut device, out, t + 10, |e| is_names_result(e) || is_command_result(e));
        t = r.end;
        results.push(r.events);
    }
    assert_eq!(names_result(&results[0]).2, Some(true));
    assert!(names_result(&results[1]).1, "written and read back");
    assert!(command_result(&results[2]).1, "armed");
    assert!(names_result(&results[3]).1, "the stock names restored");
    assert_eq!(p.names(t + 5).unwrap().names, stock_names(SHIMMER_3R));
    assert_eq!(device.reboot_armed, Some(true));
}
