//! Memory read and written by address over Bluetooth: the configuration memory (GET_INFOMEM,
//! SET_INFOMEM) and the expansion board's EEPROM (GET_DAUGHTER_CARD_MEM, SET_DAUGHTER_CARD_MEM).
//!
//! The Java driver is the reference for how a read or a write is cut (ShimmerBluetooth.readMem
//! and writeMem: chunks of 128 bytes, each `[command][length][address LSB][address MSB]`, the
//! bytes after it for a write); the firmware (log-and-stream-common `Comms/shimmer_bt_uart.c`)
//! for the expansion board's commands, which the driver does not name, their bounds (the host
//! offsets 0-2031, the EEPROM's bytes from 16), the bare ACK it gives a read out of bounds, and
//! the NACK to a write while it is sensing.
//!
//! The device is scripted after the recorded Shimmer3R, with checksums on (one byte) as its
//! handshake leaves them.

use crate::common;

use common::older_shimmer3::{handshake_older, run_until, OlderShimmer3};
use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::calibration::CalibrationDump;
use shimmer_host_core::logandstream::dock::EXPANSION_BOARD_MEMORY_SIZE;
use shimmer_host_core::logandstream::names::{
    GET_DAUGHTER_CARD_MEM_COMMAND, RECORD_HOST_OFFSET, SET_DAUGHTER_CARD_MEM_COMMAND,
};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, GET_CALIB_DUMP_COMMAND, GET_INFOMEM_COMMAND, INQUIRY_COMMAND, LONG_TIMEOUT_MS,
    SET_INFOMEM_COMMAND,
};

const START_MS: u64 = 1790960000000;

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

/// The recorded Shimmer3R after its handshake, answering memory commands from what it holds.
struct Device {
    config: Vec<u8>,
    calibration: Vec<u8>,
    /// The EEPROM after the board's identity: host offsets 0-2031.
    eeprom: Vec<u8>,
    /// The inquiry reply's tail: channel count, buffer size, the channels.
    channels: Vec<u8>,
    logging: bool,
    /// Expansion board memory chunks it takes before it refuses the rest, as when logging starts
    /// mid-write.
    takes: Option<usize>,
    silent: bool,
}

impl Device {
    fn after(p: &Traced) -> Self {
        let entries = load_session(SHIMMER3R_SESSION);
        let inquiry: Vec<u8> = entries
            .iter()
            .skip_while(|e| !(e.tx && e.data == [INQUIRY_COMMAND]))
            .skip(1)
            .take_while(|e| !e.tx)
            .flat_map(|e| e.data.clone())
            .collect();
        let mut calibration = CalibrationDump::of(p.model()).bytes();
        calibration.resize(4096, 0);
        Device {
            config: p.model().config.clone(),
            calibration,
            eeprom: (0..EXPANSION_BOARD_MEMORY_SIZE).map(|i| (i * 7 % 251) as u8).collect(),
            channels: inquiry[11..inquiry.len() - 1].to_vec(),
            logging: false,
            takes: None,
            silent: false,
        }
    }

    fn answer(&mut self, w: &[u8]) -> Vec<u8> {
        if self.silent {
            return Vec::new();
        }
        let length = w.get(1).map_or(0, |&n| n as usize);
        let at = || w[2] as usize | (w[3] as usize) << 8;
        match w[0] {
            GET_INFOMEM_COMMAND => {
                let mut f = vec![0xFF, 0x8D, length as u8];
                f.extend_from_slice(&self.config[at()..at() + length]);
                framed(f)
            }
            SET_INFOMEM_COMMAND => {
                self.config[at()..at() + length].copy_from_slice(&w[4..4 + length]);
                framed(vec![0xFF])
            }
            GET_CALIB_DUMP_COMMAND => {
                let mut f = vec![0xFF, 0x99, w[1], w[2], w[3]];
                f.extend_from_slice(&self.calibration[at()..at() + length]);
                framed(f)
            }
            INQUIRY_COMMAND => {
                let c = &self.config;
                let mut f = vec![0xFF, 0x02, c[0], c[1]];
                f.extend_from_slice(&c[6..10]);
                f.extend_from_slice(&c[130..133]);
                f.extend_from_slice(&self.channels);
                framed(f)
            }
            GET_DAUGHTER_CARD_MEM_COMMAND => {
                // Out of bounds: a bare ACK and nothing more.
                if length > 128 || at() + length > EXPANSION_BOARD_MEMORY_SIZE {
                    return framed(vec![0xFF]);
                }
                let mut f = vec![0xFF, 0x68, length as u8];
                f.extend_from_slice(&self.eeprom[at()..at() + length]);
                framed(f)
            }
            // Refused while sensing (ShimBt_isCmdBlockedWhileSensing).
            SET_DAUGHTER_CARD_MEM_COMMAND if self.logging || self.takes == Some(0) => {
                framed(vec![0xFE])
            }
            SET_DAUGHTER_CARD_MEM_COMMAND => {
                self.takes = self.takes.map(|n| n - 1);
                self.eeprom[at()..at() + length].copy_from_slice(&w[4..4 + length]);
                framed(vec![0xFF])
            }
            _ => panic!("not scripted: {}", hex(w)),
        }
    }
}

/// Every write and event, until the link is READY with nothing awaited: each write answered 20 ms
/// after it, each deadline ticked.
struct Run {
    writes: Vec<Vec<u8>>,
    events: Vec<Event>,
}

fn run(p: &mut Traced, device: &mut Device, out: Output, start: u64) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
    };
    let mut pending: Vec<(u64, Vec<u8>)> =
        out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !matches!(p.state(), State::Ready | State::Failed) {
        assert!(t < start + 20_000, "the call did not finish: {:?}", all.events);
        let deadline = p.next_deadline();
        let out = match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = when;
                let reply = device.answer(&w);
                p.receive(&reply, t)
            }
            _ => {
                t = deadline.expect("a deadline while not READY");
                p.tick(t)
            }
        };
        pending.extend(out.writes.iter().map(|w| (t + 20, w.clone())));
        all.writes.extend(out.writes);
        all.events.extend(out.events);
    }
    all
}

fn ready() -> (Traced, u64, Device) {
    ready_traced("")
}

/// `ready`, recording a conformance trace of that name (none if it is empty).
fn ready_traced(name: &str) -> (Traced, u64, Device) {
    let mut p = Traced::new(name);
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    let device = Device::after(&p);
    (p, t, device)
}

fn command_results(events: &[Event]) -> Vec<(u8, bool, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::CommandResult {
                command,
                complete,
                text,
            } => Some((*command, *complete, text.clone())),
            _ => None,
        })
        .collect()
}

fn errors(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Error(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

/// `[command][length][address LSB][address MSB]` of each write.
fn headers(writes: &[Vec<u8>]) -> Vec<[u8; 4]> {
    writes.iter().map(|w| [w[0], w[1], w[2], w[3]]).collect()
}

// --- The configuration memory -------------------------------------------------------------------

/// 200 bytes from offset 100: two chunks, 128 then 72, at their addresses; the bytes as the device
/// holds them, and the model left as it is. Traced.
#[test]
fn the_configuration_memory_is_read_in_chunks_of_128_at_its_addresses() {
    let (mut p, t, mut device) = ready_traced("memory_configuration_read");
    assert_eq!(p.memory_read_query(t + 5), None);
    // The device holds something the model does not, so that the read is seen to be the device's.
    device.config[150] ^= 0xFF;
    let model_before = p.model().config.clone();
    let out = p.read_configuration_memory(100, 200, t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(
        headers(&r.writes),
        vec![[0x8E, 128, 100, 0], [0x8E, 72, 228, 0]]
    );
    assert_eq!(
        command_results(&r.events),
        vec![(
            GET_INFOMEM_COMMAND,
            true,
            "configuration memory read: 200 byte(s) at offset 100".to_string()
        )]
    );
    let (command, offset, bytes) = p.memory_read_query(t + 2000).expect("the bytes");
    assert_eq!(command, GET_INFOMEM_COMMAND);
    assert_eq!(offset, 100);
    assert_eq!(bytes, device.config[100..300]);
    assert_eq!(p.model().config, model_before);
    assert_eq!(p.state(), State::Ready);
}

/// One byte at offset 10: only the chunk holding it is written (the device's own bytes around it),
/// then the configuration is read back, as a configuration write is. Traced.
#[test]
fn the_configuration_memory_is_written_as_the_configuration_is() {
    let (mut p, t, mut device) = ready_traced("memory_configuration_written");
    let value = device.config[10] ^ 0x01;
    let out = p.write_configuration_memory(10, &[value], t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    let sets: Vec<Vec<u8>> = r
        .writes
        .iter()
        .filter(|w| w[0] == SET_INFOMEM_COMMAND)
        .cloned()
        .collect();
    assert_eq!(headers(&sets), vec![[SET_INFOMEM_COMMAND, 128, 0, 0]]);
    assert_eq!(sets[0][4 + 10], value);
    let results: Vec<_> = r
        .events
        .iter()
        .filter_map(|e| match e {
            Event::ConfigurationResult {
                complete, message, ..
            } => Some((*complete, message.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        results,
        vec![(
            true,
            "configuration memory, 1 byte(s) at offset 10: 1 configuration chunk(s) written and \
             read back"
                .to_string()
        )]
    );
    assert_eq!(p.model().config[10], value);
    assert_eq!(device.config[10], value);
}

/// A Shimmer3 before LogAndStream v0.5.16 addresses its configuration from 0x1800: the read goes
/// there. Before v0.5.4 it has none, and the read is refused unsent.
#[test]
fn an_older_shimmer3_is_read_where_it_keeps_its_configuration_or_not_at_all() {
    let mut dev = OlderShimmer3::new((0, 5, 4));
    let mut p = Traced::untraced();
    let now = handshake_older(&mut p, &mut dev, START_MS);
    let out = p.read_configuration_memory(10, 4, now + 10);
    assert_eq!(out.writes, vec![vec![0x8E, 4, 0x0A, 0x18]]);
    run_until(&mut p, &mut dev, out, now + 10, |p| p.memory_read().is_some());
    assert_eq!(p.memory_read().unwrap().bytes, dev.config[10..14]);

    let mut dev = OlderShimmer3::new((0, 5, 3));
    let mut p = Traced::untraced();
    let now = handshake_older(&mut p, &mut dev, START_MS);
    let out = p.read_configuration_memory(10, 4, now + 10);
    assert!(out.writes.is_empty());
    let results = command_results(&out.events);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].0, GET_INFOMEM_COMMAND);
    assert!(!results[0].1);
    assert!(
        results[0]
            .2
            .starts_with("configuration memory read: not sent; LogAndStream v0.05.003 has no"),
        "{}",
        results[0].2
    );
    assert_eq!(p.state(), State::Ready);
}

// --- The expansion board's memory ---------------------------------------------------------------

/// 132 bytes from host offset 1900, over the name record: 128 then 4, at their offsets. Traced.
#[test]
fn the_expansion_board_memory_is_read_in_chunks_of_128_at_its_offsets() {
    let (mut p, t, mut device) = ready_traced("memory_expansion_board_read");
    let out = p.read_expansion_board_memory(1900, 132, t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(
        headers(&r.writes),
        vec![[0x69, 128, 0x6C, 0x07], [0x69, 4, 0xEC, 0x07]]
    );
    assert_eq!(
        command_results(&r.events),
        vec![(
            GET_DAUGHTER_CARD_MEM_COMMAND,
            true,
            "expansion board memory read: 132 byte(s) at offset 1900".to_string()
        )]
    );
    let (command, offset, bytes) = p.memory_read_query(t + 2000).unwrap();
    assert_eq!((command, offset), (GET_DAUGHTER_CARD_MEM_COMMAND, 1900));
    assert_eq!(bytes, device.eeprom[1900..2032]);
}

/// 300 bytes from offset 0: three chunks, each acknowledged before the next, as the Java driver's
/// writeMem cuts them. Traced.
#[test]
fn the_expansion_board_memory_is_written_in_chunks_of_128() {
    let (mut p, t, mut device) = ready_traced("memory_expansion_board_written");
    let bytes: Vec<u8> = (0..300).map(|i| (i % 256) as u8 ^ 0xA5).collect();
    let out = p.write_expansion_board_memory(0, &bytes, t + 10);
    assert_eq!(out.writes.len(), 1, "one chunk at a time");
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(
        headers(&r.writes),
        vec![[0x67, 128, 0, 0], [0x67, 128, 128, 0], [0x67, 44, 0, 1]]
    );
    let sent: Vec<u8> = r.writes.iter().flat_map(|w| w[4..].to_vec()).collect();
    assert_eq!(sent, bytes);
    assert_eq!(device.eeprom[..300], bytes[..]);
    assert_eq!(
        command_results(&r.events),
        vec![(
            SET_DAUGHTER_CARD_MEM_COMMAND,
            true,
            "expansion board memory write: 300 byte(s) written at offset 0".to_string()
        )]
    );
}

/// Refused while the device logs (NACK): the chunks after it are not sent, the result says how
/// many were written, and the link stays READY.
#[test]
fn a_write_refused_sends_no_more_chunks() {
    let (mut p, t, mut device) = ready();
    device.logging = true;
    let held = device.eeprom.clone();
    let out = p.write_expansion_board_memory(0, &[0x11; 300], t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(r.writes.len(), 1);
    let results = command_results(&r.events);
    assert_eq!(results.len(), 1, "{:?}", r.events);
    assert_eq!(results[0].0, SET_DAUGHTER_CARD_MEM_COMMAND);
    assert!(!results[0].1);
    assert!(
        results[0]
            .2
            .starts_with("expansion board memory write: refused (NACK) after 0 of 3 chunk(s)"),
        "{}",
        results[0].2
    );
    assert!(errors(&r.events).is_empty());
    assert_eq!(p.state(), State::Ready);
    assert_eq!(device.eeprom, held);
}

/// Refused mid-way, as when the device starts logging between two chunks: the chunk before it
/// stays written, the ones after it are not sent, and the result says so. Traced.
#[test]
fn a_write_refused_mid_way_keeps_the_chunks_before_it() {
    let (mut p, t, mut device) = ready_traced("memory_expansion_board_write_refused_mid_way");
    device.takes = Some(1);
    let out = p.write_expansion_board_memory(0, &[0x11; 300], t + 10);
    let r = run(&mut p, &mut device, out, t + 10);
    assert_eq!(
        headers(&r.writes),
        vec![[0x67, 128, 0, 0], [0x67, 128, 128, 0]]
    );
    let results = command_results(&r.events);
    assert_eq!(results.len(), 1, "{:?}", r.events);
    assert!(!results[0].1);
    assert!(
        results[0]
            .2
            .starts_with("expansion board memory write: refused (NACK) after 1 of 3 chunk(s)"),
        "{}",
        results[0].2
    );
    assert_eq!(device.eeprom[..128], [0x11; 128]);
    assert_ne!(device.eeprom[128..256], [0x11; 128]);
    assert_eq!(p.state(), State::Ready);
}

/// A write over the name record makes the record read before it stale: it is forgotten. A names
/// read and a read by address queued together each end with their own result.
#[test]
fn a_write_over_the_name_record_forgets_it_and_a_names_read_is_not_taken_for_a_read() {
    let (mut p, t, mut device) = ready();
    let out = p.read_names(t + 10);
    run(&mut p, &mut device, out, t + 10);
    assert!(p.names(t + 900).is_some());

    let out = p.write_expansion_board_memory(RECORD_HOST_OFFSET as usize + 4, &[1, 2], t + 1000);
    assert!(p.names(t + 1000).is_none());
    let r = run(&mut p, &mut device, out, t + 1000);
    assert_eq!(command_results(&r.events).len(), 1);

    let mut out = p.read_expansion_board_memory(0, 8, t + 2000);
    let names = p.read_names(t + 2000);
    out.writes.extend(names.writes);
    out.events.extend(names.events);
    let r = run(&mut p, &mut device, out, t + 2000);
    assert_eq!(
        command_results(&r.events),
        vec![(
            GET_DAUGHTER_CARD_MEM_COMMAND,
            true,
            "expansion board memory read: 8 byte(s) at offset 0".to_string()
        )]
    );
    let names_results = r
        .events
        .iter()
        .filter(|e| matches!(e, Event::NamesResult { complete: true, .. }))
        .count();
    assert_eq!(names_results, 1, "{:?}", r.events);
    assert_eq!(p.memory_read().unwrap().bytes, device.eeprom[..8]);
}

/// A Shimmer3 before log-and-stream-common's first release (v1.00.003) is not confirmed to have
/// the expansion board's commands: refused unsent. From it, they are sent.
#[test]
fn an_older_shimmer3_is_not_sent_the_expansion_board_commands() {
    let mut dev = OlderShimmer3::new((1, 0, 2));
    let mut p = Traced::untraced();
    let now = handshake_older(&mut p, &mut dev, START_MS);
    for out in [
        p.read_expansion_board_memory(0, 16, now + 10),
        p.write_expansion_board_memory(0, &[1], now + 20),
    ] {
        assert!(out.writes.is_empty());
        let results = command_results(&out.events);
        assert_eq!(results.len(), 1);
        assert!(!results[0].1);
        assert!(results[0].2.ends_with("it came with v1.00.003"), "{}", results[0].2);
    }
    let mut dev = OlderShimmer3::new((1, 0, 3));
    let mut p = Traced::untraced();
    let now = handshake_older(&mut p, &mut dev, START_MS);
    let out = p.read_expansion_board_memory(0, 16, now + 10);
    assert_eq!(out.writes, vec![vec![0x69, 16, 0, 0]]);
}

// --- Refused by the library ---------------------------------------------------------------------

/// A range outside the memory, or of no bytes, fails the protocol and is not sent: the firmware
/// would answer a read with a bare ACK and nothing more, which leaves a host waiting.
#[test]
fn a_range_outside_the_memory_fails_and_sends_nothing() {
    type Call = fn(&mut Traced, u64) -> Output;
    let cases: [(&str, Call); 5] = [
        ("read_expansion_board_memory() given 33 byte(s) at offset 2000; the memory is offsets 0 to 2031", |p, t| p.read_expansion_board_memory(2000, 33, t)),
        ("write_expansion_board_memory() given 0 byte(s) at offset 0; the memory is offsets 0 to 2031", |p, t| p.write_expansion_board_memory(0, &[], t)),
        ("read_configuration_memory() given 0 byte(s) at offset 0; the memory is offsets 0 to 383", |p, t| p.read_configuration_memory(0, 0, t)),
        ("read_configuration_memory() given 85 byte(s) at offset 300; the memory is offsets 0 to 383", |p, t| p.read_configuration_memory(300, 85, t)),
        ("write_configuration_memory() given 2 byte(s) at offset 383; the configuration is offsets 0 to 383", |p, t| p.write_configuration_memory(383, &[0, 0], t)),
    ];
    // The first is traced.
    for (i, (why, call)) in cases.into_iter().enumerate() {
        let name = if i == 0 {
            "memory_range_outside_fails"
        } else {
            ""
        };
        let (mut p, t, _) = ready_traced(name);
        let out = call(&mut p, t + 10);
        assert!(out.writes.is_empty(), "{}", why);
        assert_eq!(errors(&out.events), [why]);
        assert_eq!(p.state(), State::Failed);
    }
}

/// Unanswered, the protocol fails, as for any command from READY, and the result is not complete.
#[test]
fn a_read_unanswered_fails_the_protocol() {
    let (mut p, t, mut device) = ready();
    device.silent = true;
    p.read_expansion_board_memory(0, 8, t + 10);
    let deadline = p.next_deadline().unwrap();
    assert_eq!(deadline, t + 10 + LONG_TIMEOUT_MS);
    let out = p.tick(deadline);
    let results = command_results(&out.events);
    assert_eq!(results.len(), 1, "{:?}", out.events);
    assert!(!results[0].1);
    assert!(
        results[0].2.starts_with("expansion board memory read: not finished; no ACK to"),
        "{}",
        results[0].2
    );
    // Not taken for a names read.
    assert!(!out.events.iter().any(|e| matches!(e, Event::NamesResult { .. })));
    assert_eq!(p.state(), State::Failed);
}

/// Only from READY: otherwise refused unsent, with no result of its own (DEV-1694).
#[test]
fn outside_ready_it_is_refused_and_sends_nothing() {
    let mut p = Traced::untraced();
    let out = p.read_configuration_memory(0, 8, START_MS);
    assert_refused_in_state(&out, "read_configuration_memory", State::Disconnected);
    assert_eq!(p.state(), State::Disconnected);
}
