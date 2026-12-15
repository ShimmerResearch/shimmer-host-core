//! A Verisense node's storage over its own link (`neurolynq::node`, its storage calls): what it
//! holds, a file read in windows, a whole download into NeuroLynQ's Backup tree, erase and format.
//!
//! The node is a simulation of the storage component as verisense-firmware's storage spec
//! (`docs/VERISENSE_NEUROLYNQ_STORAGE.md` §7) and `gq_dock_storage.c` define it, built here from
//! the codec's `to_bytes` (the node's half): INFO, SESSION and FILES replies, a READ's burst of
//! data frames of up to 245 bytes and its END. Faults are injected where a test says so. The files
//! a download checks are built after the spec's file layout (`common/node_file.rs`).

mod common;
#[path = "common/node_file.rs"]
mod node_file;

use common::trace::{TracedNode, WALL_MINUS_MONOTONIC};
use node_file::NodeFile;
use shimmer_host_core::common::crc::crc;
use shimmer_host_core::common::frame::{DATA_RESPONSE, READ, WRITE};
use shimmer_host_core::common::state::State;
use shimmer_host_core::common::time::Time;
use shimmer_host_core::neurolynq::node::{
    window_budget_ms, NodeEvent, NodeOutcome, NodeOutput, NodeProtocol, NodeRequest,
    FORMAT_POLL_MS, FORMAT_TIMEOUT_MS, REPLY_TIMEOUT_MS,
};
use shimmer_host_core::neurolynq::storage::{
    crc32_update, StorageFileEntry, StorageFiles, StorageInfo, StorageReadEnd, StorageReadFrame,
    StorageSession, COMPONENT_STORAGE, END_EOF, END_NAND_ERR, END_OK, ERASE_ALL, ERASE_ONE,
    ERASE_TIMEOUT_MS, ERASE_UP_TO, FORMAT_FULL, FORMAT_QUICK, PROPERTY_END, PROPERTY_ERASE,
    PROPERTY_FILES, PROPERTY_FORMAT, PROPERTY_INFO, PROPERTY_READ, PROPERTY_SESSION, READ_MAX,
    READ_STALL_MS, READ_WINDOW_BYTES, STATE_CHECKING, STATE_FORMATTING, STATE_LOGGING,
    STATE_NAND_ERROR, STATE_READY, STATE_STOCK_DATA, STATE_UNFORMATTED,
};

const WALL_MS: u64 = 1_797_000_000_000;
/// The MAC `ready_node` answers, as a node's files carry it.
const MAC: &str = "c17e24100102";
const STAMP: &str = "2026-12-10_14.05.00";
/// The data bytes in one READ frame (INFO's `read_frame_max`).
const FRAME_DATA: usize = 245;

fn at(ms: u64) -> Time {
    Time::new(ms, WALL_MS + ms)
}

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|h| u8::from_str_radix(h, 16).unwrap())
        .collect()
}

const RX_ACK: &str = "24 FF D9 B2";
const RX_BAD_ARG: &str = "24 FD 9B 92";
/// A GQ's version, MAC, identity page and stored settings (captured; tests/neurolynq_node.rs).
const RX_VER_GQ: &str = "24 02 09 01 03 39 09 00 01 00 01 01 8B 96";
const RX_MAC_GQ: &str = "24 02 08 01 02 AA BB CC DD 01 A4 C9 10";
const RX_CARD_ID_GQ: &str = "24 02 12 03 02 39 02 00 FF FF AA BB CC DD 01 A4 FF FF FF FF FF E3 BF";
const RX_STORED: &str = "24 02 09 01 06 13 9B C8 00 02 00 83 D3 AD";

fn data_response(component: u8, property: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![
        b'$',
        DATA_RESPONSE,
        2 + payload.len() as u8,
        component,
        property,
    ];
    frame.extend_from_slice(payload);
    let check = crc(&frame);
    frame.extend_from_slice(&check);
    frame
}

/// The frames that bring a Verisense node to READY, then the GQ's: (frame, gap in ms).
fn node_connect_replies() -> Vec<Vec<u8>> {
    vec![
        data_response(0x01, 0x03, &[64, 9, 0, 1, 0, 0, 4]),
        data_response(0x01, 0x02, &[0xC1, 0x7E, 0x24, 0x10, 0x01, 0x02]),
        data_response(
            0x03,
            0x02,
            &[
                64, 6, 0, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
            ],
        ),
        unhex(RX_STORED),
    ]
}

fn gq_connect_replies() -> Vec<Vec<u8>> {
    [RX_VER_GQ, RX_MAC_GQ, RX_CARD_ID_GQ, RX_STORED]
        .iter()
        .map(|t| unhex(t))
        .collect()
}

fn ready_node() -> NodeProtocol {
    let mut node = NodeProtocol::new();
    node.connect(at(0));
    for (i, r) in node_connect_replies().iter().enumerate() {
        node.receive(r, at(5 * (i as u64 + 1)));
    }
    assert_eq!(node.state(), State::Ready);
    node
}

// --- The simulated node ------------------------------------------------------------------------

/// A session the node holds, with its files' bytes, file 0 first.
#[derive(Clone)]
struct Held {
    session: StorageSession,
    files: Vec<Vec<u8>>,
}

fn held(handle: u16, db_session: u16, folder: &str, files: Vec<Vec<u8>>) -> Held {
    Held {
        session: StorageSession {
            total: 0,
            index: 0,
            handle,
            state: 2,
            flags: 0,
            db_session,
            folder: folder[folder.len() - 3..].parse().unwrap(),
            file_count: files.len() as u16,
            total_bytes: files.iter().map(|f| f.len() as u32).sum(),
            trial_folder: "trial1_1727000000".into(),
            session_folder: folder.into(),
        },
        files,
    }
}

fn info(state: u8, sessions: u16) -> StorageInfo {
    StorageInfo {
        layout_version: 1,
        state,
        flags: 0,
        part: 2,
        page_bytes: 2048,
        pages_per_block: 64,
        blocks: 1024,
        bad_blocks: 3,
        capacity_kib: 131_072,
        used_kib: 12,
        sessions,
        max_sessions: 999,
        generation: 4,
        format_percent: 0,
        read_frame_max: FRAME_DATA as u8,
        read_max: READ_MAX,
        dropped_records: 0,
        nand_errors: 0,
    }
}

/// The storage component, and what it is to do wrong.
#[derive(Default)]
struct Node {
    state: u8,
    held: Vec<Held>,
    /// The READ data frames sent so far, counted from 0 across every READ.
    frames_sent: usize,
    /// Data frames (by that count) not sent: lost on the way.
    lose: Vec<usize>,
    /// Data frames sent with their `$` CRC broken.
    damage: Vec<usize>,
    /// The next this many READs are answered with nothing at all.
    silent: usize,
    /// The next this many READs end without their END.
    no_end: usize,
    /// The next this many ENDs carry a CRC-32 one off.
    bad_crc32: usize,
    /// The next this many READs send no data, and an END of NAND_ERR.
    nand_error: usize,
    /// The size every END gives, if not the file's.
    size_lie: Option<u32>,
    /// INFO answers FORMATTING (then CHECKING) this many times after a FORMAT.
    formatting: usize,
    /// The next this many INFOs are answered with nothing at all, as a node busy erasing may.
    info_silent: usize,
    /// An END of an earlier READ, sent before the next READ's frames.
    stale_end_first: bool,
    /// SESSION refused (BAD_ARG) for every index.
    refuse_sessions: bool,
    /// FILES answers for this handle instead.
    files_for: Option<u16>,
    /// FILES gives this total, whatever the session holds (and lists that many at most).
    files_total: Option<u8>,
    /// FILES numbers its entries from this, not from the first asked for.
    files_numbered_from: Option<u16>,
    /// Requests seen: (command, property, args).
    seen: Vec<(u8, u8, Vec<u8>)>,
    /// A write, then no reply at all.
    unanswered_writes: bool,
}

impl Node {
    fn with(state: u8, held: Vec<Held>) -> Self {
        Node {
            state,
            held,
            ..Node::default()
        }
    }

    fn info(&mut self) -> StorageInfo {
        let mut i = info(self.state, self.held.len() as u16);
        if self.formatting > 0 {
            i.state = if self.formatting == 1 {
                STATE_CHECKING
            } else {
                STATE_FORMATTING
            };
            i.format_percent = 50;
            self.formatting -= 1;
        }
        i
    }

    fn reads(&self) -> Vec<(u16, u16, u32, u32)> {
        self.seen
            .iter()
            .filter(|(c, p, _)| *c == READ && *p == PROPERTY_READ)
            .map(|(_, _, a)| {
                (
                    u16::from_le_bytes([a[0], a[1]]),
                    u16::from_le_bytes([a[2], a[3]]),
                    u32::from_le_bytes([a[4], a[5], a[6], a[7]]),
                    u32::from_le_bytes([a[8], a[9], a[10], a[11]]),
                )
            })
            .collect()
    }

    /// The frames that answer one request the host wrote.
    fn answer(&mut self, w: &[u8]) -> Vec<Vec<u8>> {
        assert_eq!(w[0], b'$', "{:02X?}", w);
        let (command, len, component, property) = (w[1], w[2] as usize, w[3], w[4]);
        let args = w[5..3 + len].to_vec();
        assert_eq!(crc(&w[..3 + len]), [w[3 + len], w[4 + len]]);
        assert_eq!(component, COMPONENT_STORAGE, "{:02X?}", w);
        self.seen.push((command, property, args.clone()));
        let le16 = |i: usize| u16::from_le_bytes([args[i], args[i + 1]]);
        let le32 = |i: usize| u32::from_le_bytes([args[i], args[i + 1], args[i + 2], args[i + 3]]);
        match (command, property) {
            (READ, PROPERTY_INFO) => {
                if self.info_silent > 0 {
                    self.info_silent -= 1;
                    return Vec::new();
                }
                let i = self.info();
                vec![data_response(
                    COMPONENT_STORAGE,
                    PROPERTY_INFO,
                    &i.to_bytes(),
                )]
            }
            (READ, PROPERTY_SESSION) => {
                let index = le16(0) as usize;
                if self.refuse_sessions || index >= self.held.len() {
                    return vec![unhex(RX_BAD_ARG)];
                }
                let mut s = self.held[index].session.clone();
                s.total = self.held.len() as u16;
                s.index = index as u16;
                vec![data_response(
                    COMPONENT_STORAGE,
                    PROPERTY_SESSION,
                    &s.to_bytes(),
                )]
            }
            (READ, PROPERTY_FILES) => {
                let (handle, first, max) = (le16(0), args[2] as usize, args[3] as usize);
                let Some(h) = self.held.iter().find(|h| h.session.handle == handle) else {
                    return vec![unhex(RX_BAD_ARG)];
                };
                let total = self.files_total.unwrap_or(h.files.len() as u8);
                let files: Vec<StorageFileEntry> = h
                    .files
                    .iter()
                    .enumerate()
                    .take(total as usize)
                    .skip(first)
                    .take(max)
                    .map(|(i, f)| StorageFileEntry {
                        file: self
                            .files_numbered_from
                            .map_or(i as u16, |from| from + (i - first) as u16),
                        size: f.len() as u32,
                    })
                    .collect();
                let page = StorageFiles {
                    handle: self.files_for.unwrap_or(handle),
                    total,
                    first: first as u8,
                    files,
                };
                vec![data_response(
                    COMPONENT_STORAGE,
                    PROPERTY_FILES,
                    &page.to_bytes(),
                )]
            }
            (READ, PROPERTY_READ) => self.read(le16(0), le16(2), le32(4), le32(8)),
            (WRITE, PROPERTY_ERASE | PROPERTY_FORMAT) => {
                if self.unanswered_writes {
                    return Vec::new();
                }
                // The spec's guard against a stray write: the arguments end in a magic word.
                let magic: &[u8] = if property == PROPERTY_ERASE {
                    b"ERAS"
                } else {
                    b"FRMT"
                };
                if !args.ends_with(magic)
                    || args.len() != magic.len() + if property == PROPERTY_ERASE { 3 } else { 1 }
                {
                    return vec![unhex(RX_BAD_ARG)];
                }
                if property == PROPERTY_FORMAT {
                    self.formatting = 3;
                    self.held.clear();
                }
                vec![unhex(RX_ACK)]
            }
            _ => panic!("no such request: {:02X?}", w),
        }
    }

    fn read(&mut self, handle: u16, file: u16, offset: u32, length: u32) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        if self.stale_end_first {
            self.stale_end_first = false;
            let stale = StorageReadEnd {
                handle,
                file,
                req_offset: offset + 1,
                bytes_sent: 0,
                file_size: 0,
                crc32: 0,
                status: END_OK,
            };
            out.push(data_response(
                COMPONENT_STORAGE,
                PROPERTY_END,
                &stale.to_bytes(),
            ));
        }
        if self.silent > 0 {
            self.silent -= 1;
            return out;
        }
        let data = self
            .held
            .iter()
            .find(|h| h.session.handle == handle)
            .and_then(|h| h.files.get(file as usize))
            .cloned()
            .expect("a file the node holds");
        let size = data.len() as u32;
        let from = offset.min(size) as usize;
        let to = (offset as u64 + length as u64).min(size as u64) as usize;
        let mut status = if to as u32 == size { END_EOF } else { END_OK };
        let mut sent = 0u32;
        let mut crc32 = 0u32;
        if self.nand_error > 0 {
            self.nand_error -= 1;
            status = END_NAND_ERR;
        } else {
            let mut at = from;
            while at < to {
                let n = (to - at).min(FRAME_DATA);
                let f = StorageReadFrame {
                    handle,
                    file,
                    offset: at as u32,
                    data: data[at..at + n].to_vec(),
                };
                let mut frame =
                    data_response(COMPONENT_STORAGE, PROPERTY_READ, &f.to_bytes().unwrap());
                let k = self.frames_sent;
                self.frames_sent += 1;
                if self.damage.contains(&k) {
                    let last = frame.len() - 1;
                    frame[last] ^= 0xFF;
                }
                if !self.lose.contains(&k) {
                    out.push(frame);
                }
                crc32 = crc32_update(crc32, &data[at..at + n]);
                sent += n as u32;
                at += n;
            }
        }
        if self.no_end > 0 {
            self.no_end -= 1;
            return out;
        }
        if self.bad_crc32 > 0 {
            self.bad_crc32 -= 1;
            crc32 ^= 1;
        }
        let end = StorageReadEnd {
            handle,
            file,
            req_offset: offset,
            bytes_sent: sent,
            file_size: self.size_lie.unwrap_or(size),
            crc32,
            status,
        };
        out.push(data_response(
            COMPONENT_STORAGE,
            PROPERTY_END,
            &end.to_bytes(),
        ));
        out
    }
}

// --- Driving a node ----------------------------------------------------------------------------

/// A node protocol, plain or traced, on one clock.
trait Driven {
    fn rx(&mut self, data: &[u8], t: u64) -> NodeOutput;
    fn tk(&mut self, t: u64) -> NodeOutput;
    /// The next deadline, on this driver's clock.
    fn due(&self) -> Option<u64>;
}

impl Driven for NodeProtocol {
    fn rx(&mut self, data: &[u8], t: u64) -> NodeOutput {
        self.receive(data, at(t))
    }
    fn tk(&mut self, t: u64) -> NodeOutput {
        self.tick(at(t))
    }
    fn due(&self) -> Option<u64> {
        self.next_deadline()
    }
}

impl Driven for TracedNode {
    fn rx(&mut self, data: &[u8], t: u64) -> NodeOutput {
        self.receive_out(data, t)
    }
    fn tk(&mut self, t: u64) -> NodeOutput {
        self.tick_out(t)
    }
    fn due(&self) -> Option<u64> {
        self.next_deadline().map(|d| d + WALL_MINUS_MONOTONIC)
    }
}

/// What a call came to once the node had answered everything.
struct Served {
    events: Vec<NodeEvent>,
    /// When the last thing happened.
    t: u64,
}

impl Served {
    fn result(&self) -> (NodeRequest, NodeOutcome, String) {
        let r: Vec<_> = self
            .events
            .iter()
            .filter_map(|e| match e {
                NodeEvent::RequestResult {
                    request,
                    outcome,
                    text,
                } => Some((*request, *outcome, text.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(r.len(), 1, "{:?}", self.events);
        r.into_iter().next().unwrap()
    }

    fn count(&self, f: impl Fn(&NodeEvent) -> bool) -> usize {
        self.events.iter().filter(|e| f(e)).count()
    }
}

/// Answers every write the call makes, a millisecond a frame, and lets every deadline pass, until
/// the protocol waits for nothing.
fn serve<D: Driven>(d: &mut D, node: &mut Node, first: NodeOutput, t: u64) -> Served {
    let mut t = t;
    let mut events = first.events;
    let mut writes: std::collections::VecDeque<Vec<u8>> = first.writes.into();
    for _ in 0..100_000 {
        if let Some(w) = writes.pop_front() {
            for frame in node.answer(&w) {
                t += 1;
                let out = d.rx(&frame, t);
                events.extend(out.events);
                writes.extend(out.writes);
            }
            continue;
        }
        let Some(due) = d.due() else {
            return Served { events, t };
        };
        t = t.max(due);
        let out = d.tk(t);
        events.extend(out.events);
        writes.extend(out.writes);
    }
    panic!("the call never ended: {:?}", events.last());
}

/// A file of `n` bytes, each its place's low byte plus a seed.
fn pattern(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_add(seed)).collect()
}

fn node_file(hw: u8, blocks: usize, session_number: u16) -> Vec<u8> {
    NodeFile::new(hw, blocks)
        .mac(MAC)
        .session_number(session_number)
        .build()
}

// --- What the node holds ------------------------------------------------------------------------

#[test]
fn info_reads_the_store() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, vec![held(3, 5, "Shimmer_ABCD-003", vec![])]);
    let first = p.read_storage_info(at(100));
    assert_eq!(first.writes, vec![unhex("24 03 02 0C 00 C8 CB")]);
    let s = serve(&mut p, &mut node, first, 100);
    assert_eq!(
        s.events[0],
        NodeEvent::StorageInfo(info(STATE_READY, 1)),
        "{:?}",
        s.events
    );
    assert_eq!(
        s.result(),
        (
            NodeRequest::ReadStorageInfo,
            NodeOutcome::Complete,
            "storage info read: state 2 (READY), flags 0x00, 1 session(s), 12 of 131072 KiB used"
                .into()
        )
    );
    assert_eq!(p.next_deadline(), None);
}

#[test]
fn a_session_is_read_by_its_index_and_refused_past_the_last() {
    let mut p = ready_node();
    let mut node = Node::with(
        STATE_READY,
        vec![held(7, 5, "Shimmer_ABCD-003", vec![pattern(10, 0)])],
    );
    let s = {
        let first = p.read_storage_session(0, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let NodeEvent::StorageSession(session) = &s.events[0] else {
        panic!("{:?}", s.events)
    };
    assert_eq!((session.handle, session.total, session.index), (7, 1, 0));
    assert_eq!(
        s.result().2,
        "storage session read: session 0 of 1, handle 7: trial1_1727000000/Shimmer_ABCD-003, 1 \
         file(s), 10 bytes"
    );
    let s = {
        let first = p.read_storage_session(1, at(200));
        serve(&mut p, &mut node, first, 200)
    };
    assert_eq!(s.result().1, NodeOutcome::BadArgument, "{:?}", s.events);
}

#[test]
fn files_are_asked_for_forty_at_a_time() {
    let mut p = ready_node();
    let files: Vec<Vec<u8>> = (0..45).map(|i| pattern(i + 1, 0)).collect();
    let mut node = Node::with(STATE_READY, vec![held(3, 5, "Shimmer_ABCD-003", files)]);
    let s = {
        let first = p.read_storage_files(3, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let asked: Vec<Vec<u8>> = node.seen.iter().map(|(_, _, a)| a.clone()).collect();
    assert_eq!(asked, vec![vec![3, 0, 0, 40], vec![3, 0, 40, 40]]);
    let NodeEvent::StorageFiles { handle, files } = &s.events[0] else {
        panic!("{:?}", s.events)
    };
    assert_eq!((*handle, files.len()), (3, 45));
    assert_eq!(files[44], StorageFileEntry { file: 44, size: 45 });
    assert_eq!(
        s.result(),
        (
            NodeRequest::ReadStorageFiles,
            NodeOutcome::Complete,
            "storage files read: session 3: 45 file(s), 1035 bytes".into()
        )
    );
}

#[test]
fn files_answered_for_another_session_are_malformed() {
    let mut p = ready_node();
    let mut node = Node::with(
        STATE_READY,
        vec![held(3, 5, "Shimmer_ABCD-003", vec![pattern(4, 0)])],
    );
    node.files_for = Some(4);
    let s = {
        let first = p.read_storage_files(3, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let (_, outcome, text) = s.result();
    assert_eq!(outcome, NodeOutcome::MalformedReply);
    assert!(
        text.ends_with("answered for session 4 from file 0, not session 3 from file 0"),
        "{}",
        text
    );
}

#[test]
fn a_listing_reads_info_then_each_session_and_its_files() {
    let mut p = ready_node();
    let mut node = Node::with(
        STATE_READY,
        vec![
            held(
                3,
                5,
                "Shimmer_ABCD-003",
                vec![pattern(100, 0), pattern(20, 1)],
            ),
            held(4, 6, "Shimmer_ABCD-004", vec![]),
        ],
    );
    let s = {
        let first = p.list_storage(at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let kinds: Vec<&str> = s
        .events
        .iter()
        .map(|e| match e {
            NodeEvent::StorageInfo(_) => "info",
            NodeEvent::StorageSession(_) => "session",
            NodeEvent::StorageFiles { .. } => "files",
            NodeEvent::RequestResult { .. } => "result",
            _ => "other",
        })
        .collect();
    assert_eq!(
        kinds,
        ["info", "session", "files", "session", "files", "result"]
    );
    assert_eq!(
        s.result().2,
        "storage listing: 2 session(s), 2 file(s), 120 bytes"
    );
    // Nothing is listed twice, and nothing is read.
    assert_eq!(node.seen.len(), 5);
    assert!(node.reads().is_empty());
}

#[test]
fn a_gq_has_no_storage_on_its_dock_link() {
    let mut p = NodeProtocol::new();
    p.connect(at(0));
    for (i, r) in gq_connect_replies().iter().enumerate() {
        p.receive(r, at(5 * (i as u64 + 1)));
    }
    assert_eq!(p.state(), State::Ready);
    let calls: Vec<NodeOutput> = vec![
        p.read_storage_info(at(100)),
        p.read_storage_session(0, at(100)),
        p.read_storage_files(3, at(100)),
        p.list_storage(at(100)),
        p.read_storage_window(3, 0, 0, 100, at(100)),
        p.read_storage_file(3, 0, 100, at(100)),
        p.download_storage(STAMP, at(100)),
        p.erase_storage(ERASE_ALL, 0, at(100)),
        p.format_storage(FORMAT_QUICK, at(100)),
    ];
    for out in calls {
        assert!(out.writes.is_empty());
        let [NodeEvent::RequestResult { outcome, text, .. }] = &out.events[..] else {
            panic!("{:?}", out.events)
        };
        assert_eq!(*outcome, NodeOutcome::NotSent);
        assert!(
            text.ends_with(
                "not sent; a ShimmerGQ has no storage on its dock link: its sessions are on its \
                 SD card, which NeuroLynQ imports from the card"
            ),
            "{}",
            text
        );
    }
}

#[test]
fn storage_calls_before_ready_are_not_sent() {
    let mut p = NodeProtocol::new();
    let out = p.list_storage(at(0));
    assert!(out.writes.is_empty());
    let [NodeEvent::RequestResult { outcome, .. }] = &out.events[..] else {
        panic!("{:?}", out.events)
    };
    assert_eq!(*outcome, NodeOutcome::NotSent);
}

// --- Reading -----------------------------------------------------------------------------------

fn one_file(size: usize) -> (NodeProtocol, Node, Vec<u8>) {
    let data = pattern(size, 7);
    let node = Node::with(
        STATE_READY,
        vec![held(3, 5, "Shimmer_ABCD-003", vec![data.clone()])],
    );
    (ready_node(), node, data)
}

fn the_window(s: &Served) -> &NodeEvent {
    s.events
        .iter()
        .find(|e| matches!(e, NodeEvent::StorageWindow { .. }))
        .expect("a window")
}

#[test]
fn a_window_brings_its_bytes_and_the_end() {
    let (mut p, mut node, data) = one_file(1000);
    let first = p.read_storage_window(3, 0, 100, 600, at(100));
    // READ handle 3, file 0, from 100, 600 bytes; its budget, not a reply timeout.
    assert_eq!(
        first.writes,
        vec![data_response_request(
            READ,
            &[3, 0, 0, 0, 100, 0, 0, 0, 88, 2, 0, 0]
        )]
    );
    assert_eq!(p.next_deadline(), Some(100 + READ_STALL_MS));
    let s = serve(&mut p, &mut node, first, 100);
    let NodeEvent::StorageWindow {
        handle,
        file,
        offset,
        data: got,
        end,
        complete,
        crc_mismatch,
        duplicates,
        past_gap,
        bad_frames,
    } = the_window(&s)
    else {
        unreachable!()
    };
    assert_eq!((*handle, *file, *offset), (3, 0, 100));
    assert_eq!(got[..], data[100..700]);
    let end = end.expect("the END");
    assert_eq!(
        (end.bytes_sent, end.file_size, end.status),
        (600, 1000, END_OK)
    );
    assert!(*complete && !*crc_mismatch);
    assert_eq!((*duplicates, *past_gap, *bad_frames), (0, 0, 0));
    assert_eq!(
        s.result(),
        (
            NodeRequest::ReadStorageWindow,
            NodeOutcome::Complete,
            "storage read: 600 byte(s) from 100, complete; END status 0, 600 byte(s) sent of a \
             file of 1000"
                .into()
        )
    );
}

/// A request frame as the host builds it: `$`, the command, the length, component 0x0C, READ, the
/// arguments and the CRC.
fn data_response_request(command: u8, args: &[u8]) -> Vec<u8> {
    let mut frame = vec![
        b'$',
        command,
        2 + args.len() as u8,
        COMPONENT_STORAGE,
        PROPERTY_READ,
    ];
    frame.extend_from_slice(args);
    let check = crc(&frame);
    frame.extend_from_slice(&check);
    frame
}

#[test]
fn a_window_keeps_what_came_in_order_before_a_lost_frame() {
    let (mut p, mut node, data) = one_file(1000);
    node.lose = vec![1];
    let s = {
        let first = p.read_storage_window(3, 0, 0, 1000, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let NodeEvent::StorageWindow {
        data: got,
        complete,
        past_gap,
        end,
        ..
    } = the_window(&s)
    else {
        unreachable!()
    };
    // Frame 0 kept; frames 2 and 3 are past the gap, the END closes the window.
    assert_eq!(got[..], data[..FRAME_DATA]);
    assert_eq!(*past_gap, 3);
    assert!(!*complete);
    assert!(end.is_some());
    // What a burst can lose does not fail it.
    assert_eq!(s.result().1, NodeOutcome::Complete);
}

#[test]
fn a_window_that_stalls_ends_with_what_came() {
    let (mut p, mut node, data) = one_file(600);
    node.no_end = 1;
    let first = p.read_storage_window(3, 0, 0, 600, at(100));
    let s = serve(&mut p, &mut node, first, 100);
    let NodeEvent::StorageWindow {
        data: got,
        end,
        complete,
        ..
    } = the_window(&s)
    else {
        unreachable!()
    };
    assert_eq!(got[..], data[..]);
    assert!(end.is_none() && !*complete);
    // Three frames at 101, 102 and 103, then a stall of READ_STALL_MS.
    assert_eq!(s.t, 103 + READ_STALL_MS);
    assert_eq!(
        s.result().2,
        "storage read: 600 byte(s) from 0; no END (the burst stalled)"
    );
}

#[test]
fn a_window_that_never_stalls_still_ends_at_its_budget() {
    let (mut p, _node, _) = one_file(600);
    p.read_storage_window(3, 0, 0, 600, at(0));
    let budget = window_budget_ms(600);
    assert_eq!(budget, 5006);
    // A stale frame every 900 ms keeps the stall away; the budget still ends it.
    let stale = data_response(
        COMPONENT_STORAGE,
        PROPERTY_READ,
        &StorageReadFrame {
            handle: 9,
            file: 0,
            offset: 0,
            data: vec![1],
        }
        .to_bytes()
        .unwrap(),
    );
    let mut t = 0;
    while t + 900 < budget {
        t += 900;
        assert!(p.receive(&stale, at(t)).is_empty());
    }
    assert_eq!(p.next_deadline(), Some(budget));
    let out = p.tick(at(budget));
    assert!(matches!(out.events[0], NodeEvent::StorageWindow { .. }));
}

#[test]
fn a_damaged_frame_in_a_burst_is_counted_not_failed() {
    let (mut p, mut node, data) = one_file(600);
    node.damage = vec![2];
    let s = {
        let first = p.read_storage_window(3, 0, 0, 600, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let NodeEvent::StorageWindow {
        data: got,
        bad_frames,
        complete,
        ..
    } = the_window(&s)
    else {
        unreachable!()
    };
    assert_eq!(got[..], data[..2 * FRAME_DATA]);
    assert_eq!(*bad_frames, 1);
    assert!(!*complete);
    assert_eq!(s.result().1, NodeOutcome::Complete);
}

#[test]
fn an_end_of_an_earlier_read_is_left_alone() {
    let (mut p, mut node, data) = one_file(300);
    node.stale_end_first = true;
    let s = {
        let first = p.read_storage_window(3, 0, 0, 300, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let NodeEvent::StorageWindow {
        data: got,
        complete,
        ..
    } = the_window(&s)
    else {
        unreachable!()
    };
    assert_eq!(got[..], data[..]);
    assert!(*complete);
}

#[test]
fn a_window_of_no_bytes_or_past_the_most_is_not_sent() {
    let mut p = ready_node();
    for length in [0, READ_MAX + 1] {
        let out = p.read_storage_window(3, 0, 0, length, at(100));
        assert!(out.writes.is_empty());
        let [NodeEvent::RequestResult { outcome, text, .. }] = &out.events[..] else {
            panic!("{:?}", out.events)
        };
        assert_eq!(*outcome, NodeOutcome::NotSent);
        assert!(
            text.contains("a READ is of 1 to 16777216 bytes"),
            "{}",
            text
        );
    }
}

#[test]
fn a_refused_read_fails_the_call() {
    let (mut p, _node, _) = one_file(300);
    p.read_storage_window(3, 0, 0, 300, at(100));
    let out = p.receive(&unhex(RX_BAD_ARG), at(110));
    let r: Vec<_> = out
        .events
        .iter()
        .filter_map(|e| match e {
            NodeEvent::RequestResult { outcome, .. } => Some(*outcome),
            _ => None,
        })
        .collect();
    assert_eq!(r, vec![NodeOutcome::BadArgument]);
    assert_eq!(p.next_deadline(), None);
}

#[test]
fn a_file_is_read_whole_across_its_windows() {
    // Over two windows, with a frame lost in the first.
    let size = READ_WINDOW_BYTES as usize + 1000;
    let (mut p, mut node, data) = one_file(size);
    node.lose = vec![10];
    let first = p.read_storage_file(3, 0, size as u32, at(100));
    let s = serve(&mut p, &mut node, first, 100);
    let got = s
        .events
        .iter()
        .find_map(|e| match e {
            NodeEvent::StorageData { handle, file, data } => Some((*handle, *file, data.clone())),
            _ => None,
        })
        .expect("the data");
    assert_eq!((got.0, got.1), (3, 0));
    assert!(got.2 == data);
    let gap = 10 * FRAME_DATA as u32;
    assert_eq!(
        node.reads(),
        vec![
            (3, 0, 0, READ_WINDOW_BYTES),
            // The second from the first byte not held, to the file's end.
            (3, 0, gap, size as u32 - gap),
        ]
    );
    let progress: Vec<(u32, u64)> = s
        .events
        .iter()
        .filter_map(|e| match e {
            NodeEvent::StorageProgress {
                file_bytes, bytes, ..
            } => Some((*file_bytes, *bytes)),
            _ => None,
        })
        .collect();
    assert_eq!(
        progress,
        vec![(gap, gap as u64), (size as u32, size as u64),]
    );
    assert_eq!(
        s.result(),
        (
            NodeRequest::ReadStorageFile,
            NodeOutcome::Complete,
            format!("storage file read: session 3 file 0: {} byte(s)", size)
        )
    );
}

#[test]
fn a_file_whose_end_went_missing_is_whole_once_every_byte_came() {
    let (mut p, mut node, data) = one_file(500);
    node.no_end = 1;
    let s = {
        let first = p.read_storage_file(3, 0, 500, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    assert_eq!(node.reads().len(), 1);
    assert!(s
        .events
        .iter()
        .any(|e| matches!(e, NodeEvent::StorageData { data: d, .. } if *d == data)));
    assert_eq!(s.result().1, NodeOutcome::Complete);
}

#[test]
fn a_file_of_no_bytes_is_whole_without_a_frame() {
    let mut p = ready_node();
    let out = p.read_storage_file(3, 2, 0, at(100));
    assert!(out.writes.is_empty());
    assert_eq!(
        out.events[0],
        NodeEvent::StorageData {
            handle: 3,
            file: 2,
            data: vec![]
        }
    );
    let [_, NodeEvent::RequestResult { outcome, text, .. }] = &out.events[..] else {
        panic!("{:?}", out.events)
    };
    assert_eq!(*outcome, NodeOutcome::Complete);
    assert_eq!(text, "storage file read: session 3 file 2: 0 byte(s)");
}

fn read_failure(prepare: impl FnOnce(&mut Node)) -> (String, Node, Served) {
    let (mut p, mut node, _) = one_file(1000);
    prepare(&mut node);
    let s = {
        let first = p.read_storage_file(3, 0, 1000, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let (request, outcome, text) = s.result();
    assert_eq!(
        (request, outcome),
        (NodeRequest::ReadStorageFile, NodeOutcome::ReadFailed)
    );
    assert!(!s
        .events
        .iter()
        .any(|e| matches!(e, NodeEvent::StorageData { .. })));
    (text, node, s)
}

#[test]
fn a_file_the_node_sends_nothing_of_fails_on_the_sixth_window() {
    let (text, node, s) = read_failure(|n| n.silent = 6);
    assert_eq!(
        text,
        "storage file read: session 3 file 0: nothing at 0 in 6 tries"
    );
    assert_eq!(node.reads(), vec![(3, 0, 0, 1000); 6]);
    assert_eq!(s.t, 100 + 6 * READ_STALL_MS);
    // Five windows running bring nothing, the sixth something: read whole.
    let (mut p, mut node, data) = one_file(1000);
    node.silent = 5;
    let s = {
        let first = p.read_storage_file(3, 0, 1000, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    assert_eq!(s.result().1, NodeOutcome::Complete);
    assert!(s
        .events
        .iter()
        .any(|e| matches!(e, NodeEvent::StorageData { data: d, .. } if *d == data)));
}

#[test]
fn a_file_whose_crc32_disagrees_six_times_fails() {
    let (text, node, _) = read_failure(|n| n.bad_crc32 = 6);
    assert_eq!(
        text,
        "storage file read: session 3 file 0: the CRC-32 at 0 disagrees 6 times"
    );
    assert_eq!(node.reads().len(), 6);
}

#[test]
fn a_file_the_node_cannot_read_fails_with_the_page() {
    let (text, _, _) = read_failure(|n| n.nand_error = 6);
    assert_eq!(
        text,
        "storage file read: session 3 file 0: the node cannot read the page at 0"
    );
}

#[test]
fn a_file_the_node_sizes_otherwise_fails_at_once() {
    let (text, node, _) = read_failure(|n| n.size_lie = Some(999));
    assert_eq!(
        text,
        "storage file read: session 3 file 0: the node sizes it 999, not 1000"
    );
    assert_eq!(node.reads().len(), 1);
}

// --- A download --------------------------------------------------------------------------------

fn two_sessions() -> Vec<Held> {
    vec![
        held(
            3,
            5,
            "Shimmer_ABCD-003",
            vec![node_file(68, 3, 5), node_file(68, 1, 5)],
        ),
        held(4, 6, "Shimmer_ABCD-004", vec![]),
        held(5, 7, "Shimmer_ABCD-005", vec![node_file(61, 2, 7)]),
    ]
}

#[test]
fn a_download_reads_every_file_checks_it_and_hands_it_over() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, two_sessions());
    let s = {
        let first = p.download_storage(STAMP, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let held = two_sessions();
    let (a, b, c) = (&held[0].files[0], &held[0].files[1], &held[2].files[0]);
    let total = (a.len() + b.len() + c.len()) as u64;
    let plan = s
        .events
        .iter()
        .find_map(|e| match e {
            NodeEvent::StoragePlan {
                stamp,
                mac,
                files,
                bytes,
            } => Some((stamp.clone(), mac.clone(), *files, *bytes)),
            _ => None,
        })
        .expect("a plan");
    assert_eq!(plan, (STAMP.to_string(), MAC.to_string(), 3, total));
    let files: Vec<(usize, u16, u16, String, Vec<u8>)> = s
        .events
        .iter()
        .filter_map(|e| match e {
            NodeEvent::StorageFile {
                index,
                handle,
                file,
                path,
                data,
            } => Some((*index, *handle, *file, path.clone(), data.clone())),
            _ => None,
        })
        .collect();
    let base = format!("{}/{}/data/trial1_1727000000", STAMP, MAC);
    assert_eq!(
        files,
        vec![
            (0, 3, 0, format!("{}/Shimmer_ABCD-003/000", base), a.clone()),
            (1, 3, 1, format!("{}/Shimmer_ABCD-003/001", base), b.clone()),
            (2, 5, 0, format!("{}/Shimmer_ABCD-005/000", base), c.clone()),
        ]
    );
    // The last progress is the whole download's.
    let last = s
        .events
        .iter()
        .rev()
        .find_map(|e| match e {
            NodeEvent::StorageProgress { bytes, total, .. } => Some((*bytes, *total)),
            _ => None,
        })
        .unwrap();
    assert_eq!(last, (total, total));
    assert_eq!(
        s.result(),
        (
            NodeRequest::DownloadStorage,
            NodeOutcome::Complete,
            format!(
                "storage download: 3 file(s), {} bytes, into {}/{}",
                total, STAMP, MAC
            )
        )
    );
    // Downloading erases nothing: that is the host's, once it has published.
    assert!(node.seen.iter().all(|(c, _, _)| *c == READ));
    assert_eq!(node.held.len(), 3);
}

#[test]
fn a_download_refused_by_the_state_sends_nothing_after_info() {
    for (state, flags, why) in [
        (STATE_LOGGING, 0, "logging"),
        (STATE_READY, 0x10, "lost its session directory"),
    ] {
        let mut p = ready_node();
        let mut node = Node::with(state, two_sessions());
        let first = p.download_storage(STAMP, at(100));
        let mut s = serve(&mut p, &mut node, first, 100);
        if flags != 0 {
            // INFO's flags are the store's; build that answer by hand.
            let mut p = ready_node();
            p.download_storage(STAMP, at(100));
            let mut i = info(state, 3);
            i.flags = flags;
            let out = p.receive(
                &data_response(COMPONENT_STORAGE, PROPERTY_INFO, &i.to_bytes()),
                at(101),
            );
            assert!(out.writes.is_empty());
            s = Served {
                events: out.events,
                t: 101,
            };
        } else {
            assert_eq!(node.seen.len(), 1);
        }
        let (request, outcome, text) = s.result();
        assert_eq!(
            (request, outcome),
            (NodeRequest::DownloadStorage, NodeOutcome::Refused)
        );
        assert!(text.to_lowercase().contains(why), "{}", text);
    }
}

#[test]
fn a_download_refuses_a_file_that_is_not_the_nodes() {
    let mut sessions = two_sessions();
    // The second session's file comes off another device.
    sessions[2].files[0] = NodeFile::new(61, 2)
        .mac("aabbccdd0196")
        .session_number(7)
        .build();
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, sessions);
    let s = {
        let first = p.download_storage(STAMP, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let (_, outcome, text) = s.result();
    assert_eq!(outcome, NodeOutcome::Refused);
    assert!(
        text.ends_with(
            "data/trial1_1727000000/Shimmer_ABCD-005/000: the header's MAC is AABBCCDD0196, the \
             device's C17E24100102"
        ),
        "{}",
        text
    );
    // The files before it were handed over, and are the host's to discard.
    assert_eq!(s.count(|e| matches!(e, NodeEvent::StorageFile { .. })), 2);
}

/// FILES is checked against itself and against SESSION before a byte is read: a closed session
/// SESSION says holds files, which FILES lists none of, is not a download with nothing to do.
/// A fault given the scripted node, with what it is and the text it must produce.
type ListingFault = (&'static str, fn(&mut Node), &'static str);

#[test]
fn a_listing_that_disagrees_with_itself_or_its_session_fails_the_download() {
    let cases: [ListingFault; 4] = [
        (
            "FILES total 0",
            |n| n.files_total = Some(0),
            "where SESSION gave 2 file(s)",
        ),
        (
            "FILES one short",
            |n| n.files_total = Some(1),
            "where SESSION gave 2 file(s)",
        ),
        (
            "SESSION's bytes",
            |n| n.held[0].session.total_bytes += 1,
            "FILES lists 2 file(s) of",
        ),
        (
            "entries misnumbered",
            |n| n.files_numbered_from = Some(1),
            "entry 0 is file 1, not 0",
        ),
    ];
    for (what, fault, expected) in cases {
        let mut p = ready_node();
        let mut node = Node::with(STATE_READY, two_sessions());
        fault(&mut node);
        let s = {
            let first = p.download_storage(STAMP, at(100));
            serve(&mut p, &mut node, first, 100)
        };
        let (_, outcome, text) = s.result();
        assert_eq!(outcome, NodeOutcome::MalformedReply, "{what}: {text}");
        assert!(text.contains(expected), "{what}: {text}");
        assert!(node.reads().is_empty(), "{what}: nothing read");
    }
}

#[test]
fn a_download_refuses_a_folder_name_it_cannot_lay_out() {
    let mut sessions = two_sessions();
    sessions[0].session.trial_folder = "../escape_1727000000".into();
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, sessions);
    let s = {
        let first = p.download_storage(STAMP, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    let (_, outcome, _) = s.result();
    assert_eq!(outcome, NodeOutcome::Refused);
    assert!(node.reads().is_empty());
    assert_eq!(s.count(|e| matches!(e, NodeEvent::StoragePlan { .. })), 0);
}

#[test]
fn a_download_of_an_empty_store_plans_nothing_and_completes() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, vec![]);
    let s = {
        let first = p.download_storage(STAMP, at(100));
        serve(&mut p, &mut node, first, 100)
    };
    assert_eq!(
        s.result().2,
        format!(
            "storage download: 0 file(s), 0 bytes, into {}/{}",
            STAMP, MAC
        )
    );
}

#[test]
fn a_link_lost_mid_download_ends_it_unfinished() {
    let mut p = ready_node();
    p.download_storage(STAMP, at(100));
    let out = p.link_lost("unplugged", at(150));
    let r: Vec<_> = out
        .events
        .iter()
        .filter_map(|e| match e {
            NodeEvent::RequestResult {
                request, outcome, ..
            } => Some((*request, *outcome)),
            _ => None,
        })
        .collect();
    assert_eq!(
        r,
        vec![(NodeRequest::DownloadStorage, NodeOutcome::Unfinished)]
    );
}

// --- Erasing and formatting --------------------------------------------------------------------

#[test]
fn an_erase_is_one_write_and_its_ack() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, two_sessions());
    let first = p.erase_storage(ERASE_ONE, 3, at(100));
    assert_eq!(first.writes.len(), 1);
    assert_eq!(p.next_deadline(), Some(100 + ERASE_TIMEOUT_MS));
    let s = serve(&mut p, &mut node, first, 100);
    assert_eq!(
        node.seen,
        vec![(
            WRITE,
            PROPERTY_ERASE,
            vec![ERASE_ONE, 3, 0, b'E', b'R', b'A', b'S']
        )]
    );
    assert_eq!(
        s.result(),
        (
            NodeRequest::EraseStorage,
            NodeOutcome::Complete,
            "storage erase: session 3 erased".into()
        )
    );
    for (scope, handle, text) in [
        (ERASE_UP_TO, 4, "every session up to and including 4 erased"),
        (ERASE_ALL, 0, "every session erased"),
    ] {
        let s = {
            let first = p.erase_storage(scope, handle, at(200));
            serve(&mut p, &mut node, first, 200)
        };
        assert_eq!(s.result().2, format!("storage erase: {}", text));
    }
}

#[test]
fn an_erase_waits_its_own_timeout() {
    let mut p = ready_node();
    p.erase_storage(ERASE_ONE, 3, at(100));
    assert!(p.tick(at(100 + REPLY_TIMEOUT_MS)).is_empty());
    let out = p.tick(at(100 + ERASE_TIMEOUT_MS));
    let [NodeEvent::RequestResult { outcome, text, .. }] = &out.events[..] else {
        panic!("{:?}", out.events)
    };
    assert_eq!(*outcome, NodeOutcome::Unanswered);
    assert!(text.ends_with("within 2000 ms"), "{}", text);
}

#[test]
fn an_erase_of_an_open_session_is_refused_by_the_node() {
    let mut p = ready_node();
    p.erase_storage(ERASE_ONE, 3, at(100));
    let out = p.receive(&unhex(RX_BAD_ARG), at(110));
    let [NodeEvent::RequestResult { outcome, .. }] = &out.events[..] else {
        panic!("{:?}", out.events)
    };
    assert_eq!(*outcome, NodeOutcome::BadArgument);
}

#[test]
fn an_erase_scope_or_format_mode_past_the_last_is_not_sent() {
    let mut p = ready_node();
    for out in [
        p.erase_storage(ERASE_ALL + 1, 0, at(100)),
        p.format_storage(FORMAT_FULL + 1, at(100)),
    ] {
        assert!(out.writes.is_empty());
        let [NodeEvent::RequestResult { outcome, .. }] = &out.events[..] else {
            panic!("{:?}", out.events)
        };
        assert_eq!(*outcome, NodeOutcome::NotSent);
    }
}

#[test]
fn a_format_polls_info_until_it_is_done() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, two_sessions());
    let first = p.format_storage(FORMAT_FULL, at(100));
    let out = p.receive(&node.answer(&first.writes[0])[0], at(110));
    // Acknowledged: nothing until the first poll.
    assert!(out.is_empty());
    assert_eq!(p.next_deadline(), Some(110 + FORMAT_POLL_MS));
    let s = serve(&mut p, &mut node, out, 110);
    let states: Vec<(u8, u8)> = s
        .events
        .iter()
        .filter_map(|e| match e {
            NodeEvent::StorageInfo(i) => Some((i.state, i.format_percent)),
            _ => None,
        })
        .collect();
    assert_eq!(
        states,
        vec![
            (STATE_FORMATTING, 50),
            (STATE_FORMATTING, 50),
            (STATE_CHECKING, 50),
            (STATE_READY, 0)
        ]
    );
    assert_eq!(
        node.seen[0],
        (
            WRITE,
            PROPERTY_FORMAT,
            vec![FORMAT_FULL, b'F', b'R', b'M', b'T']
        )
    );
    assert_eq!(
        s.result(),
        (
            NodeRequest::FormatStorage,
            NodeOutcome::Complete,
            "storage format: full, now state 2 (READY), flags 0x00, 0 session(s), 12 of 131072 \
             KiB used"
                .into()
        )
    );
    // Each poll 250 ms after the last answer.
    assert_eq!(s.t, 110 + 4 * FORMAT_POLL_MS + 4);
}

#[test]
fn a_format_still_running_at_its_deadline_fails() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, vec![]);
    let first = p.format_storage(FORMAT_QUICK, at(100));
    node.answer(&first.writes[0]);
    node.formatting = usize::MAX;
    let out = p.receive(&unhex(RX_ACK), at(101));
    let s = serve(&mut p, &mut node, out, 101);
    let (_, outcome, text) = s.result();
    assert_eq!(outcome, NodeOutcome::Unanswered);
    assert_eq!(
        text,
        "storage format: the node was still FORMATTING after 120 s"
    );
    assert!(s.t >= 101 + FORMAT_TIMEOUT_MS);
}

/// A format that leaves the store in any state but READY did not do what it was asked: it ends
/// NOT_STORED, however the node acknowledged it.
#[test]
fn a_format_that_does_not_end_ready_is_not_stored() {
    for end in [
        STATE_UNFORMATTED,
        STATE_NAND_ERROR,
        STATE_STOCK_DATA,
        STATE_LOGGING,
    ] {
        let mut p = ready_node();
        let mut node = Node::with(end, vec![]);
        let first = p.format_storage(FORMAT_QUICK, at(100));
        let out = p.receive(&node.answer(&first.writes[0])[0], at(110));
        let s = serve(&mut p, &mut node, out, 110);
        let (request, outcome, text) = s.result();
        assert_eq!(request, NodeRequest::FormatStorage);
        assert_eq!(outcome, NodeOutcome::NotStored, "{text}");
        assert!(text.contains("after the format, not READY"), "{text}");
    }
}

/// A poll the node does not answer, busy as it may be with a full format's erases, is made again
/// until the format's own deadline, not taken as the format's failure.
#[test]
fn a_format_poll_the_node_misses_is_made_again() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, vec![]);
    let first = p.format_storage(FORMAT_FULL, at(100));
    let out = p.receive(&node.answer(&first.writes[0])[0], at(110));
    node.info_silent = 2;
    let s = serve(&mut p, &mut node, out, 110);
    let (_, outcome, text) = s.result();
    assert_eq!(outcome, NodeOutcome::Complete, "{text}");
    let polls = node
        .seen
        .iter()
        .filter(|(c, property, _)| *c == READ && *property == PROPERTY_INFO)
        .count();
    assert_eq!(polls, 2 + 4);
}

/// A node that answers no poll at all still fails the format, at its deadline.
#[test]
fn a_format_whose_polls_all_go_unanswered_fails_at_its_deadline() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, vec![]);
    let first = p.format_storage(FORMAT_QUICK, at(100));
    let out = p.receive(&node.answer(&first.writes[0])[0], at(110));
    node.info_silent = usize::MAX;
    let s = serve(&mut p, &mut node, out, 110);
    let (_, outcome, text) = s.result();
    assert_eq!(outcome, NodeOutcome::Unanswered, "{text}");
    assert!(s.t >= 110 + FORMAT_TIMEOUT_MS, "{}", s.t);
}

#[test]
fn a_call_queued_behind_a_format_waits_for_it() {
    let mut p = ready_node();
    let mut node = Node::with(STATE_READY, vec![]);
    let first = p.format_storage(FORMAT_QUICK, at(100));
    let out = p.receive(&node.answer(&first.writes[0])[0], at(101));
    assert!(out.is_empty());
    // Queued while the format waits for its first poll: not sent before it.
    assert!(p.read_storage_info(at(150)).is_empty());
    let s = serve(&mut p, &mut node, NodeOutput::default(), 150);
    let results: Vec<NodeRequest> = s
        .events
        .iter()
        .filter_map(|e| match e {
            NodeEvent::RequestResult { request, .. } => Some(*request),
            _ => None,
        })
        .collect();
    assert_eq!(
        results,
        vec![NodeRequest::FormatStorage, NodeRequest::ReadStorageInfo]
    );
}

// --- Conformance traces ------------------------------------------------------------------------
//
// The cases above through a traced node (conformance/README.md, "Node traces"), written to
// `conformance/staged-traces/node/`: the C ABI test and the TypeScript binding replay them.

const T0: u64 = 1_797_200_000_000;

/// A traced Verisense node, READY; the next free time.
fn traced_node(name: &str) -> (TracedNode, u64) {
    let mut node = TracedNode::new(name);
    node.connect(T0);
    for (i, r) in node_connect_replies().iter().enumerate() {
        node.receive(r, T0 + 10 * (i as u64 + 1));
    }
    assert_eq!(node.state(), State::Ready);
    (node, T0 + 100)
}

#[test]
fn trace_storage_listing() {
    let (mut t, t0) = traced_node("node_storage_list");
    let mut node = Node::with(
        STATE_READY,
        vec![
            held(
                3,
                5,
                "Shimmer_ABCD-003",
                vec![pattern(100, 0), pattern(20, 1)],
            ),
            held(4, 6, "Shimmer_ABCD-004", vec![]),
        ],
    );
    let out = t.read_storage_info(t0);
    let s = serve(&mut t, &mut node, out, t0);
    let out = t.read_storage_session(1, s.t + 10);
    let s = serve(&mut t, &mut node, out, s.t + 10);
    let out = t.read_storage_session(2, s.t + 10);
    let s = serve(&mut t, &mut node, out, s.t + 10);
    let out = t.read_storage_files(3, s.t + 10);
    let s = serve(&mut t, &mut node, out, s.t + 10);
    let out = t.list_storage(s.t + 10);
    let s = serve(&mut t, &mut node, out, s.t + 10);
    node.files_for = Some(9);
    let out = t.read_storage_files(3, s.t + 10);
    serve(&mut t, &mut node, out, s.t + 10);
}

#[test]
fn trace_storage_reads() {
    let (mut t, t0) = traced_node("node_storage_read");
    let mut node = Node::with(
        STATE_READY,
        vec![held(
            3,
            5,
            "Shimmer_ABCD-003",
            vec![pattern(1000, 7), pattern(300, 9)],
        )],
    );
    // Whole; a frame lost; a stall; a damaged frame; a stale END.
    let out = t.read_storage_window(3, 0, 100, 600, t0);
    let mut s = serve(&mut t, &mut node, out, t0);
    node.lose = vec![node.frames_sent + 1];
    let out = t.read_storage_window(3, 0, 0, 1000, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    node.no_end = 1;
    let out = t.read_storage_window(3, 1, 0, 300, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    node.damage = vec![node.frames_sent];
    let out = t.read_storage_window(3, 1, 0, 300, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    node.stale_end_first = true;
    let out = t.read_storage_window(3, 1, 0, 300, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    // Not sent; refused.
    t.read_storage_window(3, 0, 0, 0, s.t + 10);
    t.read_storage_window(3, 0, 0, 300, s.t + 20);
    t.receive(&unhex(RX_BAD_ARG), s.t + 30);
    // Whole files: across a lost frame, with the END lost, of no bytes.
    node.lose = vec![node.frames_sent + 2];
    let out = t.read_storage_file(3, 0, 1000, s.t + 40);
    s = serve(&mut t, &mut node, out, s.t + 40);
    node.no_end = 1;
    let out = t.read_storage_file(3, 1, 300, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    t.read_storage_file(3, 2, 0, s.t + 10);
}

#[test]
fn trace_storage_read_failures() {
    let (mut t, t0) = traced_node("node_storage_read_failures");
    let mut node = Node::with(
        STATE_READY,
        vec![held(3, 5, "Shimmer_ABCD-003", vec![pattern(1000, 7)])],
    );
    node.silent = 6;
    let out = t.read_storage_file(3, 0, 1000, t0);
    let mut s = serve(&mut t, &mut node, out, t0);
    node.bad_crc32 = 6;
    let out = t.read_storage_file(3, 0, 1000, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    node.nand_error = 6;
    let out = t.read_storage_file(3, 0, 1000, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    node.size_lie = Some(999);
    let out = t.read_storage_file(3, 0, 1000, s.t + 10);
    serve(&mut t, &mut node, out, s.t + 10);
}

#[test]
fn trace_storage_download() {
    let (mut t, t0) = traced_node("node_storage_download");
    let mut node = Node::with(STATE_READY, two_sessions());
    let out = t.download_storage(STAMP, t0);
    let mut s = serve(&mut t, &mut node, out, t0);
    // Refused: the state; a file off another device; a folder name.
    node.state = STATE_LOGGING;
    let out = t.download_storage(STAMP, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    node.state = STATE_READY;
    node.held[2].files[0] = NodeFile::new(61, 2)
        .mac("aabbccdd0196")
        .session_number(7)
        .build();
    let out = t.download_storage(STAMP, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    node.held[0].session.trial_folder = "../escape_1727000000".into();
    let out = t.download_storage(STAMP, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    // Lost part way.
    t.download_storage(STAMP, s.t + 10);
    t.link_lost("unplugged", s.t + 20);
}

#[test]
fn trace_storage_erase_and_format() {
    let (mut t, t0) = traced_node("node_storage_erase_format");
    let mut node = Node::with(STATE_READY, two_sessions());
    let out = t.erase_storage(ERASE_ONE, 3, t0);
    let mut s = serve(&mut t, &mut node, out, t0);
    let out = t.erase_storage(ERASE_UP_TO, 4, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    t.erase_storage(ERASE_ALL + 1, 0, s.t + 10);
    t.erase_storage(ERASE_ALL, 0, s.t + 20);
    t.receive(&unhex(RX_BAD_ARG), s.t + 30);
    node.unanswered_writes = true;
    let out = t.erase_storage(ERASE_ALL, 0, s.t + 40);
    s = serve(&mut t, &mut node, out, s.t + 40);
    node.unanswered_writes = false;
    let out = t.format_storage(FORMAT_QUICK, s.t + 10);
    s = serve(&mut t, &mut node, out, s.t + 10);
    t.format_storage(FORMAT_FULL + 1, s.t + 10);
}

#[test]
fn trace_storage_on_a_gq() {
    let mut t = TracedNode::new("node_storage_gq");
    t.connect(T0);
    for (i, r) in gq_connect_replies().iter().enumerate() {
        t.receive(r, T0 + 10 * (i as u64 + 1));
    }
    let t0 = T0 + 100;
    t.read_storage_info(t0);
    t.list_storage(t0 + 1);
    t.read_storage_file(3, 0, 100, t0 + 2);
    t.download_storage(STAMP, t0 + 3);
    t.erase_storage(ERASE_ALL, 0, t0 + 4);
    t.format_storage(FORMAT_QUICK, t0 + 5);
}
