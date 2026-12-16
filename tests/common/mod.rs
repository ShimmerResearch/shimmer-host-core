//! The recorded sessions and the Java reference exports, shared by the integration tests.
#![allow(dead_code)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs;
use std::path::PathBuf;

use shimmer_host_core::common::state::State;
use shimmer_host_core::logandstream::names::{FEATURE_LOG_START_NACK, SET_FEATURE_COMMAND};
use shimmer_host_core::logandstream::protocol::{
    Event, Output, NACK_COMMAND_PROCESSED, SET_CRC_COMMAND, SET_RWC_COMMAND,
};

pub mod companion_files;
pub mod older_shimmer3;
pub mod trace;
#[allow(unused_imports)]
pub use trace::*;

pub const SHIMMER3R_SESSION: &str = "tests/data/shimmer3r_2f31_handshake_stream10s.bytes.log";
pub const SHIMMER3_SESSION: &str = "tests/data/shimmer3_3e36_handshake_stream10s.bytes.log";
pub const SHIMMER3R_REFERENCE: &str = "tests/data/java_shimmer3r_session.csv";
pub const SHIMMER3_REFERENCE: &str = "tests/data/java_shimmer3_session.csv";

/// The words a call made in a state that cannot take it is refused with (DEV-1694).
pub fn refusal_in_state(call: &str, state: State) -> String {
    format!("{}() not sent; called in state {:?}", call, state)
}

/// A call made in a state that cannot take it (DEV-1694): nothing written, and only the
/// `Discarded` event that says why, not a result of its own and not an error. The session goes on.
#[track_caller]
pub fn assert_refused_in_state(out: &Output, call: &str, state: State) {
    assert!(out.writes.is_empty(), "{}() wrote {:?}", call, out.writes);
    assert_eq!(
        out.events,
        vec![Event::Discarded(refusal_in_state(call, state))],
        "{}() in state {:?}",
        call,
        state
    );
}

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Milliseconds since the first TX or RX line.
    pub time_ms: u64,
    pub tx: bool,
    pub data: Vec<u8>,
}

/// One entry per BLE write (TX) or notification (RX); other lines are skipped.
pub fn load_session(path: &str) -> Vec<Entry> {
    let text = fs::read_to_string(repo(path)).expect("recording");
    let mut entries = Vec::new();
    let mut first = None;
    for line in text.lines() {
        let tx = line.contains(" TX ");
        if !tx && !line.contains(" RX ") {
            continue;
        }
        let (Some(open), Some(close)) = (line.find('['), line.rfind(']')) else {
            continue;
        };
        let t: Vec<u64> = line[..12]
            .split([':', '.'])
            .map(|n| n.parse().unwrap())
            .collect();
        let ms = ((t[0] * 60 + t[1]) * 60 + t[2]) * 1000 + t[3];
        let first_ms = *first.get_or_insert(ms);
        let data = line[open + 1..close]
            .split_whitespace()
            .map(|h| u8::from_str_radix(h.trim_start_matches("0x"), 16).unwrap())
            .collect();
        entries.push(Entry {
            time_ms: ms - first_ms,
            tx,
            data,
        });
    }
    entries
}

/// Answers each write with the RX entries recorded after the same command.
///
/// One write the recordings cannot hold is answered as their firmware answers it: the
/// handshake's SET_FEATURE with FEATURE_LOG_START_NACK, which came after every recorded release.
/// Firmware with SET_FEATURE but not that feature NACKs it, at once, in the checksum mode the
/// last SET_CRC chose (log-and-stream-common docs/SHIMMER3_BT_COMMUNICATION_PROTOCOL.md §7.12).
pub struct SessionResponder {
    pub entries: Vec<Entry>,
    pub cursor: usize,
    pub unanswered: Vec<Vec<u8>>,
    /// Checksum bytes on each reply, as the last SET_CRC written set them.
    crc_bytes: usize,
    /// How the log-start NACK opt-in is answered: NACKed unless a test says otherwise.
    pub opt_in: OptInReply,
}

/// How a scripted device answers the handshake's SET_FEATURE with FEATURE_LOG_START_NACK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptInReply {
    /// ACK: firmware with the feature (log-and-stream-common DEV-1701).
    Ack,
    /// NACK: firmware with SET_FEATURE but not the feature, as every recorded release.
    Nack,
    /// Nothing.
    Silent,
}

/// The NACK firmware without FEATURE_LOG_START_NACK sends it, with `crc_bytes` checksum bytes.
pub fn log_start_nack_refusal(crc_bytes: usize) -> Vec<u8> {
    let mut nack = vec![NACK_COMMAND_PROCESSED];
    let crc = shimmer_host_core::common::crc::crc(&nack);
    nack.extend_from_slice(&crc[..crc_bytes]);
    nack
}

/// Whether a write is the handshake's opt-in to the log-start NACK.
pub fn is_log_start_nack_opt_in(written: &[u8]) -> bool {
    written.len() == 3 && written[0] == SET_FEATURE_COMMAND && written[1] == FEATURE_LOG_START_NACK
}

impl SessionResponder {
    pub fn new(entries: Vec<Entry>) -> Self {
        SessionResponder {
            entries,
            cursor: 0,
            unanswered: Vec::new(),
            crc_bytes: 0,
            opt_in: OptInReply::Nack,
        }
    }

    fn same_command(recorded: &[u8], written: &[u8]) -> bool {
        // The clock in SET_RWC always differs.
        !recorded.is_empty()
            && !written.is_empty()
            && recorded[0] == written[0]
            && (written[0] == SET_RWC_COMMAND || recorded == written)
    }

    fn answer_at(&self, tx: usize) -> (u64, Vec<Entry>) {
        let rx = self.entries[tx + 1..]
            .iter()
            .take_while(|e| !e.tx)
            .cloned()
            .collect();
        (self.entries[tx].time_ms, rx)
    }

    /// When the recorded command was sent, and the notifications that followed it.
    pub fn answer(&mut self, written: &[u8]) -> Option<(u64, Vec<Entry>)> {
        if written.len() == 2 && written[0] == SET_CRC_COMMAND {
            self.crc_bytes = usize::from(written[1]);
        }
        if is_log_start_nack_opt_in(written) {
            let data = match self.opt_in {
                OptInReply::Nack => log_start_nack_refusal(self.crc_bytes),
                OptInReply::Ack => {
                    let mut ack = vec![0xFF];
                    let crc = shimmer_host_core::common::crc::crc(&ack);
                    ack.extend_from_slice(&crc[..self.crc_bytes]);
                    ack
                }
                OptInReply::Silent => return Some((0, Vec::new())),
            };
            let reply = Entry {
                time_ms: 0,
                tx: false,
                data,
            };
            return Some((0, vec![reply]));
        }
        if let Some(next) = (self.cursor..self.entries.len()).find(|&i| self.entries[i].tx) {
            if Self::same_command(&self.entries[next].data, written) {
                let answer = self.answer_at(next);
                self.cursor = next + 1 + answer.1.len();
                return Some(answer);
            }
        }
        if let Some(i) = (0..self.entries.len())
            .find(|&i| self.entries[i].tx && Self::same_command(&self.entries[i].data, written))
        {
            return Some(self.answer_at(i));
        }
        self.unanswered.push(written.to_vec());
        None
    }
}

/// Connects at `start_ms` and runs the handshake against a recorded session, answering each write
/// as recorded and delayed as recorded, until the protocol is READY; returns the time then.
pub fn handshake(p: &mut Traced, session: &str, start_ms: u64) -> u64 {
    handshake_with(p, load_session(session), start_ms)
}

/// A recorded session's handshake, its firmware version replaced.
pub fn session_on(session: &str, version: (u8, u8, u8)) -> Vec<Entry> {
    let mut entries = load_session(session);
    let reply = entries
        .iter_mut()
        .find(|e| !e.tx && e.data.starts_with(&[0xFF, 0x2F]))
        .expect("the FW_VERSION reply");
    let (major, minor, internal) = version;
    reply.data = vec![0xFF, 0x2F, 0x03, 0x00, major, 0x00, minor, internal];
    entries
}

/// `handshake`, against a recorded session's entries as a test changed them.
pub fn handshake_with(p: &mut Traced, entries: Vec<Entry>, start_ms: u64) -> u64 {
    handshake_answering(p, entries, start_ms, OptInReply::Nack)
}

/// `handshake_with`, its log-start NACK opt-in answered as `opt_in` says.
pub fn handshake_answering(
    p: &mut Traced,
    entries: Vec<Entry>,
    start_ms: u64,
    opt_in: OptInReply,
) -> u64 {
    run_handshake(p, entries, start_ms, opt_in, |_| false)
}

/// `handshake_with`, stopped as soon as the protocol writes what `stop_at` picks out, before that
/// write is answered. Returns the time it was written.
pub fn handshake_until_written(
    p: &mut Traced,
    entries: Vec<Entry>,
    start_ms: u64,
    stop_at: impl Fn(&[u8]) -> bool,
) -> u64 {
    run_handshake(p, entries, start_ms, OptInReply::Nack, stop_at)
}

fn run_handshake(
    p: &mut Traced,
    entries: Vec<Entry>,
    start_ms: u64,
    opt_in: OptInReply,
    stop_at: impl Fn(&[u8]) -> bool,
) -> u64 {
    let mut responder = SessionResponder::new(entries);
    responder.opt_in = opt_in;
    let mut pending: BinaryHeap<Reverse<(u64, u64, Vec<u8>)>> = BinaryHeap::new();
    let mut order = 0;
    let mut now = start_ms;
    let mut answer = |out: Output, now: u64, pending: &mut BinaryHeap<_>| -> bool {
        for w in out.writes {
            if stop_at(&w) {
                return true;
            }
            if let Some((tx_time, rx)) = responder.answer(&w) {
                for e in rx {
                    order += 1;
                    pending.push(Reverse((
                        now + e.time_ms.saturating_sub(tx_time),
                        order,
                        e.data,
                    )));
                }
            }
        }
        false
    };
    let out = p.connect(now);
    if answer(out, now, &mut pending) {
        return now;
    }
    while p.state() != State::Ready {
        assert_ne!(p.state(), State::Failed, "the recorded handshake failed");
        let next_delivery = pending.peek().map(|Reverse((t, _, _))| *t);
        let out = match (next_delivery, p.next_deadline()) {
            (Some(t), d) if d.is_none_or(|d| t <= d) => {
                let Reverse((when, _, data)) = pending.pop().unwrap();
                now = now.max(when);
                p.receive(&data, now)
            }
            (_, Some(d)) => {
                now = d;
                p.tick(now)
            }
            _ => panic!("the handshake stalled"),
        };
        if answer(out, now, &mut pending) {
            return now;
        }
    }
    now
}

/// The notifications that answer START_STREAMING: every RX after its TX, up to the next TX.
pub fn stream_notifications(entries: &[Entry]) -> Vec<Vec<u8>> {
    let start = entries
        .iter()
        .position(|e| e.tx && e.data.first() == Some(&0x07))
        .expect("START_STREAMING");
    entries[start + 1..]
        .iter()
        .take_while(|e| !e.tx)
        .map(|e| e.data.clone())
        .collect()
}

/// The raw timestamps (Timestamp, UNCAL) of every sample the Java decoder produced.
pub fn java_timestamps(reference: &str) -> Vec<u32> {
    let text = fs::read_to_string(repo(reference)).expect("Java reference");
    let mut lines = text.lines();
    let header: Vec<&str> = lines.next().unwrap().split(',').collect();
    let column = header
        .iter()
        .position(|h| *h == "Timestamp|UNCAL|Ticks")
        .expect("timestamp column");
    lines
        .map(|l| l.split(',').nth(column).unwrap().parse::<f64>().unwrap() as u32)
        .collect()
}

/// A Java reference export: one column per channel and format ("Accel_LN_X|CAL|m/(s^2)"), one
/// row per sample, as API_00030_PythonReferenceTest writes it.
pub struct JavaReference {
    /// (channel, "CAL" or "UNCAL", units)
    pub columns: Vec<(String, String, String)>,
    pub rows: Vec<Vec<f64>>,
}

pub fn java_reference(reference: &str) -> JavaReference {
    let text = fs::read_to_string(repo(reference)).expect("Java reference");
    let mut lines = text.lines();
    let columns = lines.next().unwrap().split(',').skip(1).map(|h| {
        let parts: Vec<&str> = h.split('|').collect();
        (
            parts[0].to_string(),
            parts[1].to_string(),
            parts[2].to_string(),
        )
    });
    JavaReference {
        columns: columns.collect(),
        rows: lines
            .map(|l| l.split(',').skip(1).map(java_double).collect())
            .collect(),
    }
}

/// Double.toString's output: "1.0519714E7", "NaN", "Infinity".
pub fn java_double(text: &str) -> f64 {
    match text {
        "NaN" => f64::NAN,
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ => text
            .parse()
            .unwrap_or_else(|_| panic!("not a double: {}", text)),
    }
}

/// Equal to the last bit, sign of zero included (any NaN equal to any NaN).
pub fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

pub fn repo_text(path: &str) -> String {
    fs::read_to_string(repo(path)).expect(path)
}

pub fn repo_bytes(path: &str) -> Vec<u8> {
    fs::read(repo(path)).expect(path)
}
