//! The Shimmer3R's Bluetooth module updated over BLE: the IF820 (Infineon CYW20820, running
//! EZ-Serial) takes a new image through Infineon's OTA firmware upgrade service
//! (`wiced_bt_ota_firmware_upgrade`), two GATT characteristics beside the Shimmer byte stream. The
//! Shimmer3R's MCU cannot reflash it (it reaches only the module's PUART), so the host does, on the
//! BLE link it is already connected on. The Java driver has none of it.
//!
//! The update: PREPARE_DOWNLOAD, then DOWNLOAD with the image's size, each to the control point and
//! each answered with one status byte; the image to the data characteristic in chunks, each
//! written with response; then VERIFY with the image's CRC-32. The module switches images only
//! after a good VERIFY, then resets onto the new one, which drops the link, so an update stopped
//! before VERIFY leaves the old firmware running and can be run again.
//!
//! How large a write the module takes depends on the radio packet the link agreed, which no host
//! API reports: 512 bytes when the module was powered on, 63 after a soft reset, and a write too
//! large is not refused but never answered, the link stalling. So the update starts at 512; a
//! first write refused is tried smaller on the same link, and a first write unanswered drops the
//! link and reconnects to go on at the next size (512, 63, then 20, which every link takes).
//!
//! This part is apart from any link, as `SdDownload` is: a binding's BLE link finds the service,
//! writes and reports each write's completion, passes the control point's notifications in, and
//! drops and reopens the link when told; `If820Update` decides what is written when, and how the
//! update ends. With `unsupported_for`, `module_version`, `module_build` and `update_offered`, which
//! say which sensor and which module may take an image, and `update_installed`, which says when one
//! has.

use std::cmp::Ordering;
use std::collections::VecDeque;

use crate::logandstream::bluetooth_module;
use crate::logandstream::model::{LOGANDSTREAM, SHIMMER_3R};

/// The OTA firmware upgrade service (unsigned images), and its secure variant (signed images),
/// with the same characteristics and commands. Neither is advertised.
pub const SERVICE_UUID: &str = "ae5d1e47-5c13-43a0-8635-82ad38a1381f";
pub const SECURE_SERVICE_UUID: &str = "c7261110-f425-447a-a1bd-9d7246768bd8";
/// Commands in, one status byte a notification out.
pub const CONTROL_POINT_UUID: &str = "a3dd50bf-f7a7-4e99-838e-570a086c661b";
/// The image, in chunks.
pub const DATA_UUID: &str = "a2e86c7a-d961-4091-b74f-2409e72efe26";

/// The control point's commands.
pub const PREPARE_DOWNLOAD: u8 = 1;
pub const DOWNLOAD: u8 = 2;
pub const VERIFY: u8 = 3;
pub const FINISH: u8 = 4;
pub const GET_STATUS: u8 = 5;
pub const CLEAR_STATUS: u8 = 6;
pub const ABORT: u8 = 7;

/// The control point's status bytes.
pub const STATUS_OK: u8 = 0;
pub const STATUS_UNSUPPORTED: u8 = 1;
pub const STATUS_ILLEGAL: u8 = 2;
pub const STATUS_VERIFICATION_FAILED: u8 = 3;
pub const STATUS_INVALID_IMAGE: u8 = 4;
pub const STATUS_INVALID_IMAGE_SIZE: u8 = 5;
pub const STATUS_MORE_DATA: u8 = 6;
pub const STATUS_INVALID_APP_ID: u8 = 7;
pub const STATUS_INVALID_VERSION: u8 = 8;
pub const STATUS_CONTINUE: u8 = 9;

/// The chunk sizes, tried in this order: what a link of 251-byte radio packets takes, what one of
/// ~70-byte packets takes (63 + 4 L2CAP + 3 ATT), and what the default 23-byte MTU takes.
pub const FAST_CHUNK: usize = 512;
pub const SAFE_CHUNK: usize = 63;
pub const MIN_CHUNK: usize = 20;
/// How long the first data write may go unanswered before the link is taken to have stalled (an
/// accepted 512-byte write is answered in ~45 ms).
pub const FIRST_WRITE_TIMEOUT_MS: u64 = 4000;
/// The reconnects after a stalled link is dropped, and the pause before each.
pub const RECONNECT_ATTEMPTS: u32 = 5;
pub const RECONNECT_DELAY_MS: u64 = 2000;
/// The bound on opening the service, on each write and on each command's answer.
pub const RESPONSE_TIMEOUT_MS: u64 = 10_000;
/// The bound on VERIFY's answer, the module checking the whole image it holds.
pub const VERIFY_TIMEOUT_MS: u64 = 30_000;
/// How long a write under way may take to settle after a cancel, or ABORT to be taken, before the
/// link is taken to have stalled and is dropped.
pub const ABORT_GRACE_MS: u64 = 500;

/// The first Shimmer3R LogAndStream release the update is offered on: the first to recover by
/// itself once the module restarts on its new image (it reboots the MCU, which reads the module's
/// version again), and the first to repair the SPP MTU an update to v1.4.18.x leaves broken.
pub const MIN_SENSOR_FIRMWARE: (u16, u8, u8) = (1, 1, 22);

/// The first Shimmer3R LogAndStream release that names the module's test build in its version
/// reply (`, build=test_249`; `BT_generateCyw20820FirmwareVersionStr()` in shimmer3r-firmware's
/// `CYW20820.c`). An image that is a test build is offered only from here: before it, a module on
/// that build reads as the public release of its version, so the update would be offered again
/// once it had run, and its end never confirmed.
pub const MIN_SENSOR_FIRMWARE_FOR_BUILD: (u16, u8, u8) = (1, 1, 27);

/// The name an image's `replaces` list gives the public release of its version, which has no
/// build name of its own.
pub const RELEASE: &str = "release";

/// A status byte's meaning.
pub fn status_text(status: u8) -> String {
    match status {
        STATUS_OK => "OK".into(),
        STATUS_UNSUPPORTED => "unsupported command".into(),
        STATUS_ILLEGAL => "illegal state".into(),
        STATUS_VERIFICATION_FAILED => "image verification failed".into(),
        STATUS_INVALID_IMAGE => "invalid image".into(),
        STATUS_INVALID_IMAGE_SIZE => "invalid image size".into(),
        STATUS_MORE_DATA => "more data".into(),
        STATUS_INVALID_APP_ID => "invalid application id".into(),
        STATUS_INVALID_VERSION => "invalid version".into(),
        STATUS_CONTINUE => "continue".into(),
        _ => format!("unknown status 0x{:02x}", status),
    }
}

/// CRC-32/IEEE (reflected, polynomial 0xEDB88320), which VERIFY carries.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Why a sensor's module may not be updated (`unsupported_reason`), for a host that acts on the
/// reason: one that offers a firmware update where the firmware is what is missing, and says
/// nothing for a sensor the update was never for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsupported {
    /// The sensor's hardware and firmware versions are not known.
    Unknown = 1,
    /// Not a Shimmer3R.
    NotShimmer3R = 2,
    /// A Shimmer3R on firmware other than LogAndStream.
    NotLogAndStream = 3,
    /// A Shimmer3R on LogAndStream before v1.01.022.
    FirmwareTooOld = 4,
    /// The image is a test build, and the Shimmer3R's LogAndStream is before v1.01.027, which
    /// would not name the build the module runs (`MIN_SENSOR_FIRMWARE_FOR_BUILD`).
    BuildNotReported = 5,
}

impl Unsupported {
    /// The reason in words. The firmware reasons read alike: what the update needs.
    pub fn message(self) -> String {
        let needs = |(major, minor, internal): (u16, u8, u8)| {
            format!(
                "the module update needs LogAndStream v{}.{:02}.{:03} or later on the sensor",
                major, minor, internal
            )
        };
        match self {
            Unsupported::Unknown => {
                "the sensor's hardware and firmware versions are not known".into()
            }
            Unsupported::NotShimmer3R => "the module update is for a Shimmer3R only".into(),
            Unsupported::NotLogAndStream | Unsupported::FirmwareTooOld => needs(MIN_SENSOR_FIRMWARE),
            Unsupported::BuildNotReported => format!(
                "{}, the first that names the module's test build",
                needs(MIN_SENSOR_FIRMWARE_FOR_BUILD)
            ),
        }
    }
}

/// Why this sensor's module may not be updated, or None if it may: a Shimmer3R on LogAndStream
/// v1.01.022 or later. A sensor whose versions are not known may not.
pub fn unsupported_reason(
    hardware: Option<u8>,
    firmware_identifier: Option<u16>,
    firmware: Option<(u16, u8, u8)>,
) -> Option<Unsupported> {
    unsupported_reason_for(hardware, firmware_identifier, firmware, false)
}

/// Why this sensor's module may not take an image, or None if it may. `test_build` says whether
/// the image is a test build (its manifest names one): one needs LogAndStream v1.01.027 or later,
/// any other v1.01.022 or later.
pub fn unsupported_reason_for(
    hardware: Option<u8>,
    firmware_identifier: Option<u16>,
    firmware: Option<(u16, u8, u8)>,
    test_build: bool,
) -> Option<Unsupported> {
    let (Some(hardware), Some(identifier), Some(firmware)) = (hardware, firmware_identifier, firmware)
    else {
        return Some(Unsupported::Unknown);
    };
    if hardware != SHIMMER_3R {
        return Some(Unsupported::NotShimmer3R);
    }
    if identifier != LOGANDSTREAM {
        return Some(Unsupported::NotLogAndStream);
    }
    if firmware < MIN_SENSOR_FIRMWARE {
        return Some(Unsupported::FirmwareTooOld);
    }
    if test_build && firmware < MIN_SENSOR_FIRMWARE_FOR_BUILD {
        return Some(Unsupported::BuildNotReported);
    }
    None
}

/// `unsupported_reason` in words, or None if the module may be updated.
pub fn unsupported(
    hardware: Option<u8>,
    firmware_identifier: Option<u16>,
    firmware: Option<(u16, u8, u8)>,
) -> Option<String> {
    unsupported_reason(hardware, firmware_identifier, firmware).map(Unsupported::message)
}

/// `unsupported_reason_for` in words, or None if the module may take the image.
pub fn unsupported_for(
    hardware: Option<u8>,
    firmware_identifier: Option<u16>,
    firmware: Option<(u16, u8, u8)>,
    test_build: bool,
) -> Option<String> {
    unsupported_reason_for(hardware, firmware_identifier, firmware, test_build)
        .map(Unsupported::message)
}

/// An IF820's version, as its banner gives it (`CYW20820 app=v01.04.18.18, stack=…`, the fields
/// printed `%02d`): "1.4.18.18". None for any other module, or a banner not read.
pub fn module_version(banner: &str) -> Option<String> {
    bluetooth_module::if820_version(banner)
}

/// Two dotted versions compared field by field as numbers, a missing field 0, a leading `v`
/// ignored.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let fields = |v: &str| -> Vec<u64> {
        let v = v.strip_prefix(['v', 'V']).unwrap_or(v);
        v.split('.').map(|f| f.parse().unwrap_or(0)).collect()
    };
    let (a, b) = (fields(a), fields(b));
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)))
        .find(|o| o.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// The Infineon test build an IF820 runs, as its banner names it (`…, build=test_249`): "test_249".
/// None for a public release, which the firmware gives no name, and for any other module.
///
/// Every build of one EZ-Serial version reports the same `app=` version, so this name is the only
/// thing that tells them apart. A Shimmer3R adds it from LogAndStream v1.01.027
/// (`MIN_SENSOR_FIRMWARE_FOR_BUILD`); earlier releases add nothing, so their module reads as a
/// public release.
pub fn module_build(banner: &str) -> Option<String> {
    bluetooth_module::if820_build(banner)
}

/// Whether an image of version `latest` is an update for the module whose banner this is: only for
/// an IF820 on an older version. Any other module, or one whose version was not read, never. An
/// image that names a build takes `update_offered`.
pub fn update_available(banner: &str, latest: &str) -> bool {
    update_offered(banner, latest, None, &[])
}

/// Whether an image is an update for the module whose banner this is. The image is EZ-Serial
/// `version`, and `build` is its test build's name (`module_build`), None for a public release.
/// Only an IF820 is offered one:
///
/// - on an older version, always;
/// - on the same version, when the build it runs is one of `replaces` and is not the image's own.
///   The public release of that version is `RELEASE` ("release") there, as it has no name;
/// - on a newer version, never.
///
/// Test builds can't be put in order by their names: Infineon numbered them downwards in 2026
/// (test_255 in October, test_249 on 18 December). So the image says which builds of its own
/// version it replaces, and a build not listed is left alone. An image of a test build is offered
/// only where the sensor names the build its module runs (`unsupported_reason_for`).
pub fn update_offered(banner: &str, version: &str, build: Option<&str>, replaces: &[&str]) -> bool {
    let Some(current) = module_version(banner) else {
        return false;
    };
    match compare_versions(&current, version) {
        Ordering::Less => true,
        Ordering::Greater => false,
        Ordering::Equal => {
            let running = module_build(banner);
            if running.as_deref() == build {
                return false;
            }
            let running = running.as_deref().unwrap_or(RELEASE);
            replaces.iter().any(|r| r.trim() == running)
        }
    }
}

/// Whether the module whose banner this is now runs an image of `version` and `build`, for a host
/// that waits for an update to take: a newer version also counts, and the same version only with
/// the same build. A module on its old image, or one whose version was not read, has not.
pub fn update_installed(banner: &str, version: &str, build: Option<&str>) -> bool {
    let Some(current) = module_version(banner) else {
        return false;
    };
    match compare_versions(&current, version) {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => module_build(banner).as_deref() == build,
    }
}

/// Which of the two services the link found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Plain,
    Secure,
}

impl Service {
    pub fn uuid(self) -> &'static str {
        match self {
            Service::Plain => SERVICE_UUID,
            Service::Secure => SECURE_SERVICE_UUID,
        }
    }
}

/// Which characteristic a write is to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Characteristic {
    ControlPoint,
    Data,
}

/// How an update ended.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateResult {
    /// The module took the image (a good VERIFY); it is restarting on it.
    pub complete: bool,
    /// The host stopped it.
    pub cancelled: bool,
    /// Running it again could work: the link's or the stack's trouble, not the module's refusal.
    pub transient: bool,
    /// The module's status byte, when it refused.
    pub status: Option<u8>,
    pub message: String,
    pub bytes: usize,
    pub crc32: u32,
    /// The chunk size the update ended at.
    pub chunk: usize,
    pub service: Option<Service>,
    pub duration_ms: u64,
}

/// What the link is to do, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Find the update service (either), its two characteristics, and subscribe to the control
    /// point, on the link as it is; then `opened` or `open_failed` with this attempt.
    Open { attempt: u32 },
    /// Connect again to the same device, then as `Open`. An attempt the update has given up on
    /// may still finish: its `opened` is not taken.
    Reconnect { attempt: u32 },
    /// Drop the link: it has stalled, or a late answer on it must not reach a later update. The
    /// link's loss that follows is the update's own.
    Drop,
    /// Write with response; then `written` with this id.
    Write { id: u32, to: Characteristic, bytes: Vec<u8> },
    /// Bytes of the image the module has taken, of the whole.
    Progress { sent: usize, total: usize },
    /// What the update is doing, to show.
    Status(String),
    /// The update is over.
    Finished(UpdateResult),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writing {
    Command(u8),
    Data { len: usize, first: bool },
}

#[derive(Debug, Clone, PartialEq)]
enum Then {
    /// The next chunk size, on this link (or a new one, if it went).
    Retry,
    Finish(UpdateResult),
}

#[derive(Debug, Clone, PartialEq)]
enum Phase {
    NotStarted,
    Opening { attempt: u32, since: u64 },
    /// The pause before a reconnect.
    Pausing { attempt: u32, since: u64 },
    Reconnecting { attempt: u32, since: u64 },
    Writing { id: u32, what: Writing, since: u64 },
    Awaiting { command: u8, since: u64 },
    /// ABORT written: taken, or not within the grace, and then what.
    Aborting { id: u32, since: u64, then: Then },
    /// Cancelled with a write under way: it settles, or not within the grace.
    Cancelling { id: u32, since: u64 },
    Done,
}

/// One update of the module, from opening the service to its end.
#[derive(Debug, Clone)]
pub struct If820Update {
    image: Vec<u8>,
    crc: u32,
    /// The chunk sizes to try, largest first, and the one under way.
    ladder: Vec<usize>,
    rung: usize,
    offset: usize,
    phase: Phase,
    statuses: VecDeque<u8>,
    next_id: u32,
    /// The last attempt at opening, whose `opened` alone is taken.
    attempt: u32,
    /// The reconnects tried since the link was dropped, and why the last failed.
    reconnects: u32,
    last_open_error: String,
    link_up: bool,
    service: Option<Service>,
    verify_sent: bool,
    answer_timed_out: bool,
    started_at: u64,
}

impl If820Update {
    /// An update with `image`, starting at `first_chunk` bytes a write (512 if None; 20 at the
    /// least): why not, if the image is empty or the chunk size 0.
    pub fn new(image: &[u8], first_chunk: Option<usize>) -> Result<Self, String> {
        if image.is_empty() {
            return Err("the image is empty".into());
        }
        if first_chunk == Some(0) {
            return Err("a chunk of 0 bytes is not one the module takes".into());
        }
        let first = first_chunk.unwrap_or(FAST_CHUNK).max(MIN_CHUNK);
        let mut ladder = vec![first];
        for size in [SAFE_CHUNK, MIN_CHUNK] {
            if size < first && !ladder.contains(&size) {
                ladder.push(size);
            }
        }
        Ok(If820Update {
            crc: crc32(image),
            image: image.to_vec(),
            ladder,
            rung: 0,
            offset: 0,
            phase: Phase::NotStarted,
            statuses: VecDeque::new(),
            next_id: 0,
            attempt: 0,
            reconnects: 0,
            last_open_error: String::new(),
            link_up: true,
            service: None,
            verify_sent: false,
            answer_timed_out: false,
            started_at: 0,
        })
    }

    /// The chunk sizes it will try, largest first.
    pub fn chunk_sizes(&self) -> &[usize] {
        &self.ladder
    }

    pub fn crc32(&self) -> u32 {
        self.crc
    }

    pub fn is_over(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Opens the service.
    pub fn start(&mut self, now: u64) -> Vec<Step> {
        if self.phase != Phase::NotStarted {
            return Vec::new();
        }
        self.started_at = now;
        self.phase = Phase::Opening { attempt: 0, since: now };
        vec![
            Step::Status("opening the Bluetooth module's update service".into()),
            Step::Open { attempt: 0 },
        ]
    }

    /// When `due` must be called, if at all.
    pub fn deadline(&self) -> Option<u64> {
        match self.phase {
            Phase::NotStarted | Phase::Done => None,
            Phase::Opening { since, .. } | Phase::Reconnecting { since, .. } => {
                Some(since + RESPONSE_TIMEOUT_MS)
            }
            Phase::Pausing { since, .. } => Some(since + RECONNECT_DELAY_MS),
            Phase::Writing { what, since, .. } => Some(
                since
                    + match what {
                        Writing::Data { first: true, .. } => FIRST_WRITE_TIMEOUT_MS,
                        _ => RESPONSE_TIMEOUT_MS,
                    },
            ),
            Phase::Awaiting { command, since } => Some(
                since
                    + if command == VERIFY {
                        VERIFY_TIMEOUT_MS
                    } else {
                        RESPONSE_TIMEOUT_MS
                    },
            ),
            Phase::Aborting { since, .. } | Phase::Cancelling { since, .. } => {
                Some(since + ABORT_GRACE_MS)
            }
        }
    }

    /// The service, its characteristics and the subscription are ready, for this attempt.
    pub fn opened(&mut self, attempt: u32, service: Service, now: u64) -> Vec<Step> {
        match self.phase {
            Phase::Opening { attempt: a, .. } | Phase::Reconnecting { attempt: a, .. }
                if a == attempt =>
            {
                self.link_up = true;
                self.service = Some(service);
                self.begin_pass(now)
            }
            _ => Vec::new(),
        }
    }

    /// This attempt could not open the service: `transient` if the link or the stack failed, not
    /// if the module has no update service.
    pub fn open_failed(&mut self, attempt: u32, why: &str, transient: bool, now: u64) -> Vec<Step> {
        match self.phase {
            Phase::Opening { attempt: a, .. } if a == attempt => {
                let message = format!("the module's update service could not be opened: {}", why);
                self.fail(message, None, transient, now)
            }
            Phase::Reconnecting { attempt: a, .. } if a == attempt => {
                self.last_open_error = why.to_string();
                self.next_reconnect(now)
            }
            _ => Vec::new(),
        }
    }

    /// A write ended: taken (`ok`) or failed.
    pub fn written(&mut self, id: u32, ok: bool, now: u64) -> Vec<Step> {
        match self.phase.clone() {
            Phase::Writing { id: i, what, .. } if i == id => match (what, ok) {
                (Writing::Command(command), true) => {
                    self.phase = Phase::Awaiting { command, since: now };
                    self.answer(now)
                }
                (Writing::Command(command), false) => {
                    let message = format!("the module did not take {}", command_name(command));
                    self.fail(message, None, true, now)
                }
                (Writing::Data { len, .. }, true) => {
                    self.offset += len;
                    let mut steps = vec![Step::Progress {
                        sent: self.offset,
                        total: self.image.len(),
                    }];
                    while let Some(status) = self.statuses.pop_front() {
                        if status != STATUS_CONTINUE && status != STATUS_MORE_DATA {
                            let message = format!(
                                "the module stopped the transfer at {} bytes: {}",
                                self.offset,
                                status_text(status)
                            );
                            steps.extend(self.fail(message, Some(status), false, now));
                            return steps;
                        }
                    }
                    steps.extend(self.next_write(now));
                    steps
                }
                (Writing::Data { first: true, .. }, false) if self.link_up => {
                    // Refused outright, on a link that is still up: smaller, on the same link.
                    let mut steps = vec![Step::Status(format!(
                        "the module refused {}-byte writes; trying {}",
                        self.chunk(),
                        self.ladder[self.rung + 1]
                    ))];
                    steps.extend(self.abort_then(Then::Retry, now));
                    steps
                }
                (Writing::Data { first: true, .. }, false) => self.stalled(now),
                (Writing::Data { .. }, false) => {
                    let message = format!("the module did not take the image at byte {}", self.offset);
                    self.fail(message, None, true, now)
                }
            },
            Phase::Aborting { id: i, then, .. } if i == id => self.after_abort(then, now),
            Phase::Cancelling { id: i, .. } if i == id => {
                let result = self.cancelled(now);
                self.abort_then(Then::Finish(result), now)
            }
            _ => Vec::new(),
        }
    }

    /// A status the control point notified.
    pub fn status(&mut self, status: u8, now: u64) -> Vec<Step> {
        self.statuses.push_back(status);
        match self.phase {
            Phase::Awaiting { .. } => self.answer(now),
            _ => Vec::new(),
        }
    }

    /// The link went, not at the update's asking.
    pub fn link_lost(&mut self, now: u64) -> Vec<Step> {
        let was_up = std::mem::replace(&mut self.link_up, false);
        match self.phase.clone() {
            Phase::NotStarted | Phase::Done | Phase::Pausing { .. } | Phase::Reconnecting { .. } => {
                Vec::new()
            }
            _ if !was_up => Vec::new(),
            Phase::Writing { what: Writing::Data { first: true, .. }, .. } => self.stalled(now),
            Phase::Opening { .. } => {
                let message = "the link was lost while the update service was opened".to_string();
                self.fail(message, None, true, now)
            }
            Phase::Aborting { then: Then::Retry, .. } => {
                self.rung += 1;
                self.reconnect(now)
            }
            Phase::Aborting { then: Then::Finish(result), .. } => self.finish(result),
            Phase::Cancelling { .. } => {
                let result = self.cancelled(now);
                self.finish(result)
            }
            Phase::Writing { .. } | Phase::Awaiting { .. } => {
                self.fail("the link was lost".into(), None, true, now)
            }
        }
    }

    /// Stops the update before VERIFY: ABORT, and the module keeps its firmware. Once VERIFY is
    /// written the module may already be switching images, which ABORT cannot undo, so the update
    /// runs to its end.
    pub fn cancel(&mut self, now: u64) -> Vec<Step> {
        if self.verify_sent && self.phase != Phase::Done {
            return vec![Step::Status(
                "VERIFY is written, so the update runs to its end: the module may already be \
                 switching to its new firmware"
                    .into(),
            )];
        }
        match self.phase.clone() {
            Phase::NotStarted | Phase::Done => Vec::new(),
            Phase::Writing { id, .. } => {
                self.phase = Phase::Cancelling { id, since: now };
                Vec::new()
            }
            Phase::Awaiting { .. } => {
                let result = self.cancelled(now);
                self.abort_then(Then::Finish(result), now)
            }
            Phase::Aborting { id, since, .. } => {
                let result = self.cancelled(now);
                self.phase = Phase::Aborting { id, since, then: Then::Finish(result) };
                Vec::new()
            }
            Phase::Opening { .. } | Phase::Pausing { .. } | Phase::Reconnecting { .. } => {
                self.attempt += 1;
                let result = self.cancelled(now);
                self.finish(result)
            }
            Phase::Cancelling { .. } => Vec::new(),
        }
    }

    /// The deadline has come.
    pub fn due(&mut self, now: u64) -> Vec<Step> {
        if self.deadline().is_none_or(|d| now < d) {
            return Vec::new();
        }
        match self.phase.clone() {
            Phase::NotStarted | Phase::Done => Vec::new(),
            Phase::Opening { .. } => {
                self.attempt += 1;
                let message =
                    format!("the update service was not opened within {} ms", RESPONSE_TIMEOUT_MS);
                self.fail(message, None, true, now)
            }
            Phase::Pausing { attempt, .. } => {
                self.phase = Phase::Reconnecting { attempt, since: now };
                vec![
                    Step::Status(format!(
                        "reconnecting to the Bluetooth module (attempt {} of {})",
                        attempt, RECONNECT_ATTEMPTS
                    )),
                    Step::Reconnect { attempt },
                ]
            }
            Phase::Reconnecting { .. } => {
                self.last_open_error = format!("not reconnected within {} ms", RESPONSE_TIMEOUT_MS);
                self.next_reconnect(now)
            }
            Phase::Writing { what: Writing::Data { first: true, .. }, .. } => self.stalled(now),
            Phase::Writing { what, .. } => {
                let mut steps = self.drop_link();
                let message = match what {
                    Writing::Command(command) => {
                        let name = command_name(command);
                        format!("the module did not take {} within {} ms", name, RESPONSE_TIMEOUT_MS)
                    }
                    Writing::Data { .. } => format!(
                        "the module did not take the image at byte {} within {} ms",
                        self.offset, RESPONSE_TIMEOUT_MS
                    ),
                };
                steps.extend(self.fail(message, None, true, now));
                steps
            }
            Phase::Awaiting { command, since } => {
                self.answer_timed_out = true;
                let message = format!(
                    "no answer to {} within {} ms",
                    command_name(command),
                    self.deadline().unwrap() - since
                );
                self.fail(message, None, true, now)
            }
            Phase::Aborting { then, .. } => {
                // ABORT not even taken: the link has stalled.
                let mut steps = self.drop_link();
                steps.extend(match then {
                    Then::Retry => {
                        self.rung += 1;
                        self.reconnect(now)
                    }
                    Then::Finish(result) => self.finish(result),
                });
                steps
            }
            Phase::Cancelling { .. } => {
                let mut steps = self.drop_link();
                let result = self.cancelled(now);
                steps.extend(self.finish(result));
                steps
            }
        }
    }

    fn chunk(&self) -> usize {
        self.ladder[self.rung]
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn write(&mut self, to: Characteristic, bytes: Vec<u8>, what: Writing, now: u64) -> Step {
        let id = self.id();
        self.phase = Phase::Writing { id, what, since: now };
        Step::Write { id, to, bytes }
    }

    fn command(&mut self, command: u8, parameter: Option<u32>, now: u64) -> Step {
        let mut bytes = vec![command];
        if let Some(p) = parameter {
            bytes.extend(p.to_le_bytes());
        }
        if command == VERIFY {
            self.verify_sent = true;
        }
        self.write(Characteristic::ControlPoint, bytes, Writing::Command(command), now)
    }

    /// PREPARE_DOWNLOAD, at this chunk size: a pass from the start.
    fn begin_pass(&mut self, now: u64) -> Vec<Step> {
        self.statuses.clear();
        self.offset = 0;
        vec![
            Step::Status("preparing the Bluetooth module for the update".into()),
            self.command(PREPARE_DOWNLOAD, None, now),
        ]
    }

    /// The next chunk, or VERIFY after the last.
    fn next_write(&mut self, now: u64) -> Vec<Step> {
        if self.offset < self.image.len() {
            let end = (self.offset + self.chunk()).min(self.image.len());
            let bytes = self.image[self.offset..end].to_vec();
            let first = self.offset == 0 && self.rung + 1 < self.ladder.len();
            let what = Writing::Data { len: bytes.len(), first };
            return vec![self.write(Characteristic::Data, bytes, what, now)];
        }
        vec![
            Step::Status("verifying the firmware on the Bluetooth module".into()),
            self.command(VERIFY, Some(self.crc), now),
        ]
    }

    /// The command's answer, if one has come: a flow-control hint is never a command's answer.
    fn answer(&mut self, now: u64) -> Vec<Step> {
        let Phase::Awaiting { command, .. } = self.phase else {
            return Vec::new();
        };
        let status = loop {
            match self.statuses.pop_front() {
                None => return Vec::new(),
                Some(STATUS_CONTINUE | STATUS_MORE_DATA) => continue,
                Some(s) => break s,
            }
        };
        if status != STATUS_OK {
            let (name, why) = (command_name(command), status_text(status));
            let message = format!("the module refused {}: {}", name, why);
            return self.fail(message, Some(status), false, now);
        }
        match command {
            PREPARE_DOWNLOAD => vec![self.command(DOWNLOAD, Some(self.image.len() as u32), now)],
            DOWNLOAD => {
                let mut steps = vec![
                    Step::Status("sending the firmware to the Bluetooth module".into()),
                    Step::Progress {
                        sent: 0,
                        total: self.image.len(),
                    },
                ];
                steps.extend(self.next_write(now));
                steps
            }
            _ => {
                let result = self.result(
                    true,
                    false,
                    false,
                    None,
                    "the module took the firmware and is restarting on it".into(),
                    now,
                );
                self.finish(result)
            }
        }
    }

    /// The first write went unanswered, or the link went with it: drop the link and reconnect, to
    /// go on at the next size.
    fn stalled(&mut self, now: u64) -> Vec<Step> {
        let mut steps = vec![Step::Status(format!(
            "the link stalled on {}-byte writes; reconnecting to go on at {}",
            self.chunk(),
            self.ladder[self.rung + 1]
        ))];
        steps.extend(self.drop_link());
        self.rung += 1;
        steps.extend(self.reconnect(now));
        steps
    }

    /// The pause before the first reconnect.
    fn reconnect(&mut self, now: u64) -> Vec<Step> {
        self.attempt += 1;
        self.reconnects = 1;
        self.last_open_error.clear();
        self.phase = Phase::Pausing { attempt: self.attempt, since: now };
        Vec::new()
    }

    /// The reconnect failed: the pause before the next, or the update ends.
    fn next_reconnect(&mut self, now: u64) -> Vec<Step> {
        if self.reconnects >= RECONNECT_ATTEMPTS {
            self.attempt += 1;
            let message = format!(
                "the module could not be reconnected to go on with the update: {}",
                self.last_open_error
            );
            let result = self.result(false, false, true, None, message, now);
            return self.finish(result);
        }
        self.attempt += 1;
        self.reconnects += 1;
        self.phase = Phase::Pausing { attempt: self.attempt, since: now };
        Vec::new()
    }

    fn drop_link(&mut self) -> Vec<Step> {
        if std::mem::replace(&mut self.link_up, false) {
            vec![Step::Drop]
        } else {
            Vec::new()
        }
    }

    /// ABORT, if the link is up and the service open, and then `then`.
    fn abort_then(&mut self, then: Then, now: u64) -> Vec<Step> {
        if !self.link_up || self.service.is_none() {
            return self.after_abort_without_link(then, now);
        }
        let id = self.id();
        self.phase = Phase::Aborting { id, since: now, then };
        vec![Step::Write {
            id,
            to: Characteristic::ControlPoint,
            bytes: vec![ABORT],
        }]
    }

    fn after_abort(&mut self, then: Then, now: u64) -> Vec<Step> {
        match then {
            Then::Retry => {
                self.rung += 1;
                self.begin_pass(now)
            }
            Then::Finish(result) => {
                // A command whose answer timed out may yet be answered: not on a link a later
                // update would use.
                let mut steps = if self.answer_timed_out { self.drop_link() } else { Vec::new() };
                steps.extend(self.finish(result));
                steps
            }
        }
    }

    fn after_abort_without_link(&mut self, then: Then, now: u64) -> Vec<Step> {
        match then {
            Then::Retry => {
                self.rung += 1;
                self.reconnect(now)
            }
            Then::Finish(result) => self.finish(result),
        }
    }

    /// The update fails: before VERIFY, ABORT (on a link that is up) and the module keeps its
    /// firmware; after it, no ABORT, and the module may have taken the image.
    fn fail(&mut self, message: String, status: Option<u8>, transient: bool, now: u64) -> Vec<Step> {
        if self.verify_sent {
            let message = if status.is_none() {
                format!(
                    "{}; the module may already have taken the new firmware: reconnect and read \
                     its version",
                    message
                )
            } else {
                message
            };
            let mut steps = if self.answer_timed_out { self.drop_link() } else { Vec::new() };
            let result = self.result(false, false, transient, status, message, now);
            steps.extend(self.finish(result));
            return steps;
        }
        let result = self.result(false, false, transient, status, message, now);
        self.abort_then(Then::Finish(result), now)
    }

    fn result(
        &self,
        complete: bool,
        cancelled: bool,
        transient: bool,
        status: Option<u8>,
        message: String,
        now: u64,
    ) -> UpdateResult {
        UpdateResult {
            complete,
            cancelled,
            transient,
            status,
            message,
            bytes: self.image.len(),
            crc32: self.crc,
            chunk: self.chunk(),
            service: self.service,
            duration_ms: now.saturating_sub(self.started_at),
        }
    }

    fn cancelled(&self, now: u64) -> UpdateResult {
        let message = "cancelled before VERIFY; the module keeps its firmware".to_string();
        self.result(false, true, false, None, message, now)
    }

    fn finish(&mut self, result: UpdateResult) -> Vec<Step> {
        self.phase = Phase::Done;
        vec![Step::Finished(result)]
    }
}

fn command_name(command: u8) -> &'static str {
    match command {
        PREPARE_DOWNLOAD => "PREPARE_DOWNLOAD",
        DOWNLOAD => "DOWNLOAD",
        VERIFY => "VERIFY",
        FINISH => "FINISH",
        GET_STATUS => "GET_STATUS",
        CLEAR_STATUS => "CLEAR_STATUS",
        ABORT => "ABORT",
        _ => "a command",
    }
}
