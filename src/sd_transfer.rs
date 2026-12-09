//! The SD card over Bluetooth (C ABI 14): a Shimmer3R's files listed, read and deleted without
//! docking it, as log-and-stream-common's `docs/SHIMMER3R_SD_FILE_TRANSFER.md` specifies them and
//! `Comms/shimmer_sd_file_transfer.{c,h}` implements them. The Java driver does not have them.
//!
//! Four one-shot commands are answered `[ACK][response][status][...]` with the link's checksum, as
//! any reply is: the free space, a directory's entries (16 at a time), a file's size and date, and
//! a delete (inside `data/`, `events/` on firmware with the event channel, and `audio/` on
//! firmware that records audio). A file is read in
//! windows: SD_FILE_READ asks for a byte range,
//! acknowledged; the device then sends it as data frames, `[0x8A][0xC5][session][seq u16][len
//! u16][payload][CRC-16]`, and ends the window with one status frame, `[0x8A][0xC6][session]
//! [status][next offset u32][CRC-16]`, both carrying their own CRC whatever the link's checksum
//! mode. `SdDownload` runs the windows to the end of the file: it adopts each window's session,
//! checks every frame's CRC and sequence, and on a bad frame, a gap or a stall asks again from the
//! last byte it holds, which supersedes the window under way.
//!
//! The device ACKs every SD_FILE_READ and SD_TRANSFER_ABORT on its command path, while a window's
//! frames come from its transfer task. A read's ACK comes before its window's frames, as the
//! firmware answers a command before it sends more of a window; an abort's comes after the frames
//! sent before the abort reached the device, and after the frame that ends the window when the
//! abort crosses it (the device, idle by then, only ACKs it). The library takes an ACK owed to a
//! download wherever it comes, after the window's last frame included, and a download keeps the
//! link until every ACK it is owed has come, so that none is left for the next command to take as
//! its own reply.
//!
//! A 0xFF is an ACK only if what follows says so. A status the device pushes (docked, on USB)
//! comes with an ACK prefix, `[ACK][0x8A][0x71][status][checksum]`, and is no ACK. With the link's
//! checksum on, an ACK comes with its own checksum, which a 0xFF among the bytes of a damaged frame,
//! passed over a byte at a time, does not. With the checksum off nothing tells them apart, and
//! such a 0xFF, while an ACK is owed, is taken for it.
//!
//! Only a Shimmer3R on LogAndStream v1.01.011 or later: v1.01.009 and v1.01.010 speak the protocol
//! and corrupt every block, and a Shimmer3 compiles the commands out and ignores them.

use crate::crc::crc;
use crate::event_channel::{self, EventRecord, FrameLength, EVENT_RECORD_RESPONSE};

pub const SD_LIST_DIR_COMMAND: u8 = 0xCC;
pub const SD_LIST_DIR_RESPONSE: u8 = 0xC1;
pub const SD_FILE_STAT_COMMAND: u8 = 0xC2;
pub const SD_FILE_STAT_RESPONSE: u8 = 0xC3;
pub const SD_FILE_READ_COMMAND: u8 = 0xC4;
pub const SD_FILE_DATA_RESPONSE: u8 = 0xC5;
pub const SD_FILE_STATUS_RESPONSE: u8 = 0xC6;
pub const SD_TRANSFER_ABORT_COMMAND: u8 = 0xC7;
pub const SD_FREE_SPACE_COMMAND: u8 = 0xC8;
pub const SD_FREE_SPACE_RESPONSE: u8 = 0xC9;
pub const SD_DELETE_COMMAND: u8 = 0xCA;
pub const SD_DELETE_RESPONSE: u8 = 0xCB;

/// A one-shot reply's status: `SD_FT_STATUS_*`, or a FatFs FRESULT (1-19) passed through.
pub const STATUS_OK: u8 = 0x00;
pub const STATUS_UNAVAILABLE: u8 = 0xF0;
pub const STATUS_BUSY: u8 = 0xF1;
pub const STATUS_BAD_ARGS: u8 = 0xF2;

/// How a window ended: a status frame's `SD_FT_XFER_*`.
pub const XFER_WINDOW_COMPLETE: u8 = 0;
pub const XFER_EOF: u8 = 1;
pub const XFER_HOST_ABORT: u8 = 2;
pub const XFER_SD_LOST: u8 = 3;
pub const XFER_FS_ERROR: u8 = 4;
pub const XFER_SUPERSEDED: u8 = 5;
pub const XFER_DENIED: u8 = 6;
pub const XFER_NOT_FOUND: u8 = 7;

/// `SD_FT_MAX_PATH_LEN`.
pub const MAX_PATH_LEN: usize = 96;
/// `SD_FT_LIST_MAX_ENTRIES`: the entries a listing asks for, and the most one gives.
pub const LIST_MAX_ENTRIES: u8 = 16;
/// The bytes asked for in each window, a host's choice the firmware leaves open.
pub const WINDOW_BYTES: u32 = 128 * 1024;
/// The payload asked for in each data frame: `SD_FT_BLOCK_PAYLOAD_DEFAULT`.
pub const BLOCK_BYTES: u16 = 512;
/// `SD_FT_BLOCK_PAYLOAD_MAX`: a data frame claiming more is not one.
pub const BLOCK_BYTES_MAX: usize = 1024;
/// A window with no frame or ACK for this long is asked for again.
pub const STALL_MS: u64 = 6000;
/// Re-reads in a row, with no window completed between them, before a download gives up.
pub const MAX_REREADS: u32 = 3;
/// How long an abort waits for the window's status frame and its own ACK before the download ends
/// anyway, counted from the abort or from the window's last data frame after it, whichever is
/// later; and how long a download whose end has come waits, from the last command it sent (or,
/// aborted, that frame), for an ACK still owed to it. A Shimmer3R queues the closing frame and
/// the ACK behind what its Bluetooth TX ring (32 KB) already holds, so over a slow link they can
/// come seconds after the abort, the window's frames arriving until then.
pub const ABORT_WAIT_MS: u64 = 2000;
/// The longest an abort waits from being sent, however long the window's frames keep coming: a
/// 32 KB ring drains in that time at 1.6 KiB/s.
pub const ABORT_MAX_MS: u64 = 20_000;
/// The free space mounts and interrogates the filesystem, which can take seconds on a large card.
pub const FREE_SPACE_TIMEOUT_MS: u64 = 20_000;
/// The first command of a session powers the card up, a few hundred milliseconds.
pub const COMMAND_TIMEOUT_MS: u64 = 5_000;

const DATA_HEADER: usize = 7;
const STATUS_FRAME: usize = 10;
const INSTREAM_CMD_RESPONSE: u8 = 0x8A;
const STATUS_RESPONSE: u8 = 0x71;
const ACK: u8 = 0xFF;

/// A file or directory on the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdEntry {
    /// Its name in a listing; its path for a file's details.
    pub name: String,
    pub directory: bool,
    /// It cannot be opened by its name: the name was longer than 64 characters and was cut, or it
    /// is not a name a host's file can have (`name_problem`), which no FAT card holds and only a
    /// device that is not what it says would send.
    pub name_truncated: bool,
    pub size: u64,
    /// When it was last written, as the card's FAT date and time give it, in milliseconds since
    /// the Unix epoch (the firmware writes them from its clock, which keeps UTC); 0 if it has
    /// none.
    pub modified_ms: i64,
}

impl SdEntry {
    /// As the C ABI gives it: directory (1 or 0), name truncated (1 or 0), size, modified.
    pub fn values(&self) -> [f64; 4] {
        [
            f64::from(u8::from(self.directory)),
            f64::from(u8::from(self.name_truncated)),
            self.size as f64,
            self.modified_ms as f64,
        ]
    }
}

/// How an SD command ended; every one ends with exactly one.
#[derive(Debug, Clone, PartialEq)]
pub struct SdResult {
    /// The command: SD_FREE_SPACE_COMMAND, SD_LIST_DIR_COMMAND, SD_FILE_STAT_COMMAND,
    /// SD_DELETE_COMMAND, or SD_FILE_READ_COMMAND for a download.
    pub command: u8,
    /// The device did it: a one-shot command answered OK, a download read to the end of its file.
    pub complete: bool,
    /// The device's status: a one-shot reply's (`STATUS_*` or a FatFs result), or how a
    /// download's last window ended (`XFER_*`); None if the device gave none.
    pub status: Option<u8>,
    /// The path asked for; empty for the free space.
    pub path: String,
    /// The command's figures, as the C ABI gives them after complete, command and status: the
    /// free space's free and total KiB; a listing's start index and 1 if more entries follow; a
    /// download's end (the offset after the last byte it holds), its windows, its re-reads and its
    /// start offset. None for a file's details or a delete.
    pub numbers: Vec<f64>,
    /// A listing's entries, or the file a file's details describe.
    pub entries: Vec<SdEntry>,
    pub message: String,
}

impl SdResult {
    /// As the C ABI gives it: complete (1 or 0), the command, the status (-1 for none), then the
    /// figures.
    pub fn values(&self) -> Vec<f64> {
        let mut v = vec![
            f64::from(u8::from(self.complete)),
            f64::from(self.command),
            self.status.map_or(-1.0, f64::from),
        ];
        v.extend(&self.numbers);
        v
    }

    /// A result with nothing from the device: refused before sending, unanswered, cut short.
    pub fn without_answer(command: u8, path: &str, numbers: Vec<f64>, message: String) -> Self {
        SdResult {
            command,
            complete: false,
            status: None,
            path: path.into(),
            numbers,
            entries: Vec::new(),
            message,
        }
    }
}

/// What a command is, for its result's message.
pub fn command_name(command: u8, path: &str) -> String {
    match command {
        SD_FREE_SPACE_COMMAND => "SD free space".into(),
        SD_LIST_DIR_COMMAND => format!("SD listing of {}", path),
        SD_FILE_STAT_COMMAND => format!("SD file {}", path),
        SD_DELETE_COMMAND => format!("SD delete of {}", path),
        SD_FILE_READ_COMMAND => format!("SD download of {}", path),
        _ => "SD command".into(),
    }
}

/// A command's name in the firmware, for a message about the command itself (unanswered, say).
pub fn opcode_name(command: u8) -> &'static str {
    match command {
        SD_FREE_SPACE_COMMAND => "SD_FREE_SPACE",
        SD_LIST_DIR_COMMAND => "SD_LIST_DIR",
        SD_FILE_STAT_COMMAND => "SD_FILE_STAT",
        SD_DELETE_COMMAND => "SD_DELETE",
        SD_FILE_READ_COMMAND => "SD_FILE_READ",
        SD_TRANSFER_ABORT_COMMAND => "SD_TRANSFER_ABORT",
        _ => "SD command",
    }
}

/// Why a path cannot be sent: the firmware takes 1 to 96 bytes of printable ASCII.
pub fn path_problem(path: &str) -> Option<String> {
    if path.is_empty() || path.len() > MAX_PATH_LEN {
        return Some(format!(
            "the path is {} characters; the device takes 1 to {}",
            path.chars().count(),
            MAX_PATH_LEN
        ));
    }
    if !path.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
        return Some("the path is not printable ASCII, which the device takes".into());
    }
    None
}

/// Why `name`, one entry's name on the card, is not a name a file or folder on the host can have,
/// so that a host could be made to write outside the folder it chose: empty; `.` or `..`, or any
/// other name ending in a dot or a space, which Windows drops; a `/`, a `\`, a `:`, a `*`, a `?`,
/// a `"`, a `<`, a `>`, a `|` or a control character; or a name Windows keeps for a device (`CON`,
/// `PRN`, `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`, with any extension). A FAT card holds
/// none of these (its long names exclude the same characters and drop a trailing dot or space), so
/// only a device that is not what it says sends one. None for a name a host can use.
pub fn name_problem(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("an empty name".into());
    }
    if name == "." || name == ".." {
        return Some(format!("`{}` would leave the folder it is in", name));
    }
    if name.ends_with(['.', ' ']) {
        return Some(format!("`{}` ends in a dot or a space, which a host drops", name));
    }
    if let Some(c) = name.chars().find(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Some(format!("`{}` holds {:?}, which a host's file name cannot", name, c));
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if device {
        return Some(format!("`{}` is a name Windows keeps for a device", name));
    }
    None
}

/// Why `path`, a path on the card, cannot be a path under the folder a host chose for its files:
/// a leading `/` aside, one of its `/`-separated names has a `name_problem` (so an empty one, as in
/// `a//b`, and `..` and `\` too). None for a path that stays in the folder.
pub fn local_path_problem(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/').unwrap_or(path);
    rest.split('/')
        .find_map(name_problem)
        .map(|why| format!("not a path on the host: {}", why))
}

fn with_path(mut command: Vec<u8>, path: &str) -> Vec<u8> {
    command.push(path.len() as u8);
    command.extend(path.as_bytes());
    command
}

pub fn free_space_command() -> Vec<u8> {
    vec![SD_FREE_SPACE_COMMAND]
}

/// `[0xCC][start u16][max entries][path length][path]`.
pub fn list_command(path: &str, start: u16) -> Vec<u8> {
    let [lo, hi] = start.to_le_bytes();
    with_path(vec![SD_LIST_DIR_COMMAND, lo, hi, LIST_MAX_ENTRIES], path)
}

pub fn file_info_command(path: &str) -> Vec<u8> {
    with_path(vec![SD_FILE_STAT_COMMAND], path)
}

pub fn delete_command(path: &str) -> Vec<u8> {
    with_path(vec![SD_DELETE_COMMAND], path)
}

/// `[0xC4][offset u32][window u32][block u16][path length][path]`.
pub fn read_command(path: &str, offset: u32, window: u32, block: u16) -> Vec<u8> {
    let mut c = vec![SD_FILE_READ_COMMAND];
    c.extend(offset.to_le_bytes());
    c.extend(window.to_le_bytes());
    c.extend(block.to_le_bytes());
    with_path(c, path)
}

/// A one-shot reply's status, in words.
pub fn status_text(status: u8) -> String {
    const FRESULT: [&str; 20] = [
        "FR_OK",
        "FR_DISK_ERR",
        "FR_INT_ERR",
        "FR_NOT_READY",
        "FR_NO_FILE",
        "FR_NO_PATH",
        "FR_INVALID_NAME",
        "FR_DENIED",
        "FR_EXIST",
        "FR_INVALID_OBJECT",
        "FR_WRITE_PROTECTED",
        "FR_INVALID_DRIVE",
        "FR_NOT_ENABLED",
        "FR_NO_FILESYSTEM",
        "FR_MKFS_ABORTED",
        "FR_TIMEOUT",
        "FR_LOCKED",
        "FR_NOT_ENOUGH_CORE",
        "FR_TOO_MANY_OPEN_FILES",
        "FR_INVALID_PARAMETER",
    ];
    match status {
        STATUS_OK => "OK".into(),
        STATUS_UNAVAILABLE => {
            "the card is unavailable: the device is docked or on USB, or has no usable card"
                .into()
        }
        STATUS_BUSY => "the device is busy: it is sensing, logging or streaming".into(),
        STATUS_BAD_ARGS => {
            "bad arguments: the path is missing or too long, or (to delete) not inside data/"
                .into()
        }
        s if (s as usize) < FRESULT.len() => {
            format!("the card's filesystem said {} ({})", FRESULT[s as usize], s)
        }
        s => format!("status 0x{:02X}", s),
    }
}

/// How a window ended, in words.
pub fn transfer_status_text(status: u8) -> String {
    match status {
        XFER_WINDOW_COMPLETE => "the window was delivered".into(),
        XFER_EOF => "the end of the file".into(),
        XFER_HOST_ABORT => "aborted by the host".into(),
        XFER_SD_LOST => "the card was lost: the device was docked or put on USB".into(),
        XFER_FS_ERROR => "a filesystem error".into(),
        XFER_SUPERSEDED => "superseded by a newer read".into(),
        XFER_DENIED => "denied: the device is busy, or the path is bad".into(),
        XFER_NOT_FOUND => "the file was not found".into(),
        s => format!("transfer status {}", s),
    }
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Days from 1970-01-01 to a date in the proleptic Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// A FAT date and time, in milliseconds since the Unix epoch, read as UTC; 0 for none or one that
/// is not a date (the FAT date and time fields, read in UTC).
pub fn fat_time_ms(fdate: u16, ftime: u16) -> i64 {
    if fdate == 0 {
        return 0;
    }
    let year = 1980 + i64::from((fdate >> 9) & 0x7F);
    let month = i64::from((fdate >> 5) & 0x0F);
    let day = i64::from(fdate & 0x1F);
    let (h, m, s) = (
        i64::from((ftime >> 11) & 0x1F),
        i64::from((ftime >> 5) & 0x3F),
        i64::from(ftime & 0x1F) * 2,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || h > 23 || m > 59 || s > 59 {
        return 0;
    }
    (days_from_civil(year, month, day) * 86_400 + h * 3600 + m * 60 + s) * 1000
}

/// The length of a one-shot reply's payload (after its response opcode) from the bytes received
/// from its start, or None if not known yet.
pub fn reply_length(response: u8, payload: &[u8]) -> Option<usize> {
    match response {
        // [status][start u16][entries length u16][count][flags][entries]
        SD_LIST_DIR_RESPONSE => (payload.len() >= 5).then(|| 7 + usize::from(u16_at(payload, 3))),
        SD_FILE_STAT_RESPONSE => Some(10),
        SD_FREE_SPACE_RESPONSE => Some(9),
        SD_DELETE_RESPONSE => Some(1),
        _ => None,
    }
}

/// A one-shot reply's payload (after its response opcode) for the command asked with `command`:
/// its result.
pub fn one_shot_result(command: &[u8], payload: &[u8]) -> SdResult {
    let opcode = command[0];
    let path = match opcode {
        SD_LIST_DIR_COMMAND => String::from_utf8_lossy(&command[5..]).into_owned(),
        SD_FILE_STAT_COMMAND | SD_DELETE_COMMAND => {
            String::from_utf8_lossy(&command[2..]).into_owned()
        }
        _ => String::new(),
    };
    let status = payload[0];
    let what = command_name(opcode, &path);
    let mut r = SdResult {
        command: opcode,
        complete: status == STATUS_OK,
        status: Some(status),
        path: path.clone(),
        numbers: Vec::new(),
        entries: Vec::new(),
        message: String::new(),
    };
    if status != STATUS_OK {
        r.message = format!("{}: refused; {}", what, status_text(status));
    }
    match opcode {
        SD_FREE_SPACE_COMMAND => {
            let (free, total) = (u32_at(payload, 1), u32_at(payload, 5));
            r.numbers = vec![f64::from(free), f64::from(total)];
            if r.complete {
                r.message = format!("{}: {} KiB free of {} KiB", what, free, total);
            }
        }
        SD_LIST_DIR_COMMAND => {
            let start = u16_at(payload, 1);
            let (length, count, more) = (
                usize::from(u16_at(payload, 3)),
                usize::from(payload[5]),
                payload[6] & 0x01 != 0,
            );
            let mut at = 7;
            let end = 7 + length;
            while at + 10 <= end && r.entries.len() < count {
                let attr = payload[at];
                let name_len = usize::from(payload[at + 9]);
                let name_end = (at + 10 + name_len).min(end);
                let name = String::from_utf8_lossy(&payload[at + 10..name_end]).into_owned();
                // A name no host file can have is kept, so that the listing pages as the card
                // does, but flagged as one that cannot be opened by it: nothing is downloaded or
                // walked into through it.
                let hostile = name_problem(&name).is_some();
                r.entries.push(SdEntry {
                    name,
                    directory: attr & 0x01 != 0,
                    name_truncated: attr & 0x02 != 0 || hostile,
                    size: u64::from(u32_at(payload, at + 1)),
                    modified_ms: fat_time_ms(u16_at(payload, at + 5), u16_at(payload, at + 7)),
                });
                at = name_end;
            }
            r.numbers = vec![f64::from(start), f64::from(u8::from(more))];
            if r.complete {
                r.message = format!(
                    "{}: {} entr{} from {}{}",
                    what,
                    r.entries.len(),
                    if r.entries.len() == 1 { "y" } else { "ies" },
                    start,
                    if more { ", more to come" } else { "" }
                );
            }
        }
        SD_FILE_STAT_COMMAND => {
            let entry = SdEntry {
                name: path.clone(),
                directory: payload[9] & 0x01 != 0,
                name_truncated: false,
                size: u64::from(u32_at(payload, 1)),
                modified_ms: fat_time_ms(u16_at(payload, 5), u16_at(payload, 7)),
            };
            if r.complete {
                r.message = format!(
                    "{}: {}",
                    what,
                    if entry.directory {
                        "a directory".to_string()
                    } else {
                        format!("{} bytes", entry.size)
                    }
                );
                r.entries.push(entry);
            }
        }
        SD_DELETE_COMMAND if r.complete => {
            r.message = format!("{}: deleted", what);
        }
        _ => {}
    }
    r
}

/// The root the data files are under: `data/<trial>_<config time>/<name>-<NNN>/<NNN>`.
pub const DATA_ROOT: &str = "data";

/// A kind of companion file: a file the firmware writes beside a data file, at the data file's path
/// under a root of its own (log-and-stream-common docs/SHIMMER3_EVENT_CHANNEL.md §4.1):
/// `<root>/<trial>_<config time>/<name>-<NNN>/<NNN>[<extension>]`. It splits when its data file
/// does, and names the data file it belongs with in its header, not its name. One kind may keep
/// several files per data file, told apart by extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompanionKind {
    /// Its root on the card, in lower case.
    pub root: &'static str,
    /// What one of its files is called, for display: "event file".
    pub label: &'static str,
    /// The extensions its files add to the data file's name, each with its dot; none for a kind
    /// whose one file has the data file's bare name.
    pub extensions: &'static [&'static str],
}

/// Every kind of companion file the firmware writes, in the order a host lists them: the event
/// file (`event_channel::EventFile`, DEV-971) is the first, and a Shimmer3R's audio files the
/// second (DEV-99): `audio/.../<NNN>.WAV`, the raw audio (`audio::AudioWavHeader`), and
/// `audio/.../<NNN>.AFP`, its fingerprint (`audio::AudioFingerprintFile`), log-and-stream-common
/// docs/SHIMMER3R_AUDIO.md §2. A new kind is one more entry, as it is one more in the firmware's
/// roots a host may delete under (`sdFtDeletableRoots`) and its session numbers are counted under
/// (`sdCompanionRoots`).
pub const COMPANION_KINDS: &[CompanionKind] = &[
    CompanionKind {
        root: "events",
        label: "event file",
        extensions: &[],
    },
    CompanionKind {
        root: "audio",
        label: "audio file",
        extensions: &[".WAV", ".AFP"],
    },
];

/// What follows `root` in `path`: "" for the root itself, else from its '/'; None if `path` is not
/// in that tree. The root's case is ignored, as FAT and the firmware ignore it; a leading '/' is
/// allowed.
fn under_root<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    let p = path.trim_start_matches('/');
    let head = p.get(..root.len())?;
    let rest = &p[root.len()..];
    (head.eq_ignore_ascii_case(root) && (rest.is_empty() || rest.starts_with('/'))).then_some(rest)
}

/// The kind of companion file whose tree `path` is in, among `kinds` (`COMPANION_KINDS`, or a
/// host's own); None for any other path.
pub fn companion_kind_of<'k>(path: &str, kinds: &'k [CompanionKind]) -> Option<&'k CompanionKind> {
    kinds.iter().find(|k| under_root(path, k.root).is_some())
}

/// The path of `kind`'s companion to a data path: a folder's companion folder (`data/T_1/S-000`
/// is `events/T_1/S-000`, and `data` is `events`), or a data file's companion file
/// (`data/T_1/S-000/001` is `events/T_1/S-000/001`). For a kind with extensions, `extension` is
/// the one wanted for a file, in any case, and it is written as the kind writes it; "" for a
/// folder. None when `data_path` is not under `data/`, or `extension` is not one of the kind's.
pub fn companion_path(data_path: &str, kind: &CompanionKind, extension: &str) -> Option<String> {
    let rest = under_root(data_path, DATA_ROOT)?;
    if extension.is_empty() {
        return Some(format!("{}{}", kind.root, rest));
    }
    let known = kind
        .extensions
        .iter()
        .find(|e| e.eq_ignore_ascii_case(extension))?;
    Some(format!("{}{}{}", kind.root, rest, known))
}

/// The data path a companion path belongs with, the inverse of `companion_path`:
/// `events/T_1/S-000/001` is `data/T_1/S-000/001`, any of the kind's extensions dropped from a
/// file's name. None when `path` is not under one of `kinds`' roots. Pairing by path is only a
/// first guess: a copied or renamed file is paired by its header, whose data file initial
/// timestamp (an event file's `file_open_ticks`) is the data file's own.
pub fn data_path_for_companion(path: &str, kinds: &[CompanionKind]) -> Option<String> {
    let kind = companion_kind_of(path, kinds)?;
    let mut rest = under_root(path, kind.root)?;
    let lower = rest.to_ascii_lowercase();
    if let Some(extension) = kind
        .extensions
        .iter()
        .find(|e| lower.ends_with(&e.to_ascii_lowercase()))
    {
        rest = &rest[..rest.len() - extension.len()];
    }
    Some(format!("{}{}", DATA_ROOT, rest))
}

/// Where a file downloaded from the card goes for Consensys to import it ("Import Data From Backup
/// Directory"), laid out as Consensys imports it:
/// `<import stamp>/<MAC>/<the card's path>`, the MAC as twelve lower-case hex digits, never the
/// device's name, which is editable and not unique. Without a MAC, the session folder's device name
/// (the last segment of the path that is `<name>-<NNN>`, so a session folder's path or a file's in
/// it, a name with no `name_problem`), else `Unknown_Shimmer`. The import stamp is the host's
/// local time, as `yyyy-MM-dd_HH.mm.ss`; a leading `/` on the card's path is dropped. None for a
/// card path with a `local_path_problem`, which would leave the host's folder: a host writes no
/// file for it.
pub fn backup_path(card_path: &str, mac: Option<&str>, import_stamp: &str) -> Option<String> {
    if local_path_problem(card_path).is_some() {
        return None;
    }
    let card = card_path.trim_start_matches('/');
    let hex: String = mac
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect();
    let device = if hex.len() == 12 {
        hex.to_ascii_lowercase()
    } else {
        card.split('/')
            .rev()
            .find_map(|s| {
                let (name, number) = s.rsplit_once('-')?;
                (name_problem(name).is_none()
                    && !number.is_empty()
                    && number.bytes().all(|b| b.is_ascii_digit()))
                .then(|| name.to_string())
            })
            .unwrap_or_else(|| "Unknown_Shimmer".into())
    };
    Some(format!("{}/{}/{}", import_stamp, device, card))
}

/// What a download did with the bytes it was given.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Verified bytes of the file, at their offset in it.
    Data { offset: u64, bytes: Vec<u8> },
    /// A command to send: the next window, or a window asked for again.
    Write(Vec<u8>),
    /// A status the device pushed meanwhile: its status bytes.
    Status(Vec<u8>),
    /// An event channel record sent meanwhile, to a link that opted in.
    EventRecord(EventRecord),
    /// Bytes dropped, or a frame that failed its check; for information.
    Discarded(String),
    /// The download is over.
    Finished(SdResult),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The first window's SD_FILE_READ, queued or awaiting its ACK as any command is; `abort` if
    /// the host asked to stop meanwhile.
    Asking { abort: bool },
    Reading,
    /// SD_TRANSFER_ABORT sent: the window's status frame and the abort's ACK, or the wait, end it.
    Aborting { since: u64 },
    /// The download's result is known (`ended`) and it waits for the ACKs it is still owed, until
    /// `until` at most, taking nothing else as its own meanwhile.
    Closing { until: u64 },
}

/// A file's download, from its first window to its end.
#[derive(Debug, Clone)]
pub struct SdDownload {
    path: String,
    start: u64,
    /// The offset of the next byte the download needs: all before it is held.
    offset: u64,
    crc_bytes: usize,
    status_bytes: usize,
    phase: Phase,
    /// The window under way's session, once a frame has given it.
    session: Option<u8>,
    /// Earlier windows' sessions, the latest last, whose late frames are not this one's.
    old_sessions: Vec<u8>,
    seq: u16,
    last_activity: u64,
    windows: u32,
    rereads: u32,
    in_a_row: u32,
    dropped: usize,
    /// Whether event record frames may come among the window's: the link has opted in.
    event_frames: bool,
    /// ACKs owed to the commands this download sent itself (each read after the first, whose ACK
    /// is the protocol's, and the abort) and not yet come.
    acks_owed: u32,
    /// When the download last sent a command.
    sent_at: u64,
    /// When the window's last data frame came.
    last_data: u64,
    /// The result, once known, while the download waits for the ACKs it is owed.
    ended: Option<SdResult>,
}

impl SdDownload {
    /// A download of `path` from `offset`, the bytes before it being held already (0 for a new
    /// file, a partial file's size to resume). `known_session` is the last session of this link,
    /// whose late frames a new window must not take for its own.
    pub fn new(
        path: &str,
        offset: u64,
        crc_bytes: usize,
        status_bytes: usize,
        known_session: Option<u8>,
    ) -> Self {
        SdDownload {
            path: path.into(),
            start: offset,
            offset,
            crc_bytes,
            status_bytes,
            phase: Phase::Asking { abort: false },
            session: None,
            old_sessions: known_session.into_iter().collect(),
            seq: 0,
            last_activity: 0,
            windows: 0,
            rereads: 0,
            in_a_row: 0,
            dropped: 0,
            event_frames: false,
            acks_owed: 0,
            sent_at: 0,
            last_data: 0,
            ended: None,
        }
    }

    /// Whether the link has opted in to the event channel's record frames, which then come among
    /// the window's frames and are taken once their own CRC checks out.
    pub fn with_event_frames(mut self, on: bool) -> Self {
        self.event_frames = on;
        self
    }

    /// The last session the link saw, for the next download.
    pub fn last_session(&self) -> Option<u8> {
        self.session.or(self.old_sessions.last().copied())
    }

    /// A session that is not the window under way's, a few kept.
    fn remember(&mut self, session: u8) {
        self.old_sessions.retain(|&s| s != session);
        self.old_sessions.push(session);
        if self.old_sessions.len() > 4 {
            self.old_sessions.remove(0);
        }
    }

    /// The first window's command, for the host's protocol to send as a command once the link is
    /// free; `acknowledged` once its ACK has come.
    pub fn start(&mut self, now: u64) -> Vec<u8> {
        self.window(now)
    }

    /// The first window's ACK came: frames are this download's from now on. The abort, if the
    /// host asked for one meanwhile.
    pub fn acknowledged(&mut self, now: u64) -> Option<Vec<u8>> {
        self.last_activity = now;
        match self.phase {
            Phase::Asking { abort: true } => Some(self.send_abort(now)),
            _ => {
                self.phase = Phase::Reading;
                None
            }
        }
    }

    /// Whether the first window has been acknowledged, so that the link's bytes and deadlines are
    /// the download's.
    pub fn is_running(&self) -> bool {
        !matches!(self.phase, Phase::Asking { .. })
    }

    /// When `due` must be called: the stall's, the abort's wait, or the wait for an ACK owed.
    pub fn deadline(&self) -> u64 {
        match self.phase {
            Phase::Asking { .. } | Phase::Reading => self.last_activity + STALL_MS,
            Phase::Aborting { since } => self.abort_wait_ends(since),
            Phase::Closing { until } => until,
        }
    }

    /// When an abort sent at `since` stops waiting: `ABORT_WAIT_MS` after the abort, or after the
    /// window's last data frame if one came since, while the device drains what it had queued; at
    /// most `ABORT_MAX_MS` after the abort.
    fn abort_wait_ends(&self, since: u64) -> u64 {
        (since.max(self.last_data) + ABORT_WAIT_MS).min(since + ABORT_MAX_MS)
    }

    /// A command the download sends itself, to be ACKed.
    fn sent(&mut self, now: u64) {
        self.acks_owed += 1;
        self.sent_at = now;
    }

    /// SD_TRANSFER_ABORT, sent now.
    fn send_abort(&mut self, now: u64) -> Vec<u8> {
        self.phase = Phase::Aborting { since: now };
        self.sent(now);
        vec![SD_TRANSFER_ABORT_COMMAND]
    }

    /// Whether an abort has been sent and the download has not ended.
    fn aborting(&self) -> bool {
        matches!(self.phase, Phase::Aborting { .. })
    }

    /// Whether the result is known and the download waits only for the ACKs it is owed.
    fn closing(&self) -> bool {
        matches!(self.phase, Phase::Closing { .. })
    }

    /// The download's result has come: it ends now if no ACK is owed to it (or the wait for one
    /// is over), else once they have come. Whether it ended.
    fn finish(&mut self, result: SdResult, now: u64, steps: &mut Vec<Step>) -> bool {
        let until = match self.phase {
            Phase::Aborting { since } => self.abort_wait_ends(since),
            _ => self.sent_at + ABORT_WAIT_MS,
        };
        if self.acks_owed == 0 || now >= until {
            steps.push(Step::Finished(result));
            return true;
        }
        self.ended = Some(result);
        self.phase = Phase::Closing { until };
        false
    }

    /// Asks for the next window, from the offset held: it supersedes one under way.
    fn window(&mut self, now: u64) -> Vec<u8> {
        if let Some(s) = self.session.take() {
            self.remember(s);
        }
        self.seq = 0;
        self.last_activity = now;
        self.windows += 1;
        read_command(&self.path, self.offset as u32, WINDOW_BYTES, BLOCK_BYTES)
    }

    /// The window failed (a bad frame, a gap, a stall): asked for again, or the download's result
    /// if it gives up. Not once it is aborting: a read then would start the window again on a
    /// device that has stopped it.
    fn reread(&mut self, why: &str, now: u64, steps: &mut Vec<Step>) -> Option<SdResult> {
        let what = command_name(SD_FILE_READ_COMMAND, &self.path);
        if self.aborting() {
            steps.push(Step::Discarded(format!(
                "{}: {}; not asked again, the download being aborted",
                what, why
            )));
            return None;
        }
        self.rereads += 1;
        self.in_a_row += 1;
        if self.in_a_row > MAX_REREADS {
            return Some(self.result(
                None,
                format!("not finished; {} after {} re-reads in a row", why, MAX_REREADS),
            ));
        }
        steps.push(Step::Discarded(format!(
            "{}: {}; asked again from byte {}",
            what, why, self.offset
        )));
        let read = self.window(now);
        self.sent(now);
        steps.push(Step::Write(read));
        None
    }

    /// Asks the device to stop: the window's status frame and the abort's ACK, in either order, or
    /// a wait, end the download. The command to send, if one is to be sent now: none before the
    /// first window's ACK (it goes then), once asked, or once the download's result has come.
    pub fn abort(&mut self, now: u64) -> Option<Vec<u8>> {
        match self.phase {
            Phase::Asking { .. } => {
                self.phase = Phase::Asking { abort: true };
                None
            }
            Phase::Reading => Some(self.send_abort(now)),
            Phase::Aborting { .. } | Phase::Closing { .. } => None,
        }
    }

    /// The result of a download stopped before its first window was sent.
    pub fn aborted(&self) -> SdResult {
        self.result(None, format!("aborted by the host at byte {}", self.offset))
    }

    fn result(&self, status: Option<u8>, how: String) -> SdResult {
        let complete = status == Some(XFER_EOF);
        SdResult {
            command: SD_FILE_READ_COMMAND,
            complete,
            status,
            path: self.path.clone(),
            numbers: vec![
                self.offset as f64,
                f64::from(self.windows),
                f64::from(self.rereads),
                self.start as f64,
            ],
            entries: Vec::new(),
            message: format!("{}: {}", command_name(SD_FILE_READ_COMMAND, &self.path), how),
        }
    }

    /// The result of a download cut short by the link or the protocol: the one it had, if it was
    /// waiting only for an ACK.
    pub fn unfinished(&self, why: &str) -> SdResult {
        match &self.ended {
            Some(result) => result.clone(),
            None => self.result(None, format!("not finished; {}", why)),
        }
    }

    /// Takes what it can from `rx`; what it did. Once it returns a `Finished`, it is over.
    pub fn receive(&mut self, rx: &mut Vec<u8>, now: u64) -> Vec<Step> {
        // Read from `at`, and what was read taken off once at the end: dropping a byte at a time
        // from the front would move the rest each time.
        let mut at = 0;
        let steps = self.receive_from(rx, &mut at, now);
        rx.drain(..at);
        steps
    }

    /// `receive`, reading `buf` from `at` on and moving `at` past what it took.
    fn receive_from(&mut self, buf: &[u8], at: &mut usize, now: u64) -> Vec<Step> {
        let mut steps = Vec::new();
        loop {
            let rx = &buf[*at..];
            if rx.is_empty() {
                break;
            }
            match rx[0] {
                ACK => {
                    // A read's or an abort's acknowledgement, with the link's checksum; or the
                    // ACK prefix of a status the device pushed, `[ACK][0x8A][0x71]`, which is none:
                    // passed over, for the status to be taken below. Until the bytes after the
                    // 0xFF say which, wait; with no checksum, a lone 0xFF is the ACK owed, if one
                    // is, as nothing would tell it from one.
                    match (rx.get(1), rx.get(2)) {
                        (Some(&INSTREAM_CMD_RESPONSE), Some(&STATUS_RESPONSE)) => {
                            *at += 1;
                            continue;
                        }
                        (Some(&INSTREAM_CMD_RESPONSE), None) => break,
                        (None, _) if self.crc_bytes > 0 || self.acks_owed == 0 => break,
                        _ => {}
                    }
                    if rx.len() < 1 + self.crc_bytes {
                        break;
                    }
                    // With the link's checksum, an ACK only with its own after it, as the framer
                    // takes one, so that a 0xFF in a frame being passed over is not.
                    if rx[1..1 + self.crc_bytes] != crc(&[ACK])[..self.crc_bytes] {
                        self.drop(at, 1);
                        continue;
                    }
                    *at += 1 + self.crc_bytes;
                    self.last_activity = now;
                    self.acks_owed = self.acks_owed.saturating_sub(1);
                    if self.closing() && self.acks_owed == 0 {
                        if let Some(result) = self.ended.take() {
                            steps.push(Step::Finished(result));
                        }
                        return steps;
                    }
                }
                INSTREAM_CMD_RESPONSE => {
                    let Some(&kind) = rx.get(1) else { break };
                    match kind {
                        SD_FILE_DATA_RESPONSE => {
                            if rx.len() < DATA_HEADER {
                                break;
                            }
                            let len = usize::from(u16_at(rx, 5));
                            if len == 0 || len > BLOCK_BYTES_MAX {
                                self.drop(at, 1);
                                continue;
                            }
                            if rx.len() < DATA_HEADER + len + 2 {
                                break;
                            }
                            let end = DATA_HEADER + len;
                            if crc(&rx[..end]) != [rx[end], rx[end + 1]] {
                                // Its length cannot be trusted either: resynchronise.
                                let session = rx[2];
                                let current = self.is_current(session);
                                self.drop(at, 1);
                                if current {
                                    // The window's other frames are on their way: its session,
                                    // as the frame gives it, is an old one now.
                                    self.remember(session);
                                    let why = "a data frame failed its CRC";
                                    if let Some(done) = self.reread(why, now, &mut steps) {
                                        if self.finish(done, now, &mut steps) {
                                            return steps;
                                        }
                                    }
                                }
                                continue;
                            }
                            let (session, seq) = (rx[2], u16_at(rx, 3));
                            let payload = rx[DATA_HEADER..end].to_vec();
                            *at += end + 2;
                            if !self.adopt(session) {
                                continue;
                            }
                            self.last_activity = now;
                            self.last_data = now;
                            if seq != self.seq {
                                let why =
                                    format!("block {} came where {} was due", seq, self.seq);
                                if let Some(done) = self.reread(&why, now, &mut steps) {
                                    if self.finish(done, now, &mut steps) {
                                        return steps;
                                    }
                                }
                                continue;
                            }
                            self.seq = self.seq.wrapping_add(1);
                            let offset = self.offset;
                            self.offset += payload.len() as u64;
                            steps.push(Step::Data {
                                offset,
                                bytes: payload,
                            });
                        }
                        SD_FILE_STATUS_RESPONSE => {
                            if rx.len() < STATUS_FRAME {
                                break;
                            }
                            if crc(&rx[..8]) != [rx[8], rx[9]] {
                                let session = rx[2];
                                let current = self.is_current(session);
                                self.drop(at, 1);
                                if current {
                                    self.remember(session);
                                    let why = "a status frame failed its CRC";
                                    if let Some(done) = self.reread(why, now, &mut steps) {
                                        if self.finish(done, now, &mut steps) {
                                            return steps;
                                        }
                                    }
                                }
                                continue;
                            }
                            let (session, status, next) = (rx[2], rx[3], u64::from(u32_at(rx, 4)));
                            *at += STATUS_FRAME;
                            if status == XFER_SUPERSEDED {
                                // Always an earlier window's: one asked for again replaced it.
                                if self.session != Some(session) {
                                    self.remember(session);
                                }
                                continue;
                            }
                            if !self.adopt(session) {
                                continue;
                            }
                            self.last_activity = now;
                            if let Some(done) = self.window_ended(status, next, now, &mut steps) {
                                if self.finish(done, now, &mut steps) {
                                    return steps;
                                }
                            }
                        }
                        EVENT_RECORD_RESPONSE if self.event_frames => {
                            match event_channel::frame_length(rx) {
                                FrameLength::NeedMore => break,
                                FrameLength::Frame(length) => {
                                    let frame = rx[..length].to_vec();
                                    *at += length;
                                    steps.extend(event_channel::parse_frame(&frame).map(Step::EventRecord));
                                }
                                FrameLength::NotAFrame => self.drop(at, 1),
                            }
                        }
                        STATUS_RESPONSE => {
                            // A status the device pushed (a dock, USB), with the link's checksum.
                            let n = 2 + self.status_bytes + self.crc_bytes;
                            if rx.len() < n {
                                break;
                            }
                            steps.push(Step::Status(rx[2..2 + self.status_bytes].to_vec()));
                            *at += n;
                        }
                        _ => self.drop(at, 1),
                    }
                }
                _ => self.drop(at, 1),
            }
        }
        if self.dropped > 0 {
            steps.push(Step::Discarded(format!(
                "{} byte(s) dropped while the SD transfer lined up",
                self.dropped
            )));
            self.dropped = 0;
        }
        steps
    }

    fn drop(&mut self, at: &mut usize, n: usize) {
        *at += n;
        self.dropped += n;
    }

    /// Whether a frame of `session` would be this window's: none once the result is known.
    fn is_current(&self, session: u8) -> bool {
        if self.closing() {
            return false;
        }
        match self.session {
            Some(s) => s == session,
            None => !self.old_sessions.contains(&session),
        }
    }

    /// Takes `session` for the window under way if it has none yet and it is not an earlier
    /// window's; whether a frame of it is this window's (none once the result is known).
    fn adopt(&mut self, session: u8) -> bool {
        if self.closing() {
            return false;
        }
        if self.session.is_none() && !self.old_sessions.contains(&session) {
            self.session = Some(session);
        }
        self.session == Some(session)
    }

    /// The window under way ended with `status`, the device saying to go on from `next`.
    fn window_ended(&mut self, status: u8, next: u64, now: u64, steps: &mut Vec<Step>) -> Option<SdResult> {
        let aborting = self.aborting();
        match status {
            XFER_WINDOW_COMPLETE | XFER_EOF if next != self.offset && !aborting => {
                let why = format!(
                    "the window ended at byte {} where the bytes held end at {}",
                    next, self.offset
                );
                self.reread(&why, now, steps)
            }
            XFER_EOF if next == self.offset => Some(self.result(
                Some(status),
                format!(
                    "{} bytes from byte {}, in {} window(s), {} re-read(s)",
                    self.offset - self.start,
                    self.start,
                    self.windows,
                    self.rereads
                ),
            )),
            // Aborting, a window that ended short of the end of the file ends the download there.
            XFER_WINDOW_COMPLETE | XFER_EOF if aborting => Some(self.result(
                Some(XFER_HOST_ABORT),
                format!("aborted by the host at byte {}", self.offset),
            )),
            XFER_WINDOW_COMPLETE => {
                self.in_a_row = 0;
                let read = self.window(now);
                self.sent(now);
                steps.push(Step::Write(read));
                None
            }
            XFER_HOST_ABORT if aborting => Some(self.result(
                Some(status),
                format!("aborted by the host at byte {}", self.offset),
            )),
            _ => Some(self.result(
                Some(status),
                format!(
                    "not finished at byte {}; {}",
                    self.offset,
                    transfer_status_text(status)
                ),
            )),
        }
    }

    /// The stall's, the abort's or the ACK's time has come: asked again, or ended.
    pub fn due(&mut self, now: u64) -> Vec<Step> {
        let mut steps = Vec::new();
        if now < self.deadline() {
            return steps;
        }
        match self.phase {
            Phase::Aborting { .. } => steps.push(Step::Finished(self.aborted())),
            Phase::Closing { .. } => {
                let result = self.ended.take().unwrap_or_else(|| self.aborted());
                steps.push(Step::Finished(result));
            }
            Phase::Asking { .. } => {}
            Phase::Reading => {
                // Nothing for that long: an ACK still owed is not coming.
                self.acks_owed = 0;
                let why = format!("nothing came for {} ms", STALL_MS);
                if let Some(done) = self.reread(&why, now, &mut steps) {
                    self.finish(done, now, &mut steps);
                }
            }
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fat_date_is_read_as_utc() {
        // 2026-10-02 08:00:30: year 46 from 1980, month 10, day 2; 8 h 0 min 15 two-second units.
        let fdate = (46 << 9) | (10 << 5) | 2;
        let ftime = (8 << 11) | 15;
        assert_eq!(fat_time_ms(fdate, ftime), 1_790_928_030_000);
        assert_eq!(fat_time_ms(0, 0), 0);
        assert_eq!(fat_time_ms((46 << 9) | (13 << 5) | 2, 0), 0, "month 13");
    }

    #[test]
    fn a_backup_path_is_named_for_the_mac() {
        let card = "data/DefaultTrial_1790000000/Shimmer_2F31-000/000";
        assert_eq!(
            backup_path(card, Some("E747AA7D2F31"), "2026-11-03_14.25.01").as_deref(),
            Some("2026-11-03_14.25.01/e747aa7d2f31/data/DefaultTrial_1790000000/Shimmer_2F31-000/000")
        );
        assert_eq!(
            backup_path(&format!("/{}", card), None, "s").as_deref(),
            Some("s/Shimmer_2F31/data/DefaultTrial_1790000000/Shimmer_2F31-000/000")
        );
        assert_eq!(
            backup_path("data/x/000", Some("E747"), "s").as_deref(),
            Some("s/Unknown_Shimmer/data/x/000")
        );
    }

    /// A card path that would leave the host's folder has no backup path, and a session folder's
    /// device name is used only where it is a name a host can have.
    #[test]
    fn a_backup_path_never_leaves_the_hosts_folder() {
        for card in ["data/../../x", "../x", r"data/..\..\x", "C:/x", "data//x", "data/x/", ""] {
            assert_eq!(backup_path(card, Some("E747AA7D2F31"), "s"), None, "{:?}", card);
        }
        // `..-001` is a name a host can have; the device's folder it would give, `..`, is not.
        assert_eq!(
            backup_path("data/T/..-001/000", None, "s").as_deref(),
            Some("s/Unknown_Shimmer/data/T/..-001/000")
        );
        assert_eq!(
            backup_path("data/T/x -001/000", Some("E747"), "s").as_deref(),
            Some("s/Unknown_Shimmer/data/T/x -001/000"),
            "`x ` is not a name a host keeps, so the device's folder is Unknown_Shimmer"
        );
    }

    #[test]
    fn a_name_a_host_cannot_have_is_named() {
        for name in ["000", "Shimmer_2F31-000", "000.WAV", "sdlog.cfg", "a b", ".hidden", "CONSOLE", "COMX"] {
            assert_eq!(name_problem(name), None, "{:?}", name);
        }
        for name in [
            "", ".", "..", "x.", "x ", "a/b", r"a\b", "C:x", "a*", "a?", "a\"b", "a<", "a>", "a|",
            "a\0b", "a\u{7f}", "con", "CON.txt", "Nul", "aux.log", "COM1", "lpt9.x", "PRN",
        ] {
            assert!(name_problem(name).is_some(), "{:?}", name);
        }
        assert_eq!(local_path_problem("/data/T/S-000/000"), None);
        assert_eq!(local_path_problem("data"), None);
        assert_eq!(
            local_path_problem("data/../x").as_deref(),
            Some("not a path on the host: `..` would leave the folder it is in")
        );
    }

    #[test]
    fn a_path_is_1_to_96_printable_ascii_characters() {
        assert!(path_problem("data").is_none());
        assert!(path_problem("").is_some());
        assert!(path_problem(&"d".repeat(97)).is_some());
        assert!(path_problem("dätä").is_some());
        assert_eq!(
            read_command("data/a", 0x0102, WINDOW_BYTES, BLOCK_BYTES),
            [0xC4, 0x02, 0x01, 0, 0, 0, 0, 2, 0, 0, 2, 6, b'd', b'a', b't', b'a', b'/', b'a']
        );
    }
}
