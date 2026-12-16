//! The Span as an I/O-free state machine: the NeuroLynQ USB dongle that polls ShimmerGQ and
//! Verisense NeuroLynQ nodes over 802.15.4. The host speaks the dock protocol's `$` framing to it
//! (`dock`: the same CRC, commands and error replies) at 230400 baud, 8N1, RTS on and DTR off, on
//! the FT2232H's second port (the first is its bootloader's) or on the nRF52840 Span's one port.
//! The Span answers the host's requests to itself, and sends every radio frame it receives as
//! RX_DATA, unasked; what it sends on the air it never answers (`radio`).
//!
//! The Java Span driver the NeuroLynQ desktop application runs is the reference
//! (`com.shimmerresearch.managers.spanManager`: `SpanComms`, `CommsProtocolWiredSpan`, `Span`),
//! and the firmware where the driver is silent or wrong (`shimmerGQ-firmware` `SR9_SPAN/` at
//! `d0acdfe`); each such choice is in its item's documentation.
//!
//! **One request at a time**, as SpanComms works its instruction list: this object sends one,
//! waits for what ends it, then sends the next. Calls a host makes meanwhile wait their turn, and
//! each ends with exactly one result, in the order made. What ends a request:
//!
//! - **A request to the Span** (`read_settings`, `write_settings`, `spectrum_scan`, and VER in
//!   `connect`): its reply, or `REPLY_TIMEOUT_MS` without one, after which it is sent again up to
//!   `RETRIES` times (SpanComms.sendCommandExpectResponse, for an instruction to the Span itself).
//! - **A radio command to one node**: the node's answer, an RX_DATA from that node with the AM the
//!   command draws, or `REPLY_TIMEOUT_MS` without one. Never sent again, as the Java host never
//!   retries an instruction to a node. A node answers GET_DATA with RSP_DATA (or RSP_STATUS while
//!   it starts sensing), SYNC with SYNC only while recording with time sync on, and GET_STATUS,
//!   STARTSTOP and TEST_COMMAND with RSP_STATUS (GQ main.c:2943-3127). `send` to one node, whose
//!   answer this object cannot know, ends `SEND_REFUSAL_MS` after it is written, or sooner with the
//!   Span's refusal; the next frame waits for it, so that a refusal is not taken for its reply.
//! - **A broadcast**: the sweep, the time the nodes' slots take (`radio::sweep_ms`, for the window
//!   and highest address `set_sweep` gives), as the Java host waits that long after each broadcast
//!   before it sends anything else (SpanComms.processInstruction). Its result counts the nodes that
//!   answered meanwhile.
//!
//! **What comes unasked.** Each RX_DATA addressed to the Span is an event as it arrives: NODE_DATA
//! for an RSP_DATA with a reading, NODE_STATUS for an RSP_STATUS, RADIO_FRAME for any other. Each
//! carries the frame and when it arrived, on both clocks. A frame addressed to another node is
//! dropped, saying so, as CommsProtocolWiredSpan.processRadioPacket drops it ("spurious"). The
//! Span's power-on notice is POWER_ON_RESET. A frame whose CRC fails is dropped and counted: with
//! the radio's frames arriving unasked, it may not be the reply awaited, so it does not end one
//! (the Java Span driver does not end one either); the timeout and the retries do.
//!
//! **A call it cannot send** (before READY, after the protocol failed, or with an argument the
//! Span or the nodes do not take) ends with its result, NOT_SENT, and sends nothing; the session
//! goes on. That keeps a host's polling from failing the link over a race, as a refused call keeps
//! a Bluetooth session (`protocol`). It ends at once if no call is under way, and otherwise in its
//! turn, after the calls made before it, so that results stay in the order made. After
//! `link_lost`, calls are ignored.
//!
//! The host owns the port and the clocks: it calls `connect` once the port is open, passes every
//! chunk it receives to `receive`, calls `tick` when `next_deadline` is due, and writes each entry
//! of `SpanOutput::writes` as one write. Nothing here blocks, sleeps or calls back into the host.
//! One object serves one connection: after `link_lost` it stays DISCONNECTED.

use crate::common::frame;
use std::collections::{BTreeSet, VecDeque};

use crate::common::frame::{
    request_frame, Frame, Front, ACK_RESPONSE, COMPONENT_MAIN_PROCESSOR, DATA_RESPONSE,
    PROPERTY_VER, READ, WRITE,
};
use crate::common::state::State;
use crate::common::time::Time;
use crate::neurolynq::radio::{
    self, am, NodeData, NodeStatus, RadioSettings, RxFrame, SpanVersion, BROADCAST,
    COMPONENT_RADIO_802154, MAX_NODES_PER_SPAN, MAX_RADIO_PAYLOAD, PROPERTY_POR, PROPERTY_RX_DATA,
    PROPERTY_SETTINGS, PROPERTY_SPECTRUM_SCAN, SPAN_ADDRESS, SPECTRUM_POINTS,
    WINDOW_TICKS_NEUROLYNQ,
};

/// How long a request waits for what ends it (AmCommandDetails.TIMEOUT_RESPONSE_STANDARD, which
/// every Span instruction uses: SpanInstructionDetails.getExpectedTimeoutMillis).
pub const REPLY_TIMEOUT_MS: u64 = 2000;
/// How many times a request to the Span is sent again (SpanComms.NUMBER_OF_COMMAND_RETRIES).
pub const RETRIES: u32 = 3;
/// How long `send` to one node waits, once written, for the Span to refuse it before the next
/// frame is written. The Span answers SEND_RAW_CMD only to refuse it, at once: BAD_CRC for a frame
/// damaged on the way, BAD_ARG for a payload too long (nRF52840 `span_protocol.c`; the MSP430
/// Span answers nothing, `main.c:374`). Written straight after, the next request would take that
/// refusal as its own reply.
pub const SEND_REFUSAL_MS: u64 = 100;

/// What each call asks for; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanRequest {
    ReadSettings = 0,
    WriteSettings = 1,
    SpectrumScan = 2,
    /// `send`: any radio payload.
    Send = 3,
    RequestData = 4,
    RequestStatus = 5,
    StartRecording = 6,
    StopRecording = 7,
    StopAll = 8,
    TestCommand = 9,
    Sync = 10,
}

impl SpanRequest {
    /// What a result's text calls it.
    fn what(self) -> &'static str {
        match self {
            SpanRequest::ReadSettings => "settings read",
            SpanRequest::WriteSettings => "settings write",
            SpanRequest::SpectrumScan => "spectrum scan",
            SpanRequest::Send => "send",
            SpanRequest::RequestData => "GET_DATA",
            SpanRequest::RequestStatus => "GET_STATUS",
            SpanRequest::StartRecording => "recording start",
            SpanRequest::StopRecording => "recording stop",
            SpanRequest::StopAll => "stop of everything",
            SpanRequest::TestCommand => "test command",
            SpanRequest::Sync => "SYNC",
        }
    }
}

/// How a call ended; each code is fixed, for the C ABI. Codes 0 to 7 are the dock protocol's
/// (`frame::DockOutcome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanOutcome {
    Complete = 0,
    /// BAD_CMD_RESPONSE, on the last try.
    BadCommand = 1,
    /// BAD_ARG_RESPONSE, on the last try.
    BadArgument = 2,
    /// BAD_CRC_RESPONSE, on the last try: the Span received the request damaged.
    BadCrc = 3,
    /// Nothing ended it within `REPLY_TIMEOUT_MS`: the Span's reply, on the last try, or the node's
    /// answer.
    Unanswered = 4,
    /// Not used: a damaged frame does not end a request here (the module's documentation).
    DamagedReply = 5,
    /// A reply that does not hold what its property holds: settings of fewer than seven bytes, a
    /// spectrum of fewer than 86 points.
    MalformedReply = 6,
    /// The link was lost, or the protocol failed, first.
    Unfinished = 7,
    /// Not sent: called before READY, or with an argument the Span or the nodes do not take. The
    /// text says which.
    NotSent = 8,
    /// The Span acknowledged a settings write, but read back other settings
    /// (SpanComms.didRadioSettingsSetCorrectly; ErrorCodesSpan RADIO_SETTING_FAILED_TO_SET).
    NotApplied = 9,
}

impl SpanOutcome {
    fn of_error_reply(command: u8) -> Option<Self> {
        frame::DockOutcome::of_error_reply(command).map(|o| match o {
            frame::DockOutcome::BadCommand => SpanOutcome::BadCommand,
            frame::DockOutcome::BadArgument => SpanOutcome::BadArgument,
            _ => SpanOutcome::BadCrc,
        })
    }

    fn text(self) -> &'static str {
        match self {
            SpanOutcome::BadCommand => {
                "refused (BAD_CMD): the Span does not take that component and property"
            }
            SpanOutcome::BadArgument => {
                "refused (BAD_ARG): the Span takes that property with another length or argument"
            }
            SpanOutcome::BadCrc => {
                "refused (BAD_CRC): the Span received the request damaged; asking again may work"
            }
            _ => "",
        }
    }
}

/// A radio frame the Span received, as an event carries it: the frame, and when the bytes that
/// completed it were passed to `receive`.
#[derive(Debug, Clone, PartialEq)]
pub struct Received {
    pub frame: RxFrame,
    pub at: Time,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpanEvent {
    StateChanged(State),
    /// The Span was identified and its settings read: READY from then on. The text names it, its
    /// firmware and its settings.
    Initialised(String),
    /// The protocol failed: the device is not a Span, or `connect` could not identify it.
    Error(String),
    /// Bytes or a frame were dropped, a call was not sent, or a request is sent again; for
    /// information.
    Discarded(String),
    /// The host reported that the link to the Span was lost.
    LinkLost(String),
    /// The Span's radio settings: from `connect`, and from `read_settings` and `write_settings`
    /// (as read back), just before the result.
    Settings(RadioSettings),
    /// The spectrum scan's points in dBm, `radio::SPECTRUM_POINTS` of them from 2400 MHz in 1 MHz
    /// steps, None for one the Span could not measure; just before `spectrum_scan`'s result.
    Spectrum(Vec<Option<i16>>),
    /// A node's reading.
    NodeData {
        received: Received,
        data: NodeData,
    },
    /// A node's status.
    NodeStatus {
        received: Received,
        status: NodeStatus,
    },
    /// Any other radio frame addressed to the Span: another AM, an RSP_DATA with no reading, an
    /// RSP_STATUS too short, or the answer to SYNC.
    RadioFrame(Received),
    /// The Span restarted (its power-on notice, main.c:466-473): it holds the settings it stored.
    PowerOnReset,
    /// How a call ended; every call but `connect` ends with exactly one, in the order they were
    /// made. The text says what was done, or why not.
    RequestResult {
        request: SpanRequest,
        outcome: SpanOutcome,
        text: String,
    },
}

/// What one call produced: the bytes to write, one entry per write, and the events.
#[derive(Debug, Default)]
pub struct SpanOutput {
    pub writes: Vec<Vec<u8>>,
    pub events: Vec<SpanEvent>,
}

impl SpanOutput {
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.events.is_empty()
    }
}

/// What ends a frame once it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Awaits {
    /// The Span's DATA_RESPONSE of the same component and property (to a READ), or its ACK (to a
    /// WRITE).
    SpanReply,
    /// An RX_DATA from this node with one of these AMs.
    Node { node: u16, ams: [u8; 2] },
    /// The broadcast's sweep, this long.
    Sweep(u64),
    /// Nothing but the Span's refusal: done `SEND_REFUSAL_MS` after it is written without one.
    Nothing,
}

/// One frame of a call.
#[derive(Debug, Clone)]
struct Exchange {
    command: u8,
    component: u8,
    property: u8,
    payload: Vec<u8>,
    awaits: Awaits,
    retries: u32,
    /// A SYNC, stamped with the wall clock when sent rather than when queued.
    stamp_sync: bool,
}

impl Exchange {
    fn to_span(command: u8, component: u8, property: u8, payload: Vec<u8>) -> Self {
        Exchange {
            command,
            component,
            property,
            payload,
            awaits: Awaits::SpanReply,
            retries: RETRIES,
            stamp_sync: false,
        }
    }

    fn name(&self) -> String {
        let what = match (self.component, self.property) {
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => "VER".to_string(),
            (COMPONENT_RADIO_802154, PROPERTY_SETTINGS) => "SETTINGS".to_string(),
            (COMPONENT_RADIO_802154, PROPERTY_SPECTRUM_SCAN) => "SPECTRUM_SCAN".to_string(),
            (COMPONENT_RADIO_802154, radio::PROPERTY_SEND_RAW_CMD) => {
                let am = self.payload.get(2).copied().unwrap_or(0);
                let dest = u16::from_be_bytes([self.payload[0], self.payload[1]]);
                return format!("{} to {}", radio::am_text(am), address_text(dest));
            }
            (c, p) => format!("component 0x{:02X} property 0x{:02X}", c, p),
        };
        let command = if self.command == WRITE {
            "WRITE"
        } else {
            "READ"
        };
        format!("{} {}", command, what)
    }
}

/// What a message calls an address.
fn address_text(address: u16) -> String {
    if address == BROADCAST {
        "every node".to_string()
    } else {
        format!("node 0x{:04X}", address)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    Connect,
    Request(SpanRequest),
}

/// A call, from when it is made until its result.
struct Call {
    job: Job,
    exchanges: VecDeque<Exchange>,
    /// A settings write's settings, to compare with the read-back.
    settings: Option<RadioSettings>,
    /// The first failure, which ends it.
    failure: Option<(SpanOutcome, String)>,
    /// What a complete call reports.
    text: String,
}

impl Call {
    fn new(job: Job, exchanges: Vec<Exchange>) -> Self {
        Call {
            job,
            exchanges: exchanges.into(),
            settings: None,
            failure: None,
            text: String::new(),
        }
    }
}

pub struct SpanProtocol {
    state: State,
    version: Option<SpanVersion>,
    settings: Option<RadioSettings>,
    sweep_window_ticks: u16,
    sweep_highest_address: u16,
    calls: VecDeque<Call>,
    /// When the frame in flight ends: its timeout, or its sweep's end. None while none is.
    deadline: Option<u64>,
    /// The nodes that answered during the broadcast in flight.
    answered: BTreeSet<u16>,
    rx: Vec<u8>,
    dropped: usize,
    link_lost: bool,
}

impl Default for SpanProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl SpanProtocol {
    pub fn new() -> Self {
        SpanProtocol {
            state: State::Disconnected,
            version: None,
            settings: None,
            sweep_window_ticks: WINDOW_TICKS_NEUROLYNQ,
            sweep_highest_address: MAX_NODES_PER_SPAN,
            calls: VecDeque::new(),
            deadline: None,
            answered: BTreeSet::new(),
            rx: Vec::new(),
            dropped: 0,
            link_lost: false,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The Span's firmware, as `connect` read it; None before.
    pub fn version(&self) -> Option<SpanVersion> {
        self.version
    }

    /// The Span's radio settings as last read; None before `connect` reads them.
    pub fn settings(&self) -> Option<RadioSettings> {
        self.settings
    }

    /// The window and highest node address a broadcast's sweep is timed for (`set_sweep`).
    pub fn sweep(&self) -> (u16, u16) {
        (self.sweep_window_ticks, self.sweep_highest_address)
    }

    /// Times a broadcast's sweep for nodes up to `highest_address` answering in windows of
    /// `window_ticks` (`radio::sweep_ms`), as the Java host waits the trial's window times its
    /// highest device id (SpanComms.delayForShimmerResponse, Span.getMaxDeviceId). The window is
    /// the one the nodes hold, which the Span's own settings need not match: a Span set up by
    /// the desktop application keeps the firmware's 820 ticks while its nodes are given 131. By
    /// default `radio::WINDOW_TICKS_NEUROLYNQ` and `radio::MAX_NODES_PER_SPAN`: 200 ms. Takes
    /// effect from the next broadcast sent; sends nothing.
    pub fn set_sweep(&mut self, window_ticks: u16, highest_address: u16) {
        self.sweep_window_ticks = window_ticks;
        self.sweep_highest_address = highest_address;
    }

    /// When the host should next call `tick`, on the monotonic clock, or None if nothing is
    /// pending.
    pub fn next_deadline(&self) -> Option<u64> {
        self.deadline
    }

    // --- Calls from the host -------------------------------------------------------------------

    /// Call once the port is open: identifies the Span, as CommsProtocolWiredSpan.initialiseSpan
    /// does: READ VER, which must name a Span (`radio::SpanVersion::is_span`), then READ SETTINGS.
    /// Then SETTINGS, INITIALISED and READY; if either fails, an ERROR and FAILED. The Java host
    /// also reads MAC, which a Span answers with its settings' first six bytes rather than a MAC
    /// (main.c:427-435), and then moves the Span to the next channel and back to test it, which its
    /// own comment calls "probably overkill with new driver" (Span.java:347-349): neither is done
    /// here.
    pub fn connect(&mut self, now: Time) -> SpanOutput {
        let mut out = SpanOutput::default();
        if self.link_lost {
            out.events.push(SpanEvent::Error(
                "this link was lost; use a new SpanProtocol for a new connection".into(),
            ));
            return out;
        }
        if self.state != State::Disconnected {
            out.events.push(SpanEvent::Discarded(format!(
                "connect() not sent; called in state {:?}",
                self.state
            )));
            return out;
        }
        self.set_state(State::Connecting, &mut out);
        let call = Call::new(
            Job::Connect,
            vec![
                Exchange::to_span(READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_VER, Vec::new()),
                Exchange::to_span(READ, COMPONENT_RADIO_802154, PROPERTY_SETTINGS, Vec::new()),
            ],
        );
        self.queue(call, now, out)
    }

    /// The host lost the link. DISCONNECTED for good: every call not yet ended ends unfinished,
    /// and later bytes, ticks and calls are ignored.
    pub fn link_lost(&mut self, reason: &str, _now: Time) -> SpanOutput {
        let mut out = SpanOutput::default();
        if self.link_lost {
            return out;
        }
        self.end_all("the link was lost", &mut out);
        self.link_lost = true;
        self.rx.clear();
        out.events.push(SpanEvent::LinkLost(reason.into()));
        self.set_state(State::Disconnected, &mut out);
        out
    }

    /// Reads the Span's radio settings: READ SETTINGS. A SETTINGS, then the result.
    pub fn read_settings(&mut self, now: Time) -> SpanOutput {
        let read = Exchange::to_span(READ, COMPONENT_RADIO_802154, PROPERTY_SETTINGS, Vec::new());
        self.request(SpanRequest::ReadSettings, vec![read], None, now)
    }

    /// Writes the Span's radio settings, which it applies at once and stores (main.c:339-362):
    /// WRITE SETTINGS, then READ SETTINGS, which must read back what was written, as
    /// SpanComms.setRadioConfig checks (didRadioSettingsSetCorrectly); otherwise NOT_APPLIED. A
    /// SETTINGS of what was read back, then the result. A channel outside 11 to 26 is not sent.
    /// The Span's own address is the one frames must be addressed to for it to pass them on as
    /// events; the Java host keeps it 0x0000 (Span.java:83).
    pub fn write_settings(&mut self, settings: RadioSettings, now: Time) -> SpanOutput {
        if !radio::is_valid_channel(settings.channel) {
            let why = format!(
                "channel {} is not a 2.4 GHz 802.15.4 channel ({} to {})",
                settings.channel,
                radio::CHANNEL_MIN,
                radio::CHANNEL_MAX
            );
            return self.not_sent(SpanRequest::WriteSettings, why);
        }
        let exchanges = vec![
            Exchange::to_span(
                WRITE,
                COMPONENT_RADIO_802154,
                PROPERTY_SETTINGS,
                settings.bytes().to_vec(),
            ),
            Exchange::to_span(READ, COMPONENT_RADIO_802154, PROPERTY_SETTINGS, Vec::new()),
        ];
        self.request(SpanRequest::WriteSettings, exchanges, Some(settings), now)
    }

    /// Measures the RSSI across the band: READ SPECTRUM_SCAN, whose reply's first 86 bytes are
    /// kept (SpanComms.processSpectrumAnalyserResponse). The Span stops receiving while it scans
    /// (main.c:450-465). A SPECTRUM, then the result.
    pub fn spectrum_scan(&mut self, now: Time) -> SpanOutput {
        let scan = Exchange::to_span(
            READ,
            COMPONENT_RADIO_802154,
            PROPERTY_SPECTRUM_SCAN,
            Vec::new(),
        );
        self.request(SpanRequest::SpectrumScan, vec![scan], None, now)
    }

    /// Sends any radio payload (AM id first) to `destination`: SEND_RAW_CMD. To one node it ends
    /// `SEND_REFUSAL_MS` after it is written, or sooner with the Span's refusal; to every node,
    /// once the sweep is over. A payload that is empty or longer than `radio::MAX_RADIO_PAYLOAD` is
    /// not sent.
    pub fn send(&mut self, destination: u16, payload: &[u8], now: Time) -> SpanOutput {
        self.radio_command(SpanRequest::Send, destination, payload.to_vec(), None, now)
    }

    /// Asks for a reading: GET_DATA. A node answers RSP_DATA, or RSP_STATUS while it starts
    /// sensing, which an idle node does on its first GET_DATA (main.c:2955-2962).
    pub fn request_data(&mut self, destination: u16, now: Time) -> SpanOutput {
        let ams = [am::RSP_DATA, am::RSP_STATUS];
        self.radio_command(
            SpanRequest::RequestData,
            destination,
            radio::get_data(),
            Some(ams),
            now,
        )
    }

    /// Asks for a status: GET_STATUS, answered RSP_STATUS.
    pub fn request_status(&mut self, destination: u16, now: Time) -> SpanOutput {
        let ams = [am::RSP_STATUS, am::RSP_STATUS];
        let payload = radio::get_status();
        self.radio_command(
            SpanRequest::RequestStatus,
            destination,
            payload,
            Some(ams),
            now,
        )
    }

    /// Starts recording session `session`: STARTSTOP, answered RSP_STATUS. Session 0 is not sent:
    /// a node takes it as no session and starts nothing (main.c:3013-3016).
    pub fn start_recording(&mut self, destination: u16, session: u16, now: Time) -> SpanOutput {
        if session == 0 {
            let why = "session 0 starts nothing on a node; sessions are 1 to 65535".to_string();
            return self.not_sent(SpanRequest::StartRecording, why);
        }
        let ams = Some([am::RSP_STATUS, am::RSP_STATUS]);
        let payload = radio::start_recording(session);
        self.radio_command(SpanRequest::StartRecording, destination, payload, ams, now)
    }

    /// Stops recording, leaving the node sensing: STARTSTOP, answered RSP_STATUS.
    pub fn stop_recording(&mut self, destination: u16, now: Time) -> SpanOutput {
        let ams = Some([am::RSP_STATUS, am::RSP_STATUS]);
        let payload = radio::stop(radio::STOP_RECORDING);
        self.radio_command(SpanRequest::StopRecording, destination, payload, ams, now)
    }

    /// Stops sensing, recording and streaming: STARTSTOP, answered RSP_STATUS
    /// (SpanComms.stopSdLoggingAll).
    pub fn stop_all(&mut self, destination: u16, now: Time) -> SpanOutput {
        let ams = Some([am::RSP_STATUS, am::RSP_STATUS]);
        let payload = radio::stop(radio::STOP_ALL);
        self.radio_command(SpanRequest::StopAll, destination, payload, ams, now)
    }

    /// A test command (`radio::test`), with `led` after `radio::test::SET_LED`: TEST_COMMAND,
    /// answered RSP_STATUS. A sub-command other than 1 to 5 is not sent.
    pub fn test_command(&mut self, destination: u16, sub: u8, led: u8, now: Time) -> SpanOutput {
        if !(radio::test::SD_AND_LED_START..=radio::test::SET_LED).contains(&sub) {
            let why = format!("test command {} is not one a node takes (1 to 5)", sub);
            return self.not_sent(SpanRequest::TestCommand, why);
        }
        let ams = Some([am::RSP_STATUS, am::RSP_STATUS]);
        let payload = radio::test_command(sub, led);
        self.radio_command(SpanRequest::TestCommand, destination, payload, ams, now)
    }

    /// Sends the host's time: SYNC, stamped with the wall clock when sent, not when called
    /// (SpanComms.java:274-278 stamps it as it takes the instruction). A node answers only while
    /// recording with time sync on (main.c:3088-3113), so a SYNC to one node that is not ends
    /// UNANSWERED.
    pub fn sync(&mut self, destination: u16, now: Time) -> SpanOutput {
        let ams = Some([am::SYNC, am::SYNC]);
        let payload = radio::sync(now.wall_ms);
        self.radio_command(SpanRequest::Sync, destination, payload, ams, now)
    }

    /// Bytes received from the Span, in the order they arrived, however the reads cut them: cut
    /// into frames as the dock protocol cuts them (`dock`).
    pub fn receive(&mut self, data: &[u8], now: Time) -> SpanOutput {
        let mut out = SpanOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        self.rx.extend_from_slice(data);
        let mut at = 0;
        while at < self.rx.len() && self.state != State::Failed {
            match frame::front(&self.rx[at..]) {
                Front::Partial => break,
                Front::Junk | Front::Damaged => {
                    at += 1;
                    self.dropped += 1;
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
        self.report_dropped(&mut out);
        out
    }

    /// Ends a request whose time is up: a reply not come (sent again while it has retries), a
    /// node's answer not come, or a broadcast's sweep over.
    pub fn tick(&mut self, now: Time) -> SpanOutput {
        let mut out = SpanOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        if self.deadline.is_some_and(|d| now.monotonic_ms >= d) {
            let Some(exchange) = self.in_flight().cloned() else {
                self.deadline = None;
                return out;
            };
            self.deadline = None;
            match exchange.awaits {
                Awaits::Sweep(ms) => {
                    let answered = std::mem::take(&mut self.answered);
                    let text = format!(
                        "to every node; {} node(s) answered within the {} ms sweep",
                        answered.len(),
                        ms
                    );
                    self.exchange_done(text, now, &mut out);
                }
                Awaits::Nothing => {
                    let am = exchange.payload.get(2).copied().unwrap_or(0);
                    let dest = u16::from_be_bytes([exchange.payload[0], exchange.payload[1]]);
                    let text = format!("{} sent to {}", radio::am_text(am), address_text(dest));
                    self.exchange_done(text, now, &mut out);
                }
                Awaits::Node { node, .. } => {
                    let why = format!(
                        "{} did not answer within {} ms",
                        address_text(node),
                        REPLY_TIMEOUT_MS
                    );
                    self.fail_exchange(SpanOutcome::Unanswered, why, now, &mut out);
                }
                _ => {
                    let why = format!(
                        "no reply to {} within {} ms",
                        exchange.name(),
                        REPLY_TIMEOUT_MS
                    );
                    self.fail_exchange(SpanOutcome::Unanswered, why, now, &mut out);
                }
            }
        }
        out
    }

    // --- Calls and their frames ----------------------------------------------------------------

    /// A call not sent, which ends NOT_SENT: at once if no call is under way, and otherwise in
    /// its turn, as a call with nothing to send, so that results stay in the order made.
    fn not_sent(&mut self, request: SpanRequest, why: String) -> SpanOutput {
        let mut out = SpanOutput::default();
        if self.link_lost {
            return out;
        }
        let why = format!("not sent; {}", why);
        if self.state == State::Ready && !self.calls.is_empty() {
            let mut call = Call::new(Job::Request(request), Vec::new());
            call.failure = Some((SpanOutcome::NotSent, why));
            self.calls.push_back(call);
            return out;
        }
        out.events.push(SpanEvent::RequestResult {
            request,
            outcome: SpanOutcome::NotSent,
            text: format!("{}: {}", request.what(), why),
        });
        out
    }

    fn request(
        &mut self,
        request: SpanRequest,
        exchanges: Vec<Exchange>,
        settings: Option<RadioSettings>,
        now: Time,
    ) -> SpanOutput {
        if self.link_lost {
            return SpanOutput::default();
        }
        if self.state != State::Ready {
            let why = format!("called in state {:?}", self.state);
            return self.not_sent(request, why);
        }
        let mut call = Call::new(Job::Request(request), exchanges);
        call.settings = settings;
        self.queue(call, now, SpanOutput::default())
    }

    /// A SEND_RAW_CMD call: `ams` are the AMs a node's answer may carry, or None for `send`.
    fn radio_command(
        &mut self,
        request: SpanRequest,
        destination: u16,
        payload: Vec<u8>,
        ams: Option<[u8; 2]>,
        now: Time,
    ) -> SpanOutput {
        if payload.is_empty() || payload.len() > MAX_RADIO_PAYLOAD {
            let why = format!(
                "a radio payload of {} byte(s); a Span sends 1 to {}",
                payload.len(),
                MAX_RADIO_PAYLOAD
            );
            return self.not_sent(request, why);
        }
        if destination == SPAN_ADDRESS {
            let why = "0x0000 is the Span's own address, not a node's".to_string();
            return self.not_sent(request, why);
        }
        let awaits = match (destination, ams) {
            (BROADCAST, _) => Awaits::Sweep(0),
            (node, Some(ams)) => Awaits::Node { node, ams },
            (_, None) => Awaits::Nothing,
        };
        let mut data = destination.to_be_bytes().to_vec();
        data.extend_from_slice(&payload);
        let exchange = Exchange {
            command: WRITE,
            component: COMPONENT_RADIO_802154,
            property: radio::PROPERTY_SEND_RAW_CMD,
            payload: data,
            awaits,
            retries: 0,
            stamp_sync: request == SpanRequest::Sync,
        };
        self.request(request, vec![exchange], None, now)
    }

    fn queue(&mut self, call: Call, now: Time, mut out: SpanOutput) -> SpanOutput {
        self.calls.push_back(call);
        self.send_next(now, &mut out);
        out
    }

    fn in_flight(&self) -> Option<&Exchange> {
        self.deadline?;
        self.calls.front().and_then(|c| c.exchanges.front())
    }

    /// Sends the served call's next frame, or ends the call when it has none, and so on until a
    /// frame is in flight or no call waits.
    fn send_next(&mut self, now: Time, out: &mut SpanOutput) {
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
            if exchange.stamp_sync {
                let mut data = exchange.payload[..2].to_vec();
                data.extend_from_slice(&radio::sync(now.wall_ms));
                exchange.payload = data;
            }
            let frame = request_frame(
                exchange.command,
                exchange.component,
                exchange.property,
                &exchange.payload,
            );
            out.writes.push(frame);
            match exchange.awaits {
                Awaits::Nothing => self.deadline = Some(now.monotonic_ms + SEND_REFUSAL_MS),
                Awaits::Sweep(_) => {
                    let ms = radio::sweep_ms(self.sweep_window_ticks, self.sweep_highest_address);
                    exchange.awaits = Awaits::Sweep(ms);
                    self.answered.clear();
                    self.deadline = Some(now.monotonic_ms + ms);
                }
                _ => self.deadline = Some(now.monotonic_ms + REPLY_TIMEOUT_MS),
            }
            return;
        }
    }

    /// A frame from the Span. RX_DATA and the power-on notice are taken whenever they come; any
    /// frame may end the request in flight. False for one that is neither, which is dropped.
    fn take_frame(&mut self, frame: Frame, now: Time, out: &mut SpanOutput) -> bool {
        if frame.command == DATA_RESPONSE
            && frame.component == COMPONENT_RADIO_802154
            && frame.property == PROPERTY_RX_DATA
        {
            self.take_radio_frame(&frame.payload, now, out);
            return true;
        }
        if frame.command == DATA_RESPONSE
            && frame.component == COMPONENT_MAIN_PROCESSOR
            && frame.property == PROPERTY_POR
        {
            out.events.push(SpanEvent::PowerOnReset);
            return true;
        }
        let Some(exchange) = self.in_flight() else {
            return false;
        };
        if let Some(outcome) = SpanOutcome::of_error_reply(frame.command) {
            let why = format!("{}: {}", exchange.name(), outcome.text());
            self.fail_exchange(outcome, why, now, out);
            return true;
        }
        if exchange.awaits != Awaits::SpanReply {
            return false;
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
            self.span_reply(&frame.payload, now, out);
        }
        answers
    }

    /// An RX_DATA: its event, and the end of the request it answers.
    fn take_radio_frame(&mut self, payload: &[u8], now: Time, out: &mut SpanOutput) {
        let Some(frame) = RxFrame::parse(payload) else {
            out.events.push(SpanEvent::Discarded(format!(
                "an RX_DATA of {} byte(s) dropped: one holds two addresses, an AM id and the RSSI",
                payload.len()
            )));
            return;
        };
        let own = self.settings.map_or(SPAN_ADDRESS, |s| s.address);
        if frame.destination != own {
            out.events.push(SpanEvent::Discarded(format!(
                "a radio frame from 0x{:04X} to 0x{:04X} dropped: the Span is 0x{:04X}",
                frame.source, frame.destination, own
            )));
            return;
        }
        let (source, am_id) = (frame.source, frame.am);
        let received = Received { frame, at: now };
        let event = match am_id {
            am::RSP_DATA => match NodeData::parse(&received.frame.data) {
                Some(data) => SpanEvent::NodeData { received, data },
                None => SpanEvent::RadioFrame(received),
            },
            am::RSP_STATUS => match NodeStatus::parse(&received.frame.data) {
                Some(status) => SpanEvent::NodeStatus { received, status },
                None => SpanEvent::RadioFrame(received),
            },
            _ => SpanEvent::RadioFrame(received),
        };
        out.events.push(event);
        match self.in_flight().map(|e| e.awaits) {
            Some(Awaits::Sweep(_)) => {
                self.answered.insert(source);
            }
            Some(Awaits::Node { node, ams }) if node == source && ams.contains(&am_id) => {
                let text = format!("{} answered {}", address_text(node), radio::am_text(am_id));
                self.exchange_done(text, now, out);
            }
            _ => {}
        }
    }

    /// The Span's reply to the frame in flight: taken in, and the next frame sent.
    fn span_reply(&mut self, payload: &[u8], now: Time, out: &mut SpanOutput) {
        let exchange = self.in_flight().cloned().expect("a frame in flight");
        let taken = match (exchange.command, exchange.component, exchange.property) {
            (READ, COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => match SpanVersion::parse(payload) {
                None => Err(format!("a version of {} byte(s), not 7", payload.len())),
                Some(v) if !v.is_span() => {
                    // Not malformed, and not worth asking again: the wrong device.
                    let why = format!(
                        "connect: hardware {} with firmware id {} (version {}) is not a Span \
                         (hardware {}, firmware id {})",
                        v.hardware,
                        v.firmware_id,
                        v.text(),
                        radio::SPAN_HARDWARE,
                        radio::SPAN_FIRMWARE_ID
                    );
                    self.deadline = None;
                    self.failed(why, out);
                    return;
                }
                Some(v) => {
                    self.version = Some(v);
                    Ok(String::new())
                }
            },
            (READ, COMPONENT_RADIO_802154, PROPERTY_SETTINGS) => {
                match RadioSettings::parse(payload) {
                    None => Err(format!("settings of {} byte(s), not 7", payload.len())),
                    Some(s) => {
                        self.settings = Some(s);
                        out.events.push(SpanEvent::Settings(s));
                        Ok(s.text())
                    }
                }
            }
            (READ, COMPONENT_RADIO_802154, PROPERTY_SPECTRUM_SCAN) => {
                match radio::spectrum_dbm(payload) {
                    None => Err(format!(
                        "a spectrum of {} point(s), not {}",
                        payload.len(),
                        SPECTRUM_POINTS
                    )),
                    Some(points) => {
                        let text = format!("{} points from 2400 MHz", points.len());
                        out.events.push(SpanEvent::Spectrum(points));
                        Ok(text)
                    }
                }
            }
            _ => Ok(String::new()),
        };
        match taken {
            Ok(text) => self.exchange_done(text, now, out),
            Err(why) => {
                let why = format!("the reply to {}: {}", exchange.name(), why);
                self.fail_exchange(SpanOutcome::MalformedReply, why, now, out);
            }
        }
    }

    /// The frame in flight is done: the call keeps what it says, and its next frame is sent.
    fn exchange_done(&mut self, text: String, now: Time, out: &mut SpanOutput) {
        self.deadline = None;
        if let Some(call) = self.calls.front_mut() {
            call.exchanges.pop_front();
            if !text.is_empty() {
                call.text = text;
            }
        }
        self.send_next(now, out);
    }

    /// The frame in flight failed: sent again if it has retries left, else its call fails.
    fn fail_exchange(
        &mut self,
        outcome: SpanOutcome,
        why: String,
        now: Time,
        out: &mut SpanOutput,
    ) {
        self.deadline = None;
        let Some(call) = self.calls.front_mut() else {
            return;
        };
        let Some(exchange) = call.exchanges.front_mut() else {
            return;
        };
        if exchange.retries > 0 {
            exchange.retries -= 1;
            out.events
                .push(SpanEvent::Discarded(format!("{}; asking again", why)));
            self.send_next(now, out);
            return;
        }
        if call.job == Job::Connect {
            self.failed(format!("connect: {}", why), out);
            return;
        }
        call.exchanges.clear();
        call.failure.get_or_insert((outcome, why));
        self.send_next(now, out);
    }

    /// A call has no frames left: its result, or for `connect`, READY.
    fn finish(&mut self, call: Call, out: &mut SpanOutput) {
        let request = match call.job {
            Job::Connect => {
                let (Some(v), Some(s)) = (self.version, self.settings) else {
                    return;
                };
                out.events.push(SpanEvent::Initialised(format!(
                    "Span, firmware {}, {}",
                    v.text(),
                    s.text()
                )));
                self.set_state(State::Ready, out);
                return;
            }
            Job::Request(request) => request,
        };
        let (outcome, text) = match call.failure {
            Some((outcome, why)) => (outcome, format!("{}: {}", request.what(), why)),
            None => match (request, call.settings, self.settings) {
                (SpanRequest::WriteSettings, Some(written), Some(read)) if written != read => (
                    SpanOutcome::NotApplied,
                    format!(
                        "{}: wrote {} but read back {}",
                        request.what(),
                        written.text(),
                        read.text()
                    ),
                ),
                _ => (
                    SpanOutcome::Complete,
                    if call.text.is_empty() {
                        format!("{}: complete", request.what())
                    } else {
                        format!("{}: {}", request.what(), call.text)
                    },
                ),
            },
        };
        out.events.push(SpanEvent::RequestResult {
            request,
            outcome,
            text,
        });
    }

    fn end_all(&mut self, why: &str, out: &mut SpanOutput) {
        self.deadline = None;
        for call in std::mem::take(&mut self.calls) {
            if let Job::Request(request) = call.job {
                // A call not sent, waiting its turn, still ends NOT_SENT.
                let (outcome, text) = match call.failure {
                    Some((SpanOutcome::NotSent, not_sent)) => (
                        SpanOutcome::NotSent,
                        format!("{}: {}", request.what(), not_sent),
                    ),
                    _ => (
                        SpanOutcome::Unfinished,
                        format!("{}: not finished; {}", request.what(), why),
                    ),
                };
                out.events.push(SpanEvent::RequestResult {
                    request,
                    outcome,
                    text,
                });
            }
        }
    }

    fn report_dropped(&mut self, out: &mut SpanOutput) {
        if self.dropped > 0 {
            out.events.push(SpanEvent::Discarded(format!(
                "{} unexpected byte(s) dropped",
                self.dropped
            )));
            self.dropped = 0;
        }
    }

    fn set_state(&mut self, state: State, out: &mut SpanOutput) {
        if self.state != state {
            self.state = state;
            out.events.push(SpanEvent::StateChanged(state));
        }
    }

    /// The protocol failed: every call not yet ended ends, then the ERROR, and FAILED.
    fn failed(&mut self, why: String, out: &mut SpanOutput) {
        self.end_all(&why, out);
        out.events.push(SpanEvent::Error(why));
        self.set_state(State::Failed, out);
    }
}
