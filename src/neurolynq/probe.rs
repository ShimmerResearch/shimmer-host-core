//! What is at the other end of a serial port: a Span, a ShimmerGQ or a Verisense NeuroLynQ node
//! speaking the dock protocol's `$` frames, a Verisense speaking its own protocol, a Verisense's
//! bootloader, or nothing. `PortProbe` is a state machine with no I/O, fed and drained as a
//! protocol is: the host owns the port and the clock, and every byte sent and every decision made
//! about the bytes received is here, so that every host classifies a port alike.
//!
//! A port gives only its USB vendor and product IDs, never the bus description the desktop
//! application keys a Span off, and a Span and every Shimmer dock sit behind the same FTDI
//! FT2232H (0403:6010), two ports each. So the IDs narrow the choice (`UsbHint`), and a probe
//! decides.
//!
//! **The order is a matter of safety.** `$` is 0x24, which a Verisense's own protocol reads as a
//! header, Write (0x20) of the operational configuration (0x04): a `$` sent to a stock Verisense
//! is taken for a configuration write. So on a Nordic vendor ID, and on a port whose IDs are not
//! known, the harmless READ STATUS (`11 00 00`, `verisense::message::read_status`) goes first,
//! and `$` only once that has gone unanswered; a Nordic vendor ID always takes that order,
//! whatever the host asks. READ STATUS is given `PROBE_TIMEOUT_MS` at least, whatever wait the host
//! asks for, and `$` never follows a Verisense reply that has begun but not finished. A reply is
//! looked for outside `$` frames only: one still arriving is not read as one (its payload is any
//! bytes at all), and at the deadline it is given `FRAME_ARRIVAL_MS` to finish. Behind the
//! FTDI bridges, which carry no Verisense, `$` goes first. A bootloader (1915:521F) is sent nothing
//! at all, and a Nordic port whose product ID the host does not know, which may be one, is never
//! sent `$`.
//!
//! **Classification is by READ VER** (`radio::SpanVersion`): a Span answers hardware 7 with
//! firmware identifier 11 (shimmerGQ-firmware `SR9_SPAN/shimmer_span.h:48-49`; the nRF52840 Span
//! answers the same, verisense-firmware `SR9_SPAN_NRF52840/span_config.h`), a node firmware
//! identifier 9 with a ShimmerGQ's hardware (56, 57) or a Verisense's (61 to 68; `node::NodeKind`).
//! A Span's MAC reply is never used: on a Span, READ MAC answers InfoMem's first six bytes, its
//! radio settings. Two `$` frames are never the answer and are passed over whole: the power-on
//! reset a Span or a docked GQ sends once as it starts (`radio::PROPERTY_POR`), which the bridge
//! or the CDC endpoint holds until the port is first read, when a probe is listening; and RX_DATA,
//! which a Span on a live channel relays at any time.

use std::fmt::Write as _;

use crate::common::frame::{
    front, request_frame, Front, COMPONENT_MAIN_PROCESSOR, DATA_RESPONSE, PROPERTY_VER, READ,
};
use crate::verisense::dfu::{UsbId, USB_APPLICATION_PORT, USB_DFU_PORT};
use crate::verisense::message::{read_status, Command};

use super::node::{NodeKind, GQ_HARDWARE, GQ_HARDWARE_LONG_RANGE, VERISENSE_NODE_HARDWARE};
use super::radio::{
    SpanVersion, COMPONENT_RADIO_802154, PROPERTY_POR, PROPERTY_RX_DATA, SPAN_HARDWARE,
};

/// The FTDI FT2232H a Span (SR9) and a Shimmer dock sit behind: two ports, the protocol on the
/// second.
pub const USB_FTDI_FT2232H: UsbId = UsbId {
    vendor: 0x0403,
    product: 0x6010,
};
/// The FTDI FT4232H a Consensys Base6 or Base15 sits behind.
pub const USB_FTDI_FT4232H: UsbId = UsbId {
    vendor: 0x0403,
    product: 0x6011,
};
/// The nRF52840 Span's own USB port, one CDC port with no bridge (verisense-firmware
/// `SR9_SPAN_NRF52840/span_config.h` `SPAN_USB_VID`, `SPAN_USB_PID`). The product ID is
/// provisional, not allocated under Nordic's vendor ID, and changes when one is.
pub const USB_SPAN_NRF52840: UsbId = UsbId {
    vendor: 0x1915,
    product: 0x5210,
};
/// Nordic's vendor ID: a Verisense's application (`verisense::dfu::USB_APPLICATION_PORT`) and
/// bootloader (`USB_DFU_PORT`), a Verisense NeuroLynQ node, the nRF52840 Span.
pub const NORDIC_VENDOR_ID: u16 = USB_APPLICATION_PORT.vendor;

/// How long each step waits for its answer, by default; and the least READ STATUS is given before
/// `$`, whatever the host asks.
pub const PROBE_TIMEOUT_MS: u64 = 600;

/// How long past READ STATUS's deadline a `$` frame that has begun is given to finish, once: the
/// longest frame takes 12 ms at 115200 baud. A Span relaying RX_DATA may be part-way through one
/// at any moment, and a frame's payload must not be read as a Verisense reply.
pub const FRAME_ARRIVAL_MS: u64 = 100;

/// A port's USB IDs, as far as the host knows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UsbHint {
    pub vendor: Option<u16>,
    pub product: Option<u16>,
}

/// What a port's USB IDs say about it; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbPortKind {
    /// No IDs, or IDs that are none of these.
    Unknown = 0,
    /// One of the FTDI bridges a Span or a dock sits behind.
    ShimmerBridge = 1,
    /// A Verisense's bootloader: not a protocol port, and sent nothing.
    VerisenseDfu = 2,
    /// Another port on Nordic's vendor ID: a device that may speak the Verisense protocol.
    Nordic = 3,
}

impl UsbHint {
    pub fn new(vendor: u16, product: u16) -> Self {
        UsbHint {
            vendor: Some(vendor),
            product: Some(product),
        }
    }

    fn is(&self, id: UsbId) -> bool {
        self.vendor == Some(id.vendor) && self.product == Some(id.product)
    }

    /// Whether it is a Verisense's bootloader, which must not be probed.
    pub fn is_verisense_dfu(&self) -> bool {
        self.is(USB_DFU_PORT)
    }

    /// Whether its vendor is Nordic: a device that may speak the Verisense protocol.
    pub fn is_nordic(&self) -> bool {
        self.vendor == Some(NORDIC_VENDOR_ID)
    }

    /// Whether it may be a Verisense's bootloader: Nordic's vendor ID with the product not known.
    fn may_be_verisense_dfu(&self) -> bool {
        self.is_verisense_dfu() || (self.is_nordic() && self.product.is_none())
    }

    /// Whether it is one of the FTDI bridges a Span or a dock sits behind.
    pub fn is_shimmer_bridge(&self) -> bool {
        self.is(USB_FTDI_FT2232H) || self.is(USB_FTDI_FT4232H)
    }

    pub fn kind(&self) -> UsbPortKind {
        if self.is_shimmer_bridge() {
            UsbPortKind::ShimmerBridge
        } else if self.is_verisense_dfu() {
            UsbPortKind::VerisenseDfu
        } else if self.is_nordic() {
            UsbPortKind::Nordic
        } else {
            UsbPortKind::Unknown
        }
    }
}

/// What a probe found; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeRole {
    /// A Span answered READ VER.
    Span = 0,
    /// A ShimmerGQ answered READ VER.
    Gq = 1,
    /// A Verisense running the NeuroLynQ node firmware answered READ VER.
    VerisenseNeuroLynq = 2,
    /// A `$` reply, but not one that names any of those.
    Unknown = 3,
    /// A Verisense answered its own protocol: a stock Verisense, not a NeuroLynQ build.
    VerisenseNative = 4,
    /// A Verisense's bootloader, sent nothing.
    VerisenseDfu = 5,
    /// Nothing answered either protocol.
    Silent = 6,
}

impl ProbeRole {
    /// Its name in a report: "span", "gq", "verisense-neurolynq", "unknown", "verisense-native",
    /// "verisense-dfu", "silent".
    pub fn name(self) -> &'static str {
        match self {
            ProbeRole::Span => "span",
            ProbeRole::Gq => "gq",
            ProbeRole::VerisenseNeuroLynq => "verisense-neurolynq",
            ProbeRole::Unknown => "unknown",
            ProbeRole::VerisenseNative => "verisense-native",
            ProbeRole::VerisenseDfu => "verisense-dfu",
            ProbeRole::Silent => "silent",
        }
    }
}

/// One step of a probe, kept so that a report can show why the port was classified as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeStep {
    /// What was sent; empty when nothing was.
    pub sent: Vec<u8>,
    /// What came back; empty when nothing did in time.
    pub received: Vec<u8>,
    /// What the step established.
    pub note: String,
}

/// Bytes as `24 03 02`: two upper-case hex digits each, spaced.
pub fn hex_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            text.push(' ');
        }
        let _ = write!(text, "{:02X}", b);
    }
    text
}

/// What a probe is asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeOptions {
    pub usb: UsbHint,
    /// How long each step waits for its answer.
    pub timeout_ms: u64,
    /// Whether READ STATUS goes before `$`. None: unless the port is an FTDI bridge. On a Nordic
    /// vendor ID it goes first whatever this says.
    pub native_first: Option<bool>,
}

impl Default for ProbeOptions {
    fn default() -> Self {
        ProbeOptions {
            usb: UsbHint::default(),
            timeout_ms: PROBE_TIMEOUT_MS,
            native_first: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    /// `extended`: a `$` frame still arriving at the deadline has been given its time.
    Native {
        deadline: u64,
        extended: bool,
    },
    Dollar {
        deadline: u64,
    },
    Done,
}

const NOTE_NATIVE_ANSWERED: &str =
    "answered the Verisense native protocol: a standard Verisense, not a NeuroLynQ build";
const NOTE_NATIVE_UNANSWERED: &str = "no native reply: safe to try the $ protocol";
const NOTE_NATIVE_BEGUN: &str = "the start of a Verisense native reply: a standard Verisense, not \
     a NeuroLynQ build; $ not sent";
const NOTE_PRODUCT_UNKNOWN: &str = "no native reply, but on Nordic's vendor ID with the product \
     ID not known the port may be a Verisense bootloader: $ not sent";
const NOTE_DOLLAR_UNANSWERED: &str = "no $ reply either";
const NOTE_NOT_VER: &str = "a $ frame, but not a VER response";

/// A probe of one port, from `start` to a role. It writes at most one frame at a time and waits
/// `timeout_ms` for its answer; the host calls `receive` with every chunk it reads and `tick` at
/// `next_deadline`, and writes what each returns. Once it has a role it writes nothing more.
#[derive(Debug, Clone)]
pub struct PortProbe {
    options: ProbeOptions,
    native_first: bool,
    stage: Stage,
    rx: Vec<u8>,
    steps: Vec<ProbeStep>,
    role: Option<ProbeRole>,
    version: Option<SpanVersion>,
}

impl PortProbe {
    pub fn new(options: ProbeOptions) -> Self {
        let native_first = options.usb.is_nordic()
            || options
                .native_first
                .unwrap_or(!options.usb.is_shimmer_bridge());
        PortProbe {
            options,
            native_first,
            stage: Stage::Idle,
            rx: Vec::new(),
            steps: Vec::new(),
            role: None,
            version: None,
        }
    }

    /// Starts it, once the port is open: the first frame to write, or none for a bootloader (whose
    /// role is then known at once). Later calls write nothing.
    pub fn start(&mut self, now_ms: u64) -> Vec<Vec<u8>> {
        if self.stage != Stage::Idle {
            return Vec::new();
        }
        if self.options.usb.is_verisense_dfu() {
            self.steps.push(ProbeStep {
                sent: Vec::new(),
                received: Vec::new(),
                note: "Verisense bootloader (DFU), not a protocol port: nothing sent; a \
                       bootloader speaks neither protocol"
                    .to_string(),
            });
            self.conclude(ProbeRole::VerisenseDfu);
            return Vec::new();
        }
        if self.native_first {
            self.send(true, now_ms)
        } else {
            self.send(false, now_ms)
        }
    }

    /// Bytes read from the port, in order. A native reply that comes after its step's deadline
    /// but before `tick` still counts, so that a late answer still keeps `$` from a Verisense.
    pub fn receive(&mut self, bytes: &[u8], now_ms: u64) -> Vec<Vec<u8>> {
        match self.stage {
            Stage::Native { .. } => {
                self.rx.extend_from_slice(bytes);
                if native_scan(&self.rx, false).reply == NativeReply::Whole {
                    self.steps.push(ProbeStep {
                        sent: read_status(),
                        received: self.rx.clone(),
                        note: NOTE_NATIVE_ANSWERED.to_string(),
                    });
                    self.conclude(ProbeRole::VerisenseNative);
                    return Vec::new();
                }
            }
            Stage::Dollar { .. } => {
                self.rx.extend_from_slice(bytes);
                if let Some(answer) = first_answer(&self.rx) {
                    self.answered(answer);
                    return Vec::new();
                }
            }
            Stage::Idle | Stage::Done => return Vec::new(),
        }
        self.tick(now_ms)
    }

    /// Call at `next_deadline`: a step's answer has not come.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Vec<u8>> {
        match self.stage {
            Stage::Native { deadline, extended } if now_ms >= deadline => {
                let mut scan = native_scan(&self.rx, false);
                if scan.arriving {
                    if !extended {
                        self.stage = Stage::Native {
                            deadline: now_ms.saturating_add(FRAME_ARRIVAL_MS),
                            extended: true,
                        };
                        return Vec::new();
                    }
                    // Still unfinished. After whole `$` frames it is one more of a port that
                    // speaks `$`. With none before it, it may be no frame at all, and whatever
                    // follows its `$` is looked at, so that it cannot hide a reply.
                    if scan.frames == 0 {
                        scan = native_scan(&self.rx, true);
                    }
                }
                if scan.reply != NativeReply::None {
                    // A reply has begun: whatever is still to come, the port speaks the Verisense
                    // protocol, and `$` is not sent.
                    self.steps.push(ProbeStep {
                        sent: read_status(),
                        received: self.rx.clone(),
                        note: NOTE_NATIVE_BEGUN.to_string(),
                    });
                    self.conclude(ProbeRole::VerisenseNative);
                    return Vec::new();
                }
                if self.options.usb.may_be_verisense_dfu() {
                    self.steps.push(ProbeStep {
                        sent: read_status(),
                        received: self.rx.clone(),
                        note: NOTE_PRODUCT_UNKNOWN.to_string(),
                    });
                    self.conclude(ProbeRole::Silent);
                    return Vec::new();
                }
                self.steps.push(ProbeStep {
                    sent: read_status(),
                    received: self.rx.clone(),
                    note: NOTE_NATIVE_UNANSWERED.to_string(),
                });
                self.send(false, now_ms)
            }
            Stage::Dollar { deadline } if now_ms >= deadline => {
                self.steps.push(ProbeStep {
                    sent: ver_request(),
                    received: Vec::new(),
                    note: NOTE_DOLLAR_UNANSWERED.to_string(),
                });
                self.conclude(ProbeRole::Silent);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// When to call `tick`, on the monotonic clock `start`, `receive` and `tick` were given; None
    /// before `start` and once it has a role.
    pub fn next_deadline(&self) -> Option<u64> {
        match self.stage {
            Stage::Native { deadline, .. } | Stage::Dollar { deadline } => Some(deadline),
            Stage::Idle | Stage::Done => None,
        }
    }

    /// What the port is; None until the probe has decided.
    pub fn role(&self) -> Option<ProbeRole> {
        self.role
    }

    /// The READ VER reply, whenever one was read, whatever it named.
    pub fn version(&self) -> Option<SpanVersion> {
        self.version
    }

    /// Every step so far, in order: the evidence behind the role.
    pub fn steps(&self) -> &[ProbeStep] {
        &self.steps
    }

    pub fn usb(&self) -> UsbHint {
        self.options.usb
    }

    /// Clears what was received, and sends READ STATUS (`native`) or READ VER, its answer due
    /// `timeout_ms` after `now_ms`, and READ STATUS's never sooner than `PROBE_TIMEOUT_MS`.
    fn send(&mut self, native: bool, now_ms: u64) -> Vec<Vec<u8>> {
        self.rx.clear();
        if native {
            let wait = self.options.timeout_ms.max(PROBE_TIMEOUT_MS);
            let deadline = now_ms.saturating_add(wait);
            self.stage = Stage::Native {
                deadline,
                extended: false,
            };
            vec![read_status()]
        } else {
            let deadline = now_ms.saturating_add(self.options.timeout_ms);
            self.stage = Stage::Dollar { deadline };
            vec![ver_request()]
        }
    }

    fn answered(&mut self, frame: (u8, u8, u8, Vec<u8>)) {
        let (command, component, property, payload) = frame;
        let version = (command == DATA_RESPONSE
            && component == COMPONENT_MAIN_PROCESSOR
            && property == PROPERTY_VER)
            .then(|| SpanVersion::parse(&payload))
            .flatten();
        let (role, note) = match version {
            Some(v) => {
                self.version = Some(v);
                let role = classify(&v);
                let mut note = format!(
                    "DEVICE_VER {} ({}), FW id {}",
                    v.hardware,
                    describe_hardware(v.hardware),
                    v.firmware_id
                );
                if role == ProbeRole::Unknown && describe_hardware(v.hardware) != "unrecognised" {
                    note.push_str(", not the firmware id a NeuroLynQ device answers with");
                }
                (role, note)
            }
            None => (ProbeRole::Unknown, NOTE_NOT_VER.to_string()),
        };
        self.steps.push(ProbeStep {
            sent: ver_request(),
            received: self.rx.clone(),
            note,
        });
        self.conclude(role);
    }

    fn conclude(&mut self, role: ProbeRole) {
        self.role = Some(role);
        self.stage = Stage::Done;
    }
}

/// READ VER of the main processor: `24 03 02 01 03 CA DC`.
pub fn ver_request() -> Vec<u8> {
    request_frame(READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_VER, &[])
}

/// What a READ VER reply makes a device.
fn classify(version: &SpanVersion) -> ProbeRole {
    if version.is_span() {
        return ProbeRole::Span;
    }
    match NodeKind::of(version) {
        Some(NodeKind::ShimmerGq) => ProbeRole::Gq,
        Some(NodeKind::VerisenseNode) => ProbeRole::VerisenseNeuroLynq,
        None => ProbeRole::Unknown,
    }
}

/// A hardware byte, as a step's note names it.
fn describe_hardware(hardware: u8) -> &'static str {
    match hardware {
        SPAN_HARDWARE => "Span",
        GQ_HARDWARE => "ShimmerGQ 802.15.4",
        GQ_HARDWARE_LONG_RANGE => "ShimmerGQ 802.15.4 long range",
        h if VERISENSE_NODE_HARDWARE.contains(&h) => "Verisense",
        _ => "unrecognised",
    }
}

/// How much of a Verisense reply the bytes hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeReply {
    /// None has begun.
    None,
    /// One has begun: a reply's header, with fewer than three bytes from it on.
    Begun,
    /// Three bytes at least from a reply's header on.
    Whole,
}

/// What `native_scan` found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NativeScan {
    reply: NativeReply,
    /// Whole `$` frames passed over before the scan ended.
    frames: usize,
    /// The scan ended at a `$` frame that has begun and not finished.
    arriving: bool,
}

/// Looks for a Verisense reply: a header whose command is a response, an ACK or a NACK, and three
/// bytes from it on for a whole one. Whole `$` frames are passed over (a node's power-on reset, a
/// Span's RX_DATA), and so is any byte that is no reply's header, so that a reply after either is
/// still found. A `$` frame that has begun and not finished ends the scan, `arriving`: its payload
/// is any bytes at all, and half of them would read as a reply's header. `into_unfinished` looks
/// at the bytes after such a `$` instead, for the caller that has given it its time to finish.
/// Loose on purpose: the question is whether something speaking that protocol is there, not what
/// it said.
fn native_scan(rx: &[u8], into_unfinished: bool) -> NativeScan {
    let mut rest = rx;
    let mut frames = 0;
    while let Some(&first) = rest.first() {
        if first == b'$' {
            match front(rest) {
                Front::Frame(_, size) => {
                    frames += 1;
                    rest = &rest[size..];
                    continue;
                }
                Front::Partial if !into_unfinished => {
                    return NativeScan {
                        reply: NativeReply::None,
                        frames,
                        arriving: true,
                    };
                }
                Front::Partial | Front::Junk | Front::Damaged => {}
            }
        }
        let reply = matches!(
            Command::of_header(first),
            Some(
                Command::Response
                    | Command::Ack
                    | Command::NackGeneric
                    | Command::NackBadHeaderCommand
                    | Command::NackBadHeaderProperty
            )
        );
        if reply {
            let reply = if rest.len() >= 3 {
                NativeReply::Whole
            } else {
                NativeReply::Begun
            };
            return NativeScan {
                reply,
                frames,
                arriving: false,
            };
        }
        rest = &rest[1..];
    }
    NativeScan {
        reply: NativeReply::None,
        frames,
        arriving: false,
    }
}

/// The first whole `$` frame whose CRC holds and that is neither a power-on reset nor RX_DATA,
/// past any bytes that start no frame (the port may have been open through a device's start-up):
/// its command, component, property and payload. None until one has come.
fn first_answer(rx: &[u8]) -> Option<(u8, u8, u8, Vec<u8>)> {
    let mut rest = rx;
    loop {
        match front(rest) {
            Front::Partial => return None,
            Front::Junk | Front::Damaged => rest = &rest[1..],
            Front::Frame(frame, size) => {
                let unsolicited = frame.command == DATA_RESPONSE
                    && ((frame.component == COMPONENT_MAIN_PROCESSOR
                        && frame.property == PROPERTY_POR)
                        || (frame.component == COMPONENT_RADIO_802154
                            && frame.property == PROPERTY_RX_DATA));
                if !unsolicited {
                    return Some((
                        frame.command,
                        frame.component,
                        frame.property,
                        frame.payload,
                    ));
                }
                rest = &rest[size..];
            }
        }
    }
}
