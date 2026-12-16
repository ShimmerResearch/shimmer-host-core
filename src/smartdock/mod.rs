//! A multi-slot dock's own protocol as an I/O-free state machine: the Base6 and the Base15
//! (SmartDock), which hold six and fifteen Shimmer3s. Consensys drives them; the Java code is the
//! reference (`com.shimmerresearch.managers.dockManager`: `SmartDockUart`, `SmartDockUartListener`,
//! `SmartDock`, `AbstractDock`; the driver's `SmartDockActiveSlotDetails`), and each choice where it
//! is silent or wrong is in its item's documentation. The bases' firmware is `smartdock-firmware`
//! (`CBase6/main.c`, `CBase15/main.c`; cited here at `66532f8`).
//!
//! **Two ports, two objects.** A base is an FTDI FT4232 with four serial ports: the base's own
//! bootloader, the base's command port, a Shimmer's bootloader and the Shimmer's UART (the Java
//! `SmartDock` opens `mSmartDockUARTComPort` and `mShimmerUARTComPort` separately). The base routes
//! the Shimmer in the slot it selects onto the Shimmer's UART, which speaks the dock protocol
//! (`dock`). So this object drives the command port only, and a `DockProtocol` drives the
//! Shimmer's UART, one per Shimmer routed there; the two protocols never share a port.
//!
//! **The hand-over.** `select_slot` ends complete once the base has confirmed the slot and the
//! time the Java dock waits for it to settle has passed (`SETTLE_WITHOUT_SD_CARD_MS`,
//! `SETTLE_WITH_SD_CARD_MS`). From then until the next `select_slot` or `disconnect_all_slots` is
//! sent, the Shimmer's UART is that slot's: the host gives it to a new `DockProtocol` and
//! connects it. Before it sends the next slot change, the host ends that `DockProtocol` with
//! `link_lost`, since its Shimmer leaves the port. The order of a slot's dock requests between
//! two slot changes is the host's to keep; this object cannot see the other port.
//!
//! **The commands** (SmartDockUart.BASE_CMD) are ASCII, each ending `$`; the base answers each
//! with one line of ASCII ending CR LF (SmartDockUartListener.serialEvent), or `E` for a command
//! it refuses. One command at a time: this object sends one, waits for its answer, then sends the
//! next, and each call ends with exactly one result. A refused or unanswered command keeps the
//! link. The host calls `connect` once the port is open (115200 baud, 8N1, as SmartDockUart opens
//! it), passes every chunk it receives to `receive`, calls `tick` when `next_deadline` is due, and
//! writes each entry of `SmartDockOutput::writes`.
//!
//! **Refusals, and sending again.** A base can refuse commands at random. On 24 Nov 2026 a Base6
//! (`V,2,1,0,1,0`) began answering most `SDC,NN$`, `SDP,NN$` and `SDD$` with an `E` within 20 ms,
//! so it never tried the switch, and others not at all; its queries were refused now and then
//! too. A power cycle did not clear it. Sent again every 2 s, each command got through: a select
//! with the SD card within 6 tries, the hand-back within 3. Later the HIL harness saw a select
//! refused 8 times in a row, so it and this object send a command up to 15 times.
//!
//! The firmware shows how a base loses a command:
//! - **One byte at a time.** Its UART interrupt (`USCI_A0_ISR`) keeps only the last byte received
//!   (`receivedByte`), and the main loop decodes one byte per pass (`DecodeCommand`). So a byte that
//!   comes while the main loop is busy (an I2C read of the slots' detect lines, say) is lost.
//! - **Busy during a slot change.** `SDC` and `SDD` also busy-wait 1 s in `SetAddress`, which is
//!   why they answer after about 1.2-1.5 s.
//! - **What a short command gets.** A command short a byte reaches its `$` with the decoder out of
//!   step, and is answered `E` (`SendError`). One that loses its `$` is not answered at all.
//!
//! Why the main loop was busy on the bench is not known. Sent again once the base is idle, the
//! command arrives whole. So a command is sent up to `TRIES` times, `RETRY_INTERVAL_MS` after each
//! try that fails, until it gets the answer it should. A try fails on these:
//! - an `E`;
//! - no answer within the command's time;
//! - for a slot change, an answer naming another slot than the one asked for, or a slot for
//!   SDD$. It may be a late answer to an earlier command, so it is not taken. The answer asked for
//!   is still taken if it comes before the next try is sent.
//!
//! Each call still ends with one result: complete, or the last try's failure. A reply of the
//! command's kind that does not hold what it holds is not a refusal, and ends the call at once.
//! Consensys sends each command once (SmartDockUart.waitForSmartDockResponse throws on the first
//! `E` and the first timeout), so on such a base it fails the same calls.
//!
//! The retry is here, not left to each host, because only this object sees each line and knows
//! which command is in flight and what it asked. A host sees only a call's result, so it could not
//! tell another slot's late answer from the one asked for, nor send again without breaking the
//! one-command-at-a-time order. Here, every binding gets it at once. The cost is time when the
//! base will not answer: a query refused on every try ends after 28 s, and unanswered after 43 s;
//! a slot change unanswered, after 178 s. A host that bounds its own wait for a result must allow
//! for that.
//!
//! What a base does besides (its LEDs, its bootloader masks, the Shimmers' reset and GPIO lines,
//! its soft reset and its notifications' switch) is left for later.

use std::collections::VecDeque;

use crate::common::state::State;
use crate::common::time::Time;

/// The version (SmartDockUart.getVersionInfoCmd): answered `V,<hardware>,<firmware
/// identifier>,<major>,<minor>,<internal>`.
pub const GET_VERSION: &[u8] = b"SDV$";
/// Which slots hold a Shimmer (getConnectedSlotsCmd): answered `Q,` and a `0` or `1` per slot,
/// slot 1 first.
pub const GET_CONNECTED_SLOTS: &[u8] = b"SDQ$";
/// Which slot is routed to the Shimmer's UART (getSlotPositionCmd): answered `P,NN` without its
/// SD card, `C,NN` with it, or `C` for none.
pub const GET_ACTIVE_SLOT: &[u8] = b"SDP$";
/// Routes no slot (setDisconnectAllDevicesCmd): answered `D`.
pub const DISCONNECT_ALL_SLOTS: &[u8] = b"SDD$";

/// How long a command waits for its answer (SmartDock.SMARTDOCK_RESPONSE_TIMEOUT).
pub const RESPONSE_TIMEOUT_MS: u64 = 1000;
/// How long a slot change waits for its answer (SMARTDOCK_RESPONSE_TIMEOUT_SLOT_CHANGE): the
/// base switches the slot's lines, and its SD card's, before it answers.
pub const SLOT_CHANGE_TIMEOUT_MS: u64 = 10_000;
/// How long a slot routed without its SD card is left to settle before its Shimmer is spoken to
/// (AbstractDock.SLOT_CHANGEOVER_DELAY_WITHOUT_SD_CARD).
pub const SETTLE_WITHOUT_SD_CARD_MS: u64 = 1500;
/// How long a slot routed with its SD card is left to settle, for the host to mount the card as
/// well (AbstractDock.getSDMountDelay). The Java dock waits 5000 ms on Windows and 6000 ms
/// elsewhere; the library, which does not know the host's system, waits the longer.
pub const SETTLE_WITH_SD_CARD_MS: u64 = 6000;
/// How many times in all a command is sent, while each try fails (the module's documentation,
/// "Refusals, and sending again"); the count the HIL harness's Base6 driver uses. It was 8,
/// until the bench Base6 refused one select 8 times in a row; 15 rides out about 30 s of
/// refusals.
pub const TRIES: u32 = 15;
/// How long after a try fails the command is sent again; the 2 s that got every command through
/// on the bench.
pub const RETRY_INTERVAL_MS: u64 = 2000;

/// The version's hardware for each base (HwDriverShimmerDeviceDetails.BASE_HARDWARE_IDS).
pub const BASE15: u16 = 1;
pub const BASE6: u16 = 2;

/// The longest line a base sends is a Base15's slots, 19 bytes with its CR LF; bytes past this
/// with no CR LF are not a line, and are dropped.
const MAX_LINE: usize = 64;

/// A prototype Base15 (firmware identifier 1, v0.0.0 to v0.0.5) numbers its slots on the wire 0
/// to 14 in another order: the slot each wire number is (SmartDockUartListener
/// .remapSlotsSmartDockToUi, and remapSlotsUiToSmartDock the other way).
const PROTOTYPE_SLOTS: [u8; 15] = [13, 14, 15, 12, 11, 10, 7, 8, 9, 6, 5, 4, 1, 2, 3];

/// Whether a slot is routed with its SD card (SmartDockActiveSlotDetails.CONNECTION_TYPE_*): with
/// it, the host sees the card as a USB drive too; without it, only the Shimmer's UART. Each code
/// is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotAccess {
    WithoutSdCard = 0,
    WithSdCard = 1,
}

impl SlotAccess {
    fn text(self) -> &'static str {
        match self {
            SlotAccess::WithoutSdCard => "without its SD card",
            SlotAccess::WithSdCard => "with its SD card",
        }
    }

    /// How long the slot is left to settle once the base has confirmed it.
    pub fn settle_ms(self) -> u64 {
        match self {
            SlotAccess::WithoutSdCard => SETTLE_WITHOUT_SD_CARD_MS,
            SlotAccess::WithSdCard => SETTLE_WITH_SD_CARD_MS,
        }
    }
}

/// The slot routed to the Shimmer's UART, numbered from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveSlot {
    pub slot: u8,
    pub access: SlotAccess,
}

/// The base's versions, as it answers SDV$ (SmartDockVerInfoDetails).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmartDockVersion {
    pub hardware: u16,
    pub firmware_identifier: u16,
    pub major: u16,
    pub minor: u16,
    pub internal: u16,
}

impl SmartDockVersion {
    /// A version line, its CR LF taken off: `V,` and five decimal numbers separated by commas, as
    /// SmartDockUart.processMsgFromCallback splits it. None for anything else.
    pub fn parse(line: &str) -> Option<Self> {
        let fields: Vec<u16> = line
            .strip_prefix("V,")?
            .split(',')
            .map(decimal)
            .collect::<Option<_>>()?;
        let [hardware, firmware_identifier, major, minor, internal] = fields[..] else {
            return None;
        };
        Some(SmartDockVersion {
            hardware,
            firmware_identifier,
            major,
            minor,
            internal,
        })
    }

    /// How many slots the base has, by its hardware (HwDriverShimmerDeviceDetails: a Base15's
    /// 15, a Base6's 6); None for a hardware that is neither. The Java dock takes the count from
    /// the USB device's name instead, which the library does not see.
    pub fn slots(&self) -> Option<u8> {
        match self.hardware {
            BASE15 => Some(15),
            BASE6 => Some(6),
            _ => None,
        }
    }

    /// "Base15" or "Base6".
    pub fn name(&self) -> &'static str {
        match self.hardware {
            BASE15 => "Base15",
            BASE6 => "Base6",
            _ => "unknown base",
        }
    }

    /// A prototype Base15, whose slots are numbered otherwise on the wire (`PROTOTYPE_SLOTS`), as
    /// the Java code tells one: hardware BASE15, firmware identifier 1, v0.0.0 to v0.0.5.
    pub fn numbers_slots_as_the_prototype(&self) -> bool {
        self.hardware == BASE15
            && self.firmware_identifier == 1
            && (self.major, self.minor) == (0, 0)
            && self.internal <= 5
    }

    /// The firmware's version as the Java dock writes it (mFirmwareVersionParsed), e.g. "0.5.0".
    pub fn firmware_text(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.internal)
    }
}

/// A run of decimal digits, as Integer.parseInt takes them (without a sign).
fn decimal(text: &str) -> Option<u16> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A slot change's command: `SDP,NN$` to route the slot without its SD card, `SDC,NN$` with it,
/// the slot as two decimal digits (SmartDockUart.setSmartDockActiveSlot). `wire_slot` is the
/// number the base takes, which a prototype Base15 numbers otherwise.
pub fn select_slot_command(wire_slot: u8, access: SlotAccess) -> Vec<u8> {
    let command = match access {
        SlotAccess::WithoutSdCard => "SDP",
        SlotAccess::WithSdCard => "SDC",
    };
    format!("{},{:02}$", command, wire_slot).into_bytes()
}

/// What each call asks the base for; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartDockRequest {
    ReadOccupancy = 0,
    ReadActiveSlot = 1,
    SelectSlot = 2,
    DisconnectAllSlots = 3,
}

impl SmartDockRequest {
    /// What a result's text calls it.
    fn what(self) -> &'static str {
        match self {
            SmartDockRequest::ReadOccupancy => "occupancy read",
            SmartDockRequest::ReadActiveSlot => "active slot read",
            SmartDockRequest::SelectSlot => "slot select",
            SmartDockRequest::DisconnectAllSlots => "disconnect of every slot",
        }
    }
}

/// How a request ended; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartDockOutcome {
    Complete = 0,
    /// The base answered the last of `TRIES` tries with `E` (SmartDockUart:
    /// ErrorCodesDock.DOCK_RESPONDED_ERROR, which Consensys throws on the first).
    Refused = 1,
    /// No answer to the last of `TRIES` tries within the command's time
    /// (DOCKUART_PORT_EXCEPTION_ERR_TIMEOUT). The Java code means to send a command twice
    /// (CMD_RETRY_ATTEMPTS), but its wait throws on the first timeout, so Consensys has only ever
    /// sent it once.
    Unanswered = 2,
    /// An answer of the command's kind that does not hold what it holds: a version of other than
    /// five numbers, slots of another count than the base's or of other than `0` and `1`, or a
    /// slot the base does not have. The Java listener ignores such a line and waits out its time;
    /// the library ends the request at once, as the dock protocol does.
    MalformedReply = 3,
    /// A slot change whose last try the base answered with another slot, or none
    /// (ErrorCodesDock.DOCK_CMD_ERR_FAIL_SET).
    OtherSlot = 4,
    /// The link was lost, or the protocol failed, first.
    Unfinished = 5,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SmartDockEvent {
    StateChanged(State),
    /// The base was identified (its versions and slots) and its slots read: READY from then on.
    /// The text names the base.
    Initialised(String),
    /// The protocol failed: the base is not one the library knows, or a call was made in a state
    /// or with an argument it does not take.
    Error(String),
    /// A line was dropped, something was ignored, or a try failed and its command is to be sent
    /// again (the text says why, which try it was, and when); for information.
    Discarded(String),
    /// The host reported that the link to the base was lost.
    LinkLost(String),
    /// Which slots hold a Shimmer, slot 1 first: from `connect` and `read_occupancy`, just before
    /// its result, and unasked when the base sends its slots itself (`S,`, once its
    /// notifications are on).
    Occupancy(Vec<bool>),
    /// The slot routed to the Shimmer's UART, or none, as the base answered a slot change or
    /// `read_active_slot`, just before that call's result (a select's after the slot settles).
    ActiveSlot(Option<ActiveSlot>),
    /// The base restarted (it printed "Shimmer SmartDock Initialised"): it routes no slot now.
    Restarted,
    /// How a call ended; every call but `connect` ends with exactly one, in the order they were
    /// made. The text says what was done, or why not.
    RequestResult {
        request: SmartDockRequest,
        outcome: SmartDockOutcome,
        text: String,
    },
}

/// What one call produced: the bytes to write, one entry per write, and the events.
#[derive(Debug, Default)]
pub struct SmartDockOutput {
    pub writes: Vec<Vec<u8>>,
    pub events: Vec<SmartDockEvent>,
}

impl SmartDockOutput {
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.events.is_empty()
    }
}

/// A line from the base, its CR LF taken off, by its first character as the Java listener sorts
/// them.
enum Line<'a> {
    Version(&'a str),
    /// `Q,`: the answer to SDQ$.
    Slots(&'a str),
    /// `S,`: the slots, sent unasked.
    NotifiedSlots(&'a str),
    /// `P,NN`, `C,NN`, `C` or `D`: which slot is routed.
    ActiveSlot(&'a str),
    /// `E`: the command was refused.
    Refused,
    Restarted,
    Other,
}

fn line_kind(line: &str) -> Line<'_> {
    match line.as_bytes() {
        b"E" => Line::Refused,
        b"C" | b"D" => Line::ActiveSlot(line),
        [b'V', b',', ..] => Line::Version(line),
        [b'Q', b',', ..] => Line::Slots(line),
        [b'S', b',', ..] => Line::NotifiedSlots(line),
        [b'P', b',', ..] | [b'C', b',', ..] => Line::ActiveSlot(line),
        _ if line.contains("Shimmer SmartDock Initialised") => Line::Restarted,
        _ => Line::Other,
    }
}

/// What answers a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Version,
    Slots,
    ActiveSlot,
}

/// A command, the answer it waits for and for how long, and how many times it has been sent.
#[derive(Debug, Clone)]
struct Exchange {
    bytes: Vec<u8>,
    answer: Answer,
    timeout_ms: u64,
    tries: u32,
}

impl Exchange {
    fn of(bytes: &[u8], answer: Answer, timeout_ms: u64) -> Self {
        Exchange {
            bytes: bytes.to_vec(),
            answer,
            timeout_ms,
            tries: 0,
        }
    }

    /// What a result after more than one try adds, e.g. " on try 3 of 15"; nothing after one.
    fn on_try(&self) -> String {
        match self.tries {
            0 | 1 => String::new(),
            n => format!(" on try {} of {}", n, TRIES),
        }
    }

    /// The command as text, e.g. "SDP,04$".
    fn name(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    /// Reads the version, then the slots.
    Connect,
    Request(SmartDockRequest),
}

/// A call, from when it is made until its result.
struct Call {
    job: Job,
    exchanges: VecDeque<Exchange>,
    /// The slot a select asks for, and how.
    slot: Option<ActiveSlot>,
    /// The first failure, which ends it.
    failure: Option<(SmartDockOutcome, String)>,
    /// What a complete call reports.
    text: String,
}

impl Call {
    fn new(job: Job, exchanges: Vec<Exchange>) -> Self {
        Call {
            job,
            exchanges: exchanges.into(),
            slot: None,
            failure: None,
            text: String::new(),
        }
    }
}

pub struct SmartDockProtocol {
    version: Option<SmartDockVersion>,
    occupancy: Vec<bool>,
    active_slot: Option<ActiveSlot>,
    state: State,
    /// The calls made and not yet ended, the one being served first.
    calls: VecDeque<Call>,
    /// When the command in flight times out; None while none is.
    deadline: Option<u64>,
    /// When the command whose try failed is sent again; None unless one is waiting to be.
    retry_at: Option<u64>,
    /// When the slot just selected has settled; None unless one is settling.
    settled_at: Option<u64>,
    rx: Vec<u8>,
    link_lost: bool,
}

impl Default for SmartDockProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl SmartDockProtocol {
    pub fn new() -> Self {
        SmartDockProtocol {
            version: None,
            occupancy: Vec::new(),
            active_slot: None,
            state: State::Disconnected,
            calls: VecDeque::new(),
            deadline: None,
            retry_at: None,
            settled_at: None,
            rx: Vec::new(),
            link_lost: false,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The base's versions, once `connect` has read them.
    pub fn version(&self) -> Option<SmartDockVersion> {
        self.version
    }

    /// How many slots the base has: 15 or 6 once identified, else 0.
    pub fn slot_count(&self) -> u8 {
        self.version.and_then(|v| v.slots()).unwrap_or(0)
    }

    /// Which slots held a Shimmer as the base last said, slot 1 first.
    pub fn occupancy(&self) -> &[bool] {
        &self.occupancy
    }

    /// The slot routed to the Shimmer's UART as the base last said, or None.
    pub fn active_slot(&self) -> Option<ActiveSlot> {
        self.active_slot
    }

    /// When the host should next call `tick`, on the monotonic clock, or None if nothing is
    /// pending: the answer awaited, a command to send again, or the slot settling.
    pub fn next_deadline(&self) -> Option<u64> {
        self.deadline.or(self.retry_at).or(self.settled_at)
    }

    // --- Calls from the host -------------------------------------------------------------------

    /// Call once the port is open: identifies the base as the Java dock sets one up
    /// (SmartDock.setupDock): SDV$, whose hardware must be a Base6's or a Base15's, then SDQ$.
    /// Then OCCUPANCY, INITIALISED and READY; if either fails, an ERROR and FAILED.
    pub fn connect(&mut self, now: Time) -> SmartDockOutput {
        let mut out = SmartDockOutput::default();
        if self.link_lost {
            out.events.push(SmartDockEvent::Error(
                "this link was lost; use a new SmartDockProtocol for a new connection".into(),
            ));
            return out;
        }
        if self.state != State::Disconnected {
            let why = format!("connect() called in state {:?}", self.state);
            self.failed(why, &mut out);
            return out;
        }
        self.set_state(State::Connecting, &mut out);
        let call = Call::new(
            Job::Connect,
            vec![
                Exchange::of(GET_VERSION, Answer::Version, RESPONSE_TIMEOUT_MS),
                Exchange::of(GET_CONNECTED_SLOTS, Answer::Slots, RESPONSE_TIMEOUT_MS),
            ],
        );
        self.queue(call, now, out)
    }

    /// The host lost the link. DISCONNECTED for good: every call not yet ended ends unfinished,
    /// and later bytes, ticks and calls are ignored.
    pub fn link_lost(&mut self, reason: &str, _now: Time) -> SmartDockOutput {
        let mut out = SmartDockOutput::default();
        if self.link_lost {
            return out;
        }
        self.end_all("the link was lost", &mut out);
        self.link_lost = true;
        self.rx.clear();
        out.events.push(SmartDockEvent::LinkLost(reason.into()));
        self.set_state(State::Disconnected, &mut out);
        out
    }

    /// Reads which slots hold a Shimmer, as SmartDockUart.getQueryConnectedSlots: SDQ$. An
    /// OCCUPANCY, then its result.
    pub fn read_occupancy(&mut self, now: Time) -> SmartDockOutput {
        let exchange = Exchange::of(GET_CONNECTED_SLOTS, Answer::Slots, RESPONSE_TIMEOUT_MS);
        self.request(
            "read_occupancy",
            SmartDockRequest::ReadOccupancy,
            exchange,
            now,
        )
    }

    /// Reads which slot is routed to the Shimmer's UART, as SmartDockUart.getSmartDockActiveSlot:
    /// SDP$. An ACTIVE_SLOT, then its result. The Java code waits only for `P,NN` or `C,NN`, and so
    /// times out on the `C` a base routing no slot answers; the library takes `C` as none.
    pub fn read_active_slot(&mut self, now: Time) -> SmartDockOutput {
        let exchange = Exchange::of(GET_ACTIVE_SLOT, Answer::ActiveSlot, RESPONSE_TIMEOUT_MS);
        self.request(
            "read_active_slot",
            SmartDockRequest::ReadActiveSlot,
            exchange,
            now,
        )
    }

    /// Routes `slot` (from 1) to the Shimmer's UART, with or without its SD card, as
    /// SmartDockUart.setSmartDockActiveSlot: SDP,NN$ or SDC,NN$, waiting up to
    /// `SLOT_CHANGE_TIMEOUT_MS` for the base's `P,NN` or `C,NN`. The slot it confirms must be the
    /// one asked for, as the Java code checks (whether with the SD card or not, it does not
    /// check). Another, or none, is not taken: the command is sent again, as after an `E` (the
    /// module's documentation, "Refusals, and sending again"), and on the last try it ends the
    /// call OTHER_SLOT. Once confirmed, the slot is left to settle (`SlotAccess::settle_ms`, as
    /// SmartDock.internalWriteSmartDockActiveSlot waits), and then come an ACTIVE_SLOT and the
    /// result: from then the Shimmer's UART is that slot's (the module's documentation, "The
    /// hand-over"). Calls made meanwhile wait their turn. A slot the base does not have fails the
    /// protocol and is not sent.
    pub fn select_slot(&mut self, slot: u8, access: SlotAccess, now: Time) -> SmartDockOutput {
        let mut out = SmartDockOutput::default();
        if !self.accepts("select_slot", &mut out) {
            return out;
        }
        let Some(wire) = self.wire_slot(slot) else {
            let why = format!(
                "select_slot() given slot {}; a {}'s slots are 1 to {}",
                slot,
                self.version.map_or("base", |v| v.name()),
                self.slot_count()
            );
            self.failed(why, &mut out);
            return out;
        };
        let command = select_slot_command(wire, access);
        let exchange = Exchange::of(&command, Answer::ActiveSlot, SLOT_CHANGE_TIMEOUT_MS);
        let mut call = Call::new(Job::Request(SmartDockRequest::SelectSlot), vec![exchange]);
        call.slot = Some(ActiveSlot { slot, access });
        self.queue(call, now, out)
    }

    /// Routes no slot, as SmartDock.internalDisconnectAllSmartDockSlots: SDD$, waiting up to
    /// `SLOT_CHANGE_TIMEOUT_MS` for the base's `D` (or `C`, which the Java listener takes the
    /// same). An ACTIVE_SLOT of none, then its result. A slot answered is not taken, as a
    /// select's other slot is not: the command is sent again, and the last try ends it OTHER_SLOT.
    pub fn disconnect_all_slots(&mut self, now: Time) -> SmartDockOutput {
        let exchange = Exchange::of(
            DISCONNECT_ALL_SLOTS,
            Answer::ActiveSlot,
            SLOT_CHANGE_TIMEOUT_MS,
        );
        let request = SmartDockRequest::DisconnectAllSlots;
        self.request("disconnect_all_slots", request, exchange, now)
    }

    /// Bytes received from the base, in the order they arrived: cut into lines at each CR LF
    /// (SmartDockUartListener.serialEvent), however the reads cut them. An empty line is skipped,
    /// and a line not answering the command in flight is dropped, saying so. While a command waits
    /// to be sent again, only its answer for what it asked is taken.
    pub fn receive(&mut self, data: &[u8], now: Time) -> SmartDockOutput {
        let mut out = SmartDockOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        self.rx.extend_from_slice(data);
        while self.state != State::Failed {
            let Some(end) = self.rx.windows(2).position(|w| w == b"\r\n") else {
                break;
            };
            let line: Vec<u8> = self.rx.drain(..end + 2).take(end).collect();
            if !line.is_empty() {
                let text = String::from_utf8_lossy(&line).into_owned();
                self.take_line(&text, now, &mut out);
            }
        }
        if self.rx.len() > MAX_LINE {
            // Keep a last CR, whose LF may be next.
            let keep = usize::from(self.rx.last() == Some(&b'\r'));
            let dropped = self.rx.len() - keep;
            self.rx.drain(..dropped);
            out.events.push(SmartDockEvent::Discarded(format!(
                "{} byte(s) with no line end dropped",
                dropped
            )));
        }
        out
    }

    /// Ends a try whose answer has not come in time, sends a command again once its wait is over,
    /// and ends a slot's settling.
    pub fn tick(&mut self, now: Time) -> SmartDockOutput {
        let mut out = SmartDockOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        if self.deadline.is_some_and(|d| now.monotonic_ms >= d) {
            self.deadline = None;
            let why = match self.in_flight() {
                Some(exchange) => format!(
                    "no answer to {} within {} ms",
                    exchange.name(),
                    exchange.timeout_ms
                ),
                None => "no answer".to_string(),
            };
            self.try_failed(SmartDockOutcome::Unanswered, why, now, &mut out);
        }
        if self.retry_at.is_some_and(|d| now.monotonic_ms >= d) {
            self.retry_at = None;
            self.send_next(now, &mut out);
        }
        if self.settled_at.is_some_and(|d| now.monotonic_ms >= d) {
            self.settled_at = None;
            self.exchange_done(now, &mut out);
        }
        out
    }

    // --- Calls and their commands --------------------------------------------------------------

    /// Whether a call is taken: from READY. Before the base is identified, or after the protocol
    /// failed, the call fails the protocol; after the link was lost, it is ignored.
    fn accepts(&mut self, call: &str, out: &mut SmartDockOutput) -> bool {
        if self.link_lost {
            return false;
        }
        if self.state == State::Ready {
            return true;
        }
        self.failed(format!("{}() called in state {:?}", call, self.state), out);
        false
    }

    fn request(
        &mut self,
        call: &str,
        request: SmartDockRequest,
        exchange: Exchange,
        now: Time,
    ) -> SmartDockOutput {
        let mut out = SmartDockOutput::default();
        if !self.accepts(call, &mut out) {
            return out;
        }
        self.queue(Call::new(Job::Request(request), vec![exchange]), now, out)
    }

    fn queue(&mut self, call: Call, now: Time, mut out: SmartDockOutput) -> SmartDockOutput {
        self.calls.push_back(call);
        self.send_next(now, &mut out);
        out
    }

    /// The number the base takes for `slot`; None for a slot it does not have.
    fn wire_slot(&self, slot: u8) -> Option<u8> {
        let version = self.version?;
        if version.numbers_slots_as_the_prototype() {
            return PROTOTYPE_SLOTS
                .iter()
                .position(|&s| s == slot)
                .map(|wire| wire as u8);
        }
        (1..=self.slot_count()).contains(&slot).then_some(slot)
    }

    /// The slot the base means by a number it sent; None for one it does not have.
    fn slot_of_wire(&self, wire: u8) -> Option<u8> {
        let version = self.version?;
        if version.numbers_slots_as_the_prototype() {
            return PROTOTYPE_SLOTS.get(wire as usize).copied();
        }
        (1..=self.slot_count()).contains(&wire).then_some(wire)
    }

    /// `Q,` or `S,` and a `0` or `1` per slot, as many as the base has (the Java listener takes
    /// only a line of that length): slot 1 first, or a prototype Base15's wire order.
    fn parse_slots(&self, bits: &str) -> Result<Vec<bool>, String> {
        let count = self.slot_count() as usize;
        if bits.len() != count || !bits.bytes().all(|b| b == b'0' || b == b'1') {
            return Err(format!(
                "{:?} is not a 0 or 1 for each of the {} slots",
                bits, count
            ));
        }
        let prototype = self
            .version
            .is_some_and(|v| v.numbers_slots_as_the_prototype());
        let mut occupancy = vec![false; count];
        for (wire, bit) in bits.bytes().enumerate() {
            let slot = if prototype {
                PROTOTYPE_SLOTS[wire]
            } else {
                wire as u8 + 1
            };
            occupancy[slot as usize - 1] = bit == b'1';
        }
        Ok(occupancy)
    }

    /// `P,NN` or `C,NN`, the slot in decimal digits (UtilShimmer.isNumeric, Integer.parseInt), or
    /// `C` or `D` for none.
    fn parse_active_slot(&self, line: &str) -> Result<Option<ActiveSlot>, String> {
        if line == "C" || line == "D" {
            return Ok(None);
        }
        let access = if line.starts_with('C') {
            SlotAccess::WithSdCard
        } else {
            SlotAccess::WithoutSdCard
        };
        let slot = decimal(&line[2..])
            .and_then(|n| u8::try_from(n).ok())
            .and_then(|wire| self.slot_of_wire(wire))
            .ok_or_else(|| format!("{:?} does not name one of the base's slots", line))?;
        Ok(Some(ActiveSlot { slot, access }))
    }

    /// Sends the next command, if none is in flight, none waits to be sent again and no slot is
    /// settling: the served call's next (or the same again, after a try that failed), or, once it
    /// has none left, its result and the next call's first.
    fn send_next(&mut self, now: Time, out: &mut SmartDockOutput) {
        loop {
            if self.deadline.is_some()
                || self.retry_at.is_some()
                || self.settled_at.is_some()
                || matches!(self.state, State::Failed | State::Disconnected)
            {
                return;
            }
            let Some(mut call) = self.calls.pop_front() else {
                return;
            };
            let Some(exchange) = call.exchanges.front_mut() else {
                self.finish(call, out);
                continue;
            };
            exchange.tries += 1;
            out.writes.push(exchange.bytes.clone());
            self.deadline = Some(now.monotonic_ms + exchange.timeout_ms);
            self.calls.push_front(call);
            return;
        }
    }

    /// The command the served call is on: in flight, or waiting to be sent again.
    fn in_flight(&self) -> Option<&Exchange> {
        self.calls.front().and_then(|c| c.exchanges.front())
    }

    /// A line from the base: an answer to the command in flight, a refusal of it, the slots or a
    /// restart sent unasked, or none of these, which is dropped. A refusal counts only while a try
    /// is in flight; between tries, only the answer for what was asked is taken.
    fn take_line(&mut self, line: &str, now: Time, out: &mut SmartDockOutput) {
        let sent = self.deadline.is_some();
        let awaited = (sent || self.retry_at.is_some())
            .then(|| self.in_flight())
            .flatten()
            .map(|e| e.answer);
        let answer = match line_kind(line) {
            Line::Restarted => {
                self.active_slot = None;
                out.events.push(SmartDockEvent::Restarted);
                return;
            }
            Line::NotifiedSlots(text) => {
                match self.version.map(|_| self.parse_slots(&text[2..])) {
                    Some(Ok(occupancy)) => {
                        self.occupancy = occupancy.clone();
                        out.events.push(SmartDockEvent::Occupancy(occupancy));
                    }
                    _ => out
                        .events
                        .push(SmartDockEvent::Discarded(format!("{:?} dropped", line))),
                }
                return;
            }
            Line::Refused if sent && awaited.is_some() => {
                self.deadline = None;
                let name = self.calls[0].exchanges[0].name();
                let why = format!("{}: refused (E)", name);
                self.try_failed(SmartDockOutcome::Refused, why, now, out);
                return;
            }
            Line::Version(text) => (Answer::Version, text),
            Line::Slots(text) => (Answer::Slots, text),
            Line::ActiveSlot(text) => (Answer::ActiveSlot, text),
            Line::Refused | Line::Other => {
                out.events
                    .push(SmartDockEvent::Discarded(format!("{:?} dropped", line)));
                return;
            }
        };
        if awaited != Some(answer.0) {
            out.events
                .push(SmartDockEvent::Discarded(format!("{:?} dropped", line)));
            return;
        }
        if let Err(why) = self.take_in(answer.1, sent, now, out) {
            if !sent {
                out.events
                    .push(SmartDockEvent::Discarded(format!("{:?} dropped", line)));
                return;
            }
            self.deadline = None;
            let name = self.calls[0].exchanges[0].name();
            let why = format!("the answer to {}: {}", name, why);
            self.call_failed(SmartDockOutcome::MalformedReply, why, now, out);
        }
    }

    /// Takes in the answer to the command in flight, or to the one waiting to be sent again
    /// (`sent` false), which is taken only if it is the answer for what was asked. Err says why it
    /// does not hold what it holds, and leaves everything as it was.
    fn take_in(
        &mut self,
        line: &str,
        sent: bool,
        now: Time,
        out: &mut SmartDockOutput,
    ) -> Result<(), String> {
        let call = self.calls.front().expect("a call being served");
        let (job, asked) = (call.job, call.slot);
        let exchange = &call.exchanges[0];
        let (answer, on_try, name) = (exchange.answer, exchange.on_try(), exchange.name());
        let last_try = exchange.tries >= TRIES;
        match answer {
            Answer::Version => {
                let version = SmartDockVersion::parse(line)
                    .ok_or_else(|| format!("{:?} is not V and five numbers", line))?;
                self.answered();
                self.version = Some(version);
                if version.slots().is_none() {
                    let why = format!(
                        "the base reports hardware version {}, not a Base15 ({}) or a Base6 ({})",
                        version.hardware, BASE15, BASE6
                    );
                    self.failed(why, out);
                    return Ok(());
                }
            }
            Answer::Slots => {
                let occupancy = self.parse_slots(&line[2..])?;
                self.answered();
                let held: Vec<String> = (1..)
                    .zip(&occupancy)
                    .filter(|(_, &held)| held)
                    .map(|(slot, _)| format!("{}", slot))
                    .collect();
                let read_on = if on_try.is_empty() {
                    String::new()
                } else {
                    format!(", read{}", on_try)
                };
                self.calls[0].text = match held.len() {
                    0 => format!("no slot holds a Shimmer{}", read_on),
                    _ => format!("slot(s) {} hold a Shimmer{}", held.join(", "), read_on),
                };
                self.occupancy = occupancy.clone();
                out.events.push(SmartDockEvent::Occupancy(occupancy));
            }
            Answer::ActiveSlot => {
                let reported = self.parse_active_slot(line)?;
                let said = match reported {
                    Some(active) => format!("slot {} {}", active.slot, active.access.text()),
                    None => "no slot".to_string(),
                };
                let wanted = asked.map(|a| a.slot);
                // Only a request asks which slot is routed.
                let request = match job {
                    Job::Request(request) => request,
                    Job::Connect => SmartDockRequest::ReadActiveSlot,
                };
                if request != SmartDockRequest::ReadActiveSlot && reported.map(|a| a.slot) != wanted
                {
                    // Not the answer for what was asked: perhaps a late one to an earlier
                    // command. Between tries it is dropped; it fails a try in flight, and only
                    // the last try's is taken as what the base routes.
                    if !sent {
                        out.events
                            .push(SmartDockEvent::Discarded(format!("{:?} dropped", line)));
                        return Ok(());
                    }
                    self.deadline = None;
                    let why = match asked {
                        Some(asked) => format!(
                            "{}: the base routed {}, not slot {}",
                            name, said, asked.slot
                        ),
                        None => format!("{}: the base still routes {}", name, said),
                    };
                    if last_try {
                        self.active_slot = reported;
                        out.events.push(SmartDockEvent::ActiveSlot(reported));
                    }
                    self.try_failed(SmartDockOutcome::OtherSlot, why, now, out);
                    return Ok(());
                }
                self.answered();
                self.active_slot = reported;
                self.calls[0].text = format!("{} routed{}", said, on_try);
                if let (SmartDockRequest::SelectSlot, Some(active)) = (request, reported) {
                    // The result once the slot has settled.
                    let settle = active.access.settle_ms();
                    self.calls[0].text.push_str(&format!(
                        ", settled {} ms; the Shimmer's UART is its Shimmer's",
                        settle
                    ));
                    self.settled_at = Some(now.monotonic_ms + settle);
                    return Ok(());
                }
                out.events.push(SmartDockEvent::ActiveSlot(reported));
            }
        }
        self.exchange_done(now, out);
        Ok(())
    }

    /// The command in flight was answered, or the slot it selected has settled: on to the next.
    fn exchange_done(&mut self, now: Time, out: &mut SmartDockOutput) {
        if self.state == State::Failed {
            return;
        }
        let Some(call) = self.calls.front_mut() else {
            return;
        };
        if call.job == Job::Request(SmartDockRequest::SelectSlot) && call.failure.is_none() {
            out.events
                .push(SmartDockEvent::ActiveSlot(self.active_slot));
        }
        call.exchanges.pop_front();
        if call.job == Job::Connect && call.exchanges.is_empty() {
            self.calls.pop_front();
            self.set_state(State::Ready, out);
            let version = self.version.expect("read first");
            out.events.push(SmartDockEvent::Initialised(format!(
                "{}, firmware {} (identifier {}), {} slots",
                version.name(),
                version.firmware_text(),
                version.firmware_identifier,
                self.slot_count()
            )));
        }
        self.send_next(now, out);
    }

    /// The command in flight, or the one waiting to be sent again, has its answer: no time is
    /// waited on it any longer.
    fn answered(&mut self) {
        self.deadline = None;
        self.retry_at = None;
    }

    /// A try of the command in flight failed (an `E`, no answer in time, or another slot), and
    /// nothing is in flight now: the command is sent again `RETRY_INTERVAL_MS` from now, saying
    /// so, or after the last try the call fails with this try's outcome.
    fn try_failed(
        &mut self,
        outcome: SmartDockOutcome,
        why: String,
        now: Time,
        out: &mut SmartDockOutput,
    ) {
        let tries = self.in_flight().map_or(TRIES, |e| e.tries);
        let why = format!("{}, try {} of {}", why, tries, TRIES);
        if tries < TRIES {
            self.retry_at = Some(now.monotonic_ms + RETRY_INTERVAL_MS);
            out.events.push(SmartDockEvent::Discarded(format!(
                "{}; sent again in {} ms",
                why, RETRY_INTERVAL_MS
            )));
            return;
        }
        self.call_failed(outcome, why, now, out);
    }

    /// The served call failed: a connection fails the protocol; any other call ends with it.
    fn call_failed(
        &mut self,
        outcome: SmartDockOutcome,
        why: String,
        now: Time,
        out: &mut SmartDockOutput,
    ) {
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

    /// A call has no commands left: its result.
    fn finish(&mut self, call: Call, out: &mut SmartDockOutput) {
        let Job::Request(request) = call.job else {
            return;
        };
        let (outcome, text) = match call.failure {
            None => (SmartDockOutcome::Complete, call.text),
            Some((outcome, why)) => (outcome, format!("{}: {}", request.what(), why)),
        };
        out.events.push(SmartDockEvent::RequestResult {
            request,
            outcome,
            text,
        });
    }

    /// Every call not yet ended ends unfinished, in the order made.
    fn end_all(&mut self, why: &str, out: &mut SmartDockOutput) {
        self.deadline = None;
        self.retry_at = None;
        self.settled_at = None;
        for call in std::mem::take(&mut self.calls) {
            if let Job::Request(request) = call.job {
                out.events.push(SmartDockEvent::RequestResult {
                    request,
                    outcome: SmartDockOutcome::Unfinished,
                    text: format!("{}: not finished; {}", request.what(), why),
                });
            }
        }
    }

    fn set_state(&mut self, state: State, out: &mut SmartDockOutput) {
        if self.state != state {
            self.state = state;
            out.events.push(SmartDockEvent::StateChanged(state));
        }
    }

    /// The protocol failed: every call not yet ended ends, then the ERROR, and FAILED.
    fn failed(&mut self, why: String, out: &mut SmartDockOutput) {
        self.end_all(&why, out);
        out.events.push(SmartDockEvent::Error(why));
        self.set_state(State::Failed, out);
    }
}
