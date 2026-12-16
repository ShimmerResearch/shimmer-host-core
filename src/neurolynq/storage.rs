//! A Verisense NeuroLynQ node's session storage over its `$` link: the dock protocol's storage
//! component (0x0C), byte for byte. Pure functions over payloads, with no state: the request
//! arguments a host sends (`session_args`, `files_args`, `read_args`, `erase_args`,
//! `format_args`), the replies it parses (`StorageInfo`, `StorageSession`, `StorageFiles`, and a
//! READ's burst of `StorageReadFrame`s closed by one `StorageReadEnd`), and the node's half of
//! each (`to_bytes`, `ReadArgs::parse`), for tests and a simulated node. `node::NodeProtocol`
//! sends the requests and hands each reply's payload here; a host may call these too.
//!
//! The node firmware is the authority: verisense-firmware at `a544feb`,
//! `docs/VERISENSE_NEUROLYNQ_STORAGE.md` §7 (the definition) and
//! `Includes/ASM_neurolynq_source/GqDockProtocol/gq_dock_storage.[ch]` (its codec, cited below as
//! `gq_dock_storage.c`). A ShimmerGQ answers the component BAD_CMD, as it does any component it
//! does not know (the codec's header, :9-10). Every field is little-endian.
//!
//! **What a host does with it**, request by request. One request is outstanding at a time, as on
//! the rest of the link (§7), and a NACK follows the GQ's rules: BAD_CMD for an unknown property
//! or the wrong command, BAD_ARG for a wrong length or argument (`gq_dock_storage.c:208-269`).
//!
//! 1. **INFO** (READ, no arguments; 500 ms): the store's state, geometry and contents, 36 bytes.
//!    A host reads it first: a download goes ahead only in READY (or UNFORMATTED, which holds
//!    nothing), never with the ORPHANED flag (`backup::storage_state_refusal`).
//! 2. **SESSION** (READ `session_args(index)`; 500 ms), for each index from 0 to INFO's session
//!    count less one, oldest first: the session's handle (its sequence, stable across reboots,
//!    which FILES, READ and ERASE take), counts, and the two folder names a GQ would have written
//!    it under. BAD_ARG for an index past the last.
//! 3. **FILES** (READ `files_args(handle, first, FILES_PER_ANSWER)`; 500 ms), from `first` 0: up
//!    to 40 `{file, size}` an answer. The answer names its handle and first file, which must be
//!    those asked for, and the session's file count (`total`). Ask again from the count held
//!    until it reaches `total`; an answer with no files before then is a fault, not the end.
//! 4. **READ** (READ `read_args(handle, file, offset, length)`), one window at a time, the
//!    length at most INFO's maximum READ (`READ_MAX`) and by default `READ_WINDOW_BYTES`. The node
//!    answers with a burst: data frames (property READ, `StorageReadFrame`), each carrying its
//!    absolute offset in the file and up to 245 bytes, in order with no frame between them but a
//!    power-on reset's (§7 READ rule 1); then one END frame (property END, `StorageReadEnd`) with
//!    the count and CRC-32 of the bytes sent and how the burst ended (`END_*`). A host allows a
//!    stall of 1 s between two frames (`READ_STALL_MS`), and the window as a whole 5 s and 1 ms for
//!    every 100 bytes asked for (a floor of 100 kB/s, under a third of the 329 kB/s the storage
//!    spec's §5.1 takes for the node's USB link). `ReadWindow` collects one window: it keeps the
//!    bytes that arrive in order from the window's offset, up to the first gap, and checks them
//!    against the END. A frame lost leaves a gap, and the burst runs on to its END regardless: the
//!    host then asks again from the first byte it does not hold (§7, READ rule 5). A file is whole
//!    once every byte has arrived in order, whether or not the last window's END did: each frame
//!    carries its place in the file and a `$` CRC of its own. A window whose END counts every byte
//!    that arrived but whose CRC-32 is not theirs is thrown away whole and asked for again. The
//!    END's file size must be the size FILES gave. The bytes before a gap are kept on their frames'
//!    `$` CRC-16s alone: the END's CRC-32 covers everything sent, which such a window does not
//!    hold, so only a window that arrives whole is checked end to end. An offset past the end is
//!    BAD_ARG; one at the end answers END EOF with no data. A new request, a NACK or the port
//!    closing ends a burst early, with END ABORTED where the node can still send it, so an END for
//!    an earlier window (its handle, file and request offset are not this window's) is ignored. A
//!    host gives up on a file once six windows in a row have brought nothing, saying whether the
//!    node could not read a page (END NAND_ERR) or the CRC-32 never agreed. While the node logs,
//!    FILES and READ answer BAD_ARG.
//! 5. **ERASE** (WRITE `erase_args(scope, handle)`; 2 s): ACK, or BAD_ARG, as for a session open
//!    for logging. Scope ONE is the one session, UP_TO every session up to and including it,
//!    ALL every session. It only edits the directory, so it is quick.
//! 6. **FORMAT** (WRITE `format_args(mode)`; 500 ms for the ACK): ACKed at once, then INFO says
//!    FORMATTING (or CHECKING) with its progress until it is READY: poll INFO. On a node holding
//!    stock Verisense data no host has fetched (INFO STOCK_DATA), a FORMAT is what hands the
//!    flash to the node, and destroys that data. Refused while logging.

use crate::common::frame::{request_frame as dock_frame, READ, WRITE};

// --- The component and its properties ----------------------------------------------------------

/// The storage component: free in every host table and in the GQ, Span, Shimmer3 and Shimmer3R
/// firmware (`gq_dock_storage.h:26-27` `GQ_DOCK_COMP_STORAGE`; storage spec §7). The Java
/// `UART_COMPONENT` table runs 0x01 to 0x0B.
pub const COMPONENT_STORAGE: u8 = 0x0C;
/// The store's state, geometry and contents: READ, no arguments, 36 bytes back
/// (`gq_dock_storage.h:29`).
pub const PROPERTY_INFO: u8 = 0x00;
/// One session: READ `index u16` (`gq_dock_storage.h:30`).
pub const PROPERTY_SESSION: u8 = 0x01;
/// A session's files: READ `handle u16, first u8, max u8` (`gq_dock_storage.h:31`).
pub const PROPERTY_FILES: u8 = 0x02;
/// A window of a file: READ `handle u16, file u16, offset u32, length u32`; also each data frame
/// of the burst that answers it (`gq_dock_storage.h:32`).
pub const PROPERTY_READ: u8 = 0x03;
/// The frame that ends a READ's burst; never asked for (`gq_dock_storage.h:33`).
pub const PROPERTY_END: u8 = 0x04;
/// Removes sessions: WRITE `scope u8, handle u16, 'E' 'R' 'A' 'S'` (`gq_dock_storage.h:34`).
pub const PROPERTY_ERASE: u8 = 0x05;
/// Formats the store: WRITE `mode u8, 'F' 'R' 'M' 'T'` (`gq_dock_storage.h:35`).
pub const PROPERTY_FORMAT: u8 = 0x06;

/// INFO's length (`gq_dock_storage.h:37`).
pub const INFO_BYTES: usize = 36;
/// INFO's layout version, its first byte (`gq_dock_storage.h:38`).
pub const INFO_LAYOUT_VERSION: u8 = 1;
/// An END frame's payload: `{handle, file, reqOffset, bytesSent, fileSize, crc32, status}`
/// (`gq_dock_storage.h:45-46`).
pub const END_BYTES: usize = 21;
/// The data bytes in one burst frame: LEN is a byte, less the component, the property and the
/// eight bytes of `{handle, file, offset}` (`gq_dock_storage.h:40-42`).
pub const READ_DATA_MAX: usize = 245;
/// The most one READ may ask for: more than any file, so one request can fetch a whole one
/// (`gq_dock_storage.h:50-52`). INFO repeats it.
pub const READ_MAX: u32 = 0x0100_0000;
/// The files one FILES answer lists: 5 + 40 x 6 bytes (`gq_dock_storage.h:54-55`).
pub const FILES_PER_ANSWER: u8 = 40;
/// A session's files at most: FILES counts them in a byte (`gq_dock_storage.c:122-127`; storage
/// spec §5.2).
pub const FILES_PER_SESSION: usize = 255;
/// A folder name's bytes at most: `<trialName>_<configTime>` is at most 12 + 1 + 10
/// (`gq_dock_storage.h:57-58`).
pub const NAME_MAX: usize = 24;

/// The bytes a host asks for in one READ unless it chooses otherwise. A frame lost costs the rest
/// of its window, since the node's burst runs on to its END whatever the host missed and only
/// then is the gap asked for again: 512 KiB bounds that to about 1.6 s at the 329 kB/s of the
/// node's USB link (storage spec §5.1), and costs one request's round trip a window, well under
/// 1 %.
pub const READ_WINDOW_BYTES: u32 = 512 * 1024;

/// What a host allows INFO, SESSION and FILES, and a FORMAT's ACK (storage spec §7, "Timeouts a
/// host should allow").
pub const REQUEST_TIMEOUT_MS: u64 = 500;
/// The longest a READ's burst may go quiet between two frames before the window is given up and
/// the rest asked for again (the same table).
pub const READ_STALL_MS: u64 = 1_000;
/// What a host allows an ERASE (the same table).
pub const ERASE_TIMEOUT_MS: u64 = 2_000;

// --- INFO's codes -------------------------------------------------------------------------------

/// INFO's state (storage spec §7 INFO; `gq_dock_storage.h:60-67`): not formatted, nothing stored.
pub const STATE_UNFORMATTED: u8 = 0;
/// Stock Verisense data no host has fetched: the node logs nothing and takes only FORMAT
/// (storage spec §5.6).
pub const STATE_STOCK_DATA: u8 = 1;
pub const STATE_READY: u8 = 2;
pub const STATE_LOGGING: u8 = 3;
pub const STATE_FORMATTING: u8 = 4;
pub const STATE_NAND_ERROR: u8 = 5;
/// Reading what the stock firmware left, just after boot (storage spec §8).
pub const STATE_CHECKING: u8 = 6;

/// INFO's flags (storage spec §7 INFO; `gq_dock_storage.h:69-73`).
pub const FLAG_SESSION_OPEN: u8 = 0x01;
pub const FLAG_DIRECTORY_FULL: u8 = 0x02;
pub const FLAG_STORAGE_FULL: u8 = 0x04;
pub const FLAG_LOGGING_REFUSED: u8 = 0x08;
/// Unformatted over a NAND that holds a store's pages: a directory lost, not a new unit. Only a
/// FORMAT proceeds, and it destroys those pages (storage spec §5.6, §7 INFO bit 4).
pub const FLAG_ORPHANED: u8 = 0x10;

/// A session's state, in SESSION (storage spec §5.4, §7 SESSION).
pub const SESSION_STATE_OPEN: u8 = 1;
pub const SESSION_STATE_CLOSED: u8 = 2;
/// Closed at the next boot after power was lost mid-session, its last partial block dropped.
pub const SESSION_STATE_RECOVERED: u8 = 3;

/// How a READ's burst ended, in its END (storage spec §7 READ; `gq_dock_storage.h:75-79`).
pub const END_OK: u8 = 0;
/// The file ended before the length asked for.
pub const END_EOF: u8 = 1;
/// A page failed its check on the node.
pub const END_NAND_ERR: u8 = 2;
/// A new request, a NACK, the port closing or a send timeout ended the burst early.
pub const END_ABORTED: u8 = 3;

/// ERASE's scope (storage spec §7 ERASE): the one session.
pub const ERASE_ONE: u8 = 0;
/// Every session up to and including it, oldest first.
pub const ERASE_UP_TO: u8 = 1;
/// Every session.
pub const ERASE_ALL: u8 = 2;

/// FORMAT's mode (storage spec §7 FORMAT; `gq_dock_storage.h:81-83`): a new generation and an
/// empty directory, nothing erased.
pub const FORMAT_QUICK: u8 = 0;
/// All of a quick format, and every good block erased; required before a unit goes back to the
/// stock firmware.
pub const FORMAT_FULL: u8 = 1;

/// The word ERASE carries, so that no stray frame destroys anything (`gq_dock_storage.c:188`).
const ERASE_WORD: &[u8; 4] = b"ERAS";
/// The word FORMAT carries (`gq_dock_storage.c:198`).
const FORMAT_WORD: &[u8; 4] = b"FRMT";
/// SESSION's bytes before its two names (`gq_dock_storage.c:21`).
const SESSION_FIXED: usize = 18;

fn le16(p: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([p[at], p[at + 1]])
}

fn le32(p: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([p[at], p[at + 1], p[at + 2], p[at + 3]])
}

fn need(p: &[u8], bytes: usize, what: &str) -> Result<(), String> {
    if p.len() < bytes {
        return Err(format!("{}: {} bytes, need {}", what, p.len(), bytes));
    }
    Ok(())
}

/// Each byte as the character of the same code, as a name is ASCII.
fn ascii(p: &[u8]) -> String {
    p.iter().map(|&b| char::from(b)).collect()
}

/// The `$` frame a host sends for storage property `property`: READ for INFO, SESSION, FILES and
/// READ, WRITE for ERASE and FORMAT (storage spec §7: GET 0x03, SET 0x01), with `args`.
pub fn request_frame(property: u8, args: &[u8]) -> Vec<u8> {
    let command = match property {
        PROPERTY_ERASE | PROPERTY_FORMAT => WRITE,
        _ => READ,
    };
    dock_frame(command, COMPONENT_STORAGE, property, args)
}

// --- INFO ---------------------------------------------------------------------------------------

/// What the store is and holds: INFO's 36 bytes (storage spec §7 INFO; `gq_dock_storage.c:52-79`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageInfo {
    pub layout_version: u8,
    /// `STATE_*`.
    pub state: u8,
    /// `FLAG_*` bits.
    pub flags: u8,
    /// 0 unknown, 1 TC58, 2 W25N.
    pub part: u8,
    pub page_bytes: u16,
    pub pages_per_block: u16,
    pub blocks: u16,
    pub bad_blocks: u16,
    pub capacity_kib: u32,
    pub used_kib: u32,
    pub sessions: u16,
    pub max_sessions: u16,
    pub generation: u16,
    /// A full format's progress, 0 to 100.
    pub format_percent: u8,
    /// Data bytes in one READ frame (245).
    pub read_frame_max: u8,
    /// The most one READ may ask for.
    pub read_max: u32,
    /// Since boot, held at 0xFFFF rather than wrapped.
    pub dropped_records: u16,
    /// Since boot, held at 0xFFFF rather than wrapped.
    pub nand_errors: u16,
}

impl StorageInfo {
    /// INFO's reply payload; refused if it is shorter than 36 bytes.
    pub fn parse(p: &[u8]) -> Result<Self, String> {
        need(p, INFO_BYTES, "STORAGE INFO")?;
        Ok(StorageInfo {
            layout_version: p[0],
            state: p[1],
            flags: p[2],
            part: p[3],
            page_bytes: le16(p, 4),
            pages_per_block: le16(p, 6),
            blocks: le16(p, 8),
            bad_blocks: le16(p, 10),
            capacity_kib: le32(p, 12),
            used_kib: le32(p, 16),
            sessions: le16(p, 20),
            max_sessions: le16(p, 22),
            generation: le16(p, 24),
            format_percent: p[26],
            read_frame_max: p[27],
            read_max: le32(p, 28),
            dropped_records: le16(p, 32),
            nand_errors: le16(p, 34),
        })
    }

    /// The node's half: INFO as a node answers it.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut p = vec![self.layout_version, self.state, self.flags, self.part];
        for v in [
            self.page_bytes,
            self.pages_per_block,
            self.blocks,
            self.bad_blocks,
        ] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(&self.capacity_kib.to_le_bytes());
        p.extend_from_slice(&self.used_kib.to_le_bytes());
        for v in [self.sessions, self.max_sessions, self.generation] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.push(self.format_percent);
        p.push(self.read_frame_max);
        p.extend_from_slice(&self.read_max.to_le_bytes());
        p.extend_from_slice(&self.dropped_records.to_le_bytes());
        p.extend_from_slice(&self.nand_errors.to_le_bytes());
        p
    }
}

// --- SESSION ------------------------------------------------------------------------------------

/// One session: 18 fixed bytes, then the trial folder's and the session folder's names, each
/// after its length (storage spec §7 SESSION; `gq_dock_storage.c:81-111`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageSession {
    /// The sessions the node holds.
    pub total: u16,
    /// This one's index among them, oldest first.
    pub index: u16,
    /// The session's sequence: stable across reboots, and what FILES, READ and ERASE take.
    pub handle: u16,
    /// `SESSION_STATE_*`.
    pub state: u8,
    /// Bit 0 sync fields, bit 1 the SR68 layout, bits 4-6 the PPG mask (green, IR, red).
    pub flags: u8,
    /// The session number the host started it with (STARTSTOP), which each file's header holds.
    pub db_session: u16,
    /// The session folder's `NNN`.
    pub folder: u16,
    pub file_count: u16,
    pub total_bytes: u32,
    /// `<trialName>_<configTime>`, as a GQ names it.
    pub trial_folder: String,
    /// `<shimmerName>-<NNN>`.
    pub session_folder: String,
}

impl StorageSession {
    /// SESSION's reply payload; refused if it is too short for its fixed bytes or for either name
    /// its length announces.
    pub fn parse(p: &[u8]) -> Result<Self, String> {
        const WHAT: &str = "STORAGE SESSION";
        need(p, SESSION_FIXED + 2, WHAT)?;
        let trial_len = usize::from(p[SESSION_FIXED]);
        let session_at = SESSION_FIXED + 1 + trial_len;
        need(p, session_at + 1, WHAT)?;
        let session_len = usize::from(p[session_at]);
        need(p, session_at + 1 + session_len, WHAT)?;
        Ok(StorageSession {
            total: le16(p, 0),
            index: le16(p, 2),
            handle: le16(p, 4),
            state: p[6],
            flags: p[7],
            db_session: le16(p, 8),
            folder: le16(p, 10),
            file_count: le16(p, 12),
            total_bytes: le32(p, 14),
            trial_folder: ascii(&p[SESSION_FIXED + 1..session_at]),
            session_folder: ascii(&p[session_at + 1..session_at + 1 + session_len]),
        })
    }

    /// The node's half: SESSION as a node answers it. Each name's characters are taken as bytes
    /// (a node's names are ASCII), and its length as a byte.
    pub fn to_bytes(&self) -> Vec<u8> {
        let name = |s: &str| -> Vec<u8> { s.chars().map(|c| c as u32 as u8).collect() };
        let trial = name(&self.trial_folder);
        let session = name(&self.session_folder);
        let mut p = Vec::with_capacity(SESSION_FIXED + 2 + trial.len() + session.len());
        for v in [self.total, self.index, self.handle] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.push(self.state);
        p.push(self.flags);
        for v in [self.db_session, self.folder, self.file_count] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(&self.total_bytes.to_le_bytes());
        p.push(trial.len() as u8);
        p.extend_from_slice(&trial);
        p.push(session.len() as u8);
        p.extend_from_slice(&session);
        p
    }
}

// --- FILES --------------------------------------------------------------------------------------

/// One file of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageFileEntry {
    /// Its number, the `NNN` of its name: 0 at the session's start, one more at each hourly
    /// split.
    pub file: u16,
    pub size: u32,
}

/// A FILES answer: `handle u16, total u8, first u8, n u8`, then n `{file u16, size u32}`, n at
/// most 40 (storage spec §7; `gq_dock_storage.c:113-151`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageFiles {
    pub handle: u16,
    /// The session's file count.
    pub total: u8,
    /// The first file listed.
    pub first: u8,
    pub files: Vec<StorageFileEntry>,
}

impl StorageFiles {
    /// FILES's reply payload; refused if it is shorter than the entries it counts.
    pub fn parse(p: &[u8]) -> Result<Self, String> {
        const WHAT: &str = "STORAGE FILES";
        need(p, 5, WHAT)?;
        let n = usize::from(p[4]);
        need(p, 5 + 6 * n, WHAT)?;
        let files = (0..n)
            .map(|i| StorageFileEntry {
                file: le16(p, 5 + 6 * i),
                size: le32(p, 7 + 6 * i),
            })
            .collect();
        Ok(StorageFiles {
            handle: le16(p, 0),
            total: p[2],
            first: p[3],
            files,
        })
    }

    /// The node's half: FILES as a node answers it.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut p = self.handle.to_le_bytes().to_vec();
        p.extend_from_slice(&[self.total, self.first, self.files.len() as u8]);
        for e in &self.files {
            p.extend_from_slice(&e.file.to_le_bytes());
            p.extend_from_slice(&e.size.to_le_bytes());
        }
        p
    }
}

// --- READ's burst -------------------------------------------------------------------------------

/// One data frame of a READ's burst: `handle u16, file u16, offset u32`, then up to 245 bytes,
/// `offset` the data's place in the file (storage spec §7 READ rule 1; `gq_dock_storage.c:273-292`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageReadFrame {
    pub handle: u16,
    pub file: u16,
    pub offset: u32,
    pub data: Vec<u8>,
}

impl StorageReadFrame {
    /// A data frame's payload; refused if it is shorter than its eight bytes of place.
    pub fn parse(p: &[u8]) -> Result<Self, String> {
        need(p, 8, "STORAGE READ frame")?;
        Ok(StorageReadFrame {
            handle: le16(p, 0),
            file: le16(p, 2),
            offset: le32(p, 4),
            data: p[8..].to_vec(),
        })
    }

    /// The node's half: the frame's payload. Refused for more than 245 bytes of data, which LEN,
    /// a byte, cannot count.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        if self.data.len() > READ_DATA_MAX {
            return Err(format!(
                "STORAGE READ frame: {} bytes, at most {}",
                self.data.len(),
                READ_DATA_MAX
            ));
        }
        let mut p = Vec::with_capacity(8 + self.data.len());
        p.extend_from_slice(&self.handle.to_le_bytes());
        p.extend_from_slice(&self.file.to_le_bytes());
        p.extend_from_slice(&self.offset.to_le_bytes());
        p.extend_from_slice(&self.data);
        Ok(p)
    }
}

/// The frame that ends a READ's burst (storage spec §7 READ rule 2; `gq_dock_storage.c:341-362`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageReadEnd {
    pub handle: u16,
    pub file: u16,
    /// The offset the READ asked for.
    pub req_offset: u32,
    /// The data bytes the node sent, from `req_offset`.
    pub bytes_sent: u32,
    pub file_size: u32,
    /// CRC-32/IEEE of the bytes sent (`crc32_update`).
    pub crc32: u32,
    /// `END_*`.
    pub status: u8,
}

impl StorageReadEnd {
    /// END's payload; refused if it is shorter than 21 bytes.
    pub fn parse(p: &[u8]) -> Result<Self, String> {
        need(p, END_BYTES, "STORAGE END")?;
        Ok(StorageReadEnd {
            handle: le16(p, 0),
            file: le16(p, 2),
            req_offset: le32(p, 4),
            bytes_sent: le32(p, 8),
            file_size: le32(p, 12),
            crc32: le32(p, 16),
            status: p[20],
        })
    }

    /// The node's half: END's payload.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut p = Vec::with_capacity(END_BYTES);
        p.extend_from_slice(&self.handle.to_le_bytes());
        p.extend_from_slice(&self.file.to_le_bytes());
        for v in [self.req_offset, self.bytes_sent, self.file_size, self.crc32] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.push(self.status);
        p
    }
}

/// CRC-32/IEEE (reflected, polynomial 0xEDB88320) of `data`, continuing from `crc`, the value so
/// far (0 for none), as zlib's `crc32()` the node computes an END's with
/// (`gq_dock_storage.c:179`, `:330`).
pub fn crc32_update(crc: u32, data: &[u8]) -> u32 {
    let mut c = !crc;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0xEDB8_8320
            } else {
                c >> 1
            };
        }
    }
    !c
}

// --- Request arguments --------------------------------------------------------------------------

/// SESSION's arguments: the session's index, oldest first.
pub fn session_args(index: u16) -> Vec<u8> {
    index.to_le_bytes().to_vec()
}

/// FILES's arguments: the session's handle, the first file to list, and how many at most (the
/// node lists 40 at most whatever is asked, `gq_dock_storage.c:128-131`).
pub fn files_args(handle: u16, first: u8, max: u8) -> Vec<u8> {
    let mut p = handle.to_le_bytes().to_vec();
    p.extend_from_slice(&[first, max]);
    p
}

/// READ's arguments: `length` bytes of the session's file from `offset`.
pub fn read_args(handle: u16, file: u16, offset: u32, length: u32) -> Vec<u8> {
    let mut p = Vec::with_capacity(12);
    p.extend_from_slice(&handle.to_le_bytes());
    p.extend_from_slice(&file.to_le_bytes());
    p.extend_from_slice(&offset.to_le_bytes());
    p.extend_from_slice(&length.to_le_bytes());
    p
}

/// ERASE's arguments: the scope (`ERASE_*`), the handle, and the word the node insists on.
pub fn erase_args(scope: u8, handle: u16) -> Vec<u8> {
    let mut p = vec![scope];
    p.extend_from_slice(&handle.to_le_bytes());
    p.extend_from_slice(ERASE_WORD);
    p
}

/// FORMAT's arguments: the mode (`FORMAT_*`) and the word the node insists on.
pub fn format_args(mode: u8) -> Vec<u8> {
    let mut p = vec![mode];
    p.extend_from_slice(FORMAT_WORD);
    p
}

/// The arguments a READ carried, as the node's half reads them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadArgs {
    pub handle: u16,
    pub file: u16,
    pub offset: u32,
    pub length: u32,
}

impl ReadArgs {
    /// READ's arguments; refused if they are shorter than 12 bytes.
    pub fn parse(p: &[u8]) -> Result<Self, String> {
        need(p, 12, "STORAGE READ args")?;
        Ok(ReadArgs {
            handle: le16(p, 0),
            file: le16(p, 2),
            offset: le32(p, 4),
            length: le32(p, 8),
        })
    }
}

// --- One READ's window --------------------------------------------------------------------------

/// One READ's burst, collected: the bytes that arrived in order from the window's offset, up to
/// the first gap, and the END that closed it, checked against them (storage spec §7 READ rule 5).
/// The host feeds it each data frame and END of component 0x0C that arrives while the window is
/// under way (`take_frame`, `take_end`), and each frame of that component whose `$` CRC failed
/// (`take_damaged`); then reads what it holds. Nothing here waits: the stall timeout, and asking
/// again from `next_offset`, are the host's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadWindow {
    handle: u16,
    file: u16,
    offset: u32,
    /// Where the window ends: its offset plus its length.
    limit: u64,
    data: Vec<u8>,
    crc: u32,
    gap: bool,
    end: Option<StorageReadEnd>,
    duplicates: u32,
    past_gap: u32,
    bad_frames: u32,
}

impl ReadWindow {
    /// The window of `length` bytes of the session's file from `offset`. Send
    /// `request_frame(PROPERTY_READ, &window.args())` to ask for it.
    pub fn new(handle: u16, file: u16, offset: u32, length: u32) -> Self {
        ReadWindow {
            handle,
            file,
            offset,
            limit: u64::from(offset) + u64::from(length),
            data: Vec::new(),
            crc: 0,
            gap: false,
            end: None,
            duplicates: 0,
            past_gap: 0,
            bad_frames: 0,
        }
    }

    /// The READ's arguments.
    pub fn args(&self) -> Vec<u8> {
        let length = (self.limit - u64::from(self.offset)) as u32;
        read_args(self.handle, self.file, self.offset, length)
    }

    /// A data frame. One of another session or file, or past the window, is not this window's
    /// (an earlier READ's) and is left alone: false. A frame past a gap is dropped and counted, a
    /// frame for bytes already held is counted, and of a frame that overlaps them only what is new
    /// is kept.
    pub fn take_frame(&mut self, f: &StorageReadFrame) -> bool {
        if f.handle != self.handle || f.file != self.file || u64::from(f.offset) >= self.limit {
            return false;
        }
        let next = self.next_offset();
        let at = u64::from(f.offset);
        if self.gap || at > next {
            self.gap = true;
            self.past_gap += 1;
        } else if at + f.data.len() as u64 <= next {
            self.duplicates += 1;
        } else {
            let from = (next - at) as usize;
            let to = f.data.len().min((self.limit - at) as usize);
            let fresh = &f.data[from..to];
            self.crc = crc32_update(self.crc, fresh);
            self.data.extend_from_slice(fresh);
        }
        true
    }

    /// An END frame: true if it ends this window (its handle, file and request offset are this
    /// window's), when the window is over; false for an earlier READ's, which is left alone.
    pub fn take_end(&mut self, end: &StorageReadEnd) -> bool {
        if end.handle != self.handle || end.file != self.file || end.req_offset != self.offset {
            return false;
        }
        self.end = Some(*end);
        true
    }

    /// A frame of the component whose `$` CRC failed: nothing in it can be trusted, which frame it
    /// was included, so it is counted and lost.
    pub fn take_damaged(&mut self) {
        self.bad_frames += 1;
    }

    /// The bytes that arrived in order from the window's offset, up to the first gap. Right as far
    /// as they go, whatever `complete` says, since each frame carries a `$` CRC of its own; but
    /// not to be kept when `crc_mismatch`.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The offset of the first byte not held: where to ask again from.
    pub fn next_offset(&self) -> u64 {
        u64::from(self.offset) + self.data.len() as u64
    }

    /// The END, once it came.
    pub fn end(&self) -> Option<&StorageReadEnd> {
        self.end.as_ref()
    }

    /// The END counts every byte that arrived, with no gap.
    fn counted(&self) -> bool {
        self.end
            .is_some_and(|e| !self.gap && u64::from(e.bytes_sent) == self.data.len() as u64)
    }

    /// The END counts every byte that arrived, and its CRC-32 is not theirs: something the frames'
    /// own CRCs passed is wrong. The window is to be thrown away and asked for again.
    pub fn crc_mismatch(&self) -> bool {
        self.counted() && self.end.is_some_and(|e| e.crc32 != self.crc)
    }

    /// Every byte the node says it sent arrived, in order, their CRC-32 is the node's, and the
    /// burst ended OK or EOF: the window is checked end to end.
    pub fn complete(&self) -> bool {
        self.counted()
            && !self.crc_mismatch()
            && self
                .end
                .is_some_and(|e| e.status == END_OK || e.status == END_EOF)
    }

    /// Frames for bytes already held.
    pub fn duplicates(&self) -> u32 {
        self.duplicates
    }

    /// Frames past a gap, dropped.
    pub fn past_gap(&self) -> u32 {
        self.past_gap
    }

    /// Frames whose `$` CRC failed, dropped.
    pub fn bad_frames(&self) -> u32 {
        self.bad_frames
    }
}
