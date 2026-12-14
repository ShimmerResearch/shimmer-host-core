//! A Verisense node's storage over its own link: the calls of component 0x0C (`storage`), and a
//! whole download into NeuroLynQ's Backup tree (`backup`), run inside `NodeProtocol` as its other
//! calls are. A ShimmerGQ has no storage component: its sessions are on its SD card, which
//! NeuroLynQ imports from the card, so these calls are not sent to one.
//!
//! A call here is one `Call` whose frames are not known when it is made: each reply says what to
//! ask next (how many sessions, how many files, how much of a file has come). So its run keeps
//! its own state, and after each reply the next frame is put in front of the call's queue.
//!
//! A READ is a burst: the node answers with data frames and an END, and the host listens until
//! the END, a stall of `storage::READ_STALL_MS` between frames, or the window's whole budget
//! (`window_budget_ms`). What arrived is kept however the burst ended, as far as it goes in
//! order (`storage::ReadWindow`); a file is read whole by asking again from the first byte that
//! did not come, until a sixth window running brings nothing (verisense-firmware
//! `docs/VERISENSE_NEUROLYNQ_STORAGE.md` §7, READ rule 5).

use super::*;
use crate::neurolynq::backup::{
    plan_node_backup, storage_state_refusal, ListedSession, NodeBackupPlan,
};
use crate::neurolynq::storage::{
    self, ReadWindow, StorageFileEntry, StorageFiles, StorageInfo, StorageReadEnd,
    StorageReadFrame, StorageSession, COMPONENT_STORAGE, END_NAND_ERR, ERASE_ALL, ERASE_UP_TO,
    FILES_PER_ANSWER, FORMAT_FULL, PROPERTY_END, PROPERTY_ERASE, PROPERTY_FILES, PROPERTY_FORMAT,
    PROPERTY_INFO, PROPERTY_READ, PROPERTY_SESSION, READ_MAX, READ_STALL_MS, READ_WINDOW_BYTES,
    SESSION_STATE_OPEN, STATE_CHECKING, STATE_FORMATTING, STATE_READY,
};

/// How many windows running may bring nothing before reading a file stops: five, so the sixth
/// such ends it, as the node's host does.
pub const STORAGE_MAX_STALLS: u32 = 5;
/// How often a format is polled with INFO, and how long it may take.
pub const FORMAT_POLL_MS: u64 = 250;
pub const FORMAT_TIMEOUT_MS: u64 = 120_000;

/// How long a READ of `length` bytes may take in all: long enough at 100 kB/s, under a third of
/// the link's rate, and 5 s besides.
pub fn window_budget_ms(length: u32) -> u64 {
    5_000 + (length as u64).div_ceil(100)
}

/// What a storage call is for.
#[derive(Debug, Clone)]
pub(super) enum StorageJob {
    Info,
    Session(u16),
    Files(u16),
    List,
    Window {
        handle: u16,
        file: u16,
        offset: u32,
        length: u32,
    },
    ReadFile {
        handle: u16,
        file: u16,
        size: u32,
    },
    Download {
        stamp: String,
    },
    Erase,
    Format,
}

/// A file being read whole.
#[derive(Debug)]
struct WholeFile {
    handle: u16,
    file: u16,
    size: u32,
    data: Vec<u8>,
    stalls: u32,
}

/// A storage call's run, from its first frame to its result.
pub(super) struct StorageRun {
    job: StorageJob,
    info: Option<StorageInfo>,
    /// The sessions listed so far, each with its files; the one being paged is the last.
    listed: Vec<ListedSession>,
    /// The files of the session being paged, so far.
    page_files: Vec<StorageFileEntry>,
    plan: Option<NodeBackupPlan>,
    /// The plan's file being read.
    plan_file: usize,
    whole: Option<WholeFile>,
    window: Option<ReadWindow>,
    window_budget_end: u64,
    /// Bytes of the plan kept so far.
    bytes_done: u64,
    format_deadline: u64,
    /// What a complete call reports.
    pub(super) text: String,
}

impl StorageRun {
    pub(super) fn new(job: StorageJob) -> Self {
        StorageRun {
            job,
            info: None,
            listed: Vec::new(),
            page_files: Vec::new(),
            plan: None,
            plan_file: 0,
            whole: None,
            window: None,
            window_budget_end: 0,
            bytes_done: 0,
            format_deadline: 0,
            text: String::new(),
        }
    }
}

impl Exchange {
    fn storage_read(property: u8, args: Vec<u8>) -> Self {
        Exchange::read(COMPONENT_STORAGE, property, args)
    }

    fn storage_window(window: &ReadWindow) -> Self {
        Exchange::storage_read(PROPERTY_READ, window.args())
    }

    /// A READ of the storage component: a burst, not one reply.
    pub(super) fn is_storage_read(&self) -> bool {
        self.is(READ, COMPONENT_STORAGE, PROPERTY_READ)
    }
}

/// The text a storage call's result gives for `info`.
fn info_text(i: &StorageInfo) -> String {
    format!(
        "state {} ({}), flags 0x{:02X}, {} session(s), {} of {} KiB used",
        i.state,
        state_name(i.state),
        i.flags,
        i.sessions,
        i.used_kib,
        i.capacity_kib
    )
}

fn state_name(state: u8) -> &'static str {
    match state {
        storage::STATE_UNFORMATTED => "UNFORMATTED",
        storage::STATE_STOCK_DATA => "STOCK_DATA",
        storage::STATE_READY => "READY",
        storage::STATE_LOGGING => "LOGGING",
        STATE_FORMATTING => "FORMATTING",
        storage::STATE_NAND_ERROR => "NAND_ERROR",
        STATE_CHECKING => "CHECKING",
        _ => "unknown",
    }
}

impl NodeProtocol {
    // --- Calls from the host -------------------------------------------------------------------

    /// The store's state, geometry and contents: a NODE_STORAGE_INFO, then its result.
    pub fn read_storage_info(&mut self, now: Time) -> NodeOutput {
        self.storage_call(NodeRequest::ReadStorageInfo, StorageJob::Info, now)
    }

    /// Session `index`, oldest first: a NODE_STORAGE_SESSION, then its result. The node refuses
    /// (BAD_ARG) an index past the last.
    pub fn read_storage_session(&mut self, index: u16, now: Time) -> NodeOutput {
        self.storage_call(
            NodeRequest::ReadStorageSession,
            StorageJob::Session(index),
            now,
        )
    }

    /// Session `handle`'s files and their sizes, asked for 40 at a time: a NODE_STORAGE_FILES,
    /// then its result.
    pub fn read_storage_files(&mut self, handle: u16, now: Time) -> NodeOutput {
        self.storage_call(
            NodeRequest::ReadStorageFiles,
            StorageJob::Files(handle),
            now,
        )
    }

    /// INFO, then every session with its files: a NODE_STORAGE_INFO, then a NODE_STORAGE_SESSION
    /// and a NODE_STORAGE_FILES for each, then its result.
    pub fn list_storage(&mut self, now: Time) -> NodeOutput {
        self.storage_call(NodeRequest::ListStorage, StorageJob::List, now)
    }

    /// One READ: `length` bytes of a session's file from `offset`, as far as they arrive in
    /// order: a NODE_STORAGE_WINDOW, then its result. What a burst can lose (frames, the END, a
    /// stall) does not fail it, since the answer to each is to ask again from the first byte that
    /// did not come; a refusal does. A length of 0, or past `storage::READ_MAX`, is not sent.
    pub fn read_storage_window(
        &mut self,
        handle: u16,
        file: u16,
        offset: u32,
        length: u32,
        now: Time,
    ) -> NodeOutput {
        if length == 0 || length > READ_MAX {
            let why = format!("a READ is of 1 to {} bytes, not {}", READ_MAX, length);
            return self.not_sent(NodeRequest::ReadStorageWindow, why);
        }
        let job = StorageJob::Window {
            handle,
            file,
            offset,
            length,
        };
        self.storage_call(NodeRequest::ReadStorageWindow, job, now)
    }

    /// A session's file of `size` bytes, whole: READ from wherever the last window stopped until
    /// every byte has come, a NODE_STORAGE_PROGRESS after each window; then a NODE_STORAGE_DATA,
    /// and its result. READ_FAILED if the node sizes the file otherwise, cannot read a page, or
    /// sends nothing usable six windows running.
    pub fn read_storage_file(
        &mut self,
        handle: u16,
        file: u16,
        size: u32,
        now: Time,
    ) -> NodeOutput {
        let job = StorageJob::ReadFile { handle, file, size };
        self.storage_call(NodeRequest::ReadStorageFile, job, now)
    }

    /// Every session the node holds, read whole and checked, laid out in NeuroLynQ's Backup tree
    /// under `stamp` (the host's local time, `yyyy-MM-dd_HH.mm.ss`). INFO first, refused
    /// (REFUSED) in a state a download cannot run in; then the listing, a NODE_STORAGE_SESSION and
    /// a NODE_STORAGE_FILES for each session; the plan, a NODE_STORAGE_PLAN; then each file read
    /// whole, with a NODE_STORAGE_PROGRESS after each window, and checked against the plan
    /// (`NodeBackupPlan::verify`) before its NODE_STORAGE_FILE, which carries its path in the tree
    /// and its bytes. The host stages each and publishes them all on COMPLETE; on any other
    /// outcome it discards what it staged, and the node keeps everything. Erasing is the host's,
    /// after it has published: `erase_storage` for each session listed.
    pub fn download_storage(&mut self, stamp: &str, now: Time) -> NodeOutput {
        let job = StorageJob::Download {
            stamp: stamp.to_string(),
        };
        self.storage_call(NodeRequest::DownloadStorage, job, now)
    }

    /// Removes sessions from the node's directory: `scope` ERASE_ONE is session `handle`,
    /// ERASE_UP_TO every session up to it and itself, ERASE_ALL every one. The node refuses
    /// (BAD_ARG) a session open for logging. A scope past ERASE_ALL is not sent.
    pub fn erase_storage(&mut self, scope: u8, handle: u16, now: Time) -> NodeOutput {
        if scope > ERASE_ALL {
            let why = format!("erase scope {} is not ONE (0), UP_TO (1) or ALL (2)", scope);
            return self.not_sent(NodeRequest::EraseStorage, why);
        }
        let what = match scope {
            ERASE_ALL => "every session".to_string(),
            ERASE_UP_TO => format!("every session up to and including {}", handle),
            _ => format!("session {}", handle),
        };
        let mut exchange = Exchange::write(
            COMPONENT_STORAGE,
            PROPERTY_ERASE,
            storage::erase_args(scope, handle),
        );
        exchange.timeout_ms = storage::ERASE_TIMEOUT_MS;
        self.storage_call_with(
            NodeRequest::EraseStorage,
            StorageJob::Erase,
            exchange,
            format!("{} erased", what),
            now,
        )
    }

    /// Formats the store (`storage::FORMAT_QUICK` retires every session at once, `FORMAT_FULL`
    /// erases every good block as well), then polls INFO every 250 ms, a NODE_STORAGE_INFO each
    /// time, until it is past FORMATTING and CHECKING, for up to 120 s. On a node holding stock
    /// Verisense data no host has fetched, this is what hands the flash to the node, and destroys
    /// that data. A mode past FORMAT_FULL is not sent.
    pub fn format_storage(&mut self, mode: u8, now: Time) -> NodeOutput {
        if mode > FORMAT_FULL {
            let why = format!("format mode {} is not QUICK (0) or FULL (1)", mode);
            return self.not_sent(NodeRequest::FormatStorage, why);
        }
        let exchange = Exchange::write(
            COMPONENT_STORAGE,
            PROPERTY_FORMAT,
            storage::format_args(mode),
        );
        let what = if mode == FORMAT_FULL { "full" } else { "quick" };
        self.storage_call_with(
            NodeRequest::FormatStorage,
            StorageJob::Format,
            exchange,
            what.to_string(),
            now,
        )
    }

    // --- Internals -----------------------------------------------------------------------------

    fn storage_call(&mut self, request: NodeRequest, job: StorageJob, now: Time) -> NodeOutput {
        let first = match &job {
            StorageJob::Info | StorageJob::List | StorageJob::Download { .. } => {
                Exchange::storage_read(PROPERTY_INFO, Vec::new())
            }
            StorageJob::Session(index) => {
                Exchange::storage_read(PROPERTY_SESSION, storage::session_args(*index))
            }
            StorageJob::Files(handle) => Exchange::storage_read(
                PROPERTY_FILES,
                storage::files_args(*handle, 0, FILES_PER_ANSWER),
            ),
            StorageJob::Window {
                handle,
                file,
                offset,
                length,
            } => Exchange::storage_window(&ReadWindow::new(*handle, *file, *offset, *length)),
            StorageJob::ReadFile { handle, file, size } => {
                let window = ReadWindow::new(*handle, *file, 0, (*size).min(READ_WINDOW_BYTES));
                Exchange::storage_window(&window)
            }
            StorageJob::Erase | StorageJob::Format => unreachable!("sent by storage_call_with"),
        };
        let mut run = StorageRun::new(job.clone());
        if let StorageJob::ReadFile { handle, file, size } = job {
            run.whole = Some(WholeFile {
                handle,
                file,
                size,
                data: Vec::new(),
                stalls: 0,
            });
        }
        // A file of no bytes is whole already: no frames, and `complete` hands over its data.
        let frames = match job {
            StorageJob::ReadFile { size: 0, .. } => Vec::new(),
            _ => vec![first],
        };
        let mut call = Call::new(Job::Request(request), frames);
        call.storage = Some(Box::new(run));
        self.storage_queue(call, now)
    }

    fn storage_call_with(
        &mut self,
        request: NodeRequest,
        job: StorageJob,
        first: Exchange,
        text: String,
        now: Time,
    ) -> NodeOutput {
        let mut run = StorageRun::new(job);
        run.text = text;
        let mut call = Call::new(Job::Request(request), vec![first]);
        call.storage = Some(Box::new(run));
        self.storage_queue(call, now)
    }

    /// Queues a storage call, or ends it NOT_SENT for a ShimmerGQ, which has no storage component.
    fn storage_queue(&mut self, call: Call, now: Time) -> NodeOutput {
        if self.state == State::Ready && self.kind == Some(NodeKind::ShimmerGq) {
            let Job::Request(request) = call.job else {
                return NodeOutput::default();
            };
            return self.not_sent(
                request,
                "a ShimmerGQ has no storage on its dock link: its sessions are on its SD card, \
                 which NeuroLynQ imports from the card"
                    .to_string(),
            );
        }
        self.request_call(call, now)
    }

    /// A format's INFO poll unanswered: made again `FORMAT_POLL_MS` on while the format's deadline
    /// has not passed, since a node may be too busy erasing to answer one. True if it was; false
    /// for any other request, or once the deadline has passed, when the request fails as any
    /// unanswered one does.
    pub(super) fn storage_format_poll_missed(&mut self, now: Time, out: &mut NodeOutput) -> bool {
        let polling = self.calls.front().is_some_and(|c| {
            c.exchanges
                .front()
                .is_some_and(|e| e.is(READ, COMPONENT_STORAGE, PROPERTY_INFO))
        });
        let deadline = match self.run() {
            Some(run) if polling && matches!(run.job, StorageJob::Format) => run.format_deadline,
            _ => return false,
        };
        // Zero until FORMAT is acknowledged: an INFO before that is no poll.
        if deadline == 0 || now.monotonic_ms >= deadline {
            return false;
        }
        let mut next = Exchange::storage_read(PROPERTY_INFO, Vec::new());
        next.not_before = now.monotonic_ms + FORMAT_POLL_MS;
        let call = self.calls.front_mut().expect("a call");
        call.exchanges.insert(1, next);
        self.exchange_done(String::new(), now, out);
        true
    }

    /// The run of the call being served, if it is a storage call.
    fn run(&mut self) -> Option<&mut StorageRun> {
        self.calls.front_mut()?.storage.as_deref_mut()
    }

    /// A storage frame's reply, from `reply`: taken into the run, and the next frame queued, or
    /// the call failed.
    pub(super) fn storage_reply(
        &mut self,
        exchange: &Exchange,
        payload: &[u8],
        now: Time,
        out: &mut NodeOutput,
    ) {
        match self.storage_step(exchange, payload, now, out) {
            Ok(next) => {
                if let Some(next) = next {
                    let call = self.calls.front_mut().expect("a call");
                    call.exchanges.insert(1, next);
                }
                self.exchange_done(String::new(), now, out);
            }
            Err((outcome, why)) => {
                self.fail_exchange(outcome, why, now, out);
            }
        }
    }

    /// What a reply says, and the frame to send next, if any.
    fn storage_step(
        &mut self,
        exchange: &Exchange,
        payload: &[u8],
        now: Time,
        out: &mut NodeOutput,
    ) -> Result<Option<Exchange>, (NodeOutcome, String)> {
        let malformed = |why: String| {
            (
                NodeOutcome::MalformedReply,
                format!("the reply to {}: {}", exchange.name(), why),
            )
        };
        let job = self.run().map(|r| r.job.clone()).expect("a storage call");
        match (exchange.command, exchange.property) {
            (READ, PROPERTY_INFO) => {
                let info = StorageInfo::parse(payload).map_err(malformed)?;
                out.events.push(NodeEvent::StorageInfo(info));
                let run = self.run().expect("a storage call");
                run.info = Some(info);
                match job {
                    StorageJob::Info => {
                        run.text = info_text(&info);
                        Ok(None)
                    }
                    StorageJob::Format => {
                        if info.state == STATE_FORMATTING || info.state == STATE_CHECKING {
                            if now.monotonic_ms >= run.format_deadline {
                                return Err((
                                    NodeOutcome::Unanswered,
                                    format!(
                                        "the node was still {} after {} s",
                                        state_name(info.state),
                                        FORMAT_TIMEOUT_MS / 1000
                                    ),
                                ));
                            }
                            let mut next = Exchange::storage_read(PROPERTY_INFO, Vec::new());
                            next.not_before = now.monotonic_ms + FORMAT_POLL_MS;
                            Ok(Some(next))
                        } else if info.state != STATE_READY {
                            // A format leaves the store READY (verisense-firmware
                            // docs/VERISENSE_NEUROLYNQ_STORAGE.md §5.6); in any other state it
                            // did not do what it was asked, however the node acknowledged it.
                            Err((
                                NodeOutcome::NotStored,
                                format!(
                                    "the store is {} after the format, not READY: {}",
                                    state_name(info.state),
                                    info_text(&info)
                                ),
                            ))
                        } else {
                            run.text = format!("{}, now {}", run.text, info_text(&info));
                            Ok(None)
                        }
                    }
                    StorageJob::Download { .. } => {
                        if let Some(refusal) = storage_state_refusal(info.state, info.flags) {
                            return Err((NodeOutcome::Refused, refusal.to_string()));
                        }
                        self.next_listing(now, out)
                    }
                    _ => self.next_listing(now, out),
                }
            }
            (READ, PROPERTY_SESSION) => {
                let session = StorageSession::parse(payload).map_err(malformed)?;
                out.events.push(NodeEvent::StorageSession(session.clone()));
                let handle = session.handle;
                if let StorageJob::Session(_) = job {
                    let run = self.run().expect("a storage call");
                    run.text = format!(
                        "session {} of {}, handle {}: {}/{}, {} file(s), {} bytes",
                        session.index,
                        session.total,
                        handle,
                        session.trial_folder,
                        session.session_folder,
                        session.file_count,
                        session.total_bytes
                    );
                    return Ok(None);
                }
                let run = self.run().expect("a storage call");
                run.listed.push(ListedSession {
                    session,
                    files: Vec::new(),
                });
                run.page_files.clear();
                Ok(Some(Exchange::storage_read(
                    PROPERTY_FILES,
                    storage::files_args(handle, 0, FILES_PER_ANSWER),
                )))
            }
            (READ, PROPERTY_FILES) => {
                let page = StorageFiles::parse(payload).map_err(malformed)?;
                let asked_handle = u16::from_le_bytes([exchange.payload[0], exchange.payload[1]]);
                let asked_first = exchange.payload[2];
                if page.handle != asked_handle || page.first != asked_first {
                    return Err(malformed(format!(
                        "answered for session {} from file {}, not session {} from file {}",
                        page.handle, page.first, asked_handle, asked_first
                    )));
                }
                // Each entry is the file `first` plus its place (gq_dock_storage.c `files`), so a
                // page that starts where the last ended lists no file twice and skips none.
                for (i, entry) in page.files.iter().enumerate() {
                    let expected = u16::from(page.first) + i as u16;
                    if entry.file != expected {
                        return Err(malformed(format!(
                            "entry {} is file {}, not {}",
                            i, entry.file, expected
                        )));
                    }
                }
                let run = self.run().expect("a storage call");
                run.page_files.extend(page.files.iter().cloned());
                let have = run.page_files.len();
                if have > page.total as usize {
                    return Err(malformed(format!(
                        "{} file(s) listed of a total of {}",
                        have, page.total
                    )));
                }
                if have < page.total as usize {
                    if page.files.is_empty() {
                        return Err(malformed(format!(
                            "{} of {} file(s), then none",
                            have, page.total
                        )));
                    }
                    return Ok(Some(Exchange::storage_read(
                        PROPERTY_FILES,
                        storage::files_args(page.handle, have as u8, FILES_PER_ANSWER),
                    )));
                }
                let files = std::mem::take(&mut run.page_files);
                out.events.push(NodeEvent::StorageFiles {
                    handle: page.handle,
                    files: files.clone(),
                });
                if let StorageJob::Files(handle) = job {
                    let bytes: u64 = files.iter().map(|f| f.size as u64).sum();
                    run.text = format!(
                        "session {}: {} file(s), {} bytes",
                        handle,
                        files.len(),
                        bytes
                    );
                    return Ok(None);
                }
                if let Some(listed) = run.listed.last_mut() {
                    // A closed session's listing is what SESSION said it holds: the node counts
                    // and sums its files once, as the session closes (nlq_store.c `measure`). An
                    // open one is still growing.
                    let session = &listed.session;
                    let bytes: u64 = files.iter().map(|f| u64::from(f.size)).sum();
                    if session.state != SESSION_STATE_OPEN
                        && (files.len() != usize::from(session.file_count)
                            || bytes != u64::from(session.total_bytes))
                    {
                        return Err(malformed(format!(
                            "FILES lists {} file(s) of {} bytes for session {}, where SESSION \
                             gave {} file(s), {} bytes",
                            files.len(),
                            bytes,
                            session.handle,
                            session.file_count,
                            session.total_bytes
                        )));
                    }
                    listed.files = files;
                }
                self.next_listing(now, out)
            }
            (WRITE, PROPERTY_ERASE) => Ok(None),
            (WRITE, PROPERTY_FORMAT) => {
                let run = self.run().expect("a storage call");
                run.format_deadline = now.monotonic_ms + FORMAT_TIMEOUT_MS;
                let mut next = Exchange::storage_read(PROPERTY_INFO, Vec::new());
                next.not_before = now.monotonic_ms + FORMAT_POLL_MS;
                Ok(Some(next))
            }
            _ => Ok(None),
        }
    }

    /// The listing's next frame: the next session, or once every session is listed, what the call
    /// does with the listing.
    fn next_listing(
        &mut self,
        now: Time,
        out: &mut NodeOutput,
    ) -> Result<Option<Exchange>, (NodeOutcome, String)> {
        let _ = now;
        let mac = self.mac.clone().unwrap_or_default();
        let run = self.run().expect("a storage call");
        let sessions = run.info.as_ref().map_or(0, |i| i.sessions) as usize;
        if run.listed.len() < sessions {
            return Ok(Some(Exchange::storage_read(
                PROPERTY_SESSION,
                storage::session_args(run.listed.len() as u16),
            )));
        }
        let StorageJob::Download { stamp } = run.job.clone() else {
            let files: usize = run.listed.iter().map(|l| l.files.len()).sum();
            let bytes: u64 = run
                .listed
                .iter()
                .flat_map(|l| l.files.iter())
                .map(|f| f.size as u64)
                .sum();
            run.text = format!(
                "{} session(s), {} file(s), {} bytes",
                run.listed.len(),
                files,
                bytes
            );
            return Ok(None);
        };
        let plan = plan_node_backup(&mac, &run.listed, &stamp)
            .map_err(|refusal| (NodeOutcome::Refused, refusal.to_string()))?;
        out.events.push(NodeEvent::StoragePlan {
            stamp: plan.stamp.clone(),
            mac: plan.mac.clone(),
            files: plan.files.len(),
            bytes: plan.bytes,
        });
        run.text = format!(
            "{} file(s), {} bytes, into {}/{}",
            plan.files.len(),
            plan.bytes,
            plan.stamp,
            plan.mac
        );
        run.plan = Some(plan);
        run.plan_file = 0;
        self.advance_download(out)
    }

    /// The download's next file from `plan_file` on: its first window; or None once every file
    /// is handed over. A file of no bytes is whole at once, and checked as the others are.
    fn advance_download(
        &mut self,
        out: &mut NodeOutput,
    ) -> Result<Option<Exchange>, (NodeOutcome, String)> {
        loop {
            let run = self.run().expect("a storage call");
            let plan = run.plan.as_ref().expect("a plan");
            let Some(f) = plan.files.get(run.plan_file) else {
                return Ok(None);
            };
            let (handle, file, size) = (f.handle, f.file, f.size);
            run.whole = Some(WholeFile {
                handle,
                file,
                size,
                data: Vec::new(),
                stalls: 0,
            });
            if size > 0 {
                let window = ReadWindow::new(handle, file, 0, size.min(READ_WINDOW_BYTES));
                return Ok(Some(Exchange::storage_window(&window)));
            }
            self.hand_over(out)?;
        }
    }

    /// The download's file being read is whole: checked against the plan, then handed over in a
    /// NODE_STORAGE_FILE, and the next file is the plan's.
    fn hand_over(&mut self, out: &mut NodeOutput) -> Result<(), (NodeOutcome, String)> {
        let mac = self.mac.clone().unwrap_or_default();
        let run = self.run().expect("a storage call");
        let whole = run.whole.take().expect("a file being read");
        let plan = run.plan.as_ref().expect("a plan");
        let index = run.plan_file;
        plan.verify(index, &whole.data, &mac)
            .map_err(|refusal| (NodeOutcome::Refused, refusal.to_string()))?;
        let entry = &plan.files[index];
        out.events.push(NodeEvent::StorageFile {
            index,
            handle: entry.handle,
            file: entry.file,
            path: entry.path(),
            data: whole.data,
        });
        run.bytes_done += entry.size as u64;
        run.plan_file += 1;
        Ok(())
    }

    // --- READ bursts ---------------------------------------------------------------------------

    /// A READ frame has gone: listen for its burst.
    pub(super) fn storage_window_sent(&mut self, exchange: &Exchange, now: Time) {
        let args = &exchange.payload;
        let handle = u16::from_le_bytes([args[0], args[1]]);
        let file = u16::from_le_bytes([args[2], args[3]]);
        let offset = u32::from_le_bytes([args[4], args[5], args[6], args[7]]);
        let length = u32::from_le_bytes([args[8], args[9], args[10], args[11]]);
        let budget_end = now.monotonic_ms + window_budget_ms(length);
        if let Some(run) = self.run() {
            run.window = Some(ReadWindow::new(handle, file, offset, length));
            run.window_budget_end = budget_end;
        }
        self.deadline = Some((now.monotonic_ms + READ_STALL_MS).min(budget_end));
    }

    /// A frame of the storage component while a READ is in flight: a data frame or an END. True
    /// if taken (an earlier READ's is taken too, and left alone).
    pub(super) fn storage_burst_frame(
        &mut self,
        frame: &Frame,
        now: Time,
        out: &mut NodeOutput,
    ) -> bool {
        if frame.command != DATA_RESPONSE || frame.component != COMPONENT_STORAGE {
            return false;
        }
        match frame.property {
            PROPERTY_READ => {
                let Ok(f) = StorageReadFrame::parse(&frame.payload) else {
                    return false;
                };
                let Some(run) = self.run() else {
                    return false;
                };
                let budget_end = run.window_budget_end;
                if let Some(w) = run.window.as_mut() {
                    w.take_frame(&f);
                }
                self.deadline = Some((now.monotonic_ms + READ_STALL_MS).min(budget_end));
                true
            }
            PROPERTY_END => {
                let Ok(end) = StorageReadEnd::parse(&frame.payload) else {
                    return false;
                };
                let over = self
                    .run()
                    .and_then(|r| r.window.as_mut())
                    .is_some_and(|w| w.take_end(&end));
                if over {
                    self.storage_window_over(now, out);
                }
                true
            }
            _ => false,
        }
    }

    /// A frame whose `$` CRC failed while a READ is in flight: counted against the window.
    pub(super) fn storage_burst_damaged(&mut self) {
        if let Some(w) = self.run().and_then(|r| r.window.as_mut()) {
            w.take_damaged();
        }
    }

    /// The READ in flight is over: its END came, or it stalled, or its budget ran out. What came
    /// is taken in, and the next frame queued.
    pub(super) fn storage_window_over(&mut self, now: Time, out: &mut NodeOutput) {
        let Some(window) = self.run().and_then(|r| r.window.take()) else {
            return;
        };
        let job = self.run().map(|r| r.job.clone()).expect("a storage call");
        if let StorageJob::Window { .. } = job {
            let end = window.end().cloned();
            out.events.push(NodeEvent::StorageWindow {
                handle: window_handle(&window),
                file: window_file(&window),
                offset: window_offset(&window),
                data: window.data().to_vec(),
                end,
                complete: window.complete(),
                crc_mismatch: window.crc_mismatch(),
                duplicates: window.duplicates(),
                past_gap: window.past_gap(),
                bad_frames: window.bad_frames(),
            });
            let how = match &end {
                None => "no END (the burst stalled)".to_string(),
                Some(e) if window.crc_mismatch() => {
                    format!("the END's CRC-32 0x{:08X} is not the bytes'", e.crc32)
                }
                Some(e) => format!(
                    "END status {}, {} byte(s) sent of a file of {}",
                    e.status, e.bytes_sent, e.file_size
                ),
            };
            let run = self.run().expect("a storage call");
            run.text = format!(
                "{} byte(s) from {}{}; {}",
                window.data().len(),
                window_offset(&window),
                if window.complete() { ", complete" } else { "" },
                how
            );
            self.exchange_done(String::new(), now, out);
            return;
        }
        match self.window_into_whole(&window, out) {
            Err(why) => self.fail_exchange(NodeOutcome::ReadFailed, why, now, out),
            Ok(next) => {
                let next = match next {
                    Some(next) => Some(next),
                    None => match self.whole_done(out) {
                        Ok(next) => next,
                        Err((outcome, why)) => {
                            self.fail_exchange(outcome, why, now, out);
                            return;
                        }
                    },
                };
                if let Some(next) = next {
                    let call = self.calls.front_mut().expect("a call");
                    call.exchanges.insert(1, next);
                }
                self.exchange_done(String::new(), now, out);
            }
        }
    }

    /// A window of the file being read whole: what it kept, and the next window, or None once the
    /// file is whole.
    fn window_into_whole(
        &mut self,
        window: &ReadWindow,
        out: &mut NodeOutput,
    ) -> Result<Option<Exchange>, String> {
        let run = self.run().expect("a storage call");
        let total = run.plan.as_ref().map_or(0, |p| p.bytes);
        let done_before = run.bytes_done;
        let whole = run.whole.as_mut().expect("a file being read");
        let (handle, file, size) = (whole.handle, whole.file, whole.size);
        if let Some(end) = window.end() {
            if end.file_size != size {
                return Err(format!(
                    "session {} file {}: the node sizes it {}, not {}",
                    handle, file, end.file_size, size
                ));
            }
        }
        let kept = if window.crc_mismatch() {
            0
        } else {
            window.data().len()
        };
        whole.data.extend_from_slice(&window.data()[..kept]);
        let have = whole.data.len() as u32;
        if kept > 0 {
            whole.stalls = 0;
        } else {
            whole.stalls += 1;
            if whole.stalls > STORAGE_MAX_STALLS {
                let tries = STORAGE_MAX_STALLS + 1;
                return Err(if window.crc_mismatch() {
                    format!(
                        "session {} file {}: the CRC-32 at {} disagrees {} times",
                        handle, file, have, tries
                    )
                } else if window.end().is_some_and(|e| e.status == END_NAND_ERR) {
                    format!(
                        "session {} file {}: the node cannot read the page at {}",
                        handle, file, have
                    )
                } else {
                    format!(
                        "session {} file {}: nothing at {} in {} tries",
                        handle, file, have, tries
                    )
                });
            }
        }
        let total = if total == 0 { size as u64 } else { total };
        out.events.push(NodeEvent::StorageProgress {
            handle,
            file,
            file_bytes: have,
            file_size: size,
            bytes: done_before + have as u64,
            total,
        });
        if have >= size {
            return Ok(None);
        }
        let next = ReadWindow::new(handle, file, have, (size - have).min(READ_WINDOW_BYTES));
        Ok(Some(Exchange::storage_window(&next)))
    }

    /// The file being read is whole: its data (`read_storage_file`), or checked against the plan
    /// and handed over, and the plan's next file started (`download_storage`).
    fn whole_done(
        &mut self,
        out: &mut NodeOutput,
    ) -> Result<Option<Exchange>, (NodeOutcome, String)> {
        let run = self.run().expect("a storage call");
        match run.job.clone() {
            StorageJob::ReadFile { .. } => {
                let whole = run.whole.take().expect("a file being read");
                run.text = format!(
                    "session {} file {}: {} byte(s)",
                    whole.handle,
                    whole.file,
                    whole.data.len()
                );
                out.events.push(NodeEvent::StorageData {
                    handle: whole.handle,
                    file: whole.file,
                    data: whole.data,
                });
                Ok(None)
            }
            StorageJob::Download { .. } => {
                self.hand_over(out)?;
                self.advance_download(out)
            }
            _ => Ok(None),
        }
    }

    /// What a storage call that met no failure reports, from `complete`: a file of no bytes read
    /// on its own, whole without a frame, hands over its (empty) data here.
    pub(super) fn storage_complete(run: &StorageRun, out: &mut NodeOutput) -> String {
        if let (StorageJob::ReadFile { handle, file, .. }, Some(_)) = (&run.job, &run.whole) {
            out.events.push(NodeEvent::StorageData {
                handle: *handle,
                file: *file,
                data: Vec::new(),
            });
            return format!("session {} file {}: 0 byte(s)", handle, file);
        }
        run.text.clone()
    }
}

fn window_handle(w: &ReadWindow) -> u16 {
    let args = w.args();
    u16::from_le_bytes([args[0], args[1]])
}

fn window_file(w: &ReadWindow) -> u16 {
    let args = w.args();
    u16::from_le_bytes([args[2], args[3]])
}

fn window_offset(w: &ReadWindow) -> u32 {
    let args = w.args();
    u32::from_le_bytes([args[4], args[5], args[6], args[7]])
}
