//! The recorded sensor: a Shimmer3 or Shimmer3R, a dock, a base or a Verisense that answers from
//! the conformance traces (conformance/traces), for trying a host, an app or a page with no
//! hardware on the desk. Every binding's recorded sensor is this, behind the C ABI
//! (`recorded_*`): a binding only keeps time and moves bytes.
//!
//! A trace records a device's side of a session: after each write the host made, the bytes the
//! device sent back, with their times. The recorded sensor does the same. When the host writes,
//! it finds that write in the traces and sends back what the device sent after it, at the pace it
//! was sent. A write made more than once is answered as the first trace that recorded it answered
//! it each time, in turn, the last answer again after that. A write it has no exact record of is
//! answered as the first recorded write of its kind: its opcode; for a dock frame, its command,
//! length, component and property; for a Verisense request, its header, and a debug command's
//! mode. A write it has no record of at all goes unanswered, as a real device leaves a command it
//! did not understand.
//!
//! A replay cannot give what a device keeps, so a LogAndStream device's own state is kept here,
//! across connections, as the device keeps it:
//! - **The link's checksum mode** (SET_CRC), which a new link starts without. Every reply is framed
//!   for the mode in force, whatever mode it was recorded in.
//! - **Its memory:** the configuration (InfoMem), the calibration dump, the expansion board's
//!   memory and its ID page. Each is what the recordings read of it, with what the host has written
//!   over it. A read is answered from it, at any address and length.
//! - **Its clock,** which runs from when it was set (SET_RWC), or from the first value a recording
//!   read. A set that arrives while the device is sensing (streaming, SD logging or both) is
//!   acknowledged but waits until both have stopped, and the clock reads on unchanged until then.
//!   It then reads the time the host asked for, as if set on arrival. A later set while still
//!   sensing replaces an earlier one. This is the firmware's rule (log-and-stream-common's
//!   ShimRtc_setRwc, docs/SHIMMER3_TIMEKEEPING.md §3, DEV-1539), so that a session keeps one
//!   timeline.
//! - **Whether it is streaming and logging,** from the host's acknowledged starts and stops.
//!   Streaming also ends with its link, as the firmware's does when the host disconnects; logging
//!   carries on.
//! - **The red LED** (TOGGLE_LED), which the status then carries as bit 7 of its first byte.
//! - **The Bluetooth module's version** after the module's update.
//!
//! The inquiry and the stream stay as recorded: a sensor turned on in the configuration reads back
//! on, but the stream does not grow a channel. The setting commands of a running device
//! (`LogAndStreamProtocol::write_running_settings`) are acknowledged and change nothing the host
//! reads, for the same reason.
//!
//! Its test hooks hold the answers to the writes that match until released, answer the next write
//! that matches with a given reply (a NACK, a reply cut short), send bytes unasked (a status push),
//! and drop the link, whatever the protocol.
//!
//! A device answers the writes made to it in the order they were made, and so does the recorded
//! sensor (DEV-1741). Each reply is timed from the write it answers, as recorded, so a later
//! write's reply, recorded sooner after its write, could otherwise overtake an earlier one still
//! on its way: when the host sends a command again after its reply is late, say. So a write made
//! while replies to earlier writes have not all been delivered is answered once they have, each of
//! its replies at its recorded time from then, as a device that takes one command at a time. A
//! START's stream is no reply to wait for, only its first send, the ACK: a command made while
//! streaming is answered among the packets, as the firmware answers it. A stop cancels what waits
//! with every send still on its way.
//!
//! Nothing here keeps time or calls back. Each call takes the host's monotonic time and returns
//! what the device does, as actions: bytes to send after a delay, the link dropped, and the module
//! update channel's news. The host reports each send as it delivers it (`sent`), which is how a
//! STOP knows where the stream it ends had got to, and which hands over the answers to the writes
//! that waited for it.

use std::collections::{HashMap, VecDeque};

use crate::common::crc::crc;
use crate::if820::crc32;
use crate::logandstream::event_channel::{self, FrameLength};
use crate::logandstream::model::DeviceModel;
use crate::logandstream::sd_transfer;

/// The first line of each kind of trace.
const PROTOCOL_TRACE: &str = "shimmer-host-core-trace";
const DOCK_TRACE: &str = "shimmer-host-core-dock-trace";
const SMART_DOCK_TRACE: &str = "shimmer-host-core-smart-dock-trace";
const VERISENSE_TRACE: &str = "shimmer-host-core-verisense-session-trace";
/// A Verisense session trace's calls that carry no time.
const UNTIMED_VERISENSE_CALLS: [&str; 5] = ["new", "retry", "retrybegin", "retrycancel", "retryfailed"];

const ACK: u8 = 0xFF;
const NACK: u8 = 0xFE;
const DATA_PACKET: u8 = 0x00;
const INSTREAM: u8 = 0x8A;
const INQUIRY: u8 = 0x01;
const TOGGLE_LED: u8 = 0x06;
const START_STREAMING: u8 = 0x07;
const STOP_STREAMING: u8 = 0x20;
const START_SDBT: u8 = 0x70;
const STOP_SDBT: u8 = 0x97;
const START_LOGGING_ONLY: u8 = 0x92;
const STOP_LOGGING_ONLY: u8 = 0x93;
const SET_CRC: u8 = 0x8B;
const SET_INFOMEM: u8 = 0x8C;
const GET_INFOMEM: u8 = 0x8E;
const INFOMEM_RESPONSE: u8 = 0x8D;
const SET_RWC: u8 = 0x8F;
const GET_RWC: u8 = 0x91;
const RWC_RESPONSE: u8 = 0x90;
const SET_CALIB_DUMP: u8 = 0x98;
const GET_CALIB_DUMP: u8 = 0x9A;
const RSP_CALIB_DUMP: u8 = 0x99;
const SET_DAUGHTER_CARD_ID: u8 = 0x64;
const GET_DAUGHTER_CARD_ID: u8 = 0x66;
const DAUGHTER_CARD_ID_RESPONSE: u8 = 0x65;
const SET_DAUGHTER_CARD_MEM: u8 = 0x67;
const GET_DAUGHTER_CARD_MEM: u8 = 0x69;
const DAUGHTER_CARD_MEM_RESPONSE: u8 = 0x68;
const GET_BT_VERSION_STR: u8 = 0xA1;
const BT_VERSION_STR_RESPONSE: u8 = 0xA2;
const SET_DATA_RATE_TEST: u8 = 0xA4;
const DATA_RATE_TEST_RESPONSE: u8 = 0xA5;
const SET_FACTORY_TEST: u8 = 0xA8;
const STATUS_RESPONSE: u8 = 0x71;
const SD_FILE_DATA: u8 = 0xC5;
const SD_FILE_STATUS: u8 = 0xC6;
/// The status's red LED: bit 7 of its first byte (shimmerStatus.toggleLedRedCmd).
const RED_LED: u8 = 0x80;
/// The configuration's flat address, where older firmware addresses it from 0x1800.
const LEGACY_INFOMEM_BASE: usize = 0x1800;

/// A Verisense's stream started and stopped: WRITE of STREAMING, 1 and 2.
const VERISENSE_STREAM_START: [u8; 4] = [0x2A, 0x01, 0x00, 0x01];
const VERISENSE_STREAM_STOP: [u8; 4] = [0x2A, 0x01, 0x00, 0x02];
/// A dock frame starts with `$`; its command, length, component and property follow.
const DOCK_FRAME: u8 = 0x24;

/// The least time before a reply, by default, so that none arrives inside the write that asked.
pub const DEFAULT_MIN_REPLY_MS: u64 = 2;
/// A Shimmer3R's clock: ticks a second.
pub const TICKS_PER_SECOND: u64 = 32768;

/// What the recorded sensor answers, from the traces it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    /// LogAndStream over Bluetooth: a Shimmer3 or Shimmer3R.
    LogAndStream,
    /// The dock protocol, on a USB port (`dock_capture_view`).
    Dock,
    /// A base's command port (`smart_dock_capture_view`).
    SmartDock,
    /// A Verisense over BLE (`verisense_session_*`).
    Verisense,
}

/// What the device does, for the host to carry out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Send these bytes to the host after `after_ms`, then report them sent (`sent(id)`) and
    /// carry out what that returns.
    Send { id: u32, after_ms: u64, bytes: Vec<u8> },
    /// Cancel every Send not yet delivered.
    Cancel,
    /// The link has ended: tell the host's side it is lost, with the reason.
    Lost { reason: String },
    /// After `after_ms`, drop the link with the reason (`drop`), as a module restarting does.
    DropAfter { after_ms: u64, reason: String },
    /// The module update channel opened, or reopened, after `after_ms`.
    UpdateOpened { after_ms: u64 },
    /// The module update channel's oldest write still pending has been written, after `after_ms`.
    UpdateWritten { after_ms: u64 },
    /// The module sends this status on the update channel after `after_ms`.
    UpdateStatus { after_ms: u64, status: u8 },
}

/// A setting of the recorded sensor (`set_option`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// The least time before a reply, in milliseconds.
    MinReplyMs,
    /// A data write to the module update channel longer than this many bytes is never written, as
    /// on a link short of airtime; 0, none.
    UpdateStallAbove,
    /// Each data byte written to the update channel takes this many milliseconds.
    UpdateByteDelayMs,
    /// After the module restarts on its new firmware, the device reports the old version for one
    /// more connection: 1 on, 0 off.
    UpdateLateRestart,
    /// The module refuses every VERIFY: 1 on, 0 off.
    UpdateRefuseVerify,
}

#[derive(Debug, Clone)]
struct Reply {
    bytes: Vec<u8>,
    /// After the write, on the trace's clock.
    after_ms: u64,
}

#[derive(Debug, Clone)]
struct Exchange {
    write: Vec<u8>,
    replies: Vec<Reply>,
    /// The link's checksum mode the replies were recorded in.
    crc_mode: u8,
    /// The trace it came from.
    trace: usize,
    /// The size of the data packets on its connection, after their header and before their
    /// checksum.
    packet_size: Option<usize>,
}

/// What a trace says of the device: enough to tell where its frames end.
#[derive(Debug, Clone, Copy)]
struct TraceDevice {
    hardware_version: u8,
    /// How many bytes its status carries (`DeviceModel::status_byte_count`).
    status_bytes: usize,
}

/// One of the device's memories: what the recordings read of it, and what the host wrote.
#[derive(Debug, Clone, Default)]
struct Memory {
    recorded: Vec<Option<u8>>,
    written: Vec<Option<u8>>,
}

impl Memory {
    fn grow(v: &mut Vec<Option<u8>>, len: usize) {
        if v.len() < len {
            v.resize(len, None);
        }
    }

    fn record(&mut self, at: usize, data: &[u8]) {
        Self::grow(&mut self.recorded, at + data.len());
        for (i, &b) in data.iter().enumerate() {
            self.recorded[at + i].get_or_insert(b);
        }
    }

    fn write(&mut self, at: usize, data: &[u8]) {
        Self::grow(&mut self.written, at + data.len());
        for (i, &b) in data.iter().enumerate() {
            self.written[at + i] = Some(b);
        }
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.written
            .get(at)
            .copied()
            .flatten()
            .or_else(|| self.recorded.get(at).copied().flatten())
    }

    fn written_in(&self, at: usize, len: usize) -> bool {
        (at..at + len).any(|i| self.written.get(i).copied().flatten().is_some())
    }

    fn known(&self) -> bool {
        self.recorded.iter().chain(&self.written).any(Option::is_some)
    }

    /// The bytes at `at`, as the device holds them; a byte nothing read or wrote reads 0xFF, as an
    /// erased memory does. None if nothing of this memory is known.
    fn read(&self, at: usize, len: usize) -> Option<Vec<u8>> {
        self.known()
            .then(|| (at..at + len).map(|i| self.byte(i).unwrap_or(0xFF)).collect())
    }
}

/// The four memories a LogAndStream device is read and written by address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Store {
    /// The configuration: SET_INFOMEM, GET_INFOMEM → `[0x8D][length][bytes]`.
    InfoMem,
    /// The calibration dump: SET_CALIB_DUMP, GET_CALIB_DUMP → `[0x99][length][offset u16][bytes]`.
    CalibDump,
    /// The expansion board's memory: SET_DAUGHTER_CARD_MEM, GET_DAUGHTER_CARD_MEM →
    /// `[0x68][length][bytes]`.
    CardMemory,
    /// The expansion board's ID page: SET_DAUGHTER_CARD_ID, GET_DAUGHTER_CARD_ID →
    /// `[0x65][length][bytes]`.
    CardId,
}

/// A memory command: the store, whether it writes, its address and length, and for a write its
/// bytes.
struct MemoryCommand<'a> {
    store: Store,
    write: bool,
    at: usize,
    len: usize,
    data: &'a [u8],
}

fn memory_command(w: &[u8]) -> Option<MemoryCommand<'_>> {
    let (store, write) = match *w.first()? {
        SET_INFOMEM => (Store::InfoMem, true),
        GET_INFOMEM => (Store::InfoMem, false),
        SET_CALIB_DUMP => (Store::CalibDump, true),
        GET_CALIB_DUMP => (Store::CalibDump, false),
        SET_DAUGHTER_CARD_MEM => (Store::CardMemory, true),
        GET_DAUGHTER_CARD_MEM => (Store::CardMemory, false),
        SET_DAUGHTER_CARD_ID => (Store::CardId, true),
        GET_DAUGHTER_CARD_ID => (Store::CardId, false),
        _ => return None,
    };
    let len = *w.get(1)? as usize;
    // The ID page has a one-byte offset; the others two, LSB first.
    let (at, data_start) = if store == Store::CardId {
        (*w.get(2)? as usize, 3)
    } else {
        (u16::from_le_bytes([*w.get(2)?, *w.get(3)?]) as usize, 4)
    };
    let at = if store == Store::InfoMem && at >= LEGACY_INFOMEM_BASE {
        at - LEGACY_INFOMEM_BASE
    } else {
        at
    };
    let data = if write {
        let data = w.get(data_start..)?;
        if data.len() < len {
            return None;
        }
        &data[..len]
    } else {
        &[]
    };
    Some(MemoryCommand { store, write, at, len, data })
}

/// Whether the device keeps what this write sets: memory by address, its clock or its red LED; or
/// takes it without the host reading a change: the setting commands of a running device
/// (SET_SAMPLING_RATE, SET_SENSORS, SET_GSR_RANGE, SET_INTERNAL_EXP_POWER_ENABLE), acknowledged,
/// while the inquiry stays as recorded.
fn kept_by_the_device(w: &[u8]) -> bool {
    memory_command(w).is_some_and(|c| c.write)
        || matches!((w[0], w.len()), (0x05, 3) | (0x08, 4) | (0x21, 2) | (0x5E, 2))
        || (w[0] == SET_RWC && w.len() >= 9)
        || (w[0] == TOGGLE_LED && w.len() == 1)
}

/// A memory read's reply, before its checksum: the response and what it carries.
fn memory_reply(cmd: &MemoryCommand, data: &[u8]) -> Vec<u8> {
    let mut out = vec![ACK];
    match cmd.store {
        Store::InfoMem => out.extend([INFOMEM_RESPONSE, cmd.len as u8]),
        Store::CalibDump => {
            let at = (cmd.at as u16).to_le_bytes();
            out.extend([RSP_CALIB_DUMP, cmd.len as u8, at[0], at[1]]);
        }
        Store::CardMemory => out.extend([DAUGHTER_CARD_MEM_RESPONSE, cmd.len as u8]),
        Store::CardId => out.extend([DAUGHTER_CARD_ID_RESPONSE, cmd.len as u8]),
    }
    out.extend_from_slice(data);
    out
}

/// Where the bytes a memory read's reply carries start, after its ACK.
fn memory_reply_header(store: Store) -> usize {
    match store {
        Store::CalibDump => 5,
        _ => 3,
    }
}

/// A piece of a reply: a frame with the link's checksum (its content here, without it), or bytes
/// the device sends without the link's checksum (an SD transfer's frames and an event record,
/// which carry their own; the factory test's text).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Framed(Vec<u8>),
    Raw(Vec<u8>),
}

/// The response a command is answered with after its ACK, and whether in-stream (`[0x8A][..]`).
fn expected_response(command: u8) -> Option<(u8, bool)> {
    Some(match command {
        INQUIRY => (0x02, false),
        0x3F => (0x25, false),
        0x2E => (0x2F, false),
        GET_DAUGHTER_CARD_ID => (DAUGHTER_CARD_ID_RESPONSE, false),
        GET_DAUGHTER_CARD_MEM => (DAUGHTER_CARD_MEM_RESPONSE, false),
        GET_INFOMEM => (INFOMEM_RESPONSE, false),
        GET_CALIB_DUMP => (RSP_CALIB_DUMP, false),
        GET_RWC => (RWC_RESPONSE, false),
        GET_BT_VERSION_STR => (BT_VERSION_STR_RESPONSE, false),
        0xA7 => (0xA6, false),
        0x63 => (0x62, false),
        0x2C => (0x2D, false),
        0x59 => (0x58, false),
        0xB9 => (0xBA, false),
        0xBC => (0xBD, false),
        sd_transfer::SD_LIST_DIR_COMMAND => (sd_transfer::SD_LIST_DIR_RESPONSE, false),
        sd_transfer::SD_FILE_STAT_COMMAND => (sd_transfer::SD_FILE_STAT_RESPONSE, false),
        sd_transfer::SD_FREE_SPACE_COMMAND => (sd_transfer::SD_FREE_SPACE_RESPONSE, false),
        sd_transfer::SD_DELETE_COMMAND => (sd_transfer::SD_DELETE_RESPONSE, false),
        0x72 => (STATUS_RESPONSE, true),
        0x95 => (0x94, true),
        _ => return None,
    })
}

/// The candidate lengths of a response's payload, after its opcode at `d[q]`: one where the format
/// says, two where it depends on firmware the checksum then tells apart.
fn response_payload_lengths(device: &TraceDevice, d: &[u8], q: usize) -> Vec<usize> {
    let r = d[q];
    let len_at = |i: usize| d.get(q + i).map(|&n| n as usize);
    let one = |n: Option<usize>| n.into_iter().collect::<Vec<_>>();
    match r {
        0x02 => {
            // The settings, then the channel list; a Shimmer3R's settings are longer.
            let mut out = Vec::new();
            for (settings, count_at) in [(11, 9), (8, 6)] {
                if let Some(n) = len_at(1 + count_at) {
                    out.push(settings + n);
                }
            }
            if device.hardware_version != 10 {
                out.reverse();
            }
            out
        }
        0x25 => vec![1],
        0x2F => vec![6],
        0x2D => vec![84],
        0x58 => vec![22],
        0x62 | DAUGHTER_CARD_ID_RESPONSE | DAUGHTER_CARD_MEM_RESPONSE | INFOMEM_RESPONSE
        | BT_VERSION_STR_RESPONSE | 0xA6 => one(len_at(1).map(|n| 1 + n)),
        RSP_CALIB_DUMP => one(len_at(1).map(|n| 3 + n)),
        RWC_RESPONSE => vec![8],
        0xBA => vec![event_channel::STATUS_LENGTH],
        0xBD => vec![crate::logandstream::audio::STATUS_LENGTH],
        sd_transfer::SD_LIST_DIR_RESPONSE
        | sd_transfer::SD_FILE_STAT_RESPONSE
        | sd_transfer::SD_FREE_SPACE_RESPONSE
        | sd_transfer::SD_DELETE_RESPONSE => {
            one(d.get(q + 1..).and_then(|rest| sd_transfer::reply_length(r, rest)))
        }
        STATUS_RESPONSE => {
            let n = device.status_bytes;
            vec![n, 3 - n]
        }
        0x94 => vec![3],
        _ => Vec::new(),
    }
}

/// Splits a reply the device sent in checksum mode `mode` into its frames, as the firmware framed
/// them. `command` is what it answers, and `packet_size` the size of a data packet on its link,
/// after its header and before its checksum. Returns the pieces, each with where it ends in `d`, and whether all of `d` was split:
/// what follows the last piece found is not a frame this knows.
fn split_frames(
    d: &[u8],
    mode: u8,
    command: &[u8],
    device: &TraceDevice,
    packet_size: Option<usize>,
) -> (Vec<(Piece, usize)>, bool) {
    let m = mode as usize;
    let opcode = command.first().copied().unwrap_or(0);
    let expected = expected_response(opcode);
    // Whether a framed content of this length at p is a frame: its checksum checks out, or with
    // none, it fits.
    let checks = |p: usize, len: usize| -> bool {
        let end = p + len + m;
        if end > d.len() || len == 0 {
            return false;
        }
        m == 0 || crc(&d[p..p + len])[..m] == d[p + len..end]
    };
    let mut out = Vec::new();
    let mut p = 0;
    let mut acked = false;
    while p < d.len() {
        // The factory test's report is text with no framing, after its ACK.
        if opcode == SET_FACTORY_TEST && acked {
            out.push((Piece::Raw(d[p..].to_vec()), d.len()));
            return (out, true);
        }
        let b = d[p];
        let mut framed: Vec<usize> = Vec::new();
        let mut raw: Option<usize> = None;
        match b {
            ACK => {
                if let Some((r, false)) = expected {
                    if d.get(p + 1) == Some(&r) {
                        for n in response_payload_lengths(device, d, p + 1) {
                            framed.push(2 + n);
                        }
                    }
                }
                // An in-stream reply: the one asked for, a late one, or a status pushed with its
                // ACK prefix.
                if d.get(p + 1) == Some(&INSTREAM)
                    && matches!(d.get(p + 2), Some(&STATUS_RESPONSE) | Some(&0x94))
                {
                    for n in response_payload_lengths(device, d, p + 2) {
                        framed.push(3 + n);
                    }
                }
                framed.push(1);
            }
            NACK => framed.push(1),
            DATA_PACKET => {
                if let Some(size) = packet_size {
                    framed.push(1 + size);
                }
            }
            // The data-rate test's packets carry no checksum; one the stop cut short ends where
            // the stop's ACK starts.
            DATA_RATE_TEST_RESPONSE if opcode == SET_DATA_RATE_TEST => {
                let cut = d.len().saturating_sub(1 + m);
                let n = if p + 5 > cut && cut > p && d[cut] == ACK { cut - p } else { 5 };
                raw = Some(n);
            }
            INSTREAM => match d.get(p + 1) {
                Some(&event_channel::EVENT_RECORD_RESPONSE) => {
                    if let FrameLength::Frame(n) = event_channel::frame_length(&d[p..]) {
                        raw = Some(n);
                    }
                }
                Some(&SD_FILE_DATA) => {
                    if let (Some(&lo), Some(&hi)) = (d.get(p + 5), d.get(p + 6)) {
                        raw = Some(7 + u16::from_le_bytes([lo, hi]) as usize + 2);
                    }
                }
                Some(&SD_FILE_STATUS) => raw = Some(10),
                Some(&STATUS_RESPONSE) => {
                    for n in response_payload_lengths(device, d, p + 1) {
                        framed.push(2 + n);
                    }
                }
                _ => {}
            },
            _ => {}
        }
        if let Some(n) = raw.filter(|&n| p + n <= d.len()) {
            out.push((Piece::Raw(d[p..p + n].to_vec()), p + n));
            p += n;
            continue;
        }
        let Some(len) = framed.into_iter().find(|&len| checks(p, len)) else {
            return (out, false);
        };
        if b == ACK {
            acked = true;
        }
        out.push((Piece::Framed(d[p..p + len].to_vec()), p + len + m));
        p += len + m;
    }
    (out, true)
}

/// A frame's content with the checksum for `mode`.
fn framed(content: &[u8], mode: u8) -> Vec<u8> {
    let mut out = content.to_vec();
    if mode > 0 && !content.is_empty() {
        out.extend_from_slice(&crc(content)[..mode as usize]);
    }
    out
}

/// The recorded period of a stream's data packets, from the bytes after its ACK: the length at
/// which they begin with DATA_PACKET. The recording's chunks are the link's, and do not line up
/// with packets.
fn packet_period(replies: &[Reply]) -> Option<usize> {
    let lead = usize::from(replies.first().is_some_and(|r| r.bytes.first() == Some(&ACK)));
    let data: Vec<u8> = replies[lead.min(replies.len())..]
        .iter()
        .flat_map(|r| r.bytes.iter().copied())
        .collect();
    (4..=256).take_while(|&n| data.len() / n >= 20).find(|&n| {
        let packets = (data.len() / n).min(200);
        (0..packets).all(|k| data[k * n] == DATA_PACKET)
    })
}

/// Where each whole Verisense message in `d` ends: a message is its header, its length (2 bytes,
/// LSB first) and that many bytes.
fn verisense_message_ends(d: &[u8]) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut at = 0;
    while at + 3 <= d.len() {
        let end = at + 3 + u16::from_le_bytes([d[at + 1], d[at + 2]]) as usize;
        if end > d.len() {
            break;
        }
        ends.push(end);
        at = end;
    }
    ends
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok())
        .collect()
}

/// Every write in a trace, with what the device sent after it until the next write. A protocol,
/// dock or base trace has `write <bytes>` and `call receive <monotonic> <wall> <bytes>`; a
/// Verisense session trace `write <with response> <bytes>` and `call receive <monotonic> <bytes>`,
/// and a session made afresh at each `call new`.
fn exchanges_of(text: &str, answers: Answers, trace: usize) -> Vec<Exchange> {
    let verisense = answers == Answers::Verisense;
    let mut out: Vec<Exchange> = Vec::new();
    // Each exchange's connection, for its device's packets.
    let mut connections: Vec<usize> = Vec::new();
    let mut connection = 0usize;
    let mut current: Option<(usize, u64)> = None;
    let mut call_ms = 0u64;
    let mut mode = 0u8;
    for line in text.lines() {
        let fields: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        match fields.first().copied() {
            Some("call") => {
                let what = fields.get(1).copied().unwrap_or("");
                if what == "connect" && !verisense {
                    connection += 1;
                    mode = 0;
                    current = None;
                }
                if verisense && what == "new" {
                    current = None;
                }
                if verisense && UNTIMED_VERISENSE_CALLS.contains(&what) {
                    continue;
                }
                call_ms = fields.get(2).and_then(|t| t.parse().ok()).unwrap_or(call_ms);
                let received = if verisense { fields.get(3) } else { fields.get(4) };
                if what == "receive" {
                    if let (Some((i, at)), Some(bytes)) = (current, received.and_then(|h| unhex(h))) {
                        if !bytes.is_empty() {
                            out[i].replies.push(Reply { bytes, after_ms: call_ms.saturating_sub(at) });
                        }
                    }
                }
            }
            Some("write") => {
                let hex = if verisense { fields.get(2) } else { fields.get(1) };
                let Some(write) = hex.and_then(|h| unhex(h)).filter(|w| !w.is_empty()) else {
                    continue;
                };
                // Close the previous exchange: a checksum mode set takes effect from its ACK.
                if answers == Answers::LogAndStream {
                    if let Some((i, _)) = current {
                        settle_mode(&out[i], &mut mode);
                    }
                }
                let crc_mode = if answers == Answers::LogAndStream && write[0] == SET_CRC && write.len() == 2 {
                    // Its own ACK comes in the new mode.
                    write[1].min(2)
                } else {
                    mode
                };
                out.push(Exchange { write, replies: Vec::new(), crc_mode, trace, packet_size: None });
                connections.push(connection);
                current = Some((out.len() - 1, call_ms));
            }
            _ => {}
        }
    }
    if answers == Answers::LogAndStream {
        size_packets(&mut out, &connections);
    }
    out
}

/// Each exchange's data packet size, as its connection's device then streams them: from its
/// hardware and firmware versions and its last inquiry, as a host sizes them; or failing an
/// inquiry, from the period at which its stream's packets begin.
fn size_packets(exchanges: &mut [Exchange], connections: &[usize]) {
    let mut model = DeviceModel::new();
    let mut size: Option<usize> = None;
    let mut connection = usize::MAX;
    for i in 0..exchanges.len() {
        if connections[i] != connection {
            connection = connections[i];
            model = DeviceModel::new();
            size = None;
        }
        let e = &mut exchanges[i];
        if size.is_none() && matches!(e.write[0], START_STREAMING | START_SDBT) {
            size = packet_period(&e.replies).map(|p| p.saturating_sub(1 + e.crc_mode as usize));
        }
        e.packet_size = size;
        let joined: Vec<u8> = e.replies.iter().flat_map(|r| r.bytes.iter().copied()).collect();
        let after = |response: u8| {
            joined
                .windows(2)
                .position(|w| w == [ACK, response])
                .map(|at| &joined[at + 2..])
        };
        match e.write.as_slice() {
            [0x3F] => {
                if let Some(&hw) = after(0x25).and_then(|r| r.first()) {
                    model.hardware_version = hw;
                }
            }
            [0x2E] => {
                if let Some(v) = after(0x2F).and_then(|r| r.get(..6)) {
                    model.firmware_identifier = u16::from_le_bytes([v[0], v[1]]);
                    model.firmware_version = (u16::from_le_bytes([v[2], v[3]]), v[4], v[5]);
                }
            }
            [INQUIRY] => {
                if let Some(inquiry) = after(0x02) {
                    let settings = model.inquiry_settings_length();
                    let count = inquiry.get(model.inquiry_channel_count_index()).copied();
                    if let Some(count) = count.filter(|&n| inquiry.len() >= settings + n as usize) {
                        let _ = count;
                        model.apply_inquiry(inquiry);
                        size = Some(model.packet_size);
                    }
                }
            }
            _ => {}
        }
    }
}

/// After a SET_CRC exchange: the mode is the one it asked for if the device acknowledged it.
fn settle_mode(e: &Exchange, mode: &mut u8) {
    if e.write[0] == SET_CRC
        && e.write.len() == 2
        && e.replies.first().and_then(|r| r.bytes.first()) == Some(&ACK)
    {
        *mode = e.write[1].min(2);
    }
}

/// What a write is answered by when no recording holds it exactly.
fn kind_of(answers: Answers, write: &[u8]) -> Vec<u8> {
    match answers {
        Answers::Verisense => {
            // A debug command (property 9, FW_DEBUG) by its mode too: the payload's first byte
            // after the two of its length.
            if write[0] & 0x0F == 9 && write.len() >= 4 {
                vec![write[0], write[3]]
            } else {
                vec![write[0]]
            }
        }
        _ if write[0] == DOCK_FRAME && write.len() >= 5 => write[..5].to_vec(),
        _ => vec![write[0]],
    }
}

/// A start's stream, while its replies are being sent.
#[derive(Debug, Clone)]
struct Stream {
    /// The replies scheduled: their ids and bytes.
    replies: Vec<(u32, Vec<u8>)>,
    /// Where each whole packet or message ends, in bytes from the stream's first.
    ends: Vec<usize>,
    /// The next reply not yet sent.
    next: usize,
    /// Bytes sent so far.
    sent: usize,
}

impl Stream {
    /// How many bytes are left of the packet or message in flight.
    fn left(&self) -> usize {
        self.ends.iter().find(|&&e| e >= self.sent).map_or(0, |&e| e - self.sent)
    }
}

#[derive(Debug, Clone)]
struct Hold {
    id: u32,
    prefix: Vec<u8>,
    /// The writes held, each with the link it came on.
    queue: Vec<(u64, Vec<u8>)>,
}

/// The device's clock: the ticks it read at a moment of the host's.
#[derive(Debug, Clone, Copy)]
struct Clock {
    ticks: u64,
    at_ms: u64,
}

#[derive(Debug, Clone, Default)]
struct UpdateChannel {
    open: bool,
    received: Vec<u8>,
    size: u32,
}

/// A device that answers from conformance traces. See the module's documentation.
#[derive(Debug, Clone)]
pub struct RecordedSensor {
    answers: Option<Answers>,
    exchanges: Vec<Exchange>,
    devices: Vec<TraceDevice>,
    by_write: HashMap<Vec<u8>, Vec<usize>>,
    by_kind: HashMap<Vec<u8>, Vec<usize>>,
    answered: HashMap<(bool, Vec<u8>), usize>,

    open: bool,
    /// Which link is open: one more at each `open`.
    link: u64,
    next_id: u32,
    stream: Option<Stream>,
    min_reply_ms: u64,
    /// The replies handed to the host and not yet delivered: their sends' ids, a START's stream
    /// aside.
    on_their_way: Vec<u32>,
    /// The answers to writes made while earlier replies were on their way, in order: each write's
    /// actions and its replies' ids, handed over once everything before it has been delivered.
    waiting: VecDeque<(Vec<Action>, Vec<u32>)>,

    // The device's state, across links.
    crc_mode: u8,
    memories: [Memory; 4],
    clock: Option<Clock>,
    /// A clock set made while sensing, which the clock takes once streaming and logging have both
    /// stopped.
    clock_set_waiting: Option<Clock>,
    /// Streaming: from an acknowledged START_STREAMING or START_SDBT to a stop or the link's end.
    streaming: bool,
    /// Logging to its SD card: from an acknowledged START_SDBT or START_LOGGING_ONLY to a stop.
    logging: bool,
    /// The red LED once the host has toggled it; until then, as recorded (off at power-up).
    red_led: Option<bool>,
    module_version: Option<String>,
    version_after_update: Option<String>,
    /// Links still to open after a restart before the new version is reported.
    version_switch_in: Option<u32>,

    // The hooks.
    holds: Vec<Hold>,
    next_hold: u32,
    failures: Vec<(Vec<u8>, Vec<u8>)>,

    // The module update channel and its settings.
    update: UpdateChannel,
    update_stall_above: usize,
    update_byte_delay_ms: u64,
    update_late_restart: bool,
    update_refuse_verify: bool,
}

impl Default for RecordedSensor {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordedSensor {
    pub fn new() -> Self {
        RecordedSensor {
            answers: None,
            exchanges: Vec::new(),
            devices: Vec::new(),
            by_write: HashMap::new(),
            by_kind: HashMap::new(),
            answered: HashMap::new(),
            open: false,
            link: 0,
            next_id: 0,
            stream: None,
            min_reply_ms: DEFAULT_MIN_REPLY_MS,
            on_their_way: Vec::new(),
            waiting: VecDeque::new(),
            crc_mode: 0,
            memories: Default::default(),
            clock: None,
            clock_set_waiting: None,
            streaming: false,
            logging: false,
            red_led: None,
            module_version: None,
            version_after_update: None,
            version_switch_in: None,
            holds: Vec::new(),
            next_hold: 0,
            failures: Vec::new(),
            update: UpdateChannel::default(),
            update_stall_above: 0,
            update_byte_delay_ms: 0,
            update_late_restart: false,
            update_refuse_verify: false,
        }
    }

    /// Adds a trace, after those already added, which take precedence where two record a write.
    /// Every trace must be of one kind: a Verisense's cannot be mixed with a Shimmer's.
    pub fn add_trace(&mut self, text: &str) -> Result<(), String> {
        let first = text.lines().next().unwrap_or("").trim_end_matches('\r');
        let kind = first.split('\t').next().unwrap_or("");
        let answers = match kind {
            PROTOCOL_TRACE => Answers::LogAndStream,
            DOCK_TRACE => Answers::Dock,
            SMART_DOCK_TRACE => Answers::SmartDock,
            VERISENSE_TRACE => Answers::Verisense,
            // A trace written for a test, with no first line: a protocol trace's writes and
            // receives.
            _ if text.lines().any(|l| l.starts_with("write\t")) => Answers::LogAndStream,
            _ => return Err(format!("not a trace: its first line is \"{first}\"")),
        };
        if let Some(already) = self.answers {
            let mixed = (already == Answers::Verisense) != (answers == Answers::Verisense);
            if mixed {
                return Err("a Verisense's traces cannot be mixed with a Shimmer's".to_string());
            }
        } else {
            self.answers = Some(answers);
        }
        let trace = self.devices.len();
        let exchanges = exchanges_of(text, answers, trace);
        self.devices.push(device_of(&exchanges));
        let start = self.exchanges.len();
        self.exchanges.extend(exchanges);
        let mut own: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
        let mut own_kind: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
        for i in start..self.exchanges.len() {
            let e = &self.exchanges[i];
            own.entry(e.write.clone()).or_default().push(i);
            own_kind.entry(kind_of(answers, &e.write)).or_default().push(i);
        }
        for (k, v) in own {
            self.by_write.entry(k).or_insert(v);
        }
        for (k, v) in own_kind {
            self.by_kind.entry(k).or_insert(v);
        }
        if answers == Answers::LogAndStream {
            self.learn_memory(start);
        }
        Ok(())
    }

    /// What it answers, once it has a trace.
    pub fn answers(&self) -> Option<Answers> {
        self.answers
    }

    /// Changes a setting.
    pub fn set(&mut self, setting: Setting, value: u64) {
        match setting {
            Setting::MinReplyMs => self.min_reply_ms = value,
            Setting::UpdateStallAbove => self.update_stall_above = value as usize,
            Setting::UpdateByteDelayMs => self.update_byte_delay_ms = value,
            Setting::UpdateLateRestart => self.update_late_restart = value != 0,
            Setting::UpdateRefuseVerify => self.update_refuse_verify = value != 0,
        }
    }

    /// The Bluetooth module's version text once a module update has been verified and the module
    /// has restarted: what GET_BT_VERSION_STR then answers. Unset, it answers as recorded.
    pub fn set_version_after_update(&mut self, text: &str) {
        self.version_after_update = Some(text.to_string());
    }

    /// Reads into the memories what each recorded read of them returned.
    fn learn_memory(&mut self, from: usize) {
        for i in from..self.exchanges.len() {
            let e = &self.exchanges[i];
            let Some(cmd) = memory_command(&e.write).filter(|c| !c.write) else {
                continue;
            };
            let joined: Vec<u8> = e.replies.iter().flat_map(|r| r.bytes.iter().copied()).collect();
            let device = self.devices[e.trace];
            let (pieces, _) = split_frames(&joined, e.crc_mode, &e.write, &device, e.packet_size);
            let Some(Piece::Framed(content)) = pieces.first().map(|(p, _)| p) else {
                continue;
            };
            let header = memory_reply_header(cmd.store);
            if content.len() == header + cmd.len {
                let data = content[header..].to_vec();
                self.memories[cmd.store as usize].record(cmd.at, &data);
            }
        }
    }

    // --- The link ------------------------------------------------------------------------------

    /// A new link: each write answered from its first recording again, no checksum, no stream.
    pub fn open(&mut self, _now_ms: u64) {
        self.end_link();
        self.open = true;
        self.link += 1;
        self.answered.clear();
        self.crc_mode = 0;
        if let Some(n) = self.version_switch_in.as_mut() {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.version_switch_in = None;
                self.module_version = self.version_after_update.clone();
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The host closed the link.
    pub fn close(&mut self) -> Vec<Action> {
        if !self.open {
            return Vec::new();
        }
        self.open = false;
        self.end_link();
        vec![Action::Cancel]
    }

    /// The link drops, as a device out of range would: what was to be sent is not, and the host's
    /// side is told. Nothing if no link is open.
    pub fn drop_link(&mut self, reason: &str) -> Vec<Action> {
        if !self.open {
            return Vec::new();
        }
        self.open = false;
        self.end_link();
        vec![Action::Cancel, Action::Lost { reason: reason.to_string() }]
    }

    /// The link has ended, and the stream with it: the firmware stops streaming when the host
    /// disconnects (ShimBt_handleBtRfCommStateChange), and logging carries on. Nothing still on its
    /// way, or waiting, is delivered.
    fn end_link(&mut self) {
        self.stream = None;
        self.on_their_way.clear();
        self.waiting.clear();
        self.streaming = false;
        self.sensing_changed();
    }

    /// Sensing: streaming, SD logging or both (the firmware's shimmerStatus.sensing).
    fn sensing(&self) -> bool {
        self.streaming || self.logging
    }

    /// Once streaming and logging have both stopped, a clock set that waited takes effect: the
    /// clock reads the time the host asked for, as if set on arrival. The firmware keeps the set
    /// as its difference from the clock on arrival and adds it to the clock as it reads at the stop
    /// (ShimRtc_applyDeferredRwc); with the clock running at its rate in between, the two are the
    /// same.
    fn sensing_changed(&mut self) {
        if !self.sensing() {
            if let Some(set) = self.clock_set_waiting.take() {
                self.clock = Some(set);
            }
        }
    }

    /// The host wrote these bytes. Err if no link is open.
    pub fn write(&mut self, bytes: &[u8], now_ms: u64) -> Result<Vec<Action>, &'static str> {
        if !self.open {
            return Err("the link is closed");
        }
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(hold) = self.holds.iter_mut().find(|h| bytes.starts_with(&h.prefix)) {
            hold.queue.push((self.link, bytes.to_vec()));
            return Ok(Vec::new());
        }
        if let Some(at) = self.failures.iter().position(|(m, _)| bytes.starts_with(m)) {
            let (_, reply) = self.failures.remove(at);
            let mut out = Vec::new();
            let content = reply;
            if content.first() == Some(&ACK) {
                self.apply_write(bytes, now_ms, None);
            }
            let sent = if self.answers == Some(Answers::LogAndStream) {
                framed(&content, self.crc_mode)
            } else {
                content
            };
            self.send(&mut out, sent, 0);
            return Ok(self.in_turn(out));
        }
        let out = self.answer(bytes, now_ms);
        Ok(self.in_turn(out))
    }

    /// The host delivered the send with this id. What the device then sends: once every reply on
    /// its way has been delivered, the answers to the writes that waited for them.
    pub fn sent(&mut self, id: u32) -> Vec<Action> {
        if let Some(s) = self.stream.as_mut() {
            if let Some(i) = s.replies.iter().position(|(rid, _)| *rid == id) {
                if i >= s.next {
                    for (_, b) in &s.replies[s.next..=i] {
                        s.sent += b.len();
                    }
                    s.next = i + 1;
                }
            }
        }
        self.on_their_way.retain(|&on_its_way| on_its_way != id);
        let mut out = Vec::new();
        while self.on_their_way.is_empty() {
            let Some((actions, replies)) = self.waiting.pop_front() else {
                break;
            };
            out.extend(actions);
            self.on_their_way = replies;
        }
        out
    }

    /// A write's answer, in the order the device answers: handed over now if no earlier reply is
    /// still on its way, and otherwise once they all have been delivered (`sent`). Its replies are
    /// every send but a START's stream after its first, which a command made while streaming does
    /// not wait for. A stop's CANCEL cancels what waits, with every send on its way.
    fn in_turn(&mut self, out: Vec<Action>) -> Vec<Action> {
        if out.contains(&Action::Cancel) {
            self.on_their_way.clear();
            self.waiting.clear();
        }
        if out.is_empty() {
            return out;
        }
        let stream = self.stream.as_ref().map_or(&[][..], |s| s.replies.get(1..).unwrap_or_default());
        let replies: Vec<u32> = out
            .iter()
            .filter_map(|a| match a {
                Action::Send { id, .. } if !stream.iter().any(|(sid, _)| sid == id) => Some(*id),
                _ => None,
            })
            .collect();
        if self.on_their_way.is_empty() && self.waiting.is_empty() {
            self.on_their_way = replies;
            out
        } else {
            self.waiting.push_back((out, replies));
            Vec::new()
        }
    }

    fn send(&mut self, out: &mut Vec<Action>, bytes: Vec<u8>, after_ms: u64) -> u32 {
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        out.push(Action::Send { id, after_ms: after_ms.max(self.min_reply_ms), bytes });
        id
    }

    /// The next of a write's recorded answers, in turn, the last again after that.
    fn next(&mut self, exact: bool, key: &[u8]) -> Option<usize> {
        let answers = if exact { self.by_write.get(key)? } else { self.by_kind.get(key)? };
        if answers.is_empty() {
            return None;
        }
        let n = self.answered.entry((exact, key.to_vec())).or_insert(0);
        let i = answers[(*n).min(answers.len() - 1)];
        *n += 1;
        Some(i)
    }

    fn is_start(&self, w: &[u8]) -> bool {
        match self.answers {
            Some(Answers::Verisense) => w == VERISENSE_STREAM_START,
            Some(Answers::LogAndStream) => matches!(w[0], START_STREAMING | START_SDBT),
            _ => false,
        }
    }

    fn is_stop(&self, w: &[u8]) -> bool {
        match self.answers {
            Some(Answers::Verisense) => w == VERISENSE_STREAM_STOP,
            Some(Answers::LogAndStream) => matches!(w[0], STOP_STREAMING | STOP_SDBT),
            _ => false,
        }
    }

    /// Stops the stream being sent: what is left of the packet or message in flight.
    fn end_stream(&mut self) -> Option<Vec<u8>> {
        let s = self.stream.take()?;
        let mut remaining = s.left();
        let mut tail = Vec::new();
        for (_, b) in &s.replies[s.next..] {
            if remaining == 0 {
                break;
            }
            let take = remaining.min(b.len());
            tail.extend_from_slice(&b[..take]);
            remaining -= take;
        }
        (!tail.is_empty()).then_some(tail)
    }

    fn answer(&mut self, w: &[u8], now_ms: u64) -> Vec<Action> {
        let mut out = Vec::new();
        let ls = self.answers == Some(Answers::LogAndStream);
        let answers = self.answers.unwrap_or(Answers::LogAndStream);
        // A stop ends the stream being sent, after the packet or message in flight, as the
        // firmware does: one cut short would swallow the stop's ACK.
        let tail = if self.is_stop(w) {
            let tail = self.end_stream();
            out.push(Action::Cancel);
            tail
        } else {
            None
        };
        let delay = u64::from(tail.is_some());
        if let Some(tail) = tail {
            self.send(&mut out, tail, 0);
        }
        let exact = self.next(true, w);
        let exchange = exact.or_else(|| {
            let kind = kind_of(answers, w);
            self.next(false, &kind)
        });
        let exchange = match exchange {
            Some(i) => Some(i),
            // A STOP with no recording: the ACK a Shimmer3R sends under the 1-byte checksum the
            // recorded handshake asks for, framed as the link is.
            None if ls && w[0] == STOP_STREAMING => {
                let bytes = framed(&[ACK], self.crc_mode);
                self.send(&mut out, bytes, 10 + delay);
                self.apply_write(w, now_ms, None);
                return out;
            }
            // A write the device's own state takes, which no recording makes: acknowledged, and
            // kept.
            None if ls && kept_by_the_device(w) => {
                let bytes = framed(&[ACK], self.crc_mode);
                self.send(&mut out, bytes, 10 + delay);
                self.apply_write(w, now_ms, None);
                return out;
            }
            None => None,
        };
        if !ls {
            let Some(i) = exchange else { return out };
            let replies = self.exchanges[i].replies.clone();
            if self.is_start(w) {
                self.start_stream_verisense(&mut out, replies);
            } else {
                for r in replies {
                    self.send(&mut out, r.bytes, r.after_ms + delay);
                }
            }
            return out;
        }

        // A checksum mode set takes effect at its ACK, which comes in the new mode.
        if w[0] == SET_CRC && w.len() == 2 {
            let acked = exchange.is_some_and(|i| {
                self.exchanges[i].replies.first().and_then(|r| r.bytes.first()) == Some(&ACK)
            });
            if acked {
                self.crc_mode = w[1].min(2);
            }
        }

        // What the device's own state answers.
        let first_ms = exchange
            .and_then(|i| self.exchanges[i].replies.first().map(|r| r.after_ms))
            .unwrap_or(20)
            + delay;
        if let Some(content) = self.answer_from_state(w, exchange, now_ms) {
            let bytes = framed(&content, self.crc_mode);
            self.send(&mut out, bytes, first_ms);
            return out;
        }
        let Some(i) = exchange else { return out };
        let replies = self.render(i);
        let acked = replies.first().and_then(|r| r.bytes.first()) == Some(&ACK);
        if self.is_start(w) {
            self.start_stream(&mut out, i, replies, delay);
        } else {
            for r in replies {
                self.send(&mut out, r.bytes, r.after_ms + delay);
            }
        }
        // A stop stops, as the stream being sent did above, whatever its recording starts with: the
        // packet that was in flight can come before its ACK.
        if acked || self.is_stop(w) {
            self.apply_write(w, now_ms, Some(i));
        }
        out
    }

    /// The reply the device's state gives a read, before its checksum; None to answer as recorded.
    fn answer_from_state(&mut self, w: &[u8], exchange: Option<usize>, now_ms: u64) -> Option<Vec<u8>> {
        if let Some(cmd) = memory_command(w).filter(|c| !c.write) {
            let memory = &self.memories[cmd.store as usize];
            // As recorded, turn by turn, until the host writes there or asks what no recording
            // read exactly.
            let recorded_exactly = self.by_write.contains_key(w);
            if recorded_exactly && !memory.written_in(cmd.at, cmd.len) {
                return None;
            }
            let data = memory.read(cmd.at, cmd.len)?;
            return Some(memory_reply(&cmd, &data));
        }
        match w[0] {
            GET_RWC if w.len() == 1 => {
                let clock = match self.clock {
                    Some(c) => c,
                    None => {
                        // The clock runs from the first value a recording read.
                        let i = exchange?;
                        let e = &self.exchanges[i];
                        let joined: Vec<u8> = e.replies.iter().flat_map(|r| r.bytes.iter().copied()).collect();
                        let device = self.devices[e.trace];
                        let (pieces, _) = split_frames(&joined, e.crc_mode, &e.write, &device, e.packet_size);
                        let Some((Piece::Framed(c), _)) = pieces.first() else { return None };
                        if c.len() != 10 || c[1] != RWC_RESPONSE {
                            return None;
                        }
                        let ticks = u64::from_le_bytes(c[2..10].try_into().ok()?);
                        let clock = Clock { ticks, at_ms: now_ms };
                        self.clock = Some(clock);
                        clock
                    }
                };
                let ticks = clock.ticks + now_ms.saturating_sub(clock.at_ms) * TICKS_PER_SECOND / 1000;
                let mut c = vec![ACK, RWC_RESPONSE];
                c.extend_from_slice(&ticks.to_le_bytes());
                Some(c)
            }
            GET_BT_VERSION_STR if w.len() == 1 => {
                let text = self.module_version.as_ref()?;
                let bytes = text.as_bytes();
                let n = bytes.len().min(255);
                let mut c = vec![ACK, BT_VERSION_STR_RESPONSE, n as u8];
                c.extend_from_slice(&bytes[..n]);
                Some(c)
            }
            _ => None,
        }
    }

    /// What a write the device acknowledged changes.
    fn apply_write(&mut self, w: &[u8], now_ms: u64, _exchange: Option<usize>) {
        if let Some(cmd) = memory_command(w).filter(|c| c.write) {
            let data = cmd.data.to_vec();
            self.memories[cmd.store as usize].write(cmd.at, &data);
            return;
        }
        match w[0] {
            SET_RWC if w.len() >= 9 => {
                let ticks = u64::from_le_bytes(w[1..9].try_into().unwrap_or([0; 8]));
                let set = Clock { ticks, at_ms: now_ms };
                // While sensing it waits for the stop, a later set replacing it (ShimRtc_setRwc).
                if self.sensing() {
                    self.clock_set_waiting = Some(set);
                } else {
                    self.clock = Some(set);
                }
            }
            TOGGLE_LED if w.len() == 1 => self.red_led = Some(!self.red_led.unwrap_or(false)),
            START_STREAMING if w.len() == 1 => self.streaming = true,
            START_SDBT if w.len() == 1 => {
                self.streaming = true;
                self.logging = true;
            }
            START_LOGGING_ONLY if w.len() == 1 => self.logging = true,
            STOP_STREAMING if w.len() == 1 => {
                self.streaming = false;
                self.sensing_changed();
            }
            STOP_SDBT if w.len() == 1 => {
                self.streaming = false;
                self.logging = false;
                self.sensing_changed();
            }
            STOP_LOGGING_ONLY if w.len() == 1 => {
                self.logging = false;
                self.sensing_changed();
            }
            _ => {}
        }
    }

    /// An exchange's replies as the device now sends them: framed for the link's checksum mode,
    /// with the red LED in its status. As recorded, chunk for chunk, where nothing changes them.
    fn render(&self, i: usize) -> Vec<Reply> {
        let e = &self.exchanges[i];
        let touches_status = expected_response(e.write[0]) == Some((STATUS_RESPONSE, true))
            || e.replies.iter().any(|r| r.bytes.windows(2).any(|w| w == [INSTREAM, STATUS_RESPONSE]));
        if e.crc_mode == self.crc_mode && !(self.red_led.is_some() && touches_status) {
            return e.replies.clone();
        }
        let joined: Vec<u8> = e.replies.iter().flat_map(|r| r.bytes.iter().copied()).collect();
        let device = self.devices[e.trace];
        let (pieces, complete) = split_frames(&joined, e.crc_mode, &e.write, &device, e.packet_size);
        // Each recorded chunk's end, and its time.
        let mut chunk_ends = Vec::new();
        let mut at = 0;
        for r in &e.replies {
            at += r.bytes.len();
            chunk_ends.push((at, r.after_ms));
        }
        let time_of = |end: usize| {
            chunk_ends
                .iter()
                .find(|(e, _)| *e >= end)
                .map_or_else(|| chunk_ends.last().map_or(0, |c| c.1), |c| c.1)
        };
        let mut out: Vec<Reply> = Vec::new();
        let mut push = |bytes: Vec<u8>, after_ms: u64| match out.last_mut() {
            Some(last) if last.after_ms == after_ms => last.bytes.extend(bytes),
            _ => out.push(Reply { bytes, after_ms }),
        };
        let mut done = 0;
        for (piece, end) in pieces {
            let bytes = match piece {
                Piece::Framed(mut content) => {
                    self.overlay_status(&mut content);
                    framed(&content, self.crc_mode)
                }
                Piece::Raw(b) => b,
            };
            push(bytes, time_of(end));
            done = end;
        }
        if !complete && done < joined.len() {
            // Bytes not known as frames: as recorded.
            push(joined[done..].to_vec(), time_of(joined.len()));
        }
        out
    }

    /// The red LED in a status frame: bit 7 of its first status byte.
    fn overlay_status(&self, content: &mut [u8]) {
        let at = match content {
            [ACK, INSTREAM, STATUS_RESPONSE, ..] => 3,
            [INSTREAM, STATUS_RESPONSE, ..] => 2,
            _ => return,
        };
        if let (Some(b), Some(on)) = (content.get_mut(at), self.red_led) {
            *b = (*b & !RED_LED) | if on { RED_LED } else { 0 };
        }
    }

    /// A start's replies sent as its stream: cut to whole frames, so that a STOP after all of it
    /// is acknowledged too.
    fn start_stream(&mut self, out: &mut Vec<Action>, i: usize, replies: Vec<Reply>, delay: u64) {
        let e = &self.exchanges[i];
        let joined: Vec<u8> = replies.iter().flat_map(|r| r.bytes.iter().copied()).collect();
        let device = self.devices[e.trace];
        let (pieces, _) = split_frames(&joined, self.crc_mode, &e.write, &device, e.packet_size);
        let ends: Vec<usize> = pieces.iter().map(|(_, end)| *end).collect();
        let keep = ends.last().copied().unwrap_or(joined.len());
        let mut stream = Stream { replies: Vec::new(), ends, next: 0, sent: 0 };
        let mut at = 0;
        for r in replies {
            if at >= keep {
                break;
            }
            let take = r.bytes.len().min(keep - at);
            at += take;
            let id = self.send(out, r.bytes[..take].to_vec(), r.after_ms + delay);
            stream.replies.push((id, r.bytes[..take].to_vec()));
        }
        self.stream = Some(stream);
    }

    fn start_stream_verisense(&mut self, out: &mut Vec<Action>, replies: Vec<Reply>) {
        let joined: Vec<u8> = replies.iter().flat_map(|r| r.bytes.iter().copied()).collect();
        let ends = verisense_message_ends(&joined);
        let keep = ends.last().copied().unwrap_or(0);
        let mut stream = Stream { replies: Vec::new(), ends, next: 0, sent: 0 };
        let mut at = 0;
        for r in replies {
            if at >= keep {
                break;
            }
            let take = r.bytes.len().min(keep - at);
            at += take;
            let id = self.send(out, r.bytes[..take].to_vec(), r.after_ms);
            stream.replies.push((id, r.bytes[..take].to_vec()));
        }
        self.stream = Some(stream);
    }

    // --- The hooks -------------------------------------------------------------------------------

    /// Holds the answers to every write that starts with `prefix` (one byte: its opcode or header)
    /// from now until released. Returns the hold's id.
    pub fn hold(&mut self, prefix: &[u8]) -> u32 {
        self.next_hold += 1;
        self.holds.push(Hold { id: self.next_hold, prefix: prefix.to_vec(), queue: Vec::new() });
        self.next_hold
    }

    /// How many writes a hold holds.
    pub fn held(&self, hold: u32) -> usize {
        self.holds.iter().find(|h| h.id == hold).map_or(0, |h| h.queue.len())
    }

    /// Ends a hold, answering each write it held, in order, as if it had just been made (after the
    /// replies still on their way), unless its link has since ended.
    pub fn release(&mut self, hold: u32, now_ms: u64) -> Vec<Action> {
        let Some(at) = self.holds.iter().position(|h| h.id == hold) else {
            return Vec::new();
        };
        let held = self.holds.remove(at);
        let mut out = Vec::new();
        for (link, w) in held.queue {
            if self.open && link == self.link {
                let answer = self.answer(&w, now_ms);
                out.extend(self.in_turn(answer));
            }
        }
        out
    }

    /// Answers the next write that starts with `prefix` with `reply` instead of its recording,
    /// which is left for the write after it. On LogAndStream the reply is framed as the link is.
    pub fn fail_next(&mut self, prefix: &[u8], reply: &[u8]) {
        self.failures.push((prefix.to_vec(), reply.to_vec()));
    }

    /// The device sends these bytes now, unasked: a status push, an event record. On LogAndStream
    /// the bytes are a frame, given without its checksum, and framed as the link is. Nothing if no
    /// link is open.
    pub fn push(&mut self, bytes: &[u8], _now_ms: u64) -> Vec<Action> {
        if !self.open || bytes.is_empty() {
            return Vec::new();
        }
        let sent = if self.answers == Some(Answers::LogAndStream) {
            framed(bytes, self.crc_mode)
        } else {
            bytes.to_vec()
        };
        let mut out = Vec::new();
        self.send(&mut out, sent, 0);
        out
    }

    // --- The Bluetooth module's update channel (a Shimmer3R's IF820, over BLE) -----------------

    /// The update channel opened: a healthy module, its plain service.
    pub fn update_open(&mut self, _now_ms: u64) -> Vec<Action> {
        self.update = UpdateChannel { open: true, ..Default::default() };
        vec![Action::UpdateOpened { after_ms: 30 }]
    }

    /// The update channel opened again after a stall, the transfer kept.
    pub fn update_reconnect(&mut self, _now_ms: u64) -> Vec<Action> {
        self.update.open = true;
        vec![Action::UpdateOpened { after_ms: 30 }]
    }

    /// A write to the update channel: to its data characteristic, or its control point.
    pub fn update_write(&mut self, to_data: bool, bytes: &[u8], _now_ms: u64) -> Vec<Action> {
        if to_data {
            if self.update_stall_above > 0 && bytes.len() > self.update_stall_above {
                return Vec::new();
            }
            self.update.received.extend_from_slice(bytes);
            let after_ms = 5 + self.update_byte_delay_ms * bytes.len() as u64;
            return vec![Action::UpdateWritten { after_ms }];
        }
        let mut out = vec![Action::UpdateWritten { after_ms: 5 }];
        let word = |at: usize| {
            bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let status = match bytes.first() {
            // PREPARE_DOWNLOAD's size.
            Some(2) => {
                self.update.size = word(1);
                self.update.received.clear();
                Some(0)
            }
            // VERIFY, with the image's CRC-32.
            Some(3) => {
                let image = &self.update.received;
                let good = !self.update_refuse_verify
                    && image.len() == self.update.size as usize
                    && crc32(image) == word(1);
                Some(if good { 0 } else { 3 })
            }
            Some(7) => None,
            _ => Some(0),
        };
        if let Some(status) = status {
            out.push(Action::UpdateStatus { after_ms: 15, status });
            if bytes.first() == Some(&3) && status == 0 {
                // The module restarts on its new image, dropping the link.
                self.version_switch_in = self
                    .version_after_update
                    .is_some()
                    .then_some(if self.update_late_restart { 2 } else { 1 });
                out.push(Action::DropAfter {
                    after_ms: 65,
                    reason: "the Bluetooth module restarted on its new firmware".to_string(),
                });
            }
        }
        out
    }

    pub fn update_close(&mut self) {
        self.update.open = false;
    }
}

/// The device a trace's handshake says it is: its hardware and firmware versions.
fn device_of(exchanges: &[Exchange]) -> TraceDevice {
    let mut model = DeviceModel::new();
    let reply = |opcode: u8| {
        exchanges
            .iter()
            .find(|e| e.write == [opcode] && !e.replies.is_empty())
            .map(|e| e.replies.iter().flat_map(|r| r.bytes.iter().copied()).collect::<Vec<u8>>())
    };
    if let Some(r) = reply(0x3F) {
        if let Some(at) = r.windows(2).position(|w| w == [ACK, 0x25]) {
            if let Some(&hw) = r.get(at + 2) {
                model.hardware_version = hw;
            }
        }
    }
    if let Some(r) = reply(0x2E) {
        if let Some(at) = r.windows(2).position(|w| w == [ACK, 0x2F]) {
            if let Some(v) = r.get(at + 2..at + 8) {
                model.firmware_identifier = u16::from_le_bytes([v[0], v[1]]);
                model.firmware_version = (u16::from_le_bytes([v[2], v[3]]), v[4], v[5]);
            }
        }
    }
    TraceDevice { hardware_version: model.hardware_version, status_bytes: model.status_byte_count() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Shimmer3's and Shimmer3R's traces, which the recorded sensor answers as a protocol.
    fn traces_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/traces/logandstream")
    }

    /// Every exchange recorded with the link's checksum on splits into frames whose checksums check
    /// out, consuming every byte: the split the re-framing relies on.
    #[test]
    fn every_reply_recorded_with_a_checksum_splits_into_frames_that_check_out() {
        let mut failures = Vec::new();
        let mut checked = 0;
        let mut entries: Vec<_> = std::fs::read_dir(traces_dir()).unwrap().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            let text = std::fs::read_to_string(entry.path()).unwrap();
            if !text.starts_with(PROTOCOL_TRACE) {
                continue;
            }
            let exchanges = exchanges_of(&text, Answers::LogAndStream, 0);
            let device = device_of(&exchanges);
            for e in &exchanges {
                if e.crc_mode == 0 || e.replies.is_empty() {
                    continue;
                }
                let joined: Vec<u8> = e.replies.iter().flat_map(|r| r.bytes.iter().copied()).collect();
                let (pieces, complete) = split_frames(&joined, e.crc_mode, &e.write, &device, e.packet_size);
                checked += 1;
                let done = pieces.last().map_or(0, |(_, end)| *end);
                // A stream's recording ends where it was cut, usually inside a packet.
                let cut_packet = matches!(e.write[0], START_STREAMING | START_SDBT)
                    && joined.get(done) == Some(&DATA_PACKET)
                    && e.packet_size.is_some_and(|n| joined.len() - done < 1 + n + e.crc_mode as usize);
                if !complete && !cut_packet {
                    failures.push(format!(
                        "{name}: write {} mode {}: split stops at {done} of {}: {}",
                        hex(&e.write),
                        e.crc_mode,
                        joined.len(),
                        hex(&joined[done..joined.len().min(done + 24)])
                    ));
                }
            }
        }
        assert!(checked > 1000, "only {checked} exchanges checked");
        // Traces that record a damaged or unframed reply on purpose, and the pressure traces,
        // whose replies were written with placeholder checksums.
        let damaged = [
            "crc_mode_failed_frames_counted.trace",
            // Data-rate bytes after the stop that look like a status, which a host must not take.
            "data_rate_test_status_lookalike_after_the_stop.trace",
            "event_channel_record_crc_failed.trace",
            "inquiry_reply_cut_short.trace",
            "names_read_cut_short.trace",
            "packets_before_the_start_ack.trace",
            "shimmer3r_session_corrupted_packet.trace",
            "status_pushed_while_ready.trace",
            "pressure_coefficients_",
        ];
        failures.retain(|f| !damaged.iter().any(|d| f.starts_with(d)));
        assert!(failures.is_empty(), "{} of {checked}:\n{}", failures.len(), failures.join("\n"));
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn framed_adds_the_checksum_for_the_mode() {
        assert_eq!(framed(&[ACK], 0), vec![0xFF]);
        assert_eq!(framed(&[ACK], 1), vec![0xFF, 0xF4]);
        assert_eq!(framed(&[ACK], 2), vec![0xFF, 0xF4, 0x65]);
    }

    #[test]
    fn a_memory_command_is_read_for_its_store_and_address() {
        let c = memory_command(&[0x8E, 0x06, 0xE0, 0x00]).unwrap();
        assert_eq!((c.store, c.write, c.at, c.len), (Store::InfoMem, false, 0xE0, 6));
        let c = memory_command(&[0x8E, 0x80, 0x00, 0x18]).unwrap();
        assert_eq!(c.at, 0);
        let c = memory_command(&[0x66, 0x03, 0x00]).unwrap();
        assert_eq!((c.store, c.at, c.len), (Store::CardId, 0, 3));
        let c = memory_command(&[0x67, 0x02, 0x10, 0x00, 0xAA, 0xBB]).unwrap();
        assert_eq!((c.store, c.write, c.at, c.data), (Store::CardMemory, true, 16, &[0xAA, 0xBB][..]));
    }
}
