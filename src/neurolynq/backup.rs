//! A node's sessions planned into NeuroLynQ's Backup tree, and each downloaded file checked before
//! it is published there. Pure: what the node listed in, paths and verdicts out. Reading the
//! files off the node is a node session's (`node`, the storage component in `storage`).
//!
//! NeuroLynQ imports a ShimmerGQ's sessions from its SD card, and the same tree from its Backup
//! folder ("Import data from backup directory"), laid out as Consensys lays out a download
//! (`sd_transfer::backup_path`):
//!
//! ```text
//! <Backup>/<yyyy-MM-dd_HH.mm.ss>/<mac>/data/<trialName>_<configTime>/<shimmerName>-<NNN>/<NNN>
//! ```
//!
//! A node stores everything from the trial folder down and names it as a GQ would
//! (verisense-firmware `docs/VERISENSE_NEUROLYNQ_STORAGE.md` §2, at `a544feb`); the host adds the
//! stamp (its local time) and the MAC folder (the header's MAC in lower-case hex, which must be the
//! `$ MAC` reply). The folder names are parsed as NeuroLynQ's importer splits them: the trial
//! folder at its last `_` (`Shimmer-Advance-API` `ConsensysApi/.../dockManager/UtilDock.java:565`
//! `splitFileName`, at `e64588d`), the session folder at its last `-`
//! (`ShimmerDriverAdvanced/.../binaryfile/ShimmerSDLog.java:1465` `parseSessionNameAndNumber`).
//!
//! **A download** is staged and published whole, in four steps, so that a failure anywhere up to
//! the publish leaves nothing in the Backup tree and erases nothing on the node:
//!
//! 1. **Refuse a state** a download cannot run in (`storage_state_refusal`), from INFO; then list
//!    every session (SESSION) and its files (FILES), and plan where each file goes
//!    (`plan_node_backup`). A session is open only while the node logs, which INFO has refused.
//! 2. **Stage** every file, read whole (READ, window by window).
//! 3. **Verify** each (`NodeBackupPlan::verify`): against its own header (`gq_file::check_gq_file`),
//!    the device it came off, and the session and trial it is listed under. One file wrong and
//!    nothing is published.
//! 4. **Publish** the staged tree at once, so an importer never walks a half-written session; then,
//!    if asked, **erase** the sessions published from the node (ERASE ONE), one at a time, the
//!    empty ones included, which held nothing to lose.

use std::fmt;

use crate::common::file_name::name_problem;
use crate::neurolynq::gq_file::{check_gq_file, GqFileCheck};
use crate::neurolynq::storage::{
    StorageFileEntry, StorageSession, FLAG_ORPHANED, NAME_MAX, STATE_CHECKING, STATE_FORMATTING,
    STATE_LOGGING, STATE_READY, STATE_STOCK_DATA, STATE_UNFORMATTED,
};

/// The root a node's data files are under on its card, and so in the Backup tree: `data`, as
/// on a Shimmer3's or Shimmer3R's card (`logandstream::sd_transfer::DATA_ROOT`).
const DATA_ROOT: &str = "data";

/// Why a node's storage cannot be downloaded, or a download stopped. Nothing it staged is
/// published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeStorageError {
    /// A MAC no Backup folder can be named by: not six bytes of hex.
    NotAMac(String),
    /// The node named a folder that is not a name a folder on the host can have, so that it could
    /// climb out of the Backup tree (`sd_transfer::name_problem`). `what` is "trial folder" or
    /// "session folder".
    UnsafeFolder { what: &'static str, name: String },
    /// The node named a trial folder that is not `<trialName>_<configTime>`, or a session folder
    /// that is not `<shimmerName>-<NNN>`.
    FolderName(String),
    /// The node named a folder longer than a node's names are (`storage::NAME_MAX`).
    FolderTooLong { what: &'static str, name: String },
    /// An import stamp that is not one folder's name (`sd_transfer::name_problem`).
    UnsafeStamp(String),
    /// Two files the plan would write to one path, comparing paths without regard to case, as
    /// Windows and macOS do: a file or a session listed twice, or folders alike but for case. The
    /// second would overwrite the first.
    PathTwice(String),
    /// INFO's orphaned flag: the node lost its session directory over data it wrote.
    Orphaned,
    /// INFO's STOCK_DATA.
    StockData,
    /// INFO's LOGGING.
    Logging,
    /// INFO's FORMATTING or CHECKING.
    Busy,
    /// Any other state a download cannot run in: NAND_ERROR, or one this library does not know.
    State(u8),
    /// No such file in the plan.
    NoSuchFile(usize),
    /// A downloaded file that is not to be published: its path from `data/` on, and why.
    FileRefused { path: String, problems: Vec<String> },
}

impl fmt::Display for NodeStorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NodeStorageError::NotAMac(mac) => {
                write!(
                    f,
                    "\"{}\" is not a MAC a Backup folder can be named by",
                    mac
                )
            }
            NodeStorageError::UnsafeFolder { what, name } => {
                write!(f, "the node named a {} {:?}, not a folder name", what, name)
            }
            NodeStorageError::FolderName(why) => f.write_str(why),
            NodeStorageError::FolderTooLong { what, name } => write!(
                f,
                "the node named a {} {:?} of {} bytes; a node's are {} at most",
                what,
                name,
                name.len(),
                NAME_MAX
            ),
            NodeStorageError::UnsafeStamp(stamp) => {
                write!(f, "the import stamp {:?} is not a folder name", stamp)
            }
            NodeStorageError::PathTwice(path) => {
                write!(f, "two files would be written to {}", path)
            }
            NodeStorageError::Orphaned => f.write_str(
                "the node has lost its session directory over data it wrote: nothing can be \
                 listed until it is formatted, which destroys that data",
            ),
            NodeStorageError::StockData => f.write_str(
                "the node holds stock Verisense data no host has fetched; formatting it destroys \
                 that data",
            ),
            NodeStorageError::Logging => f.write_str("the node is logging"),
            NodeStorageError::Busy => {
                f.write_str("the node is busy: try again when INFO says READY")
            }
            NodeStorageError::State(state) => write!(f, "the node's storage is in state {}", state),
            NodeStorageError::NoSuchFile(i) => write!(f, "the plan has no file {}", i),
            NodeStorageError::FileRefused { path, problems } => {
                write!(f, "{}: {}", path, problems.join("; "))
            }
        }
    }
}

impl std::error::Error for NodeStorageError {}

/// Whether a download may run on a node whose INFO says `state` and `flags`: None in READY, and in
/// UNFORMATTED (nothing to fetch, and nothing wrong) unless the orphaned flag is set; otherwise
/// why not (storage spec §5.6, §7 INFO).
pub fn storage_state_refusal(state: u8, flags: u8) -> Option<NodeStorageError> {
    if flags & FLAG_ORPHANED != 0 {
        return Some(NodeStorageError::Orphaned);
    }
    match state {
        STATE_READY | STATE_UNFORMATTED => None,
        STATE_STOCK_DATA => Some(NodeStorageError::StockData),
        STATE_LOGGING => Some(NodeStorageError::Logging),
        STATE_FORMATTING | STATE_CHECKING => Some(NodeStorageError::Busy),
        other => Some(NodeStorageError::State(other)),
    }
}

/// The MAC as NeuroLynQ and Consensys name a device's Backup folder by it: its twelve hex digits in
/// lower case, anything else dropped (`00:06:66:AB:CD:EF` is `000666abcdef`). None for anything
/// that is not six bytes of hex, as `sd_transfer::backup_path` falls back then.
pub fn mac_folder_name(mac: &str) -> Option<String> {
    let hex: String = mac.chars().filter(char::is_ascii_hexdigit).collect();
    (hex.len() == 12).then(|| hex.to_ascii_lowercase())
}

/// A trial folder's name split at its last `_`: the trial name and the configuration time, as
/// written. Refused where there is no `_`, or nothing before or after it.
pub fn parse_trial_folder(folder: &str) -> Result<(&str, &str), String> {
    match folder.rfind('_') {
        Some(i) if i > 0 && i < folder.len() - 1 => Ok((&folder[..i], &folder[i + 1..])),
        _ => Err(format!(
            "\"{}\" is not a valid trial folder name (expected <TrialName>_<ConfigTime>).",
            folder
        )),
    }
}

/// A session folder's name split at its last `-`: the Shimmer's name and the session number's
/// digits. Refused where there is no `-`, nothing before or after it, or a number that is not
/// digits.
pub fn parse_session_folder(folder: &str) -> Result<(&str, &str), String> {
    match folder.rfind('-') {
        Some(i) if i > 0 && i < folder.len() - 1 => {
            let number = &folder[i + 1..];
            if !number.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!(
                    "\"{}\" has a non-numeric session number (\"{}\").",
                    folder, number
                ));
            }
            Ok((&folder[..i], number))
        }
        _ => Err(format!(
            "\"{}\" is not a valid session folder name (expected <ShimmerName>-<SessionNumber>).",
            folder
        )),
    }
}

/// A session as the node listed it: its SESSION answer, and its files from FILES.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedSession {
    pub session: StorageSession,
    pub files: Vec<StorageFileEntry>,
}

/// One file of a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeBackupFile {
    /// Its session's index in the plan's `sessions`.
    pub session: usize,
    /// Its session's handle, which READ takes.
    pub handle: u16,
    /// Its number in the session, which READ takes.
    pub file: u16,
    /// Its size, as FILES gave it.
    pub size: u32,
    /// Its path's segments below the Backup root: the stamp, the MAC, `data`, the trial folder,
    /// the session folder, and `NNN`.
    pub segments: Vec<String>,
}

impl NodeBackupFile {
    /// Its path below the Backup root, its segments joined by `/`.
    pub fn path(&self) -> String {
        self.segments.join("/")
    }
}

/// Everything a download writes, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeBackupPlan {
    pub stamp: String,
    /// The MAC folder: twelve lower-case hex digits.
    pub mac: String,
    /// Every session listed, the empty ones included, in the order listed.
    pub sessions: Vec<StorageSession>,
    /// Every file of every session, in the order listed.
    pub files: Vec<NodeBackupFile>,
    /// The files' bytes, all told.
    pub bytes: u64,
}

/// Where each file the node listed goes, below the Backup root, for the device whose MAC is
/// `mac_id` (as `$ MAC` answered it, in any case and with any separators) and the import stamp
/// `stamp` (the host's local time, `yyyy-MM-dd_HH.mm.ss`). Refused for a MAC that is not six bytes
/// of hex, and for a folder name the node should never have sent: one a host's folder cannot
/// have, longer than a node's are, or that is not `<trialName>_<n>` and `<shimmerName>-<NNN>`; for
/// a stamp that is not one folder's name; and for two files that would be written to one path,
/// whatever the case of its letters. The first refusal is the one given: the MAC, the stamp, each
/// session in the order listed, then the paths.
pub fn plan_node_backup(
    mac_id: &str,
    listed: &[ListedSession],
    stamp: &str,
) -> Result<NodeBackupPlan, NodeStorageError> {
    let mac = mac_folder_name(mac_id).ok_or_else(|| NodeStorageError::NotAMac(mac_id.into()))?;
    if name_problem(stamp).is_some() {
        return Err(NodeStorageError::UnsafeStamp(stamp.to_string()));
    }
    let mut files = Vec::new();
    for (index, l) in listed.iter().enumerate() {
        let trial = safe_folder(&l.session.trial_folder, "trial folder")?;
        let folder = safe_folder(&l.session.session_folder, "session folder")?;
        parse_trial_folder(trial).map_err(NodeStorageError::FolderName)?;
        parse_session_folder(folder).map_err(NodeStorageError::FolderName)?;
        for e in &l.files {
            files.push(NodeBackupFile {
                session: index,
                handle: l.session.handle,
                file: e.file,
                size: e.size,
                segments: vec![
                    stamp.to_string(),
                    mac.clone(),
                    DATA_ROOT.to_string(),
                    trial.to_string(),
                    folder.to_string(),
                    format!("{:03}", e.file),
                ],
            });
        }
    }
    let mut paths = std::collections::HashSet::new();
    for f in &files {
        let path = f.path();
        if !paths.insert(path.to_lowercase()) {
            return Err(NodeStorageError::PathTwice(path));
        }
    }
    let bytes = files.iter().map(|f| u64::from(f.size)).sum();
    Ok(NodeBackupPlan {
        stamp: stamp.to_string(),
        mac,
        sessions: listed.iter().map(|l| l.session.clone()).collect(),
        files,
        bytes,
    })
}

fn safe_folder<'a>(name: &'a str, what: &'static str) -> Result<&'a str, NodeStorageError> {
    if name_problem(name).is_some() {
        return Err(NodeStorageError::UnsafeFolder {
            what,
            name: name.to_string(),
        });
    }
    if name.len() > NAME_MAX {
        return Err(NodeStorageError::FolderTooLong {
            what,
            name: name.to_string(),
        });
    }
    Ok(name)
}

/// Whether a file agrees with where the node listed it: its header's configuration time is the
/// trial folder's, and its session number the session's (storage spec §2, §3.1: the node names
/// the trial folder from the configuration time its headers carry, and stamps each header with
/// the session number STARTSTOP gave). Each disagreement, as text.
pub fn listing_problems(session: &StorageSession, check: &GqFileCheck) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok((_, config_time)) = parse_trial_folder(&session.trial_folder) {
        if config_time != check.header.config_time.to_string() {
            out.push(format!(
                "the header's config time is {}, the folder's {}",
                check.header.config_time, config_time
            ));
        }
    }
    if check.header.session_number != session.db_session {
        out.push(format!(
            "the header's session number is {}, the listing's {}",
            check.header.session_number, session.db_session
        ));
    }
    out
}

impl NodeBackupPlan {
    /// Checks file `index` of the plan, downloaded whole, before it is staged for publishing: its
    /// own header and blocks (`check_gq_file`, the record size a node's header gives), the device it
    /// came off (`device_mac`, as `$ MAC` answered it, in any case and with any separators), and
    /// where the node listed it
    /// (`listing_problems`). The check, for a file that may be published; otherwise
    /// `FileRefused`, its path from `data/` on and every problem.
    pub fn verify(
        &self,
        index: usize,
        data: &[u8],
        device_mac: &str,
    ) -> Result<GqFileCheck, NodeStorageError> {
        let file = self
            .files
            .get(index)
            .ok_or(NodeStorageError::NoSuchFile(index))?;
        let path = file.segments[2..].join("/");
        let device_mac = mac_folder_name(device_mac).unwrap_or_else(|| device_mac.to_string());
        let check = check_gq_file(data, None, Some(&device_mac)).map_err(|why| {
            NodeStorageError::FileRefused {
                path: path.clone(),
                problems: vec![why],
            }
        })?;
        let mut problems = check.problems.clone();
        problems.extend(listing_problems(&self.sessions[file.session], &check));
        if problems.is_empty() {
            Ok(check)
        } else {
            Err(NodeStorageError::FileRefused { path, problems })
        }
    }
}
