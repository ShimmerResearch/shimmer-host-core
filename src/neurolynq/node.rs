//! A NeuroLynQ node over its own link, as an I/O-free state machine: a ShimmerGQ in its dock (the
//! dock's FT2232H, second port, at 115200 baud, 8N1), or a Verisense running NeuroLynQ's node
//! firmware over its USB port. Both speak the dock protocol's `$` framing (`dock`: the same CRC,
//! commands and error replies) and one command set: the node firmware answers a docked GQ's
//! command set byte for byte, checked against frames captured from a GQ (verisense-firmware
//! `docs/VERISENSE_NEUROLYNQ_DOCK_PROTOCOL.md`). So one object serves both, and says where they
//! differ. The GQ firmware is the reference for the bytes (`shimmerGQ-firmware`
//! `SR56_GQ_802154/main.c` at `d0acdfe`: `UartCallback`, `UartProcessCmd`, `UartSendRsp`), and the
//! node firmware's document for a node.
//!
//! What it does: identifies the node and reads its stored radio settings (`connect`); reads its
//! battery and clocks and sets its clock; reads and writes its InfoMem, the configuration image;
//! reads its radio settings, stored or live, and writes them; holds or releases its LED; and puts
//! a node (not a GQ) into its bootloader. A Verisense node's session storage (component 0x0C) is
//! read through the calls in `storage_job`, over the bytes in `neurolynq::storage`; a GQ has none.
//!
//! **Where a GQ and a node differ:**
//!
//! - **Identity.** Each answers READ VER with firmware identifier 9 (`GQ_802154`). A GQ's hardware
//!   is 57, or 56 for the long-range GQ; a node's is its Verisense hardware, 61 to 68.
//! - **A radio settings write.** Both store it in InfoMem. A node applies it at once; a GQ goes on
//!   with its old settings until it next starts, as its radio re-initialisation is commented out
//!   (main.c:2581-2600 and the RADIO_802154 SETTINGS handler).
//! - **The live radio settings** (READ RADIO_802154 SETTINGS) are the radio's own. A node's are
//!   the settings it runs. A GQ's are all zero until its radio first starts (a GQ docked since it
//!   was powered never starts it), and its old ones after a write. InfoMem 0x0100 holds what a node
//!   or a GQ is set to, so `connect` and `read_radio_settings` read that.
//! - **An LED write.** A node answers ACK. A GQ sets no reply (main.c:2606-2609), so `UartSendRsp`
//!   sends the CRC of nothing, which is its seed: the two bytes `CA B0`, with no `$` before them.
//!   Either is the write's reply here, and the LED is then read back.
//! - **The bootloader.** A node enters it on WRITE ENTER_BOOTLOADER (0x09). A GQ's main processor
//!   has no such property (its list stops at POR, 0x08), so the call is not sent to one.
//! - **The power-on notice** (DATA_RESPONSE POR). A GQ sends it as it starts if it is docked then
//!   (main.c:326-329); a node sends it once as its port is opened. Either is an event whenever it
//!   comes.
//!
//! **One request at a time**, as the dock protocol: this object sends one frame, waits for its
//! reply or `REPLY_TIMEOUT_MS`, then sends the next; calls a host makes meanwhile wait their turn.
//! Every call but `connect` ends with exactly one result, in the order made. A frame is not sent
//! again, as the Java driver's dock does not resend. A damaged frame (its CRC fails) while a reply
//! is awaited ends the request at once, as the dock protocol's does: nothing else comes unasked on
//! this link but the power-on notice.
//!
//! **A call it cannot send** (before READY, after the protocol failed, or with an argument the
//! node does not take) ends NOT_SENT and sends nothing, as the Span's does (`span`): at once if no
//! call is under way, and otherwise in its turn. After `link_lost`, calls are ignored.
//!
//! The host owns the port and the clocks: it calls `connect` once the port is open, passes every
//! chunk it receives to `receive`, calls `tick` when `next_deadline` is due, and writes each entry
//! of `NodeOutput::writes` as one write. Nothing here blocks, sleeps or calls back into the host.
//! One object serves one connection: after `link_lost` it stays DISCONNECTED.

use crate::common::frame;
use std::collections::VecDeque;
use std::ops::RangeInclusive;

use crate::common::battery::BatteryStatus;
use crate::common::frame::{
    request_frame, Frame, Front, ACK_RESPONSE, COMPONENT_BAT, COMPONENT_DAUGHTER_CARD,
    COMPONENT_MAIN_PROCESSOR, DATA_RESPONSE, PROPERTY_BAT_VALUE, PROPERTY_CARD_ID,
    PROPERTY_CURR_LOCAL_TIME, PROPERTY_ENTER_BOOTLOADER, PROPERTY_INFOMEM, PROPERTY_MAC,
    PROPERTY_RTC_CFG_TIME, PROPERTY_VER, READ, WRITE,
};
use crate::common::state::State;
use crate::common::time::rtc_ms_from_ticks;
use crate::common::time::{rtc_bytes, Time};
use crate::neurolynq::radio::{
    self, RadioSettings, SpanVersion, BROADCAST, COMPONENT_RADIO_802154, PROPERTY_POR,
    PROPERTY_SETTINGS, SETTINGS_LENGTH, SPAN_ADDRESS,
};
use crate::neurolynq::storage::{
    self, StorageFileEntry, StorageInfo, StorageReadEnd, StorageSession,
};

mod storage_job;
use storage_job::StorageRun;
pub use storage_job::{window_budget_ms, FORMAT_POLL_MS, FORMAT_TIMEOUT_MS, STORAGE_MAX_STALLS};

/// How long a request waits for its reply: the dock protocol's (`frame::REPLY_TIMEOUT_MS`, the
/// Java driver's SERIAL_PORT_TIMEOUT).
pub const REPLY_TIMEOUT_MS: u64 = frame::REPLY_TIMEOUT_MS;

/// The firmware identifier a GQ and a node answer READ VER with (shimmer_btsd.h:52
/// `FW_IDENTIFIER`, `GQ_802154`; the node firmware shares it).
pub const NODE_FIRMWARE_ID: u16 = 9;
/// A ShimmerGQ's hardware (shimmer_btsd.h:51 `DEVICE_VER`; ShimmerVerDetails
/// SHIMMER_GQ_802154_NR).
pub const GQ_HARDWARE: u8 = 57;
/// The long-range ShimmerGQ's hardware (ShimmerVerDetails SHIMMER_GQ_802154_LR).
pub const GQ_HARDWARE_LONG_RANGE: u8 = 56;
/// The hardware a Verisense running the node firmware answers: its own Verisense hardware
/// (`gPROD.hwVerMajor`; the node firmware's document, decision 6).
pub const VERISENSE_NODE_HARDWARE: RangeInclusive<u8> = 61..=68;

/// The main processor's LED override (UART_PROP_TOGGLE_LED0): bit 0 the LED's state, bit 1 that
/// the host holds it. A GQ re-applies bit 0 on every blink while bit 1 is set.
pub const PROPERTY_TOGGLE_LED0: u8 = 0x07;
/// Hands the LED back to the node's own indication.
pub const LED_RELEASE: u8 = 0;
/// Holds the LED off.
pub const LED_HOLD_OFF: u8 = 2;
/// Holds the LED on.
pub const LED_HOLD_ON: u8 = 3;

/// The InfoMem a request reaches: offsets 0 to 511, as both firmwares guard a request
/// (`len <= 0x80`, `offset <= 0x1FF`, `len + offset <= 0x200`, main.c:2475 and :2585).
pub const INFOMEM_SIZE: usize = 0x200;
/// The most InfoMem one request reads or writes.
pub const INFOMEM_CHUNK: usize = 0x80;
/// Where InfoMem holds the node's MAC, six bytes, which a write never changes: the firmware writes
/// its own back over whatever a write put there (main.c:2588-2590).
pub const INFOMEM_MAC: u16 = 0x00E0;
/// Where InfoMem holds the radio settings, seven bytes laid out as RADIO_802154 SETTINGS
/// (ConfigByteLayoutShimmerGq802154, bytes 256-262).
pub const INFOMEM_RADIO_SETTINGS: u16 = 0x0100;

/// The MAC's length in READ MAC's reply.
const MAC_LENGTH: usize = 6;
/// The expansion board's identity page, read whole at `connect`.
const CARD_ID_SIZE: usize = 16;
/// What a GQ sends for a write it sets no reply for: the CRC of nothing, the seed 0xB0CA, LSB
/// first.
const GQ_EMPTY_REPLY: [u8; 2] = [0xCA, 0xB0];

/// Which kind of node answered; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    ShimmerGq = 1,
    VerisenseNode = 2,
}

impl NodeKind {
    /// The kind a READ VER reply names, or None for a device that is not a node.
    pub fn of(version: &SpanVersion) -> Option<Self> {
        if version.firmware_id != NODE_FIRMWARE_ID {
            return None;
        }
        if version.hardware == GQ_HARDWARE || version.hardware == GQ_HARDWARE_LONG_RANGE {
            Some(NodeKind::ShimmerGq)
        } else if VERISENSE_NODE_HARDWARE.contains(&version.hardware) {
            Some(NodeKind::VerisenseNode)
        } else {
            None
        }
    }

    /// What a message calls it.
    pub fn text(self) -> &'static str {
        match self {
            NodeKind::ShimmerGq => "ShimmerGQ",
            NodeKind::VerisenseNode => "Verisense NeuroLynQ node",
        }
    }
}

/// What each call asks for; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeRequest {
    ReadBattery = 0,
    ReadRealTimeClock = 1,
    SetRealTimeClock = 2,
    ReadClockSetTime = 3,
    ReadInfoMem = 4,
    WriteInfoMem = 5,
    /// The stored settings, InfoMem 0x0100.
    ReadRadioSettings = 6,
    /// The radio's own, READ RADIO_802154 SETTINGS.
    ReadLiveRadioSettings = 7,
    WriteRadioSettings = 8,
    SetLed = 9,
    EnterBootloader = 10,
    /// A Verisense node's storage (component 0x0C; `storage_job`): INFO.
    ReadStorageInfo = 11,
    ReadStorageSession = 12,
    ReadStorageFiles = 13,
    /// INFO, then every session and its files.
    ListStorage = 14,
    /// One READ window.
    ReadStorageWindow = 15,
    /// One file, whole.
    ReadStorageFile = 16,
    /// Every session, read whole, checked and laid out in the Backup tree.
    DownloadStorage = 17,
    EraseStorage = 18,
    FormatStorage = 19,
}

impl NodeRequest {
    /// What a result's text calls it.
    fn what(self) -> &'static str {
        match self {
            NodeRequest::ReadBattery => "battery read",
            NodeRequest::ReadRealTimeClock => "clock read",
            NodeRequest::SetRealTimeClock => "clock set",
            NodeRequest::ReadClockSetTime => "clock set time read",
            NodeRequest::ReadInfoMem => "InfoMem read",
            NodeRequest::WriteInfoMem => "InfoMem write",
            NodeRequest::ReadRadioSettings => "radio settings read",
            NodeRequest::ReadLiveRadioSettings => "live radio settings read",
            NodeRequest::WriteRadioSettings => "radio settings write",
            NodeRequest::SetLed => "LED",
            NodeRequest::EnterBootloader => "bootloader entry",
            NodeRequest::ReadStorageInfo => "storage info read",
            NodeRequest::ReadStorageSession => "storage session read",
            NodeRequest::ReadStorageFiles => "storage files read",
            NodeRequest::ListStorage => "storage listing",
            NodeRequest::ReadStorageWindow => "storage read",
            NodeRequest::ReadStorageFile => "storage file read",
            NodeRequest::DownloadStorage => "storage download",
            NodeRequest::EraseStorage => "storage erase",
            NodeRequest::FormatStorage => "storage format",
        }
    }
}

/// How a call ended; each code is fixed, for the C ABI. Codes 0 to 8 are the Span's
/// (`span::SpanOutcome`), and 0 to 7 the dock protocol's (`frame::DockOutcome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeOutcome {
    Complete = 0,
    /// BAD_CMD_RESPONSE: the node does not take that component and property.
    BadCommand = 1,
    /// BAD_ARG_RESPONSE: the node takes that property with another length or argument.
    BadArgument = 2,
    /// BAD_CRC_RESPONSE: the node received the request damaged.
    BadCrc = 3,
    /// No reply within `REPLY_TIMEOUT_MS`.
    Unanswered = 4,
    /// A frame whose CRC fails came while the reply was awaited.
    DamagedReply = 5,
    /// A reply that does not hold what its property holds: too short for it, or memory of
    /// another length than asked.
    MalformedReply = 6,
    /// The link was lost, or the protocol failed, first.
    Unfinished = 7,
    /// Not sent: called before READY, or with an argument the node does not take. The text says
    /// which.
    NotSent = 8,
    /// The node acknowledged a write, but reads back something else: the radio settings InfoMem
    /// holds, the LED's state, or a store in any state but READY once a format is over.
    NotStored = 9,
    /// A download that may not run, or a file it read that is not to be published: the storage's
    /// state, a folder name the node gave, or a file that fails its check (`backup`). The text
    /// says which.
    Refused = 10,
    /// A file that could not be read whole: the node sizes it otherwise, cannot read a page, or
    /// sent nothing usable six windows running.
    ReadFailed = 11,
}

impl NodeOutcome {
    fn of_error_reply(command: u8) -> Option<Self> {
        frame::DockOutcome::of_error_reply(command).map(|o| match o {
            frame::DockOutcome::BadCommand => NodeOutcome::BadCommand,
            frame::DockOutcome::BadArgument => NodeOutcome::BadArgument,
            _ => NodeOutcome::BadCrc,
        })
    }

    fn text(self) -> &'static str {
        match self {
            NodeOutcome::BadCommand => {
                "refused (BAD_CMD): the node does not take that component and property"
            }
            NodeOutcome::BadArgument => {
                "refused (BAD_ARG): the node takes that property with another length or argument"
            }
            NodeOutcome::BadCrc => {
                "refused (BAD_CRC): the node received the request damaged; asking again may work"
            }
            _ => "",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum NodeEvent {
    StateChanged(State),
    /// The node was identified and its stored radio settings read: READY from then on. The text
    /// names it, its firmware, its MAC and its settings.
    Initialised(String),
    /// The protocol failed: the device is not a node, or `connect` could not identify it.
    Error(String),
    /// Bytes were dropped, or something was ignored; for information.
    Discarded(String),
    /// The host reported that the link was lost.
    LinkLost(String),
    /// The battery, from `read_battery`, just before its result. The node firmware sends its
    /// charger's status in the Verisense's own encoding, not the GQ's (its document, §5).
    Battery(BatteryStatus),
    /// The node's clock now, from `read_real_time_clock`, just before its result: milliseconds
    /// since 1970, as the dock protocol converts the ticks.
    RealTimeClock(i64),
    /// The InfoMem bytes `read_infomem` read, whole, at their offset, just before its result.
    InfoMem {
        offset: u16,
        bytes: Vec<u8>,
    },
    /// Radio settings, just before the result of the call that read them: stored (InfoMem 0x0100:
    /// from `connect`, `read_radio_settings`, and `write_radio_settings`'s read-back) or live (the
    /// radio's own: `read_live_radio_settings`).
    RadioSettings {
        settings: RadioSettings,
        stored: bool,
    },
    /// The node started, or its port was opened (the power-on notice).
    PowerOnReset,
    /// A Verisense node's storage: INFO.
    StorageInfo(StorageInfo),
    /// A session of the node's directory.
    StorageSession(StorageSession),
    /// A session's files and their sizes.
    StorageFiles {
        handle: u16,
        files: Vec<StorageFileEntry>,
    },
    /// One READ window: the bytes that came in order from `offset`, the END if it came, and what
    /// the window counted.
    StorageWindow {
        handle: u16,
        file: u16,
        offset: u32,
        data: Vec<u8>,
        end: Option<StorageReadEnd>,
        complete: bool,
        crc_mismatch: bool,
        duplicates: u32,
        past_gap: u32,
        bad_frames: u32,
    },
    /// After each window of a file read whole: the file's bytes so far, and for a download, the
    /// plan's.
    StorageProgress {
        handle: u16,
        file: u16,
        file_bytes: u32,
        file_size: u32,
        bytes: u64,
        total: u64,
    },
    /// A download's plan: its stamp, the MAC folder, and how many files and bytes.
    StoragePlan {
        stamp: String,
        mac: String,
        files: usize,
        bytes: u64,
    },
    /// A file read whole on its own.
    StorageData {
        handle: u16,
        file: u16,
        data: Vec<u8>,
    },
    /// A download's file, read whole and checked: its place in the plan, and its path in the
    /// Backup tree (`<stamp>/<mac>/data/<trial>/<session>/<NNN>`).
    StorageFile {
        index: usize,
        handle: u16,
        file: u16,
        path: String,
        data: Vec<u8>,
    },
    /// How a call ended; every call but `connect` ends with exactly one, in the order they were
    /// made. The text says what was done, or why not.
    RequestResult {
        request: NodeRequest,
        outcome: NodeOutcome,
        text: String,
    },
}

/// What one call produced: the bytes to write, one entry per write, and the events.
#[derive(Debug, Default)]
pub struct NodeOutput {
    pub writes: Vec<Vec<u8>>,
    pub events: Vec<NodeEvent>,
}

impl NodeOutput {
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.events.is_empty()
    }
}

/// One frame of a call.
#[derive(Debug, Clone)]
struct Exchange {
    command: u8,
    component: u8,
    property: u8,
    payload: Vec<u8>,
    /// A clock write, stamped with the wall clock when sent rather than when queued.
    stamp_clock: bool,
    /// How long its reply may take: `REPLY_TIMEOUT_MS`, or a storage erase's longer wait. A READ
    /// of the storage is a burst, timed by `storage_job` instead.
    timeout_ms: u64,
    /// Not sent before this monotonic time (a format's next poll); 0 for at once.
    not_before: u64,
}

impl Exchange {
    fn read(component: u8, property: u8, payload: Vec<u8>) -> Self {
        Exchange {
            command: READ,
            component,
            property,
            payload,
            stamp_clock: false,
            timeout_ms: REPLY_TIMEOUT_MS,
            not_before: 0,
        }
    }

    fn write(component: u8, property: u8, payload: Vec<u8>) -> Self {
        Exchange {
            command: WRITE,
            ..Exchange::read(component, property, payload)
        }
    }

    /// InfoMem: `[length][offset LSB][offset MSB]`, then any bytes to write.
    fn infomem(command: u8, offset: usize, length: usize, data: &[u8]) -> Self {
        let mut payload = vec![length as u8, (offset & 0xFF) as u8, (offset >> 8) as u8];
        payload.extend_from_slice(data);
        Exchange {
            command,
            ..Exchange::read(COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM, payload)
        }
    }

    fn stored_settings() -> Self {
        Exchange::infomem(READ, INFOMEM_RADIO_SETTINGS as usize, SETTINGS_LENGTH, &[])
    }

    fn is(&self, command: u8, component: u8, property: u8) -> bool {
        self.command == command && self.component == component && self.property == property
    }

    /// For an InfoMem request, its offset and length.
    fn infomem_range(&self) -> Option<(usize, usize)> {
        (self.component == COMPONENT_MAIN_PROCESSOR && self.property == PROPERTY_INFOMEM).then(
            || {
                (
                    u16::from_le_bytes([self.payload[1], self.payload[2]]) as usize,
                    self.payload[0] as usize,
                )
            },
        )
    }

    /// E.g. "READ MAIN_PROCESSOR VER", "WRITE MAIN_PROCESSOR INFOMEM@256".
    fn name(&self) -> String {
        let command = if self.command == WRITE {
            "WRITE"
        } else {
            "READ"
        };
        let what = match (self.component, self.property) {
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC) => "MAIN_PROCESSOR MAC".to_string(),
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => "MAIN_PROCESSOR VER".to_string(),
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => {
                "MAIN_PROCESSOR RTC_CFG_TIME".to_string()
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_CURR_LOCAL_TIME) => {
                "MAIN_PROCESSOR CURR_LOCAL_TIME".to_string()
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM) => {
                let (offset, _) = self.infomem_range().expect("an InfoMem request");
                format!("MAIN_PROCESSOR INFOMEM@{}", offset)
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_TOGGLE_LED0) => {
                "MAIN_PROCESSOR TOGGLE_LED0".to_string()
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_ENTER_BOOTLOADER) => {
                "MAIN_PROCESSOR ENTER_BOOTLOADER".to_string()
            }
            (COMPONENT_BAT, PROPERTY_BAT_VALUE) => "BAT VALUE".to_string(),
            (COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => "DAUGHTER_CARD CARD_ID".to_string(),
            (COMPONENT_RADIO_802154, PROPERTY_SETTINGS) => "RADIO_802154 SETTINGS".to_string(),
            (c, p) => format!("component 0x{:02X} property 0x{:02X}", c, p),
        };
        format!("{} {}", command, what)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    Connect,
    Request(NodeRequest),
}

/// A call, from when it is made until its result.
struct Call {
    job: Job,
    exchanges: VecDeque<Exchange>,
    /// An InfoMem read's offset, and what its reads gathered; a LED write's read-back.
    offset: usize,
    read: Vec<u8>,
    /// A radio settings write's settings, to compare with the read-back.
    settings: Option<RadioSettings>,
    /// A LED write's byte, to compare with the read-back.
    led: Option<u8>,
    /// The first failure, which ends it.
    failure: Option<(NodeOutcome, String)>,
    /// What a complete call reports.
    text: String,
    /// A storage call's run (`storage_job`): its frames are decided as its replies come.
    storage: Option<Box<StorageRun>>,
}

impl Call {
    fn new(job: Job, exchanges: Vec<Exchange>) -> Self {
        Call {
            job,
            exchanges: exchanges.into(),
            offset: 0,
            read: Vec::new(),
            settings: None,
            led: None,
            failure: None,
            text: String::new(),
            storage: None,
        }
    }
}

pub struct NodeProtocol {
    state: State,
    kind: Option<NodeKind>,
    version: Option<SpanVersion>,
    mac: Option<String>,
    board: Option<[u8; 3]>,
    stored_settings: Option<RadioSettings>,
    clock_set_time: Option<i64>,
    calls: VecDeque<Call>,
    /// When the frame in flight times out; None while none is.
    deadline: Option<u64>,
    /// When a frame waiting for its `not_before` is to be sent; None while none waits.
    wake: Option<u64>,
    /// How many frames have been written, so that a damaged frame ends only the request it came
    /// during.
    sent: u64,
    rx: Vec<u8>,
    dropped: usize,
    link_lost: bool,
}

impl Default for NodeProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl NodeProtocol {
    pub fn new() -> Self {
        NodeProtocol {
            state: State::Disconnected,
            kind: None,
            version: None,
            mac: None,
            board: None,
            stored_settings: None,
            clock_set_time: None,
            calls: VecDeque::new(),
            deadline: None,
            wake: None,
            sent: 0,
            rx: Vec::new(),
            dropped: 0,
            link_lost: false,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Which kind of node answered, once `connect` has read its version; None before.
    pub fn kind(&self) -> Option<NodeKind> {
        self.kind
    }

    /// The node's version, as `connect` read it; None before, and for a device that is not a node.
    pub fn version(&self) -> Option<SpanVersion> {
        self.version
    }

    /// The node's MAC, twelve hex digits in capitals in the order it sends them; None before
    /// `connect` reads it. A GQ's is its own; a node's is its Verisense ID as the product prints
    /// it (the node firmware's document, §5).
    pub fn mac(&self) -> Option<&str> {
        self.mac.as_deref()
    }

    /// The board its identity page names (ID, revision, special revision); None before `connect`
    /// reads it. A GQ's is the GQ board's own page; a node synthesises one from its production
    /// identity.
    pub fn board(&self) -> Option<[u8; 3]> {
        self.board
    }

    /// The radio settings InfoMem holds, as last read (by `connect`, `read_radio_settings` or
    /// `write_radio_settings`); None before. An `write_infomem` over them does not update this.
    pub fn stored_settings(&self) -> Option<RadioSettings> {
        self.stored_settings
    }

    /// When the node's clock was set, as `read_clock_set_time` last read it, in milliseconds since
    /// 1970; None before. A GQ whose clock was not set since it started answers 0.
    pub fn clock_set_time(&self) -> Option<i64> {
        self.clock_set_time
    }

    /// When the host should next call `tick`, on the monotonic clock, or None if nothing is
    /// pending.
    pub fn next_deadline(&self) -> Option<u64> {
        match (self.deadline, self.wake) {
            (Some(d), Some(w)) => Some(d.min(w)),
            (d, w) => d.or(w),
        }
    }

    // --- Calls from the host -------------------------------------------------------------------

    /// Call once the port is open: identifies the node, as the Java dock reads a docked GQ
    /// (BasicDock.internalReadShimmerDetails), and reads its stored radio settings. READ VER, which
    /// must name a node (`NodeKind::of`; another device fails the connection after VER, and
    /// nothing more is sent to it); READ MAC; READ CARD_ID, the identity page's 16 bytes; and READ
    /// INFOMEM, the radio settings at 0x0100. Then RADIO_SETTINGS (stored), INITIALISED and
    /// READY; if any fails, an ERROR and FAILED.
    pub fn connect(&mut self, now: Time) -> NodeOutput {
        let mut out = NodeOutput::default();
        if self.link_lost {
            out.events.push(NodeEvent::Error(
                "this link was lost; use a new NodeProtocol for a new connection".into(),
            ));
            return out;
        }
        if self.state != State::Disconnected {
            out.events.push(NodeEvent::Discarded(format!(
                "connect() not sent; called in state {:?}",
                self.state
            )));
            return out;
        }
        self.set_state(State::Connecting, &mut out);
        let call = Call::new(
            Job::Connect,
            vec![
                Exchange::read(COMPONENT_MAIN_PROCESSOR, PROPERTY_VER, Vec::new()),
                Exchange::read(COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC, Vec::new()),
                Exchange::read(
                    COMPONENT_DAUGHTER_CARD,
                    PROPERTY_CARD_ID,
                    vec![CARD_ID_SIZE as u8, 0],
                ),
                Exchange::stored_settings(),
            ],
        );
        self.queue(call, now, out)
    }

    /// The host lost the link. DISCONNECTED for good: every call not yet ended ends, and later
    /// bytes, ticks and calls are ignored.
    pub fn link_lost(&mut self, reason: &str, _now: Time) -> NodeOutput {
        let mut out = NodeOutput::default();
        if self.link_lost {
            return out;
        }
        self.end_all("the link was lost", &mut out);
        self.link_lost = true;
        self.rx.clear();
        out.events.push(NodeEvent::LinkLost(reason.into()));
        self.set_state(State::Disconnected, &mut out);
        out
    }

    /// Reads the battery: READ BAT VALUE, `[adc LSB][adc MSB][charger status]`, converted as a
    /// Shimmer's (`adc × 3000/4095 × 1.988` mV, the GQ's divider, which the node firmware answers
    /// in). A BATTERY, then the result.
    pub fn read_battery(&mut self, now: Time) -> NodeOutput {
        let read = Exchange::read(COMPONENT_BAT, PROPERTY_BAT_VALUE, Vec::new());
        self.request(NodeRequest::ReadBattery, vec![read], now)
    }

    /// Reads the node's clock: READ CURR_LOCAL_TIME, 8 bytes of 32768 Hz ticks, LSB first. A clock
    /// not set since the node started reads the time since then, in 1970. A REAL_TIME_CLOCK, then
    /// the result.
    pub fn read_real_time_clock(&mut self, now: Time) -> NodeOutput {
        let read = Exchange::read(
            COMPONENT_MAIN_PROCESSOR,
            PROPERTY_CURR_LOCAL_TIME,
            Vec::new(),
        );
        self.request(NodeRequest::ReadRealTimeClock, vec![read], now)
    }

    /// Sets the node's clock to the wall clock: WRITE RTC_CFG_TIME, stamped with `now.wall_ms`
    /// when it is sent (`protocol::rtc_bytes`), as the NeuroLynQ application sets a docked GQ's.
    /// A GQ also clears InfoMem 217 bit 7 (SDH_RTC_SET_BY_BT: the time did not come over
    /// Bluetooth, main.c:2567-2577), and a node does the same.
    pub fn set_real_time_clock(&mut self, now: Time) -> NodeOutput {
        let mut write =
            Exchange::write(COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME, Vec::new());
        write.stamp_clock = true;
        self.request(NodeRequest::SetRealTimeClock, vec![write], now)
    }

    /// Reads when the node's clock was set: READ RTC_CFG_TIME, the ticks it was set to (0 if not
    /// since the node started). A node keeps one clock and answers this from it (its document,
    /// "Still unverified"). It is `clock_set_time` from then on, and the result's text gives it.
    pub fn read_clock_set_time(&mut self, now: Time) -> NodeOutput {
        let read = Exchange::read(COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME, Vec::new());
        self.request(NodeRequest::ReadClockSetTime, vec![read], now)
    }

    /// Reads `length` bytes of InfoMem from `offset`, in requests of up to `INFOMEM_CHUNK`. A range
    /// of no bytes, or past `INFOMEM_SIZE`, is not sent. The NeuroLynQ application reads a GQ's
    /// image as 384 bytes from 0. An INFOMEM, then the result.
    pub fn read_infomem(&mut self, offset: u16, length: u16, now: Time) -> NodeOutput {
        let (offset, length) = (offset as usize, length as usize);
        if let Some(why) = infomem_range_refused(offset, length) {
            return self.not_sent(NodeRequest::ReadInfoMem, why);
        }
        let exchanges = chunks(offset, length)
            .map(|(at, n)| Exchange::infomem(READ, at, n, &[]))
            .collect();
        let mut call = Call::new(Job::Request(NodeRequest::ReadInfoMem), exchanges);
        call.offset = offset;
        self.request_call(call, now)
    }

    /// Writes `bytes` into InfoMem at `offset`, in requests of up to `INFOMEM_CHUNK`, each ACKed.
    /// A range of no bytes, or past `INFOMEM_SIZE`, is not sent. The node keeps its own MAC
    /// (`INFOMEM_MAC`) whatever is written there. A write over the radio settings is a radio
    /// settings change, which a node applies at once and a GQ at its next start, and
    /// `stored_settings` is not updated by it: `read_radio_settings` reads them again.
    pub fn write_infomem(&mut self, offset: u16, bytes: &[u8], now: Time) -> NodeOutput {
        let offset = offset as usize;
        if let Some(why) = infomem_range_refused(offset, bytes.len()) {
            return self.not_sent(NodeRequest::WriteInfoMem, why);
        }
        let exchanges = chunks(offset, bytes.len())
            .map(|(at, n)| Exchange::infomem(WRITE, at, n, &bytes[at - offset..at - offset + n]))
            .collect();
        let mut call = Call::new(Job::Request(NodeRequest::WriteInfoMem), exchanges);
        call.offset = offset;
        call.text = format!("{} byte(s) written at {}", bytes.len(), offset);
        let mac = INFOMEM_MAC as usize..INFOMEM_MAC as usize + MAC_LENGTH;
        if offset < mac.end && mac.start < offset + bytes.len() {
            call.text += "; the node keeps its own MAC at 224 to 229";
        }
        self.request_call(call, now)
    }

    /// Reads the radio settings the node is set to: InfoMem 0x0100, seven bytes. A RADIO_SETTINGS
    /// (stored), then the result.
    pub fn read_radio_settings(&mut self, now: Time) -> NodeOutput {
        let read = Exchange::stored_settings();
        self.request(NodeRequest::ReadRadioSettings, vec![read], now)
    }

    /// Reads the radio's own settings: READ RADIO_802154 SETTINGS. On a node, the settings it runs.
    /// On a GQ, all zero until its radio first starts, and the old ones after a write until it
    /// next starts (the module's documentation). A RADIO_SETTINGS (live), then the result.
    pub fn read_live_radio_settings(&mut self, now: Time) -> NodeOutput {
        let read = Exchange::read(COMPONENT_RADIO_802154, PROPERTY_SETTINGS, Vec::new());
        self.request(NodeRequest::ReadLiveRadioSettings, vec![read], now)
    }

    /// Writes the node's radio settings: WRITE RADIO_802154 SETTINGS, then InfoMem 0x0100 is read
    /// back, which must hold them; otherwise NOT_STORED. A node applies them at once; a GQ stores
    /// them and runs on its old ones until it next starts, and the result's text says so. A
    /// RADIO_SETTINGS (stored) of what was read back, then the result. A channel outside 11 to 26,
    /// and the Span's address (0x0000) or every node's (0xFFFF), are not sent.
    pub fn write_radio_settings(&mut self, settings: RadioSettings, now: Time) -> NodeOutput {
        let why = if !radio::is_valid_channel(settings.channel) {
            Some(format!(
                "channel {} is not a 2.4 GHz 802.15.4 channel ({} to {})",
                settings.channel,
                radio::CHANNEL_MIN,
                radio::CHANNEL_MAX
            ))
        } else if settings.address == SPAN_ADDRESS {
            Some("address 0x0000 is the Span's, not a node's".to_string())
        } else if settings.address == BROADCAST {
            Some("address 0xFFFF is every node's, not one node's".to_string())
        } else {
            None
        };
        if let Some(why) = why {
            return self.not_sent(NodeRequest::WriteRadioSettings, why);
        }
        let exchanges = vec![
            Exchange::write(
                COMPONENT_RADIO_802154,
                PROPERTY_SETTINGS,
                settings.bytes().to_vec(),
            ),
            Exchange::stored_settings(),
        ];
        let mut call = Call::new(Job::Request(NodeRequest::WriteRadioSettings), exchanges);
        call.settings = Some(settings);
        self.request_call(call, now)
    }

    /// Holds the node's LED or hands it back: WRITE TOGGLE_LED0 with `LED_HOLD_ON`, `LED_HOLD_OFF`
    /// or `LED_RELEASE` (bit 1 the hold, bit 0 the state; another byte is not sent), then READ
    /// TOGGLE_LED0, which must read back the same; otherwise NOT_STORED. A node ACKs the write; a
    /// GQ sends `CA B0` (the module's documentation).
    pub fn set_led(&mut self, state: u8, now: Time) -> NodeOutput {
        if state > LED_HOLD_ON {
            let why = format!(
                "LED state {} is not one a node takes (0 release, 2 hold off, 3 hold on; bit 1 the \
                 hold, bit 0 the state)",
                state
            );
            return self.not_sent(NodeRequest::SetLed, why);
        }
        let exchanges = vec![
            Exchange::write(COMPONENT_MAIN_PROCESSOR, PROPERTY_TOGGLE_LED0, vec![state]),
            Exchange::read(COMPONENT_MAIN_PROCESSOR, PROPERTY_TOGGLE_LED0, Vec::new()),
        ];
        let mut call = Call::new(Job::Request(NodeRequest::SetLed), exchanges);
        call.led = Some(state);
        self.request_call(call, now)
    }

    /// Restarts a node into its bootloader for a firmware update: WRITE ENTER_BOOTLOADER, with no
    /// data for no delay, or one byte of `seconds` (the node firmware's document, §5). Ends with
    /// the ACK; the node then restarts, and the link goes with it. A node answers BAD_ARG while it
    /// logs or formats. Not sent to a GQ, which has no such property.
    pub fn enter_bootloader(&mut self, seconds: u8, now: Time) -> NodeOutput {
        if self.state == State::Ready && self.kind == Some(NodeKind::ShimmerGq) {
            let why = "a ShimmerGQ has no bootloader entry over its dock (its main processor's \
                       properties stop at POR, 0x08)"
                .to_string();
            return self.not_sent(NodeRequest::EnterBootloader, why);
        }
        let payload = if seconds == 0 {
            Vec::new()
        } else {
            vec![seconds]
        };
        let write = Exchange::write(COMPONENT_MAIN_PROCESSOR, PROPERTY_ENTER_BOOTLOADER, payload);
        self.request(NodeRequest::EnterBootloader, vec![write], now)
    }

    /// Bytes received from the node, in the order they arrived, however the reads cut them: cut
    /// into frames as the dock protocol cuts them (`dock`), and a GQ's `CA B0` taken as the reply
    /// to its LED write.
    pub fn receive(&mut self, data: &[u8], now: Time) -> NodeOutput {
        let mut out = NodeOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        self.rx.extend_from_slice(data);
        let mut at = 0;
        let mut damaged_during = None;
        while at < self.rx.len() && self.state != State::Failed {
            let rest = &self.rx[at..];
            if rest[0] == GQ_EMPTY_REPLY[0] && self.awaits_led_write() {
                match rest.get(1) {
                    None => break,
                    Some(&b) if b == GQ_EMPTY_REPLY[1] => {
                        at += 2;
                        self.reply(&[], now, &mut out);
                        continue;
                    }
                    Some(_) => {}
                }
            }
            match frame::front_up_to(rest, u8::MAX) {
                Front::Partial => break,
                Front::Junk => {
                    at += 1;
                    self.dropped += 1;
                }
                Front::Damaged => {
                    at += 1;
                    self.dropped += 1;
                    if self.in_flight().is_some_and(Exchange::is_storage_read) {
                        self.storage_burst_damaged();
                    } else if self.deadline.is_some() && damaged_during.is_none() {
                        damaged_during = Some(self.sent);
                    }
                }
                Front::Frame(frame, size) => {
                    at += size;
                    if !self.take_frame(frame, now, &mut out) {
                        self.dropped += size;
                    }
                }
            }
        }
        self.rx.drain(..at.min(self.rx.len()));
        // A damaged frame ends the request it came during, if no reply ended it since.
        if damaged_during == Some(self.sent) && self.deadline.is_some() {
            let name = self.in_flight().map(Exchange::name).unwrap_or_default();
            let why = format!("a frame whose CRC failed came in reply to {}", name);
            self.fail_exchange(NodeOutcome::DamagedReply, why, now, &mut out);
        }
        self.report_dropped(&mut out);
        out
    }

    /// Ends a request whose reply has not come within `REPLY_TIMEOUT_MS`.
    pub fn tick(&mut self, now: Time) -> NodeOutput {
        let mut out = NodeOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        if self.wake.is_some_and(|w| now.monotonic_ms >= w) {
            self.wake = None;
            self.send_next(now, &mut out);
        }
        if self.deadline.is_some_and(|d| now.monotonic_ms >= d) {
            if self.in_flight().is_some_and(Exchange::is_storage_read) {
                self.deadline = None;
                self.storage_window_over(now, &mut out);
            } else if !self.storage_format_poll_missed(now, &mut out) {
                let (name, ms) = self
                    .in_flight()
                    .map(|e| (e.name(), e.timeout_ms))
                    .unwrap_or((String::new(), REPLY_TIMEOUT_MS));
                let why = format!("no reply to {} within {} ms", name, ms);
                self.fail_exchange(NodeOutcome::Unanswered, why, now, &mut out);
            }
        }
        out
    }

    // --- Calls and their frames ----------------------------------------------------------------

    /// A call not sent, which ends NOT_SENT: at once if no call is under way, and otherwise in
    /// its turn, as a call with nothing to send, so that results stay in the order made.
    fn not_sent(&mut self, request: NodeRequest, why: String) -> NodeOutput {
        let mut out = NodeOutput::default();
        if self.link_lost {
            return out;
        }
        let why = format!("not sent; {}", why);
        if self.state == State::Ready && !self.calls.is_empty() {
            let mut call = Call::new(Job::Request(request), Vec::new());
            call.failure = Some((NodeOutcome::NotSent, why));
            self.calls.push_back(call);
            return out;
        }
        out.events.push(NodeEvent::RequestResult {
            request,
            outcome: NodeOutcome::NotSent,
            text: format!("{}: {}", request.what(), why),
        });
        out
    }

    fn request(&mut self, request: NodeRequest, exchanges: Vec<Exchange>, now: Time) -> NodeOutput {
        self.request_call(Call::new(Job::Request(request), exchanges), now)
    }

    fn request_call(&mut self, call: Call, now: Time) -> NodeOutput {
        if self.link_lost {
            return NodeOutput::default();
        }
        if self.state != State::Ready {
            let Job::Request(request) = call.job else {
                return NodeOutput::default();
            };
            let why = format!("called in state {:?}", self.state);
            return self.not_sent(request, why);
        }
        self.queue(call, now, NodeOutput::default())
    }

    fn queue(&mut self, call: Call, now: Time, mut out: NodeOutput) -> NodeOutput {
        self.calls.push_back(call);
        self.send_next(now, &mut out);
        out
    }

    fn in_flight(&self) -> Option<&Exchange> {
        self.deadline?;
        self.calls.front().and_then(|c| c.exchanges.front())
    }

    /// Whether the frame in flight is a LED write, whose reply from a GQ is `CA B0`.
    fn awaits_led_write(&self) -> bool {
        self.in_flight()
            .is_some_and(|e| e.is(WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_TOGGLE_LED0))
    }

    /// Sends the served call's next frame, or ends the call when it has none, and so on until a
    /// frame is in flight or no call waits.
    fn send_next(&mut self, now: Time, out: &mut NodeOutput) {
        loop {
            if self.deadline.is_some() || matches!(self.state, State::Failed | State::Disconnected)
            {
                return;
            }
            let Some(call) = self.calls.front_mut() else {
                return;
            };
            let Some(exchange) = call.exchanges.front_mut() else {
                let call = self.calls.pop_front().expect("a call");
                self.finish(call, out);
                continue;
            };
            if exchange.not_before > now.monotonic_ms {
                self.wake = Some(exchange.not_before);
                return;
            }
            self.wake = None;
            if exchange.stamp_clock {
                exchange.payload = rtc_bytes(now.wall_ms).to_vec();
            }
            out.writes.push(request_frame(
                exchange.command,
                exchange.component,
                exchange.property,
                &exchange.payload,
            ));
            self.sent += 1;
            let exchange = exchange.clone();
            if exchange.is_storage_read() {
                self.storage_window_sent(&exchange, now);
            } else {
                self.deadline = Some(now.monotonic_ms + exchange.timeout_ms);
            }
            return;
        }
    }

    /// A frame from the node. The power-on notice is taken whenever it comes; an error reply, or
    /// the reply the frame in flight awaits, ends it. False for any other, which is dropped.
    fn take_frame(&mut self, frame: Frame, now: Time, out: &mut NodeOutput) -> bool {
        if frame.command == DATA_RESPONSE
            && frame.component == COMPONENT_MAIN_PROCESSOR
            && frame.property == PROPERTY_POR
        {
            out.events.push(NodeEvent::PowerOnReset);
            return true;
        }
        let Some(exchange) = self.in_flight() else {
            return false;
        };
        if let Some(outcome) = NodeOutcome::of_error_reply(frame.command) {
            let why = format!("{}: {}", exchange.name(), outcome.text());
            self.fail_exchange(outcome, why, now, out);
            return true;
        }
        if exchange.is_storage_read() {
            return self.storage_burst_frame(&frame, now, out);
        }
        let answers = match exchange.command {
            WRITE => frame.command == ACK_RESPONSE,
            _ => {
                frame.command == DATA_RESPONSE
                    && frame.component == exchange.component
                    && frame.property == exchange.property
            }
        };
        if answers {
            self.reply(&frame.payload, now, out);
        }
        answers
    }

    /// The node's reply to the frame in flight: taken in, and the next frame sent.
    fn reply(&mut self, payload: &[u8], now: Time, out: &mut NodeOutput) {
        let exchange = self.in_flight().cloned().expect("a frame in flight");
        if exchange.component == storage::COMPONENT_STORAGE {
            self.storage_reply(&exchange, payload, now, out);
            return;
        }
        let short = |n: usize| -> Result<(), String> {
            if payload.len() < n {
                Err(format!("{} byte(s), not {}", payload.len(), n))
            } else {
                Ok(())
            }
        };
        let taken: Result<String, String> =
            match (exchange.command, exchange.component, exchange.property) {
                (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => match SpanVersion::parse(payload)
                {
                    None => Err(format!("a version of {} byte(s), not 7", payload.len())),
                    Some(v) => match NodeKind::of(&v) {
                        Some(kind) => {
                            self.version = Some(v);
                            self.kind = Some(kind);
                            Ok(String::new())
                        }
                        None => {
                            // Not malformed, and not worth asking again: the wrong device.
                            let why = format!("connect: {}", not_a_node(&v));
                            self.deadline = None;
                            self.failed(why, out);
                            return;
                        }
                    },
                },
                (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC) => short(MAC_LENGTH).map(|()| {
                    self.mac = Some(
                        payload[..MAC_LENGTH]
                            .iter()
                            .map(|b| format!("{:02X}", b))
                            .collect(),
                    );
                    String::new()
                }),
                (READ, COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => {
                    if payload.len() != CARD_ID_SIZE {
                        Err(format!(
                            "an identity page of {} byte(s), not {}",
                            payload.len(),
                            CARD_ID_SIZE
                        ))
                    } else {
                        self.board = Some([payload[0], payload[1], payload[2]]);
                        Ok(String::new())
                    }
                }
                (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM) => {
                    let (offset, length) = exchange.infomem_range().expect("an InfoMem request");
                    if payload.len() != length {
                        Err(format!(
                            "{} byte(s) of InfoMem, not the {} asked for",
                            payload.len(),
                            length
                        ))
                    } else if offset == INFOMEM_RADIO_SETTINGS as usize
                        && length == SETTINGS_LENGTH
                        && self.serving() != Some(NodeRequest::ReadInfoMem)
                    {
                        let s = RadioSettings::parse(payload).expect("seven bytes");
                        self.stored_settings = Some(s);
                        out.events.push(NodeEvent::RadioSettings {
                            settings: s,
                            stored: true,
                        });
                        Ok(s.text())
                    } else {
                        if let Some(call) = self.calls.front_mut() {
                            call.read.extend_from_slice(payload);
                        }
                        Ok(String::new())
                    }
                }
                (READ, COMPONENT_BAT, PROPERTY_BAT_VALUE) => short(3).map(|()| {
                    let battery = BatteryStatus::from_reply(payload);
                    let text = format!(
                        "{:.3} V (ADC {}), charger status 0x{:02X}",
                        battery.volts, battery.adc, battery.charger_status
                    );
                    out.events.push(NodeEvent::Battery(battery));
                    text
                }),
                (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_CURR_LOCAL_TIME) => short(8).map(|()| {
                    let ms = rtc_ms_from_ticks(payload[..8].try_into().expect("8 bytes"));
                    out.events.push(NodeEvent::RealTimeClock(ms));
                    format!("{} ms since 1970", ms)
                }),
                (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => short(8).map(|()| {
                    let ms = rtc_ms_from_ticks(payload[..8].try_into().expect("8 bytes"));
                    self.clock_set_time = Some(ms);
                    if ms == 0 {
                        "0: not set since the node started".to_string()
                    } else {
                        format!("{} ms since 1970", ms)
                    }
                }),
                (READ, COMPONENT_RADIO_802154, PROPERTY_SETTINGS) => {
                    match RadioSettings::parse(payload) {
                        None => Err(format!("settings of {} byte(s), not 7", payload.len())),
                        Some(s) => {
                            out.events.push(NodeEvent::RadioSettings {
                                settings: s,
                                stored: false,
                            });
                            Ok(if s.bytes() == [0; SETTINGS_LENGTH] {
                                format!(
                                "{} (all zero: a GQ's radio has not started since it was powered)",
                                s.text()
                            )
                            } else {
                                s.text()
                            })
                        }
                    }
                }
                (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_TOGGLE_LED0) => short(1).map(|()| {
                    if let Some(call) = self.calls.front_mut() {
                        call.read = vec![payload[0]];
                    }
                    led_text(payload[0]).to_string()
                }),
                (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => {
                    let ms = rtc_ms_from_ticks(exchange.payload[..8].try_into().expect("8 bytes"));
                    Ok(format!("set to {} ms since 1970", ms))
                }
                (WRITE, COMPONENT_MAIN_PROCESSOR, PROPERTY_ENTER_BOOTLOADER) => {
                    Ok(match exchange.payload.first() {
                        Some(s) => format!(
                            "the node restarts into its bootloader in {} s; the link goes with it",
                            s
                        ),
                        None => "the node restarts into its bootloader; the link goes with it"
                            .to_string(),
                    })
                }
                _ => Ok(String::new()),
            };
        match taken {
            Ok(text) => self.exchange_done(text, now, out),
            Err(why) => {
                let why = format!("the reply to {}: {}", exchange.name(), why);
                self.fail_exchange(NodeOutcome::MalformedReply, why, now, out);
            }
        }
    }

    /// The request the served call makes, or None for `connect` or no call.
    fn serving(&self) -> Option<NodeRequest> {
        match self.calls.front()?.job {
            Job::Request(r) => Some(r),
            Job::Connect => None,
        }
    }

    /// The frame in flight is done: the call keeps what it says, and its next frame is sent.
    fn exchange_done(&mut self, text: String, now: Time, out: &mut NodeOutput) {
        self.deadline = None;
        if let Some(call) = self.calls.front_mut() {
            call.exchanges.pop_front();
            if !text.is_empty() {
                call.text = text;
            }
        }
        self.send_next(now, out);
    }

    /// The frame in flight failed: its call fails with it, or for `connect`, the protocol.
    fn fail_exchange(
        &mut self,
        outcome: NodeOutcome,
        why: String,
        now: Time,
        out: &mut NodeOutput,
    ) {
        self.deadline = None;
        let Some(call) = self.calls.front_mut() else {
            return;
        };
        if call.job == Job::Connect {
            self.failed(format!("connect: {}", why), out);
            return;
        }
        call.exchanges.clear();
        call.failure.get_or_insert((outcome, why));
        self.send_next(now, out);
    }

    /// A call has no frames left: its result, or for `connect`, READY.
    fn finish(&mut self, call: Call, out: &mut NodeOutput) {
        let request = match call.job {
            Job::Connect => {
                let (Some(kind), Some(v), Some(mac), Some(s)) = (
                    self.kind,
                    self.version,
                    self.mac.as_deref(),
                    self.stored_settings,
                ) else {
                    return;
                };
                out.events.push(NodeEvent::Initialised(format!(
                    "{}, hardware {}, firmware {}, MAC {}, stored radio settings: {}",
                    kind.text(),
                    v.hardware,
                    v.text(),
                    mac,
                    s.text()
                )));
                self.set_state(State::Ready, out);
                return;
            }
            Job::Request(request) => request,
        };
        let (outcome, text) = match call.failure {
            Some((outcome, why)) => (outcome, format!("{}: {}", request.what(), why)),
            None => self.complete(request, &call, out),
        };
        out.events.push(NodeEvent::RequestResult {
            request,
            outcome,
            text,
        });
    }

    /// What a call that met no failure reports: NOT_STORED for a write whose read-back differs.
    fn complete(
        &self,
        request: NodeRequest,
        call: &Call,
        out: &mut NodeOutput,
    ) -> (NodeOutcome, String) {
        let what = request.what();
        if let Some(run) = call.storage.as_deref() {
            let text = Self::storage_complete(run, out);
            return (NodeOutcome::Complete, format!("{}: {}", what, text));
        }
        match request {
            NodeRequest::ReadInfoMem => {
                out.events.push(NodeEvent::InfoMem {
                    offset: call.offset as u16,
                    bytes: call.read.clone(),
                });
                (
                    NodeOutcome::Complete,
                    format!("{}: {} byte(s) from {}", what, call.read.len(), call.offset),
                )
            }
            NodeRequest::WriteRadioSettings => {
                let (Some(written), Some(read)) = (call.settings, self.stored_settings) else {
                    return (NodeOutcome::Complete, format!("{}: complete", what));
                };
                if written != read {
                    return (
                        NodeOutcome::NotStored,
                        format!(
                            "{}: wrote {} but InfoMem holds {}",
                            what,
                            written.text(),
                            read.text()
                        ),
                    );
                }
                let when = match self.kind {
                    Some(NodeKind::ShimmerGq) => {
                        "stored; a ShimmerGQ runs on its old settings until it next starts"
                    }
                    _ => "stored and applied",
                };
                (
                    NodeOutcome::Complete,
                    format!("{}: {}: {}", what, when, written.text()),
                )
            }
            NodeRequest::SetLed => {
                let written = call.led.unwrap_or(0);
                match call.read.first() {
                    Some(&read) if read != written => (
                        NodeOutcome::NotStored,
                        format!(
                            "{}: wrote {} ({}) but reads back {} ({})",
                            what,
                            written,
                            led_text(written),
                            read,
                            led_text(read)
                        ),
                    ),
                    _ => (
                        NodeOutcome::Complete,
                        format!("{}: {}", what, led_text(written)),
                    ),
                }
            }
            _ => (
                NodeOutcome::Complete,
                if call.text.is_empty() {
                    format!("{}: complete", what)
                } else {
                    format!("{}: {}", what, call.text)
                },
            ),
        }
    }

    fn end_all(&mut self, why: &str, out: &mut NodeOutput) {
        self.deadline = None;
        self.wake = None;
        for call in std::mem::take(&mut self.calls) {
            if let Job::Request(request) = call.job {
                // A call not sent, waiting its turn, still ends NOT_SENT.
                let (outcome, text) = match call.failure {
                    Some((NodeOutcome::NotSent, not_sent)) => (
                        NodeOutcome::NotSent,
                        format!("{}: {}", request.what(), not_sent),
                    ),
                    _ => (
                        NodeOutcome::Unfinished,
                        format!("{}: not finished; {}", request.what(), why),
                    ),
                };
                out.events.push(NodeEvent::RequestResult {
                    request,
                    outcome,
                    text,
                });
            }
        }
    }

    fn report_dropped(&mut self, out: &mut NodeOutput) {
        if self.dropped > 0 {
            out.events.push(NodeEvent::Discarded(format!(
                "{} unexpected byte(s) dropped",
                self.dropped
            )));
            self.dropped = 0;
        }
    }

    fn set_state(&mut self, state: State, out: &mut NodeOutput) {
        if self.state != state {
            self.state = state;
            out.events.push(NodeEvent::StateChanged(state));
        }
    }

    /// The protocol failed: every call not yet ended ends, then the ERROR, and FAILED.
    fn failed(&mut self, why: String, out: &mut NodeOutput) {
        self.end_all(&why, out);
        out.events.push(NodeEvent::Error(why));
        self.set_state(State::Failed, out);
    }
}

/// Why a version is not a node's, naming what it is where that is known.
fn not_a_node(v: &SpanVersion) -> String {
    let what = if v.is_span() {
        " (a Span: connect with a SpanProtocol)".to_string()
    } else {
        String::new()
    };
    format!(
        "hardware {} with firmware id {} (version {}) is not a NeuroLynQ node{}; a ShimmerGQ \
         answers hardware {} or {}, a Verisense NeuroLynQ node {} to {}, each with firmware id {}",
        v.hardware,
        v.firmware_id,
        v.text(),
        what,
        GQ_HARDWARE,
        GQ_HARDWARE_LONG_RANGE,
        VERISENSE_NODE_HARDWARE.start(),
        VERISENSE_NODE_HARDWARE.end(),
        NODE_FIRMWARE_ID
    )
}

/// Why an InfoMem range is not sent, or None.
fn infomem_range_refused(offset: usize, length: usize) -> Option<String> {
    if length == 0 {
        Some("no bytes".to_string())
    } else if offset + length > INFOMEM_SIZE {
        Some(format!(
            "InfoMem {} byte(s) at {} runs past its {} bytes",
            length, offset, INFOMEM_SIZE
        ))
    } else {
        None
    }
}

/// A range cut into requests of up to `INFOMEM_CHUNK`: (offset, length) each.
fn chunks(offset: usize, length: usize) -> impl Iterator<Item = (usize, usize)> {
    (offset..offset + length)
        .step_by(INFOMEM_CHUNK)
        .map(move |at| (at, INFOMEM_CHUNK.min(offset + length - at)))
}

/// What a message calls a LED byte.
fn led_text(state: u8) -> &'static str {
    match state {
        LED_RELEASE => "released to the node",
        1 => "on, not held",
        LED_HOLD_OFF => "held off",
        LED_HOLD_ON => "held on",
        _ => "not a LED state",
    }
}
