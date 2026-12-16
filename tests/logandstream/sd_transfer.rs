//! The SD card over Bluetooth (C ABI 14): the free space, a directory's entries, a file's details,
//! a delete, and a file downloaded in windows, as log-and-stream-common's
//! `docs/SHIMMER3R_SD_FILE_TRANSFER.md` specifies them. The Java driver has none of it; the
//! firmware (`Comms/shimmer_sd_file_transfer.c`) is the reference.
//!
//! The device is the recorded Shimmer3R (LogAndStream v1.01.016) after its handshake, with
//! checksums on (one byte), and a card scripted after the firmware's builders: its replies laid
//! out as the specification's appendix gives them, each window's data frames and its one status
//! frame with their own CRC-16, and a session counter that moves on with every read. It can be
//! told to corrupt or drop a frame, stop a window part-way, be docked mid-window, or say nothing.
//! On v1.01.026, with the event channel and audio recording, it also deletes under `events/` and
//! `audio/`, where the firmware writes the files beside a data file (`common::companion_files`).

use crate::common;

use std::collections::{BTreeMap, HashMap, HashSet};

use common::companion_files::{
    chunk_header, fp_header, record, sample, wav_header, worked_event_file, Info,
};
use common::*;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::names::SET_FEATURE_COMMAND;
use shimmer_host_core::logandstream::protocol::{Event, Output, GET_STATUS_COMMAND};
use shimmer_host_core::logandstream::sd_transfer::{
    SdResult, ABORT_MAX_MS, ABORT_WAIT_MS, BLOCK_BYTES, COMMAND_TIMEOUT_MS, FREE_SPACE_TIMEOUT_MS,
    SD_DELETE_COMMAND, SD_FILE_READ_COMMAND, SD_FILE_STAT_COMMAND, SD_FREE_SPACE_COMMAND,
    SD_LIST_DIR_COMMAND, SD_TRANSFER_ABORT_COMMAND, STALL_MS, STATUS_BAD_ARGS, STATUS_BUSY,
    WINDOW_BYTES, XFER_DENIED, XFER_EOF, XFER_HOST_ABORT, XFER_NOT_FOUND, XFER_SD_LOST,
};

const START_MS: u64 = 1790960000000;
/// Status byte 0 of an idle unit: an SD card in, the clock set.
const IDLE: u8 = 0x24;
/// Docked besides.
const DOCKED: u8 = 0x01;
/// 2026-10-02 08:00:30 as a FAT date and time.
const FDATE: u16 = (46 << 9) | (10 << 5) | 2;
const FTIME: u16 = (8 << 11) | 15;
const MODIFIED_MS: f64 = 1_790_928_030_000.0;

/// The session the recorded files sit in.
const SESSION_DIR: &str = "data/DefaultTrial_1790927000/Shimmer_2F31-000";

fn framed(mut frame: Vec<u8>) -> Vec<u8> {
    frame.push(crc(&frame)[0]);
    frame
}

fn ack() -> Vec<u8> {
    framed(vec![0xFF])
}

/// A status as the firmware pushes it, unasked (docked, on USB), or answers GET_STATUS with it:
/// with its ACK prefix, which the library never turns off, and the link's checksum.
fn pushed_status(status: u8) -> Vec<u8> {
    framed(vec![0xFF, 0x8A, 0x71, status, 0x00])
}

/// A data or status frame, with its own CRC-16 whatever the link's checksum.
fn sd_framed(mut frame: Vec<u8>) -> Vec<u8> {
    let c = crc(&frame);
    frame.extend(c);
    frame
}

fn data_frame(session: u8, seq: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0x8A, 0xC5, session];
    f.extend(seq.to_le_bytes());
    f.extend((payload.len() as u16).to_le_bytes());
    f.extend(payload);
    sd_framed(f)
}

fn status_frame(session: u8, status: u8, next: u32) -> Vec<u8> {
    let mut f = vec![0x8A, 0xC6, session, status];
    f.extend(next.to_le_bytes());
    sd_framed(f)
}

/// A file's bytes: never 0xFF, and 0x8A never followed by a frame's opcode.
fn content(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 % 251) as u8).collect()
}

struct Node {
    directory: bool,
    bytes: Vec<u8>,
}

/// Where an ACK goes among the frames that answer a command.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AckOrder {
    First,
    Last,
    Never,
}

/// The recorded Shimmer3R after its handshake, with a card.
struct Card {
    recorded: SessionResponder,
    /// Every file and directory by its path, without a leading `/`.
    nodes: BTreeMap<String, Node>,
    free_kib: u32,
    total_kib: u32,
    /// Sensing, logging or streaming: the commands are refused.
    busy: bool,
    session: u8,
    /// Reads asked for, counted from 1.
    windows: u32,
    /// Data frames sent with a payload byte flipped after the CRC: (window, block).
    corrupt: HashSet<(u32, u16)>,
    /// Data frames not sent.
    missing: HashSet<(u32, u16)>,
    /// Windows that stop after this many blocks, with no status frame.
    stop_after: HashMap<u32, u16>,
    /// The window and block at which the device is docked: its status pushed, the window ended
    /// SD_LOST.
    docked_at: Option<(u32, u16)>,
    /// A window stopped part-way: its session, next block and offset.
    open: Option<(u8, u16, u32)>,
    /// A frame of an earlier session, sent after the next read's ACK.
    leftover: Option<Vec<u8>>,
    /// Windows whose read's ACK comes after the window's frames. The firmware ACKs a read before
    /// it sends the window, but the library does not count on it.
    late_read_ack: HashSet<u32>,
    /// Where the abort's ACK goes among what the device sends when the abort comes.
    abort_ack: AckOrder,
    /// What the device sends when the abort comes, in place of a HOST_ABORT status frame: frames
    /// it had already queued (the rest of a window it finished before the abort reached it, then,
    /// idle, it only ACKs the abort; or a frame damaged on the way, then HOST_ABORT).
    queued_before_abort: Option<Vec<Vec<u8>>>,
    /// Commands it does not answer.
    silent: HashSet<u8>,
    /// Its replies cut into reads of this many bytes, across frames, as a serial port or 20-byte
    /// notifications deliver them; otherwise a frame to a read.
    cut: Option<usize>,
    /// The roots it deletes under (`sdFtDeletableRoots`): `data`, and on firmware with the event
    /// channel and audio recording, `events` and `audio` too.
    roots: &'static [&'static str],
    /// SET_FEATURE acknowledged, as firmware with the event channel does; otherwise as recorded.
    event_channel: bool,
    /// Names a listing of a folder gives after its own entries, as files of 10 bytes: names no
    /// FAT card holds (`..`, a `/` or a `\` in one), as a device that is not what it says could
    /// send them.
    odd_names: Vec<(&'static str, &'static [u8])>,
}

impl Card {
    fn after(session: &str) -> Self {
        Self::answering(load_session(session))
    }

    /// The card, the device answering anything else from `entries`.
    fn answering(entries: Vec<Entry>) -> Self {
        let mut nodes = BTreeMap::new();
        let mut dir = |path: &str| {
            nodes.insert(
                path.to_string(),
                Node {
                    directory: true,
                    bytes: Vec::new(),
                },
            );
        };
        dir("data");
        dir("data/DefaultTrial_1790927000");
        dir(SESSION_DIR);
        // A trial folder whose name is longer than the 64 characters a listing gives.
        dir(&format!("data/{}", "LongTrialName_".repeat(5)));
        for i in 0..17 {
            dir(&format!("data/Trial_{:02}", i));
        }
        let mut card = Card {
            recorded: SessionResponder::new(entries),
            nodes,
            free_kib: 15_558_144,
            total_kib: 15_558_656,
            busy: false,
            session: 0x40,
            windows: 0,
            corrupt: HashSet::new(),
            missing: HashSet::new(),
            stop_after: HashMap::new(),
            docked_at: None,
            open: None,
            leftover: None,
            late_read_ack: HashSet::new(),
            abort_ack: AckOrder::First,
            queued_before_abort: None,
            silent: HashSet::new(),
            cut: None,
            roots: &["data"],
            event_channel: false,
            odd_names: Vec::new(),
        };
        card.file("sdlog.cfg", 300);
        card.file(&format!("{}/000", SESSION_DIR), 4096);
        card.file(&format!("{}/001", SESSION_DIR), 1500);
        card
    }

    fn file(&mut self, path: &str, size: usize) {
        self.nodes.insert(
            path.into(),
            Node {
                directory: false,
                bytes: content(size),
            },
        );
    }

    /// A directory and every directory above it.
    fn folder(&mut self, path: &str) {
        let mut at = 0;
        while at < path.len() {
            at = path[at..].find('/').map_or(path.len(), |i| at + i);
            self.nodes.insert(
                path[..at].to_string(),
                Node {
                    directory: true,
                    bytes: Vec::new(),
                },
            );
            at += 1;
        }
    }

    fn put(&mut self, path: &str, bytes: Vec<u8>) {
        self.nodes.insert(
            path.into(),
            Node {
                directory: false,
                bytes,
            },
        );
    }

    fn path_of(command: &[u8], at: usize) -> String {
        let n = usize::from(command[at]);
        String::from_utf8(command[at + 1..at + 1 + n].to_vec())
            .unwrap()
            .trim_start_matches('/')
            .to_string()
    }

    /// The entries of `dir` in the card's order, without the dot entries.
    fn children(&self, dir: &str) -> Vec<(&String, &Node)> {
        self.nodes
            .iter()
            .filter(|(p, _)| {
                let parent = p.rsplit_once('/').map_or("", |(d, _)| d);
                parent == dir && !p.is_empty()
            })
            .collect()
    }

    fn reply(response: u8, payload: Vec<u8>) -> Vec<Vec<u8>> {
        let mut f = vec![0xFF, response];
        f.extend(payload);
        vec![framed(f)]
    }

    fn answer(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        if self.silent.contains(&w[0]) {
            return Vec::new();
        }
        let refused = self.busy.then_some(STATUS_BUSY);
        match w[0] {
            SD_FREE_SPACE_COMMAND => {
                let mut p = vec![refused.unwrap_or(0)];
                let (free, total) = if refused.is_some() {
                    (0, 0)
                } else {
                    (self.free_kib, self.total_kib)
                };
                p.extend(free.to_le_bytes());
                p.extend(total.to_le_bytes());
                Self::reply(0xC9, p)
            }
            SD_LIST_DIR_COMMAND => {
                let start = u16::from_le_bytes([w[1], w[2]]);
                let max = usize::from(w[3]);
                let path = Self::path_of(w, 4);
                let dir = if path.is_empty() { "" } else { path.as_str() };
                let status = refused.unwrap_or(
                    match self.nodes.get(dir) {
                        Some(n) if n.directory => 0,
                        _ if dir.is_empty() => 0,
                        _ => 5, // FR_NO_PATH
                    },
                );
                let mut entries = Vec::new();
                let mut count = 0u8;
                let mut more = false;
                if status == 0 {
                    let mut children: Vec<(&[u8], bool, usize)> = self
                        .children(dir)
                        .into_iter()
                        .map(|(p, n)| {
                            let name = p.rsplit_once('/').map_or(p.as_str(), |(_, n)| n);
                            (name.as_bytes(), n.directory, n.bytes.len())
                        })
                        .collect();
                    children.extend(
                        self.odd_names
                            .iter()
                            .filter(|(d, _)| *d == dir)
                            .map(|(_, name)| (*name, false, 10)),
                    );
                    for (i, (name, directory, size)) in
                        children.iter().enumerate().skip(usize::from(start))
                    {
                        if usize::from(count) == max {
                            more = i < children.len();
                            break;
                        }
                        let cut = name.len() > 64;
                        let name = &name[..name.len().min(64)];
                        entries.push(u8::from(*directory) | if cut { 2 } else { 0 });
                        entries.extend((*size as u32).to_le_bytes());
                        entries.extend(FDATE.to_le_bytes());
                        entries.extend(FTIME.to_le_bytes());
                        entries.push(name.len() as u8);
                        entries.extend(name);
                        count += 1;
                    }
                }
                let mut p = vec![status];
                p.extend(start.to_le_bytes());
                p.extend((entries.len() as u16).to_le_bytes());
                p.push(count);
                p.push(u8::from(more));
                p.extend(entries);
                Self::reply(0xC1, p)
            }
            SD_FILE_STAT_COMMAND => {
                let path = Self::path_of(w, 1);
                let node = self.nodes.get(&path);
                let status = refused.unwrap_or(if node.is_some() { 0 } else { 4 });
                let mut p = vec![status];
                match node.filter(|_| status == 0) {
                    Some(n) => {
                        p.extend((n.bytes.len() as u32).to_le_bytes());
                        p.extend(FDATE.to_le_bytes());
                        p.extend(FTIME.to_le_bytes());
                        p.push(u8::from(n.directory));
                    }
                    None => p.extend([0; 9]),
                }
                Self::reply(0xC3, p)
            }
            SD_DELETE_COMMAND => {
                let path = Self::path_of(w, 1);
                let directory = self.nodes.get(&path).is_some_and(|n| n.directory);
                let under = |root: &&str| {
                    path.strip_prefix(root)
                        .is_some_and(|rest| rest.len() > 1 && rest.starts_with('/'))
                };
                let status = refused.unwrap_or(if !self.roots.iter().any(under) {
                    STATUS_BAD_ARGS
                } else if directory && !self.children(&path).is_empty() {
                    7 // FR_DENIED: f_unlink refuses a directory that is not empty
                } else if self.nodes.remove(&path).is_some() {
                    0
                } else {
                    4 // FR_NO_FILE
                });
                Self::reply(0xCB, vec![status])
            }
            SD_FILE_READ_COMMAND => self.read(w),
            SET_FEATURE_COMMAND if self.event_channel => vec![ack()],
            SD_TRANSFER_ABORT_COMMAND => {
                let mut out = Vec::new();
                if let Some(queued) = self.queued_before_abort.take() {
                    self.open = None;
                    out.extend(queued);
                } else if let Some((session, _, offset)) = self.open.take() {
                    out.push(status_frame(session, XFER_HOST_ABORT, offset));
                }
                match self.abort_ack {
                    AckOrder::First => out.insert(0, ack()),
                    AckOrder::Last => out.push(ack()),
                    AckOrder::Never => {}
                }
                out
            }
            GET_STATUS_COMMAND => vec![pushed_status(IDLE | if self.busy { 0x02 } else { 0 })],
            _ => match self.recorded.answer(w) {
                Some((_, entries)) => entries.into_iter().map(|e| e.data).collect(),
                None => panic!("nothing recorded for {}", hex(w)),
            },
        }
    }

    /// SD_FILE_READ: its ACK, then the window's frames and its status frame, a frame to a
    /// notification; the ACK last for a window in `late_read_ack`.
    fn read(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        let mut out = self.window(w);
        if self.late_read_ack.contains(&self.windows) {
            let ack = out.remove(0);
            out.push(ack);
        }
        out
    }

    fn window(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        let offset = u32::from_le_bytes([w[1], w[2], w[3], w[4]]);
        let window = u32::from_le_bytes([w[5], w[6], w[7], w[8]]);
        let block = u32::from(u16::from_le_bytes([w[9], w[10]]));
        let path = Self::path_of(w, 11);
        self.windows += 1;
        let n = self.windows;
        let mut out = vec![ack()];
        out.extend(self.leftover.take());
        if let Some((old, seq, at)) = self.open.take() {
            // A frame already queued for the old window, then its SUPERSEDED status.
            if let Some(node) = self.nodes.get(&path) {
                let end = (at + block).min(node.bytes.len() as u32);
                out.push(data_frame(old, seq, &node.bytes[at as usize..end as usize]));
            }
            out.push(status_frame(old, 5, at));
        }
        self.session = self.session.wrapping_add(1);
        let s = self.session;
        if self.busy {
            out.push(status_frame(s, XFER_DENIED, offset));
            return out;
        }
        let bytes = match self.nodes.get(&path) {
            Some(node) if !node.directory => node.bytes.clone(),
            _ => {
                out.push(status_frame(s, XFER_NOT_FOUND, offset));
                return out;
            }
        };
        let end = (offset + window).min(bytes.len() as u32);
        let mut at = offset;
        let mut seq = 0u16;
        while at < end {
            if self.stop_after.get(&n) == Some(&seq) {
                self.open = Some((s, seq, at));
                return out;
            }
            if self.docked_at == Some((n, seq)) {
                out.push(pushed_status(IDLE | DOCKED));
                out.push(status_frame(s, XFER_SD_LOST, at));
                return out;
            }
            let next = (at + block).min(end);
            let mut frame = data_frame(s, seq, &bytes[at as usize..next as usize]);
            if self.corrupt.contains(&(n, seq)) {
                frame[9] ^= 0x01;
            }
            if !self.missing.contains(&(n, seq)) {
                out.push(frame);
            }
            at = next;
            seq += 1;
        }
        let status = if end as usize == bytes.len() { XFER_EOF } else { 0 };
        out.push(status_frame(s, status, end));
        out
    }
}

/// Every write and event of a call, and when it ended.
struct Run {
    writes: Vec<Vec<u8>>,
    events: Vec<Event>,
    end: u64,
}

/// Runs the protocol against the card from `out` until `done` holds for an event and nothing is
/// left to answer: each write answered 20 ms after it, a notification each millisecond, each
/// deadline ticked.
fn run(p: &mut Traced, card: &mut Card, out: Output, start: u64, done: impl Fn(&Event) -> bool) -> Run {
    let mut all = Run {
        writes: out.writes.clone(),
        events: out.events,
        end: start,
    };
    let mut pending: Vec<(u64, Vec<u8>)> = out.writes.into_iter().map(|w| (start + 20, w)).collect();
    let mut t = start;
    while !pending.is_empty() || !all.events.iter().any(&done) {
        assert!(t < start + 120_000, "the call did not finish: {:?}", all.events);
        let deadline = p.next_deadline();
        match pending.first() {
            Some(&(when, _)) if deadline.is_none_or(|d| when <= d) => {
                let (when, w) = pending.remove(0);
                t = t.max(when);
                let mut reads = card.answer(&w);
                if let Some(n) = card.cut {
                    reads = reads.concat().chunks(n).map(<[u8]>::to_vec).collect();
                }
                for chunk in reads {
                    let o = p.receive(&chunk, t);
                    pending.extend(o.writes.iter().map(|w| (t + 20, w.clone())));
                    all.writes.extend(o.writes);
                    all.events.extend(o.events);
                    t += 1;
                }
            }
            _ => {
                t = t.max(deadline.expect("a deadline while the call is unfinished"));
                let o = p.tick(t);
                pending.extend(o.writes.iter().map(|w| (t + 20, w.clone())));
                all.writes.extend(o.writes);
                all.events.extend(o.events);
            }
        }
    }
    all.end = t;
    all
}

fn is_result(e: &Event) -> bool {
    matches!(e, Event::SdResult(_))
}

/// The one SD result.
fn result(events: &[Event]) -> SdResult {
    let results: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::SdResult(r) => Some(r.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 1, "exactly one result: {:?}", events);
    results[0].clone()
}

/// The bytes the SdData events gave, checked to come in order from `offset`.
fn downloaded(events: &[Event], offset: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    for e in events {
        if let Event::SdData { offset: at, bytes: b } = e {
            assert_eq!(*at, offset + bytes.len() as u64, "in order, with no gap");
            bytes.extend(b);
        }
    }
    bytes
}

fn states(events: &[Event]) -> Vec<State> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::StateChanged(s) => Some(*s),
            _ => None,
        })
        .collect()
}

fn discarded(events: &[Event]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded(m) => Some(m.as_str()),
            _ => None,
        })
        .collect()
}

/// The recorded Shimmer3R, READY: the protocol (traced as `name`, or not if empty), the time, and
/// the card.
fn ready(name: &str) -> (Traced, u64, Card) {
    let mut p = if name.is_empty() {
        Traced::untraced()
    } else {
        Traced::new(name)
    };
    let t = handshake(&mut p, SHIMMER3R_SESSION, START_MS);
    (p, t, Card::after(SHIMMER3R_SESSION))
}

/// The recorded Shimmer3R's handshake, its firmware version replaced.
fn shimmer3r_on(version: (u8, u8, u8)) -> Vec<Entry> {
    let mut entries = load_session(SHIMMER3R_SESSION);
    let reply = entries
        .iter_mut()
        .find(|e| !e.tx && e.data.starts_with(&[0xFF, 0x2F]))
        .expect("the FW_VERSION reply");
    let (major, minor, internal) = version;
    reply.data = vec![0xFF, 0x2F, 0x03, 0x00, major, 0x00, minor, internal];
    entries
}

// --- One-shot commands ---------------------------------------------------------------------------

/// SD_FREE_SPACE: `[0xC8]`, answered with the free and total KiB.
#[test]
fn the_free_space_is_read_in_kib() {
    let (mut p, t, mut card) = ready("sd_free_space");
    let out = p.sd_free_space(t + 10);
    assert_eq!(out.writes, [vec![SD_FREE_SPACE_COMMAND]]);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let res = result(&r.events);
    assert!(res.complete);
    assert_eq!(res.status, Some(0));
    assert_eq!(res.numbers, [15_558_144.0, 15_558_656.0]);
    assert_eq!(res.message, "SD free space: 15558144 KiB free of 15558656 KiB");
    assert_eq!(res.values(), [1.0, 200.0, 0.0, 15_558_144.0, 15_558_656.0]);
    assert_eq!(p.state(), State::Ready);
}

/// SD_LIST_DIR: 16 entries at a time, with more to come, then the rest from the 16th; a name over
/// 64 characters comes cut, and flagged.
#[test]
fn a_directory_is_listed_16_entries_at_a_time() {
    let (mut p, t, mut card) = ready("sd_list_directory_paged");
    let out = p.sd_list_directory("data", 0, t + 10);
    assert_eq!(
        out.writes,
        [vec![SD_LIST_DIR_COMMAND, 0, 0, 16, 4, b'd', b'a', b't', b'a']]
    );
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let first = result(&r.events);
    assert!(first.complete);
    assert_eq!(first.numbers, [0.0, 1.0]);
    assert_eq!(first.entries.len(), 16);
    assert_eq!(
        first.message,
        "SD listing of data: 16 entries from 0, more to come"
    );
    assert_eq!(first.entries[0].name, "DefaultTrial_1790927000");
    assert_eq!(first.entries[0].values(), [1.0, 0.0, 0.0, MODIFIED_MS]);
    let long = &first.entries[1];
    assert_eq!(long.name, "LongTrialName_".repeat(5)[..64]);
    assert!(long.name_truncated);

    let out = p.sd_list_directory("data", 16, r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    let rest = result(&r.events);
    assert_eq!(rest.numbers, [16.0, 0.0]);
    assert_eq!(
        rest.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["Trial_14", "Trial_15", "Trial_16"]
    );
    assert_eq!(rest.message, "SD listing of data: 3 entries from 16");

    // The card's root, its files with their sizes.
    let out = p.sd_list_directory("/", 0, r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    let root = result(&r.events);
    assert_eq!(root.entries.len(), 2);
    assert_eq!(root.entries[1].name, "sdlog.cfg");
    assert_eq!(root.entries[1].values(), [0.0, 0.0, 300.0, MODIFIED_MS]);

    // A path that is not there: the filesystem's own result.
    let out = p.sd_list_directory("nothing", 0, r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    let none = result(&r.events);
    assert!(!none.complete);
    assert_eq!(none.status, Some(5));
    assert_eq!(
        none.message,
        "SD listing of nothing: refused; the card's filesystem said FR_NO_PATH (5)"
    );
    assert!(none.entries.is_empty());
    assert_eq!(p.state(), State::Ready);
}

/// SD_FILE_STAT: a file's size and date, a directory as one; a file not there is FR_NO_FILE.
#[test]
fn a_files_details_are_its_size_and_date() {
    let (mut p, t, mut card) = ready("sd_file_info");
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_file_info(&path, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let res = result(&r.events);
    assert!(res.complete);
    assert_eq!(res.message, format!("SD file {}: 4096 bytes", path));
    assert_eq!(res.entries.len(), 1);
    assert_eq!(res.entries[0].name, path);
    assert_eq!(res.entries[0].values(), [0.0, 0.0, 4096.0, MODIFIED_MS]);

    let out = p.sd_file_info("data", r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    assert_eq!(result(&r.events).message, "SD file data: a directory");

    let out = p.sd_file_info("data/none", r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    let none = result(&r.events);
    assert!(!none.complete);
    assert_eq!(none.status, Some(4));
    assert!(none.entries.is_empty());
    assert_eq!(
        none.message,
        "SD file data/none: refused; the card's filesystem said FR_NO_FILE (4)"
    );
}

/// SD_DELETE: inside `data/` only; the firmware refuses anything else with bad arguments.
#[test]
fn a_file_is_deleted_only_inside_data() {
    let (mut p, t, mut card) = ready("sd_delete");
    let path = format!("{}/001", SESSION_DIR);
    let out = p.sd_delete(&path, t + 10);
    assert_eq!(out.writes[0][..2], [SD_DELETE_COMMAND, path.len() as u8]);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let res = result(&r.events);
    assert!(res.complete);
    assert_eq!(res.message, format!("SD delete of {}: deleted", path));
    assert!(!card.nodes.contains_key(&path));

    let out = p.sd_delete("sdlog.cfg", r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    let refused = result(&r.events);
    assert!(!refused.complete);
    assert_eq!(refused.status, Some(STATUS_BAD_ARGS));
    assert_eq!(
        refused.message,
        "SD delete of sdlog.cfg: refused; bad arguments: the path is missing or too long, or (to \
         delete) not inside data/"
    );
    assert!(card.nodes.contains_key("sdlog.cfg"));

    // A folder still holding something: the firmware's f_unlink refuses it.
    let out = p.sd_delete("data/DefaultTrial_1790927000", r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    let full = result(&r.events);
    assert_eq!(full.status, Some(7));
    assert_eq!(
        full.message,
        "SD delete of data/DefaultTrial_1790927000: refused; the card's filesystem said FR_DENIED (7)"
    );
}

/// While the device senses, logs or streams it refuses them all: one-shots with SD_FT_STATUS_BUSY,
/// a read with a DENIED window.
#[test]
fn a_busy_device_refuses_the_card() {
    let (mut p, t, mut card) = ready("sd_refused_while_busy");
    card.busy = true;
    let out = p.sd_free_space(t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let res = result(&r.events);
    assert_eq!(res.status, Some(STATUS_BUSY));
    assert_eq!(
        res.message,
        "SD free space: refused; the device is busy: it is sensing, logging or streaming"
    );

    let out = p.sd_download("sdlog.cfg", 0, r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    let res = result(&r.events);
    assert!(!res.complete);
    assert_eq!(res.status, Some(XFER_DENIED));
    assert_eq!(
        res.message,
        "SD download of sdlog.cfg: not finished at byte 0; denied: the device is busy, or the \
         path is bad"
    );
    assert_eq!(res.numbers, [0.0, 1.0, 0.0, 0.0]);
    assert_eq!(p.state(), State::Ready);
}

/// Unanswered, a one-shot fails the protocol, as any command from READY does; the free space waits
/// 20 s for the card to be mounted and read.
#[test]
fn a_one_shot_unanswered_fails_the_protocol() {
    let (mut p, t, mut card) = ready("sd_free_space_unanswered");
    card.silent.insert(SD_FREE_SPACE_COMMAND);
    let out = p.sd_free_space(t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let why = format!("no ACK to SD_FREE_SPACE within {} ms", FREE_SPACE_TIMEOUT_MS);
    let res = result(&r.events);
    assert!(!res.complete);
    assert_eq!(res.status, None);
    assert_eq!(res.message, format!("SD free space: not finished; {}", why));
    assert_eq!(r.end, t + 10 + FREE_SPACE_TIMEOUT_MS);
    assert_eq!(p.state(), State::Failed);
}

/// A path the firmware cannot take, and a device without the commands, are refused before
/// anything is sent: the result says why, and the link stays READY.
#[test]
fn what_the_device_cannot_take_is_not_sent() {
    let (mut p, t, _) = ready("sd_paths_refused");
    for (path, why) in [
        ("", "the path is 0 characters; the device takes 1 to 96"),
        (&"d".repeat(97)[..], "the path is 97 characters; the device takes 1 to 96"),
        ("data/dätä", "the path is not printable ASCII, which the device takes"),
    ] {
        let out = p.sd_file_info(path, t + 10);
        assert!(out.writes.is_empty());
        let res = result(&out.events);
        assert_eq!(res.message, format!("SD file {}: not sent; {}", path, why));
        assert_eq!(res.values(), [0.0, f64::from(SD_FILE_STAT_COMMAND), -1.0]);
    }
    let out = p.sd_download("", 0, t + 20);
    assert!(out.writes.is_empty());
    assert_eq!(result(&out.events).values(), [0.0, 196.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(p.state(), State::Ready);
}

/// Only a Shimmer3R on LogAndStream v1.01.011 or later: v1.01.009 and .010 corrupt the blocks,
/// earlier releases have no transfer, and a Shimmer3's firmware ignores the commands.
#[test]
fn only_a_shimmer3r_from_v1_01_011_transfers() {
    let mut p = Traced::new("sd_refused_on_shimmer3");
    let t = handshake(&mut p, SHIMMER3_SESSION, START_MS);
    let out = p.sd_list_directory("data", 0, t + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        result(&out.events).message,
        "SD listing of data: not sent; a Shimmer3 has no SD file transfer: its firmware ignores \
         the commands"
    );
    drop(p);

    let mut p = Traced::new("sd_refused_on_v1_01_010");
    let t = handshake_with(&mut p, shimmer3r_on((1, 1, 10)), START_MS);
    let out = p.sd_download("data/a", 0, t + 10);
    assert!(out.writes.is_empty());
    assert_eq!(
        result(&out.events).message,
        "SD download of data/a: not sent; LogAndStream v1.01.010 corrupts every block it \
         transfers; SD file transfer needs LogAndStream v1.01.011 or later"
    );
    assert_eq!(p.state(), State::Ready);
    drop(p);

    let mut p = Traced::untraced();
    let t = handshake_with(&mut p, shimmer3r_on((1, 1, 8)), START_MS);
    let out = p.sd_free_space(t + 10);
    assert_eq!(
        result(&out.events).message,
        "SD free space: not sent; LogAndStream v1.01.008 has no SD file transfer; it needs \
         LogAndStream v1.01.011 or later"
    );

    let mut p = Traced::untraced();
    let t = handshake_with(&mut p, shimmer3r_on((1, 1, 11)), START_MS);
    let out = p.sd_free_space(t + 10);
    assert_eq!(out.writes, [vec![SD_FREE_SPACE_COMMAND]]);
}

/// From READY only: while streaming, any of them is refused unsent, as the other calls are, with
/// no `SdResult` of its own, and the stream goes on (DEV-1694).
#[test]
fn the_card_is_reached_only_from_ready() {
    let (mut p, t, _) = ready("");
    p.start_streaming(t + 10);
    p.receive(&ack(), t + 30);
    assert_eq!(p.state(), State::Streaming);
    let out = p.sd_download("data/a", 0, t + 40);
    assert_refused_in_state(&out, "sd_download", State::Streaming);
    let out = p.sd_free_space(t + 50);
    assert_refused_in_state(&out, "sd_free_space", State::Streaming);
    assert_eq!(p.state(), State::Streaming);
}

// --- Downloads -----------------------------------------------------------------------------------

/// A file over one window, read to its end: two windows of 128 KiB asked in turn, each verified
/// block given as it came, TRANSFERRING meanwhile and READY after.
#[test]
fn a_file_is_downloaded_window_by_window() {
    let (mut p, t, mut card) = ready("sd_download_two_windows");
    let path = format!("{}/002", SESSION_DIR);
    let size = WINDOW_BYTES as usize + 1000;
    card.file(&path, size);
    let out = p.sd_download(&path, 0, t + 10);
    let mut first = vec![SD_FILE_READ_COMMAND, 0, 0, 0, 0];
    first.extend(WINDOW_BYTES.to_le_bytes());
    first.extend(BLOCK_BYTES.to_le_bytes());
    first.push(path.len() as u8);
    first.extend(path.as_bytes());
    assert_eq!(out.writes, [first]);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    assert_eq!(downloaded(&r.events, 0), content(size));
    let res = result(&r.events);
    assert!(res.complete);
    assert_eq!(res.status, Some(XFER_EOF));
    assert_eq!(res.numbers, [size as f64, 2.0, 0.0, 0.0]);
    assert_eq!(
        res.message,
        format!(
            "SD download of {}: {} bytes from byte 0, in 2 window(s), 0 re-read(s)",
            path, size
        )
    );
    assert_eq!(r.writes.len(), 2);
    assert_eq!(r.writes[1][1..5], WINDOW_BYTES.to_le_bytes());
    assert_eq!(states(&r.events), [State::Transferring, State::Ready]);
    assert!(discarded(&r.events).is_empty(), "{:?}", discarded(&r.events));
}

/// From an offset, to resume a file part held: only the rest comes.
#[test]
fn a_download_resumes_from_the_bytes_held() {
    let (mut p, t, mut card) = ready("sd_download_resumed");
    let path = format!("{}/001", SESSION_DIR);
    let out = p.sd_download(&path, 1000, t + 10);
    assert_eq!(out.writes[0][1..5], 1000u32.to_le_bytes());
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    assert_eq!(downloaded(&r.events, 1000), content(1500)[1000..]);
    let res = result(&r.events);
    assert!(res.complete);
    assert_eq!(res.numbers, [1500.0, 1.0, 0.0, 1000.0]);
}

/// A block that fails its CRC: the window is asked for again from the last byte held, and the old
/// window's frames that follow are not taken for the new one's.
#[test]
fn a_bad_block_is_asked_for_again() {
    let (mut p, t, mut card) = ready("sd_download_crc_reread");
    card.corrupt.insert((1, 2));
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    assert_eq!(downloaded(&r.events, 0), content(4096));
    let res = result(&r.events);
    assert!(res.complete);
    assert_eq!(res.numbers, [4096.0, 2.0, 1.0, 0.0]);
    assert_eq!(r.writes.len(), 2);
    assert_eq!(r.writes[1][1..5], 1024u32.to_le_bytes(), "from the bad block");
    assert!(discarded(&r.events).contains(&&*format!(
        "SD download of {}: a data frame failed its CRC; asked again from byte 1024",
        path
    )));
}

/// A block missing: the next one's sequence gives it away, and the window is asked for again.
#[test]
fn a_missing_block_is_asked_for_again() {
    let (mut p, t, mut card) = ready("sd_download_gap_reread");
    card.missing.insert((1, 3));
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    assert_eq!(downloaded(&r.events, 0), content(4096));
    assert_eq!(result(&r.events).numbers, [4096.0, 2.0, 1.0, 0.0]);
    assert!(discarded(&r.events).contains(&&*format!(
        "SD download of {}: block 4 came where 3 was due; asked again from byte 1536",
        path
    )));
}

/// A window that stops: after 6 s it is asked for again, which supersedes it. A frame of the old
/// window still on its way, and its SUPERSEDED status, are passed over.
#[test]
fn a_stalled_window_is_superseded() {
    let (mut p, t, mut card) = ready("sd_download_stall_superseded");
    card.stop_after.insert(1, 2);
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    assert_eq!(downloaded(&r.events, 0), content(4096));
    let res = result(&r.events);
    assert!(res.complete);
    assert_eq!(res.numbers, [4096.0, 2.0, 1.0, 0.0]);
    assert!(discarded(&r.events).contains(&&*format!(
        "SD download of {}: nothing came for {} ms; asked again from byte 1024",
        path, STALL_MS
    )));
}

/// The session of the last download's last window is remembered: a late frame of it at the start
/// of the next download is not taken for the new window's.
#[test]
fn the_last_downloads_late_frames_are_passed_over() {
    let (mut p, t, mut card) = ready("sd_download_late_frame");
    let path = format!("{}/001", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    assert!(result(&r.events).complete);
    card.leftover = Some(data_frame(card.session, 0, &[0x55; 16]));
    let out = p.sd_download(&path, 0, r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, is_result);
    assert_eq!(downloaded(&r.events, 0), content(1500));
    assert_eq!(result(&r.events).numbers, [1500.0, 1.0, 0.0, 0.0]);
}

/// Three re-reads in a row, and a fourth failure ends the download.
#[test]
fn a_download_gives_up_after_three_rereads_in_a_row() {
    let (mut p, t, mut card) = ready("sd_download_gives_up");
    for window in 1..=4 {
        card.corrupt.insert((window, 0));
    }
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let res = result(&r.events);
    assert!(!res.complete);
    assert_eq!(res.status, None);
    assert_eq!(res.numbers, [0.0, 4.0, 4.0, 0.0]);
    assert_eq!(
        res.message,
        format!(
            "SD download of {}: not finished; a data frame failed its CRC after 3 re-reads in a row",
            path
        )
    );
    assert_eq!(p.state(), State::Ready);
}

/// A file not on the card: the window says so.
#[test]
fn a_file_not_there_is_not_found() {
    let (mut p, t, mut card) = ready("sd_download_not_found");
    let out = p.sd_download("data/none", 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let res = result(&r.events);
    assert!(!res.complete);
    assert_eq!(res.status, Some(XFER_NOT_FOUND));
    assert_eq!(
        res.message,
        "SD download of data/none: not finished at byte 0; the file was not found"
    );
}

/// Docked mid-window: the status it pushes is reported, and the window ends SD_LOST at the byte
/// it reached, from which a later download can resume.
#[test]
fn a_device_docked_mid_download_loses_the_card() {
    let (mut p, t, mut card) = ready("sd_download_docked");
    card.docked_at = Some((1, 3));
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    assert_eq!(downloaded(&r.events, 0), content(1536));
    let res = result(&r.events);
    assert_eq!(res.status, Some(XFER_SD_LOST));
    assert_eq!(res.numbers, [1536.0, 1.0, 0.0, 0.0]);
    assert_eq!(
        res.message,
        format!(
            "SD download of {}: not finished at byte 1536; the card was lost: the device was \
             docked or put on USB",
            path
        )
    );
    let docked = r.events.iter().find_map(|e| match e {
        Event::Status(s) => Some(*s),
        _ => None,
    });
    assert!(docked.expect("the pushed status").docked);
}

/// SD_TRANSFER_ABORT: the window's HOST_ABORT status ends it; with none, the wait does.
#[test]
fn a_download_is_aborted() {
    let (mut p, t, mut card) = ready("sd_download_aborted");
    card.stop_after.insert(1, 3);
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, |e| matches!(e, Event::SdData { .. }));
    let out = p.sd_abort(r.end + 100);
    assert_eq!(out.writes, [vec![SD_TRANSFER_ABORT_COMMAND]]);
    let r = run(&mut p, &mut card, out, r.end + 100, is_result);
    let res = result(&r.events);
    assert!(!res.complete);
    assert_eq!(res.status, Some(XFER_HOST_ABORT));
    assert_eq!(res.numbers, [1536.0, 1.0, 0.0, 0.0]);
    assert_eq!(
        res.message,
        format!("SD download of {}: aborted by the host at byte 1536", path)
    );
    assert_eq!(p.state(), State::Ready);

    // No status frame: ended after the wait.
    card.stop_after.insert(2, 1);
    card.silent.insert(SD_TRANSFER_ABORT_COMMAND);
    let out = p.sd_download(&path, 0, r.end + 10);
    let r = run(&mut p, &mut card, out, r.end + 10, |e| matches!(e, Event::SdData { .. }));
    let abort_at = r.end + 100;
    let out = p.sd_abort(abort_at);
    let r = run(&mut p, &mut card, out, abort_at, is_result);
    let res = result(&r.events);
    assert_eq!(res.status, None);
    assert_eq!(r.end, abort_at + ABORT_WAIT_MS);
    assert_eq!(
        res.message,
        format!("SD download of {}: aborted by the host at byte 512", path)
    );
    assert_eq!(p.state(), State::Ready);
}

/// Each read passed in, one a millisecond from `at`: what each gave.
fn feed(p: &mut Traced, reads: Vec<Vec<u8>>, at: u64) -> Vec<Output> {
    reads
        .iter()
        .enumerate()
        .map(|(i, read)| p.receive(read, at + i as u64))
        .collect()
}

fn has_result(o: &Output) -> bool {
    o.events.iter().any(is_result)
}

/// The command after a download gets its own reply, nothing of the download's left over: a status
/// read, answered, and READY after it.
fn status_read_is_answered(p: &mut Traced, card: &mut Card, at: u64) {
    let out = p.read_status(at);
    assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
    let r = run(p, card, out, at, |e| matches!(e, Event::Status(_)));
    assert!(
        !r.events.iter().any(|e| matches!(e, Event::Error(_))),
        "{:?}",
        r.events
    );
    assert_eq!(p.state(), State::Ready);
}

/// A download of `000` (4096 bytes) stopped at its fourth block and aborted there: the protocol,
/// the card, the abort's write and when it was sent.
fn aborted_at_byte_1536(name: &str) -> (Traced, Card, Vec<u8>, u64) {
    let (mut p, t, mut card) = ready(name);
    card.stop_after.insert(1, 3);
    let out = p.sd_download(&format!("{}/000", SESSION_DIR), 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, |e| matches!(e, Event::SdData { .. }));
    let at = r.end + 100;
    let out = p.sd_abort(at);
    assert_eq!(out.writes, [vec![SD_TRANSFER_ABORT_COMMAND]]);
    (p, card, out.writes[0].clone(), at)
}

/// The device ACKs the abort on its command path and sends the window's HOST_ABORT frame from its
/// transfer task, so either can come first. The download ends on whichever comes second, and
/// until then the link is its own: a second abort sends nothing, and the next command's reply is
/// its own, not the abort's ACK (`ff` and its checksum, which a status read would take for its
/// own ACK and then fail on).
#[test]
fn an_abort_ends_on_its_ack_and_the_windows_status_in_either_order() {
    for (name, order) in [
        ("sd_download_aborted_ack_first", AckOrder::First),
        ("sd_download_aborted_ack_last", AckOrder::Last),
    ] {
        let (mut p, mut card, abort, at) = aborted_at_byte_1536(name);
        assert!(p.sd_abort(at + 1).writes.is_empty(), "{}: one abort", name);
        card.abort_ack = order;
        let reply = card.answer(&abort);
        assert_eq!(reply.len(), 2, "{}: an ACK and a status frame", name);
        let outs = feed(&mut p, reply, at + 20);
        assert!(!has_result(&outs[0]), "{}: not over before both have come", name);
        assert_eq!(p.state(), State::Ready, "{}", name);
        let res = result(&outs[1].events);
        assert!(!res.complete);
        assert_eq!(res.status, Some(XFER_HOST_ABORT));
        assert_eq!(res.numbers, [1536.0, 1.0, 0.0, 0.0]);
        assert_eq!(
            res.message,
            format!("SD download of {}/000: aborted by the host at byte 1536", SESSION_DIR)
        );
        assert!(outs.iter().all(|o| o.writes.is_empty()), "{}", name);
        status_read_is_answered(&mut p, &mut card, at + 30);
    }
}

/// Between the window's status frame and the abort's ACK the download is still TRANSFERRING, and
/// a second abort sends nothing.
#[test]
fn a_second_abort_while_the_ack_is_owed_sends_nothing() {
    let (mut p, mut card, abort, at) = aborted_at_byte_1536("");
    card.abort_ack = AckOrder::Last;
    let reply = card.answer(&abort);
    let status = p.receive(&reply[0], at + 20);
    assert!(!has_result(&status));
    assert_eq!(p.state(), State::Transferring);
    assert!(p.sd_abort(at + 21).writes.is_empty());
    let o = p.receive(&reply[1], at + 22);
    assert_eq!(result(&o.events).status, Some(XFER_HOST_ABORT));
    assert_eq!(p.state(), State::Ready);
}

/// The window's status frame and no ACK: the download ends with the frame's result once the
/// abort's wait is over.
#[test]
fn an_abort_never_acknowledged_ends_after_the_wait() {
    let (mut p, mut card, abort, at) = aborted_at_byte_1536("sd_download_abort_unacknowledged");
    card.abort_ack = AckOrder::Never;
    let r = run(&mut p, &mut card, Output { writes: vec![abort], ..Output::default() }, at, is_result);
    assert_eq!(r.end, at + ABORT_WAIT_MS);
    let res = result(&r.events);
    assert_eq!(res.status, Some(XFER_HOST_ABORT));
    assert_eq!(res.numbers, [1536.0, 1.0, 0.0, 0.0]);
    assert_eq!(p.state(), State::Ready);
    status_read_is_answered(&mut p, &mut card, r.end + 10);
}

/// An abort that crosses the window's last frame: the device sent the rest of the file and its
/// EOF frame before the abort reached it, and then, idle, only ACKs it. The file is complete,
/// and the ACK is still the download's.
#[test]
fn an_abort_that_crosses_the_end_of_the_file_still_takes_its_ack() {
    let (mut p, mut card, abort, at) = aborted_at_byte_1536("sd_download_abort_crosses_the_end");
    let s = card.session;
    let bytes = content(4096);
    let mut rest: Vec<Vec<u8>> = (3u16..8)
        .map(|seq| {
            let from = usize::from(seq) * 512;
            data_frame(s, seq, &bytes[from..from + 512])
        })
        .collect();
    rest.push(status_frame(s, XFER_EOF, 4096));
    card.queued_before_abort = Some(rest);
    card.abort_ack = AckOrder::Last;
    let outs = feed(&mut p, card.answer(&abort), at + 20);
    let (last, before) = outs.split_last().unwrap();
    assert!(!before.iter().any(has_result), "not over before the abort's ACK");
    let res = result(&last.events);
    assert!(res.complete);
    assert_eq!(res.status, Some(XFER_EOF));
    assert_eq!(res.numbers, [4096.0, 1.0, 0.0, 0.0]);
    let events: Vec<Event> = outs.into_iter().flat_map(|o| o.events).collect();
    assert_eq!(downloaded(&events, 1536), bytes[1536..]);
    assert_eq!(p.state(), State::Ready);
    status_read_is_answered(&mut p, &mut card, at + 40);
}

/// Each read at its time, the protocol's deadlines ticked in between as time passes: what each
/// read and each tick gave, in order.
fn feed_at(p: &mut Traced, reads: Vec<(u64, Vec<u8>)>) -> Vec<Output> {
    let mut outs = Vec::new();
    for (when, read) in reads {
        while let Some(d) = p.next_deadline() {
            if d > when {
                break;
            }
            outs.push(p.tick(d));
        }
        outs.push(p.receive(&read, when));
    }
    outs
}

/// The device has the rest of the window queued when the abort comes: a Shimmer3R keeps its
/// Bluetooth TX ring (32 KB) full during a window, and queues the window's HOST_ABORT frame and
/// the abort's ACK behind what is in it. Over a slow link the ring takes longer than the abort's
/// wait to drain. While the window's frames keep coming, the download waits for them, and ends
/// on the frame and the ACK; the next command's reply is its own.
#[test]
fn an_abort_waits_while_the_window_drains() {
    let (mut p, mut card, _abort, at) = aborted_at_byte_1536("sd_download_abort_drains_slowly");
    let s = card.session;
    let bytes = content(4096);
    let block = |seq: u16| {
        let from = usize::from(seq) * 512;
        data_frame(s, seq, &bytes[from..from + 512])
    };
    // A block every 700 ms: the last of them 2.1 s after the abort, past its wait from the abort.
    let reads = vec![
        (at + 700, block(3)),
        (at + 1400, block(4)),
        (at + 2100, block(5)),
        (at + 2150, status_frame(s, XFER_HOST_ABORT, 3072)),
        (at + 2160, ack()),
    ];
    let outs = feed_at(&mut p, reads);
    let (last, before) = outs.split_last().unwrap();
    assert!(!before.iter().any(has_result), "not over while the window drains");
    let res = result(&last.events);
    assert!(!res.complete);
    assert_eq!(res.status, Some(XFER_HOST_ABORT));
    assert_eq!(res.numbers, [3072.0, 1.0, 0.0, 0.0]);
    let events: Vec<Event> = outs.into_iter().flat_map(|o| o.events).collect();
    assert_eq!(downloaded(&events, 1536), bytes[1536..3072]);
    assert!(discarded(&events).is_empty(), "{:?}", discarded(&events));
    assert_eq!(p.state(), State::Ready);
    status_read_is_answered(&mut p, &mut card, at + 2200);
}

/// A window whose frames never stop coming after the abort: the download ends `ABORT_MAX_MS`
/// after the abort, with the bytes delivered by then.
#[test]
fn an_abort_waits_at_most_its_longest_wait() {
    let (mut p, t, mut card) = ready("sd_download_abort_wait_capped");
    let path = format!("{}/002", SESSION_DIR);
    card.file(&path, 64 * 512);
    card.stop_after.insert(1, 3);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, |e| matches!(e, Event::SdData { .. }));
    let at = r.end + 100;
    assert_eq!(p.sd_abort(at).writes, [vec![SD_TRANSFER_ABORT_COMMAND]]);
    let s = card.session;
    let bytes = content(64 * 512);
    // A block every 900 ms, on past the longest wait.
    let reads: Vec<(u64, Vec<u8>)> = (3u16..25)
        .map(|seq| {
            let from = usize::from(seq) * 512;
            (at + 900 * u64::from(seq - 2), data_frame(s, seq, &bytes[from..from + 512]))
        })
        .collect();
    let outs = feed_at(&mut p, reads);
    assert!(!outs.iter().any(has_result), "not over while the window's frames come");
    assert_eq!(p.next_deadline(), Some(at + ABORT_MAX_MS));
    let o = p.tick(at + ABORT_MAX_MS);
    let res = result(&o.events);
    assert_eq!(res.status, None);
    assert_eq!(res.numbers, [12800.0, 1.0, 0.0, 0.0]);
    assert_eq!(
        res.message,
        format!("SD download of {}: aborted by the host at byte 12800", path)
    );
    assert_eq!(p.state(), State::Ready);
}

/// A frame that fails its CRC once the abort is sent is not asked for again: a read then would
/// start the window again on a device that has stopped it.
#[test]
fn a_bad_frame_while_aborting_is_not_asked_for_again() {
    let (mut p, mut card, abort, at) = aborted_at_byte_1536("sd_download_bad_frame_while_aborting");
    let s = card.session;
    let mut bad = data_frame(s, 3, &content(4096)[1536..2048]);
    bad[9] ^= 0x01;
    card.queued_before_abort = Some(vec![bad, status_frame(s, XFER_HOST_ABORT, 1536)]);
    let r = run(&mut p, &mut card, Output { writes: vec![abort], ..Output::default() }, at, is_result);
    assert_eq!(r.writes, [vec![SD_TRANSFER_ABORT_COMMAND]], "no read after the abort");
    assert!(discarded(&r.events).contains(&&*format!(
        "SD download of {}/000: a data frame failed its CRC; not asked again, the download being \
         aborted",
        SESSION_DIR
    )));
    let res = result(&r.events);
    assert_eq!(res.status, Some(XFER_HOST_ABORT));
    assert_eq!(res.numbers, [1536.0, 1.0, 0.0, 0.0]);
    status_read_is_answered(&mut p, &mut card, r.end + 10);
}

/// The fourth block, sent before the abort reached the device and damaged on the way, with a 0xFF
/// among its bytes as a file's have, then the window's HOST_ABORT frame.
fn a_bad_frame_with_a_0xff_then_host_abort(card: &Card) -> Vec<Vec<u8>> {
    let s = card.session;
    let mut payload = content(4096)[1536..2048].to_vec();
    payload[100] = 0xFF;
    payload[101] = 0x00;
    let mut bad = data_frame(s, 3, &payload);
    bad[9] ^= 0x01;
    vec![bad, status_frame(s, XFER_HOST_ABORT, 1536)]
}

/// A frame that fails its CRC while aborting is passed over a byte at a time. With the link's
/// checksum on, a 0xFF in it is not the abort's ACK, which comes with its own checksum: the
/// download ends on the ACK after the frames, not before it.
#[test]
fn a_0xff_in_a_bad_frame_is_not_the_aborts_ack() {
    let (mut p, mut card, abort, at) = aborted_at_byte_1536("");
    card.queued_before_abort = Some(a_bad_frame_with_a_0xff_then_host_abort(&card));
    card.abort_ack = AckOrder::Last;
    let reply = card.answer(&abort);
    assert_eq!(reply.len(), 3, "the bad frame, the status frame and the ACK");
    let outs = feed(&mut p, reply, at + 20);
    let (last, before) = outs.split_last().unwrap();
    assert!(
        !before.iter().any(has_result),
        "ended before the abort's ACK: {:?}",
        before.iter().flat_map(|o| o.events.clone()).collect::<Vec<_>>()
    );
    let res = result(&last.events);
    assert_eq!(res.status, Some(XFER_HOST_ABORT));
    assert_eq!(res.numbers, [1536.0, 1.0, 0.0, 0.0]);
    assert_eq!(p.state(), State::Ready);
    status_read_is_answered(&mut p, &mut card, at + 30);
}

/// The same as a host sees it, sending a status read as soon as the download's result comes: the
/// read gets its own reply, not the abort's ACK, which a 0xFF in the bad frame had been taken for.
#[test]
fn a_0xff_in_a_bad_frame_leaves_the_next_command_its_own_reply() {
    let (mut p, mut card, abort, at) = aborted_at_byte_1536("");
    card.queued_before_abort = Some(a_bad_frame_with_a_0xff_then_host_abort(&card));
    card.abort_ack = AckOrder::Last;
    let mut events = Vec::new();
    let mut asked = false;
    let mut t = at + 20;
    for read in card.answer(&abort) {
        let o = p.receive(&read, t);
        let ended = has_result(&o);
        events.extend(o.events);
        if ended && !asked {
            let out = p.read_status(t);
            assert_eq!(out.writes, [vec![GET_STATUS_COMMAND]]);
            events.extend(out.events);
            asked = true;
        }
        t += 1;
    }
    assert!(asked, "the download ended");
    for read in card.answer(&[GET_STATUS_COMMAND]) {
        events.extend(p.receive(&read, t + 20).events);
    }
    assert!(!events.iter().any(|e| matches!(e, Event::Error(_))), "{:?}", events);
    assert!(events.iter().any(|e| matches!(e, Event::Status(_))), "{:?}", events);
    assert_eq!(p.state(), State::Ready);
}

/// A status the device pushes (docked) between the window's status frame and the abort's late
/// ACK comes with its ACK prefix, `ff 8a 71`, as the firmware sends it: reported, and not taken
/// for the abort's ACK.
#[test]
fn a_status_pushed_while_aborting_is_not_the_aborts_ack() {
    let (mut p, mut card, abort, at) = aborted_at_byte_1536("");
    card.abort_ack = AckOrder::Last;
    let mut reply = card.answer(&abort);
    assert_eq!(reply.len(), 2, "a status frame and an ACK");
    reply.insert(1, pushed_status(IDLE | DOCKED));
    let outs = feed(&mut p, reply, at + 20);
    let (last, before) = outs.split_last().unwrap();
    assert!(
        !before.iter().any(has_result),
        "the pushed status taken for the abort's ACK: {:?}",
        before.iter().flat_map(|o| o.events.clone()).collect::<Vec<_>>()
    );
    assert!(
        outs[1].events.iter().any(|e| matches!(e, Event::Status(s) if s.docked)),
        "{:?}",
        outs[1].events
    );
    assert_eq!(result(&last.events).status, Some(XFER_HOST_ABORT));
    assert_eq!(p.state(), State::Ready);
    status_read_is_answered(&mut p, &mut card, at + 30);
}

/// A status the device pushes mid-window, with its ACK prefix and the link's checksum as the
/// firmware sends it, is reported, and none of its bytes taken for an ACK or dropped.
#[test]
fn a_status_pushed_mid_download_is_reported() {
    let (mut p, t, mut card) = ready("");
    card.stop_after.insert(1, 3);
    let out = p.sd_download(&format!("{}/000", SESSION_DIR), 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, |e| matches!(e, Event::SdData { .. }));
    let o = p.receive(&pushed_status(IDLE | DOCKED), r.end + 50);
    assert!(
        o.events.iter().any(|e| matches!(e, Event::Status(s) if s.docked)),
        "{:?}",
        o.events
    );
    assert!(discarded(&o.events).is_empty(), "{:?}", discarded(&o.events));
    assert_eq!(p.state(), State::Transferring);
}

/// A read the download sends itself (the second window's) ACKed after its window's frames: the
/// download ends on the ACK, not on the EOF frame before it.
#[test]
fn a_reads_ack_after_its_window_is_still_the_downloads() {
    let (mut p, t, mut card) = ready("sd_download_read_ack_after_the_window");
    let path = format!("{}/002", SESSION_DIR);
    let size = WINDOW_BYTES as usize + 1000;
    card.file(&path, size);
    card.late_read_ack.insert(2);
    let out = p.sd_download(&path, 0, t + 10);
    let first = feed(&mut p, card.answer(&out.writes[0]), t + 30);
    let read = first.last().unwrap().writes.clone();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0][0], SD_FILE_READ_COMMAND);
    let at = t + 30 + first.len() as u64 + 20;
    let second = feed(&mut p, card.answer(&read[0]), at);
    let (last, before) = second.split_last().unwrap();
    assert!(!before.iter().any(has_result), "not over before the read's ACK");
    let res = result(&last.events);
    assert!(res.complete);
    assert_eq!(res.numbers, [size as f64, 2.0, 0.0, 0.0]);
    let events: Vec<Event> = first.into_iter().chain(second).flat_map(|o| o.events).collect();
    assert_eq!(downloaded(&events, 0), content(size));
    assert!(discarded(&events).is_empty(), "{:?}", discarded(&events));
    status_read_is_answered(&mut p, &mut card, at + 300);
}

/// The first read waits for a command in flight (a status read) to be answered, as any command
/// does; aborted before it is sent, it ends at once and nothing reaches the device.
#[test]
fn the_first_read_waits_for_the_link() {
    let (mut p, t, mut card) = ready("sd_download_waits_for_the_link");
    let status = p.read_status(t + 10);
    assert_eq!(status.writes, [vec![GET_STATUS_COMMAND]]);
    let path = format!("{}/001", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 11);
    assert!(out.writes.is_empty(), "queued behind the status read");
    assert_eq!(p.state(), State::Transferring);
    let r = run(&mut p, &mut card, status, t + 10, is_result);
    assert_eq!(r.writes[0], [GET_STATUS_COMMAND]);
    assert_eq!(r.writes[1][0], SD_FILE_READ_COMMAND);
    assert!(r.events.iter().any(|e| matches!(e, Event::Status(_))));
    assert_eq!(downloaded(&r.events, 0), content(1500));
    assert!(result(&r.events).complete);

    let status = p.read_status(r.end + 10);
    p.sd_download(&path, 0, r.end + 11);
    let out = p.sd_abort(r.end + 12);
    assert!(out.writes.is_empty());
    let res = result(&out.events);
    assert_eq!(
        res.message,
        format!("SD download of {}: aborted by the host at byte 0", path)
    );
    assert_eq!(res.numbers, [0.0, 1.0, 0.0, 0.0]);
    assert_eq!(p.state(), State::Ready);
    let r = run(&mut p, &mut card, status, r.end + 10, |e| matches!(e, Event::Status(_)));
    assert_eq!(r.writes, [vec![GET_STATUS_COMMAND]]);
}

/// The first read unacknowledged: the download ends unfinished and the link is READY, as a
/// factory test's start unacknowledged leaves it.
#[test]
fn a_download_unacknowledged_ends_unfinished() {
    let (mut p, t, mut card) = ready("sd_download_unanswered");
    card.silent.insert(SD_FILE_READ_COMMAND);
    let out = p.sd_download("data/a", 0, t + 10);
    assert_eq!(p.next_deadline(), Some(t + 10 + COMMAND_TIMEOUT_MS));
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let res = result(&r.events);
    assert_eq!(
        res.message,
        format!(
            "SD download of data/a: not finished; no ACK to SD_FILE_READ within {} ms",
            COMMAND_TIMEOUT_MS
        )
    );
    assert_eq!(p.state(), State::Ready);
    // READY from the timeout on, and at once due its status read.
    assert_eq!(r.writes[1], [GET_STATUS_COMMAND]);
}

/// The link lost mid-download: the download ends unfinished at the byte it reached, then
/// DISCONNECTED.
#[test]
fn a_download_ends_when_the_link_is_lost() {
    let (mut p, t, mut card) = ready("sd_download_link_lost");
    card.stop_after.insert(1, 2);
    let path = format!("{}/000", SESSION_DIR);
    let out = p.sd_download(&path, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, |e| matches!(e, Event::SdData { .. }));
    let out = p.link_lost("the device went out of range", r.end + 100);
    let res = result(&out.events);
    assert_eq!(
        res.message,
        format!("SD download of {}: not finished; the link was lost", path)
    );
    assert_eq!(res.numbers, [1024.0, 1.0, 0.0, 0.0]);
    assert_eq!(p.state(), State::Disconnected);
}

/// Where a downloaded file goes for Consensys: under the import's time and the device's MAC.
#[test]
fn a_backup_path_is_under_the_devices_mac() {
    let (mut p, t, _) = ready("sd_backup_path");
    let path = format!("{}/000", SESSION_DIR);
    let mac: String = p
        .mac_address(t + 5)
        .expect("the recorded MAC")
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect::<String>()
        .to_lowercase();
    assert_eq!(mac.len(), 12);
    let expected = format!("2026-11-03_14.25.01/{}/{}", mac, path);
    assert_eq!(p.sd_backup_path(&path, "2026-11-03_14.25.01", t + 10), expected);
    assert_eq!(
        p.sd_backup_path(&format!("/{}", path), "2026-11-03_14.25.01", t + 20),
        expected
    );
}

/// A device that is not what it says can name entries no FAT card holds (`..`, a name with a `/`,
/// a `\` or a `:`). The listing keeps them, so that it pages as the card does, but flags each as
/// one that cannot be opened by its name, as a name cut at 64 characters is; a download or a delete
/// of a path that would leave the host's folder is not sent; and it has no backup path. So a host
/// never writes a file outside the folder it chose.
#[test]
fn a_path_that_would_leave_the_hosts_folder_is_refused() {
    let (mut p, t, mut card) = ready("sd_host_paths_refused");
    card.odd_names = vec![
        (SESSION_DIR, b".."),
        (SESSION_DIR, b"../../x"),
        (SESSION_DIR, br"..\..\x"),
        (SESSION_DIR, b"C:x"),
    ];
    let out = p.sd_list_directory(SESSION_DIR, 0, t + 10);
    let r = run(&mut p, &mut card, out, t + 10, is_result);
    let listing = result(&r.events);
    assert!(listing.complete);
    let flagged: Vec<(&str, bool)> = listing
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.name_truncated))
        .collect();
    assert_eq!(
        flagged,
        [
            ("000", false),
            ("001", false),
            ("..", true),
            ("../../x", true),
            (r"..\..\x", true),
            ("C:x", true),
        ]
    );
    assert_eq!(listing.entries[2].values(), [0.0, 1.0, 10.0, MODIFIED_MS]);

    let mut at = r.end;
    for path in ["data/../../x", "../x", r"data/..\..\x", "C:/x", "data//000"] {
        at += 10;
        let out = p.sd_download(path, 0, at);
        assert!(out.writes.is_empty(), "{}", path);
        let res = result(&out.events);
        assert!(!res.complete);
        assert!(
            res.message.starts_with(&format!("SD download of {}: not sent; not a path on the host: ", path)),
            "{}",
            res.message
        );
        at += 10;
        let out = p.sd_delete(path, at);
        assert!(out.writes.is_empty(), "{}", path);
        assert!(result(&out.events)
            .message
            .contains("not sent; not a path on the host: "));
        at += 10;
        assert_eq!(p.sd_backup_path(path, "2026-11-03_14.25.01", at), "", "{}", path);
    }
    assert_eq!(
        result(&p.sd_download("data/../x", 0, at + 10).events).message,
        "SD download of data/../x: not sent; not a path on the host: `..` would leave the folder it is in"
    );
    assert_eq!(p.state(), State::Ready);
}

/// The card's replies cut anywhere, as a serial port delivers them (reads of 1 or 3 bytes) or a
/// BLE link in 20-byte notifications: every call ends as it does when each frame comes whole. The
/// free space, a listing over two pages, a refusal, a download with a block that fails its CRC,
/// and a delete.
#[allow(clippy::type_complexity)]
#[test]
fn how_the_reads_cut_the_replies_makes_no_difference() {
    let path = format!("{}/000", SESSION_DIR);
    let calls: [&dyn Fn(&mut Traced, u64) -> Output; 6] = [
        &|p, t| p.sd_free_space(t),
        &|p, t| p.sd_list_directory("data", 0, t),
        &|p, t| p.sd_list_directory("data", 16, t),
        &|p, t| p.sd_file_info("data/none", t),
        &|p, t| p.sd_download(&path, 0, t),
        &|p, t| p.sd_delete(&path, t),
    ];
    let all = |cut: Option<usize>| {
        let (mut p, mut t, mut card) = ready("");
        card.cut = cut;
        card.corrupt.insert((1, 2));
        let mut events = Vec::new();
        for call in &calls {
            let out = call(&mut p, t + 10);
            let r = run(&mut p, &mut card, out, t + 10, is_result);
            t = r.end;
            events.extend(r.events);
        }
        assert_eq!(p.state(), State::Ready);
        events
    };
    let whole = all(None);
    assert_eq!(downloaded(&whole, 0), content(4096));
    for n in [1, 3, 20] {
        assert_eq!(all(Some(n)), whole, "in reads of {} bytes", n);
    }
}

// --- The codecs' known answers --------------------------------------------------------------------

/// The codecs' known answers: the CRC's (the firmware's own self-test vectors,
/// `CRC/shimmer_crc.c`), a read command's layout, a listing's entries and dates, and the Consensys
/// layout, MAC given in each form it takes, and without one.
#[test]
fn the_codecs_give_their_known_answers() {
    use shimmer_host_core::logandstream::sd_transfer::{
        backup_path, fat_time_ms, one_shot_result, read_command,
    };

    for (n, expected) in [(8u8, 0x48AAu16), (9, 0x2A5D), (10, 0x8B17), (11, 0x794E)] {
        let bytes: Vec<u8> = (1..=n).collect();
        assert_eq!(crc(&bytes), expected.to_le_bytes(), "{} bytes", n);
    }

    let cmd = read_command("data/t/000", 0x0102_0304, 0x0002_0000, 512);
    assert_eq!(cmd[0], SD_FILE_READ_COMMAND);
    assert_eq!(cmd[1..5], [0x04, 0x03, 0x02, 0x01]);
    assert_eq!(cmd[5..9], [0x00, 0x00, 0x02, 0x00]);
    assert_eq!(cmd[9..11], [0x00, 0x02]);
    assert_eq!(cmd[11], 10);
    assert_eq!(cmd.len(), 12 + 10);

    // Its listing: Trial_123, a directory, then 000, 4096 bytes, of 2026-08-18 13:37:00.
    let (fdate, ftime) = ((46u16 << 9) | (8 << 5) | 18, (13u16 << 11) | (37 << 5));
    let mut entries = vec![0x01];
    entries.extend(0u32.to_le_bytes());
    entries.extend([0, 0, 0, 0, 9]);
    entries.extend(b"Trial_123");
    entries.push(0x00);
    entries.extend(4096u32.to_le_bytes());
    entries.extend(fdate.to_le_bytes());
    entries.extend(ftime.to_le_bytes());
    entries.push(3);
    entries.extend(b"000");
    let mut payload = vec![0x00];
    payload.extend(2u16.to_le_bytes());
    payload.extend((entries.len() as u16).to_le_bytes());
    payload.extend([2, 1]);
    payload.extend(&entries);
    let page = one_shot_result(
        &shimmer_host_core::logandstream::sd_transfer::list_command("data", 2),
        &payload,
    );
    assert!(page.complete);
    assert_eq!(page.numbers, [2.0, 1.0]);
    assert_eq!(page.entries[0].name, "Trial_123");
    assert!(page.entries[0].directory);
    assert_eq!(page.entries[0].modified_ms, 0, "unset");
    assert_eq!(page.entries[1].name, "000");
    assert_eq!(page.entries[1].size, 4096);
    assert_eq!(page.entries[1].modified_ms, 1_787_060_220_000);
    assert_eq!(fat_time_ms(fdate, ftime), 1_787_060_220_000);
    // 2024-01-01, as its unset-timestamp test reads one.
    assert_eq!(fat_time_ms((44 << 9) | (1 << 5) | 1, 0), 1_704_067_200_000);

    let session = "data/RN4678_v1_23_1669669660/RN4678_v1_00-000";
    for mac in ["E8EB1B9767A0", "e8:eb:1b:97:67:a0", "e8-eb-1b-97-67-a0"] {
        assert_eq!(
            backup_path(session, Some(mac), "2022-11-29_10.36.45"),
            Some(format!("2022-11-29_10.36.45/e8eb1b9767a0/{}", session))
        );
    }
    for mac in [Some("e8eb1b9767"), Some("(unavailable)"), None] {
        assert_eq!(
            backup_path("data/sync_1750856068/Shimmer_5AA4-002", mac, "2025-06-25_15.30.36").as_deref(),
            Some("2025-06-25_15.30.36/Shimmer_5AA4/data/sync_1750856068/Shimmer_5AA4-002")
        );
    }
    assert_eq!(
        backup_path("data/sync_1750856068/Shimmer_5AA4-002/001", None, "S").as_deref(),
        Some("S/Shimmer_5AA4/data/sync_1750856068/Shimmer_5AA4-002/001"),
        "a file's path names its session folder too"
    );
    assert_eq!(
        backup_path("data/oddly_named", None, "S").as_deref(),
        Some("S/Unknown_Shimmer/data/oddly_named")
    );
}

// --- The Capture apps' SD card view ----------------------------------------------------------------

/// What the Capture apps do in their SD card view (bindings/CAPTURE.md), against a card whose
/// session holds two real logged files, so that the recorded sensor answers the apps: the free space
/// and the root; down to the session, `data` in two pages; both files downloaded, each read whole by
/// `SdDataFile`; then each deleted, and the session's folder and the trial's, left empty, after
/// them.
#[test]
fn the_capture_apps_browse_download_and_delete() {
    use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

    let (mut p, mut t, mut card) = ready("sd_card_browsed");
    let trial = "data/DefaultTrial_1790927000";
    let files = [
        (format!("{}/000", SESSION_DIR), repo_bytes("tests/data/sd/shimmer3r_bmp390_gsr.bin")[..3000].to_vec()),
        (format!("{}/001", SESSION_DIR), repo_bytes("tests/data/sd/shimmer3r_exg_24bit.bin")[..2500].to_vec()),
    ];
    for (path, bytes) in &files {
        card.put(path, bytes.clone());
    }
    let call = |p: &mut Traced, card: &mut Card, t: &mut u64, f: &dyn Fn(&mut Traced, u64) -> Output| {
        let out = f(p, *t + 10);
        let r = run(p, card, out, *t + 10, is_result);
        *t = r.end;
        r.events
    };

    let free = call(&mut p, &mut card, &mut t, &|p, t| p.sd_free_space(t));
    assert!(result(&free).complete);
    let root = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory("/", 0, t));
    assert_eq!(result(&root).entries.len(), 2);
    let first = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory("data", 0, t));
    assert_eq!(result(&first).numbers, [0.0, 1.0]);
    let rest = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory("data", 16, t));
    assert_eq!(result(&rest).entries.len(), 3);
    let trial_list = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(trial, 0, t));
    assert_eq!(result(&trial_list).entries[0].name, "Shimmer_2F31-000");
    let session = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(SESSION_DIR, 0, t));
    let names: Vec<String> = result(&session).entries.iter().map(|e| e.name.clone()).collect();
    assert_eq!(names, ["000", "001"]);

    for (path, bytes) in &files {
        let events = call(&mut p, &mut card, &mut t, &|p, t| p.sd_download(path, 0, t));
        assert!(result(&events).complete);
        let got = downloaded(&events, 0);
        assert_eq!(&got, bytes);
        let mut f = SdDataFile::new();
        let mut read = f.receive(&got);
        read.extend(f.finish());
        assert!(!read.iter().any(|e| matches!(e, Event::Error(_))), "{} reads: {:?}", path, read);
        assert!(f.records() > 0);
    }

    for path in [files[0].0.as_str(), files[1].0.as_str(), SESSION_DIR, trial] {
        let events = call(&mut p, &mut card, &mut t, &|p, t| p.sd_delete(path, t));
        assert!(result(&events).complete, "{}", path);
    }
    assert!(!card.nodes.contains_key(trial));
    assert_eq!(p.state(), State::Ready);
}

// --- The files written beside a data file, in the Capture apps' SD card view -----------------------

/// The trial and the session the Capture apps download with their companions: a trial folder
/// that sd_card_browsed's listing of `data` gives and that trace never opens.
const COMPANION_TRIAL: &str = "data/Trial_00";
const COMPANION_SESSION: &str = "data/Trial_00/Shimmer_2F31-000";

/// A data file's companions on the card, in the library's order of kinds and extensions: the
/// event file, then the WAV and the fingerprint file (`sd_transfer::companion_path`).
fn companions_of(data_path: &str) -> Vec<String> {
    use shimmer_host_core::logandstream::sd_transfer::{companion_path, COMPANION_KINDS};
    COMPANION_KINDS
        .iter()
        .flat_map(|kind| {
            let extensions: Vec<&str> = if kind.extensions.is_empty() {
                vec![""]
            } else {
                kind.extensions.to_vec()
            };
            extensions
                .into_iter()
                .map(move |e| companion_path(data_path, kind, e).expect("a data path"))
        })
        .collect()
}

/// The folder a path is in.
fn folder_of(path: &str) -> String {
    path.rsplit_once('/').map_or("", |(d, _)| d).to_string()
}

/// A closed WAV of `samples` samples beside data file `number`, and its fingerprint file: two
/// chunks, three landmarks, as `Audio/shimmer_audio_file.c` packs them.
fn audio_files(number: u16, samples: u32) -> (Vec<u8>, Vec<u8>) {
    let info = Info {
        file_index: number,
        samples,
        // 16000 samples a second, 32768 ticks.
        last_sample_ticks: sample().first_sample_ticks + u64::from(samples) * 2048 / 1000,
        silence_samples: 0,
        ..sample()
    };
    let mut wav = wav_header(&info);
    wav.extend(content(2 * samples as usize));
    let mut afp = fp_header(&info, 2, 100_000 + 2 * 131_072, 3, 1);
    afp.extend(chunk_header(0, 100_000, 2));
    afp.extend(record(1, 10, 12, 3));
    afp.extend(record(2, 20, 25, 4));
    afp.extend(chunk_header(2, 100_000 + 2 * 131_072, 1));
    afp.extend(record(300, 30, 31, 5));
    (wav, afp)
}

/// What the Capture apps add to sd_card_browsed's in their SD card view (bindings/CAPTURE.md) for
/// the files written beside a data file, which their recorded sensor answers from this trace,
/// after that one in its list. The device is the recorded Shimmer3R on LogAndStream v1.01.026, as
/// events_and_audio_view makes it, and has said yes to both probes; its card is sd_card_browsed's
/// with the `events/` and `audio/` trees the firmware writes beside it, and its session counter
/// carries on from that trace's two reads.
///
/// - With Consensys backup layout on (sd_card_browsed's download of
///   `data/DefaultTrial_1790927000/Shimmer_2F31-000`): before its two files are downloaded, the
///   session's folder under `events/` is listed, two event files, and under `audio/`, which the
///   card does not have (FR_NO_PATH): no audio, and not a failure. Nothing more is asked: the two
///   event files stay on the card, and that trace's deletes leave `events/` alone.
/// - With it off: `data/Trial_00` and its session listed; the session's folder under `events/`
///   and `audio/` listed; each data file downloaded, then its event file, WAV and fingerprint
///   file, each read whole by the library's parser for its kind; then the eight deleted in that
///   order, then the session's folder under `data/`, `events/` and `audio/`, and the trial's
///   under `data/`: each folder that what was listed shows empty, deepest first.
#[test]
fn the_capture_apps_download_a_session_with_the_files_written_beside_it() {
    use shimmer_host_core::logandstream::audio::{AudioFingerprintFile, AudioWavHeader};
    use shimmer_host_core::logandstream::event_channel::{EventFile, FEATURE_EVENT_STREAM};
    use shimmer_host_core::logandstream::sd_data_file::SdDataFile;

    let entries = shimmer3r_on((1, 1, 26));
    let mut p = Traced::new("sd_card_companions");
    let mut t = handshake_with(&mut p, entries.clone(), START_MS);
    let mut card = Card::answering(entries);
    card.roots = &["data", "events", "audio"];
    card.event_channel = true;
    card.session = 0x42;

    // sd_card_browsed's session, with an event file beside each data file and no audio.
    let logged = [
        repo_bytes("tests/data/sd/shimmer3r_bmp390_gsr.bin")[..3000].to_vec(),
        repo_bytes("tests/data/sd/shimmer3r_exg_24bit.bin")[..2500].to_vec(),
    ];
    for (name, bytes) in ["000", "001"].iter().zip(&logged) {
        let path = format!("{}/{}", SESSION_DIR, name);
        card.put(&path, bytes.clone());
        let event_file = &companions_of(&path)[0];
        card.folder(&folder_of(event_file));
        card.put(event_file, worked_event_file());
    }
    // The session downloaded with its companions: all three beside each data file.
    card.folder(COMPANION_SESSION);
    let mut held = Vec::new();
    for (number, bytes) in logged.iter().enumerate() {
        let path = format!("{}/{:03}", COMPANION_SESSION, number);
        let (wav, afp) = audio_files(number as u16, 100 + 50 * number as u32);
        let companions = companions_of(&path);
        held.push((path, bytes.clone()));
        for (companion, bytes) in companions.into_iter().zip([worked_event_file(), wav, afp]) {
            card.folder(&folder_of(&companion));
            held.push((companion, bytes));
        }
    }
    for (path, bytes) in &held {
        card.put(path, bytes.clone());
    }

    let call = |p: &mut Traced, card: &mut Card, t: &mut u64, f: &dyn Fn(&mut Traced, u64) -> Output| {
        let out = f(p, *t + 10);
        let r = run(p, card, out, *t + 10, is_result);
        *t = r.end;
        r.events
    };
    let names = |events: &[Event]| -> Vec<String> {
        result(events).entries.iter().map(|e| e.name.clone()).collect()
    };

    // The two probes, as the event markers and audio view asks them: both yes.
    let out = p.probe_audio(t + 10);
    assert!(out.writes.is_empty(), "{:?}", out.writes);
    let out = p.probe_event_channel(t + 20);
    assert_eq!(out.writes, [vec![SET_FEATURE_COMMAND, FEATURE_EVENT_STREAM, 0]]);
    let probed = |e: &Event| matches!(e, Event::EventStreamResult { complete: true, .. });
    t = run(&mut p, &mut card, out, t + 20, probed).end;
    assert_eq!(p.audio_query(t + 10), Some(true));
    assert_eq!(p.event_channel_query(t + 10), Some(true));
    t += 10;

    // Backup layout on: sd_card_browsed's session's companions listed, to say how many stay.
    let beside = companions_of(&format!("{}/000", SESSION_DIR));
    let (events_folder, audio_folder) = (folder_of(&beside[0]), folder_of(&beside[1]));
    assert_eq!(events_folder, "events/DefaultTrial_1790927000/Shimmer_2F31-000");
    let listed = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(&events_folder, 0, t));
    assert_eq!(names(&listed), ["000", "001"]);
    let listed = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(&audio_folder, 0, t));
    let none = result(&listed);
    assert!(!none.complete);
    assert_eq!(none.status, Some(5), "FR_NO_PATH: {}", none.message);

    // Backup layout off: down to the session, then its companions' folders listed.
    let trial = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(COMPANION_TRIAL, 0, t));
    assert_eq!(names(&trial), ["Shimmer_2F31-000"]);
    let session = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(COMPANION_SESSION, 0, t));
    assert_eq!(names(&session), ["000", "001"]);
    let beside = companions_of(&format!("{}/000", COMPANION_SESSION));
    let folders = [folder_of(&beside[0]), folder_of(&beside[1])];
    assert_eq!(
        folders,
        ["events/Trial_00/Shimmer_2F31-000", "audio/Trial_00/Shimmer_2F31-000"]
    );
    let listed = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(&folders[0], 0, t));
    assert_eq!(names(&listed), ["000", "001"]);
    let listed = call(&mut p, &mut card, &mut t, &|p, t| p.sd_list_directory(&folders[1], 0, t));
    assert_eq!(
        names(&listed),
        ["000.AFP", "000.WAV", "001.AFP", "001.WAV"],
        "the card's order, not the order they are downloaded in"
    );

    // Each data file, then its event file, WAV and fingerprint file, each read whole.
    let order: Vec<&str> = held.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        order,
        [
            "data/Trial_00/Shimmer_2F31-000/000",
            "events/Trial_00/Shimmer_2F31-000/000",
            "audio/Trial_00/Shimmer_2F31-000/000.WAV",
            "audio/Trial_00/Shimmer_2F31-000/000.AFP",
            "data/Trial_00/Shimmer_2F31-000/001",
            "events/Trial_00/Shimmer_2F31-000/001",
            "audio/Trial_00/Shimmer_2F31-000/001.WAV",
            "audio/Trial_00/Shimmer_2F31-000/001.AFP",
        ]
    );
    for (path, bytes) in &held {
        let events = call(&mut p, &mut card, &mut t, &|p, t| p.sd_download(path, 0, t));
        assert!(result(&events).complete, "{}", path);
        let got = downloaded(&events, 0);
        assert_eq!(&got, bytes, "{}", path);
        if path.starts_with("data/") {
            let mut f = SdDataFile::new();
            let mut read = f.receive(&got);
            read.extend(f.finish());
            assert!(!read.iter().any(|e| matches!(e, Event::Error(_))), "{} reads: {:?}", path, read);
            assert!(f.records() > 0);
        } else if path.starts_with("events/") {
            let file = EventFile::parse(&got).unwrap();
            assert!(file.complete, "{}", path);
            assert_eq!(file.records.len(), 17, "{}", path);
        } else if path.ends_with(".WAV") {
            let wav = AudioWavHeader::parse(&got).unwrap();
            assert_eq!(wav.samples, Some((got.len() as u32 - 512) / 2), "{}", path);
        } else {
            let afp = AudioFingerprintFile::parse(&got).unwrap();
            assert_eq!(afp.chunks.len(), 2, "{}", path);
            assert_eq!(afp.trailing_bytes, 0, "{}", path);
        }
    }

    // Delete verified: the eight in the order they were downloaded, then each folder that what
    // was listed shows empty, deepest first, `data/` then `events/` then `audio/`. The trial's
    // folders under `events/` and `audio/` were not listed, so they stay.
    let mut deletes = order.clone();
    deletes.extend([COMPANION_SESSION, &folders[0], &folders[1], COMPANION_TRIAL]);
    for path in deletes {
        let events = call(&mut p, &mut card, &mut t, &|p, t| p.sd_delete(path, t));
        assert!(result(&events).complete, "{}", path);
    }
    assert!(!card.nodes.contains_key(COMPANION_TRIAL));
    assert!(card.nodes.contains_key("events/Trial_00") && card.nodes.contains_key("audio/Trial_00"));
    let left = format!("{}/000", events_folder);
    assert!(card.nodes.contains_key(&left), "{} left on the card", left);
    assert_eq!(p.state(), State::Ready);
}
