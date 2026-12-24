//! A Verisense over one link, from its bootstrap to its end: which request goes out when, what
//! answers it, how long to wait, and what the host is told. No I/O and no clock, as
//! `LogAndStreamProtocol`: each call takes the monotonic time and returns the writes to make, in
//! order, and the events; the host calls `tick` at `next_deadline`.
//!
//! The Java driver (`VerisenseProtocolByteCommunication`) is the reference for the logged data's
//! transfer; where it leaves the host the choice (how long to wait, what a lost ACK does, when to
//! retry a connection), each item's doc gives the choice made. The behaviour:
//!
//! - **The bootstrap** (`connect`): the production configuration read, then the operational one.
//!   An operational configuration that is not valid is taken for an erased one when the production
//!   configuration is erased too, as it is on a unit never provisioned; otherwise the bootstrap
//!   fails. Each read waits `REQUEST_TIMEOUT_MS`; a reply of another property fails it too.
//!   `ConnectRetry` says whether the host tries again.
//! - **Streaming**: the start waits `SENSORS_START_TIMEOUT_MS` for its ACK, which the firmware
//!   sends once the sensors are up. The stop does not: at a high rate its ACK can be lost, or
//!   buried in the stream's tail, so the stop is written with response (reliable at the ATT layer)
//!   and the session is READY again at once. Stream payloads after it are discarded.
//! - **The operational configuration's write**: the firmware's comms interlock, and Bluetooth kept
//!   on for firmware that cannot be reached over USB with it off (DEV-1096), applied to the bytes
//!   written, with the version the device reported; a write that would turn Bluetooth off when
//!   none is known reads the production configuration first. A write that keeps Bluetooth on reads
//!   nothing. Its ACK is waited for `SENSORS_START_TIMEOUT_MS`: the firmware applies the new
//!   settings to the sensors before it sends it.
//! - **The logged data's transfer** (`sync`): each data response's CRC checked; one that passes
//!   handed over (its whole payload, as the Java writes it to its file) and acknowledged, one that
//!   fails refused; a repeat of the last index taken (its ACK lost) acknowledged again but not
//!   handed over twice. The device's ACK of DATA ends it. Nothing for `DATA_TIMEOUT_MS` asks again:
//!   the read, before any reply, else a refusal. Five refusals in a row end it, not complete.
//! - **The calibration blob** (`read_calibration`, `write_calibration`; firmware v2.00.004 on):
//!   the read is one response, the whole blob in as many notifications as the link needs, waited
//!   for `CALIBRATION_READ_TIMEOUT_MS`, and given as its bytes and as the blob they read as. The
//!   write goes a chunk at a time (`message::write_calibration`), each sent once the one before is
//!   ACKed, each waited for `REQUEST_TIMEOUT_MS`; a NACK or a chunk unanswered ends it, the chunks
//!   after it not sent, and the device holds a part-written blob until it is written again or the
//!   device restarts (asm_calibration.c, AsmCalib_ramWrite). The read checks no version first:
//!   firmware before v2.00.004 NACKs it, and the result says so. The write is refused unsent unless
//!   the device reports v2.00.006 or later (`calibration::FIRMWARE_BLOB_WRITABLE`), the first
//!   firmware that supports it.
//! - **The MAX86xxx PPG LED test** (`max86xxx_led_test`): started or stopped, its ACK waited for
//!   `REQUEST_TIMEOUT_MS`. A NACK, no reply or the link lost ends it with a `PpgLedTestFailure`,
//!   the board the production configuration gives deciding what a NACK means (`ppg_led_test`).
//!
//! - **The debug commands** (`debug_command`, a `DebugCommand`): each written, then its ACK
//!   waited for `REQUEST_TIMEOUT_MS`, or for the two that are answered, the reply: the payload
//!   CRC check's bank indexes, and the test lookup table. A NACK ends it refused, saying what the
//!   firmware refuses it for. The system reset is complete on its ACK: the device resets when the
//!   link next closes.
//!
//! - **The factory test report** (`run_factory_test_report`; `factory_test_run` has its rules):
//!   test mode 0xFE written, its ACK waited for `REQUEST_TIMEOUT_MS`, then every byte the report's
//!   text, however the link cuts it, until the end of its `TEST END` line. It is given up when
//!   the link has been quiet for the quiet period, counted from the last bytes received, never
//!   from the start; the device is then told to stop (test mode 0x00), and what it still sends is
//!   swallowed before the result is given.
//!
//! These last four are operations: their events are `Output::operations`, apart from `events`,
//! and each ends with one `OperationEvent::Result`. They run from READY, one request at a time as
//! the others do, and leave the state as it was.
//!
//! - **The queries** (`query`, a `Query`): a request the device answers at once, a read of its
//!   state or its clock set. The status (STATUS, its battery measured once a connection, and
//!   STATUS2, measured afresh), the clock read and set, and the BLE link's parameters read and its
//!   optimisation asked for (from firmware v1.04.023, refused unsent before it or when the
//!   firmware is not known). Each is written, then its reply waited for `REQUEST_TIMEOUT_MS`; a
//!   NACK of its property ends it refused. Its end is one `QueryResult` in `Output::queries`, with
//!   the reply's payload for `payloads` to read. They run from READY, as the operations do, and
//!   leave the state as it was.

use super::calibration::{self, CalibrationBlob};
use super::factory_test_run::{Phase, ReportRun, REPORT_MAX_BYTES};
use super::message::{self, Command, Message, MessageAssembler, Property, Received};
use super::operational_config::{
    bluetooth_enabled, enforce_bluetooth_off_guard, enforce_comms_interlock,
};
use super::payloads::{
    payload_crc_error_bank_indexes, BleLinkParameters, ProductionConfig, StatusPayload,
    TimePayload, VALID_CONFIG_BYTE,
};
use super::ppg_led_test::{self, PpgLedTestFailure};
use super::FirmwareVersion;
use crate::common::factory_test::FactoryTestOutcome;

/// How long a request waits for its reply.
pub const REQUEST_TIMEOUT_MS: u64 = 3000;
/// How long the stream's start and the operational configuration's write wait for their ACK. The
/// firmware queues it behind the sensors' start (main.c runs TASK_CONFIG_OPER_PARSE and
/// TASK_CONFIG_OPER_WRITE before TASK_SEND_RESPONSE), so it comes once they are up. Measured from
/// the start's request to its ACK on v2.02.000: 0.39 s on an SR61-6 with its IMU on; on an
/// SR68-10, whose algorithm hub takes most of it, 2.7 s, and 3.1 s with its IMU on as well. A
/// session of the firmware's own PPG before it makes that 3.7 s, for either request (DEV-1784).
pub const SENSORS_START_TIMEOUT_MS: u64 = 10_000;
/// How long the calibration's read waits for the whole blob, a kilobyte that can take many
/// notifications.
pub const CALIBRATION_READ_TIMEOUT_MS: u64 = 8000;
/// The most bank indexes the payload CRC check's reply holds: the firmware stops looking after
/// this many (main.c passes `sizeof` of an expression as `checkForCrcFailsInPayloads`'s
/// `maxResultsToFind`, 4 on the nRF52), so a reply this long may leave more out.
pub const PAYLOAD_CRC_CHECK_MOST: usize = 4;
/// How long the logged data's transfer waits for the next data response before asking again.
pub const DATA_TIMEOUT_MS: u64 = 5000;
/// Refusals in a row that end the transfer.
pub const NACKS_IN_A_ROW: u32 = 5;
/// The retries `ConnectRetry` makes by default.
pub const CONNECT_RETRIES: u32 = 2;

/// A write to make: with response (acknowledged at the ATT layer) for the stop of a stream, else
/// without.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub bytes: Vec<u8>,
    pub with_response: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Disconnected,
    Bootstrapping,
    Ready,
    Streaming,
    Syncing,
    Failed,
}

/// What a request was, for its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    StartStreaming,
    StopStreaming,
    WriteOperationalConfig,
}

/// Why the session failed, for `ConnectRetry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A reply did not come in its time.
    Timeout,
    /// The link went.
    LinkLost,
    /// A reply of another property than the request's.
    UnexpectedReply,
    /// The device's answer was not one the session can go on from.
    Refused,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State(State),
    /// The bootstrap's end: the device's production configuration (None if erased) and its
    /// operational configuration (None if erased).
    Ready {
        production: Option<ProductionConfig>,
        operational: Option<Vec<u8>>,
    },
    /// A request's end.
    Result {
        request: Request,
        complete: bool,
        message: String,
    },
    /// A stream payload, as the device sent it.
    StreamPayload(Vec<u8>),
    /// A data response taken in the transfer: its index, and its whole payload.
    SyncPayload {
        index: u16,
        payload: Vec<u8>,
    },
    /// The transfer's end.
    SyncResult {
        complete: bool,
        payloads: u32,
        message: String,
    },
    Discarded(String),
    /// The session cannot go on.
    Error {
        cause: Cause,
        message: String,
    },
}

/// A debug command the session sends and waits for (`message`'s builder of the same name says
/// what each does on the device).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugCommand {
    /// `message::write_led_test`: the status LED at the index lit, 0xFF all off.
    LedTest(u8),
    /// `message::write_power_profiler`: run once the link closes.
    PowerProfiler,
    /// `message::write_system_reset`: the device resets when the link next closes.
    SystemReset,
    /// `message::write_ic_power_consumption_test`.
    IcPowerConsumptionTest { loops: u16, stage_interval_ms: u16 },
    /// `message::write_delete_all_bonds`: every bonded host must pair again.
    DeleteAllBonds,
    /// `message::write_erase_flash_lookup_table`, which the firmware refuses.
    EraseFlashLookupTable,
    /// `message::write_erase_long_term_flash`, which the firmware refuses.
    EraseLongTermFlash,
    /// `message::write_erase_short_term_flash_1`, which the firmware refuses.
    EraseShortTermFlash1,
    /// `message::write_erase_short_term_flash_2`, which the firmware refuses.
    EraseShortTermFlash2,
    /// `message::write_load_test_lookup_table`: erases all the logged data; answered with the
    /// lookup table. Current firmware is built without it and refuses it. One built with it sends
    /// the reply's header without its table (main.c clears the command before the reply's task
    /// runs), so the wait ends at its deadline, unanswered.
    LoadTestLookupTable,
    /// `message::read_payload_crc_errors`: answered with the bank indexes that fail.
    CheckPayloadCrcErrors,
}

impl DebugCommand {
    /// Its request.
    pub fn request(self) -> Vec<u8> {
        match self {
            DebugCommand::LedTest(index) => message::write_led_test(index),
            DebugCommand::PowerProfiler => message::write_power_profiler(),
            DebugCommand::SystemReset => message::write_system_reset(),
            DebugCommand::IcPowerConsumptionTest {
                loops,
                stage_interval_ms,
            } => message::write_ic_power_consumption_test(loops, stage_interval_ms),
            DebugCommand::DeleteAllBonds => message::write_delete_all_bonds(),
            DebugCommand::EraseFlashLookupTable => message::write_erase_flash_lookup_table(),
            DebugCommand::EraseLongTermFlash => message::write_erase_long_term_flash(),
            DebugCommand::EraseShortTermFlash1 => message::write_erase_short_term_flash_1(),
            DebugCommand::EraseShortTermFlash2 => message::write_erase_short_term_flash_2(),
            DebugCommand::LoadTestLookupTable => message::write_load_test_lookup_table(),
            DebugCommand::CheckPayloadCrcErrors => message::read_payload_crc_errors(),
        }
    }

    /// Whether the device answers it with an FW_DEBUG response rather than an ACK.
    pub fn is_answered(self) -> bool {
        matches!(
            self,
            DebugCommand::LoadTestLookupTable | DebugCommand::CheckPayloadCrcErrors
        )
    }

    /// Its name, as hosts and traces give it.
    pub fn name(self) -> &'static str {
        match self {
            DebugCommand::LedTest(_) => "led_test",
            DebugCommand::PowerProfiler => "power_profiler",
            DebugCommand::SystemReset => "system_reset",
            DebugCommand::IcPowerConsumptionTest { .. } => "ic_power_consumption_test",
            DebugCommand::DeleteAllBonds => "delete_all_bonds",
            DebugCommand::EraseFlashLookupTable => "erase_flash_lookup_table",
            DebugCommand::EraseLongTermFlash => "erase_long_term_flash",
            DebugCommand::EraseShortTermFlash1 => "erase_short_term_flash_1",
            DebugCommand::EraseShortTermFlash2 => "erase_short_term_flash_2",
            DebugCommand::LoadTestLookupTable => "load_test_lookup_table",
            DebugCommand::CheckPayloadCrcErrors => "check_payload_crc_errors",
        }
    }

    /// What its ACK, or its reply, means.
    fn done(self) -> &'static str {
        match self {
            DebugCommand::LedTest(0xFF) => "the status LEDs turned off",
            DebugCommand::LedTest(_) => "the status LED lit, the others off",
            DebugCommand::PowerProfiler => "the power profiler runs once the link closes",
            DebugCommand::SystemReset => "the device resets when the link next closes",
            DebugCommand::IcPowerConsumptionTest { .. } => {
                "the ICs' power-consumption test started"
            }
            DebugCommand::DeleteAllBonds => {
                "the bonds are deleted once advertising stops; every bonded host must pair again"
            }
            DebugCommand::LoadTestLookupTable => {
                "the logged data erased and the test lookup table loaded"
            }
            _ => "done",
        }
    }

    /// Why the firmware refuses it.
    fn refused(self) -> &'static str {
        match self {
            DebugCommand::LedTest(_) => "the board has no status LEDs",
            DebugCommand::DeleteAllBonds => "a DFU request is pending in this connection",
            DebugCommand::EraseFlashLookupTable
            | DebugCommand::EraseLongTermFlash
            | DebugCommand::EraseShortTermFlash1
            | DebugCommand::EraseShortTermFlash2 => "the firmware does not run it",
            DebugCommand::LoadTestLookupTable => "firmware built without the test lookup table",
            _ => "firmware without it",
        }
    }
}

/// An operation a host asks for, for its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    ReadCalibration,
    WriteCalibration,
    /// The MAX86xxx PPG LED test started: its LEDs lit.
    StartPpgLedTest,
    /// The MAX86xxx PPG LED test stopped: its LEDs off.
    StopPpgLedTest,
    Debug(DebugCommand),
    /// The factory test report run (`run_factory_test_report`).
    FactoryTestReport,
}

/// What an operation gave.
#[derive(Debug, Clone, PartialEq)]
pub enum OperationEvent {
    /// Text of the factory test report, as it came: the next part of it, in order, however the
    /// link cut it.
    FactoryTestReportText(String),
    /// The factory test report's end: how it ended, and the report as far as it came, every
    /// `FactoryTestReportText` joined, for `factory_test_report::FactoryTestReport::parse`.
    /// Before the run's result, whose message says it in words.
    FactoryTestReport {
        outcome: FactoryTestOutcome,
        text: String,
    },
    /// The calibration read: the blob's bytes as the device sent them, and the blob they read as
    /// (None where they do not read as one, the result saying why). Before the read's result.
    Calibration {
        bytes: Vec<u8>,
        blob: Option<CalibrationBlob>,
    },
    /// The PPG LED test did not pass: why, and whether the board is known to have a MAX86xxx
    /// (`ppg_led_test::hardware_ppg_support`). Before the test's result, whose message says it in
    /// words.
    PpgLedTestFailed {
        failure: PpgLedTestFailure,
        hardware_ppg_support: Option<bool>,
    },
    /// An answered debug command's reply, as the device sent it: the test lookup table
    /// (`payloads::MemoryLookupTable` reads it), or the payload CRC check's. Before its result.
    DebugReply {
        command: DebugCommand,
        payload: Vec<u8>,
    },
    /// The payload CRC check's bank indexes, those whose payload fails its CRC; none if every one
    /// passes. At most `PAYLOAD_CRC_CHECK_MOST`, the firmware's limit, so a full list may leave
    /// some out. After its `DebugReply`, before its result.
    PayloadCrcErrors { bank_indexes: Vec<u16> },
    /// An operation's end.
    Result {
        operation: Operation,
        complete: bool,
        message: String,
    },
}

/// A request the device answers at once (`VerisenseSession::query`): a read of its state, or its
/// clock set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    /// STATUS (`message::read_status`): the battery as the device measured it once this
    /// connection, repeated on every later read (VERISENSE_COMMUNICATION_PROTOCOL.md 7.2).
    Status,
    /// STATUS2 (`message::read_status2`): the same status, the battery measured afresh.
    Status2,
    /// The device's clock (`message::read_time`).
    Time,
    /// Sets the device's clock (`message::write_time`) to this time, milliseconds since 1970 on
    /// the clock the host means the device to keep. ACKed; refused unsent before 1970.
    SetTime(i64),
    /// The BLE link's parameters (`message::read_ble_link_parameters`), from firmware v1.04.023.
    BleLinkParameters,
    /// Asks the device to speed the BLE link up (`message::write_ble_link_optimisation`), from
    /// firmware v1.04.023: answered with the link's parameters and what was asked for.
    BleLinkOptimisation,
}

impl Query {
    /// Its name, as hosts and traces give it.
    pub fn name(self) -> &'static str {
        match self {
            Query::Status => "status",
            Query::Status2 => "status2",
            Query::Time => "time",
            Query::SetTime(_) => "set_time",
            Query::BleLinkParameters => "ble_link_parameters",
            Query::BleLinkOptimisation => "ble_link_optimisation",
        }
    }

    /// Its request, or why it is not sent: the BLE link's two need the firmware the production
    /// configuration reports, from v1.04.023.
    fn request(self, firmware: Option<FirmwareVersion>) -> Result<Vec<u8>, String> {
        match self {
            Query::Status => Ok(message::read_status()),
            Query::Status2 => Ok(message::read_status2()),
            Query::Time => Ok(message::read_time()),
            Query::SetTime(time_ms) => message::write_time(time_ms),
            Query::BleLinkParameters => message::read_ble_link_parameters(firmware),
            Query::BleLinkOptimisation => message::write_ble_link_optimisation(firmware),
        }
    }

    /// The property it asks about, whose NACK refuses it.
    fn property(self) -> Property {
        match self {
            Query::Status => Property::Status,
            Query::Status2 => Property::Status2,
            Query::Time | Query::SetTime(_) => Property::Time,
            Query::BleLinkParameters | Query::BleLinkOptimisation => Property::FwDebug,
        }
    }

    /// The header of the message that answers it: a response of its property, or for the clock
    /// set, its ACK.
    fn reply(self) -> u8 {
        match self {
            Query::SetTime(_) => header(Command::Ack, Property::Time),
            q => header(Command::Response, q.property()),
        }
    }
}

/// A query's end (`Output::queries`): complete on its reply, with the reply's payload as the
/// device sent it, for `payloads` to read (`StatusPayload`, `TimePayload`, `BleLinkParameters`).
/// The payload is None for the clock set, which the device ACKs, and for a query not answered.
#[derive(Debug, Clone, PartialEq)]
pub struct QueryResult {
    pub query: Query,
    pub complete: bool,
    pub payload: Option<Vec<u8>>,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    pub writes: Vec<Write>,
    pub events: Vec<Event>,
    /// The operations' events (`read_calibration`, `write_calibration`, `max86xxx_led_test`,
    /// `debug_command`, `run_factory_test_report`).
    pub operations: Vec<OperationEvent>,
    /// The queries' ends (`query`).
    pub queries: Vec<QueryResult>,
}

/// What a reply is awaited for.
#[derive(Debug, Clone, PartialEq)]
enum Awaiting {
    Production,
    Operational,
    StreamStart,
    /// A factory test report, from its start until the link is handed back (`report`).
    FactoryTestReport,
    /// The production configuration, read for a write that would turn Bluetooth off.
    VersionFor(Vec<u8>, Vec<String>),
    ConfigWrite(Vec<u8>, Vec<String>),
    CalibrationRead,
    /// The write's requests, and the one whose ACK is awaited.
    CalibrationWrite(Vec<Vec<u8>>, usize),
    /// The LED test, started (true) or stopped.
    PpgLedTest(bool),
    Debug(DebugCommand),
    Query(Query),
}

#[derive(Debug, Clone)]
struct Transfer {
    /// The last index taken, whose repeat is acknowledged again but not handed over.
    last_index: Option<u16>,
    payloads: u32,
    nacks: u32,
    /// Any reply yet: before one, a timeout asks for the data again.
    replied: bool,
}

/// One Verisense on one link.
pub struct VerisenseSession {
    state: State,
    assembler: MessageAssembler,
    production: Option<ProductionConfig>,
    production_erased: bool,
    operational: Option<Vec<u8>>,
    awaiting: Option<Awaiting>,
    transfer: Option<Transfer>,
    report: Option<ReportRun>,
    deadline: Option<u64>,
}

impl Default for VerisenseSession {
    fn default() -> Self {
        Self::new()
    }
}

const fn header(command: Command, property: Property) -> u8 {
    command.mask() | property.mask()
}

const PRODUCTION: u8 = header(Command::Response, Property::ConfigProd);
const OPERATIONAL: u8 = header(Command::Response, Property::ConfigOper);
const OPERATIONAL_ACK: u8 = header(Command::Ack, Property::ConfigOper);
const STREAM: u8 = header(Command::Response, Property::Streaming);
const TEST_ACK: u8 = header(Command::Ack, Property::FwTest);
const STREAM_ACK: u8 = header(Command::Ack, Property::Streaming);
const CALIBRATION: u8 = header(Command::Response, Property::Calibration);
const CALIBRATION_ACK: u8 = header(Command::Ack, Property::Calibration);
const DEBUG_ACK: u8 = header(Command::Ack, Property::FwDebug);
const DEBUG_RESPONSE: u8 = header(Command::Response, Property::FwDebug);

impl VerisenseSession {
    pub fn new() -> Self {
        VerisenseSession {
            state: State::Disconnected,
            assembler: MessageAssembler::new(),
            production: None,
            production_erased: false,
            operational: None,
            awaiting: None,
            transfer: None,
            report: None,
            deadline: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The production configuration the device reported; None before, or if erased.
    pub fn production(&self) -> Option<&ProductionConfig> {
        self.production.as_ref()
    }

    /// The operational configuration as last read or written; None before, or if erased.
    pub fn operational(&self) -> Option<&[u8]> {
        self.operational.as_deref()
    }

    /// The firmware the device reported, if a production configuration was read and not erased.
    pub fn firmware(&self) -> Option<FirmwareVersion> {
        self.production.as_ref().map(|p| p.firmware)
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.deadline
    }

    /// The link is open: the bootstrap.
    pub fn connect(&mut self, now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Disconnected {
            return self.misuse("connect", out);
        }
        self.assembler.reset();
        self.set_state(State::Bootstrapping, &mut out);
        self.ask(
            message::read_production_config(),
            Awaiting::Production,
            now,
            &mut out,
        );
        out
    }

    /// Bytes from the link, in order, in chunks of any size.
    pub fn receive(&mut self, bytes: &[u8], now: u64) -> Output {
        let mut out = Output::default();
        if matches!(self.state, State::Disconnected | State::Failed) {
            return out;
        }
        let mut rest = bytes;
        while !rest.is_empty() && self.state != State::Failed {
            // A factory test report past its ACK: the bytes are its text, not messages.
            if self.report.as_ref().is_some_and(ReportRun::takes_bytes) {
                let taken = self.on_report_bytes(rest, now, &mut out);
                rest = &rest[taken..];
                continue;
            }
            // While a report's ACK is awaited, a byte at a time: what follows the ACK in the same
            // bytes is the report's.
            let n = if self.report.is_some() { 1 } else { rest.len() };
            let (messages, after) = rest.split_at(n);
            rest = after;
            for received in self.assembler.push(messages) {
                match received {
                    Received::Message(m) => self.on_message(m, now, &mut out),
                    Received::Dropped(n) => {
                        discard(&mut out, format!("{} bytes no message starts with", n))
                    }
                }
                if self.state == State::Failed {
                    break;
                }
            }
        }
        out
    }

    /// The deadline has come.
    pub fn tick(&mut self, now: u64) -> Output {
        let mut out = Output::default();
        if self.deadline.is_none_or(|d| now < d) {
            return out;
        }
        self.deadline = None;
        // A reply cut short is given up with its wait: left in, its bytes would be taken as the
        // start of the next reply.
        self.assembler.reset();
        if let Some(run) = self.report.as_ref() {
            match run.phase {
                Phase::Starting => {
                    // The ACK may be what was lost, and the report running: stopped all the same.
                    let why = format!(
                        "no ACK to the factory test report's start within {} ms; the device was \
                         told to stop",
                        REQUEST_TIMEOUT_MS
                    );
                    self.stop_report(FactoryTestOutcome::Unanswered, why, now, &mut out);
                }
                Phase::Reporting => {
                    let why = format!(
                        "not finished: no report data for {} ms; the device was told to stop",
                        run.quiet_ms()
                    );
                    self.stop_report(FactoryTestOutcome::Incomplete, why, now, &mut out);
                }
                Phase::Draining => self.end_report(None, &mut out),
            }
            return out;
        }
        if let Some(t) = self.transfer.as_mut() {
            if t.replied {
                self.refuse("nothing came for 5000 ms", now, &mut out);
            } else {
                // The read never answered: asked again.
                out.writes.push(plain(message::read_logged_data()));
                self.deadline = Some(now + DATA_TIMEOUT_MS);
            }
            return out;
        }
        match self.awaiting.take() {
            None => {}
            // A report's deadlines are its own, above.
            Some(Awaiting::FactoryTestReport) => {}
            Some(Awaiting::StreamStart) => {
                let why = format!(
                    "no ACK to the stream's start within {} ms",
                    SENSORS_START_TIMEOUT_MS
                );
                self.result(Request::StartStreaming, false, &why, &mut out);
            }
            Some(Awaiting::VersionFor(bytes, notes)) => {
                // The version could not be read: Bluetooth kept on, as for a version not known.
                self.write_config(bytes, notes, None, true, now, &mut out);
            }
            Some(Awaiting::ConfigWrite(..)) => {
                let why = format!(
                    "no ACK to the operational configuration's write within {} ms",
                    SENSORS_START_TIMEOUT_MS
                );
                self.result(Request::WriteOperationalConfig, false, &why, &mut out);
            }
            Some(Awaiting::CalibrationRead) => {
                let why = format!(
                    "no reply to the calibration's read within {} ms (firmware before v2.00.004 \
                     has no calibration blob)",
                    CALIBRATION_READ_TIMEOUT_MS
                );
                operation_result(Operation::ReadCalibration, false, why, &mut out);
            }
            Some(Awaiting::CalibrationWrite(chunks, at)) => {
                let why = format!(
                    "no ACK to chunk {} of {} within {} ms; the device holds a part-written blob \
                     until it is written again or restarts",
                    at + 1,
                    chunks.len(),
                    REQUEST_TIMEOUT_MS
                );
                operation_result(Operation::WriteCalibration, false, why, &mut out);
            }
            Some(Awaiting::PpgLedTest(start)) => {
                let why = format!("no reply within {} ms", REQUEST_TIMEOUT_MS);
                self.led_test_failed(start, PpgLedTestFailure::NoResponse, &why, &mut out);
            }
            Some(Awaiting::Debug(command)) => {
                let what = if command.is_answered() { "reply" } else { "ACK" };
                let why = format!("no {} within {} ms", what, REQUEST_TIMEOUT_MS);
                operation_result(Operation::Debug(command), false, why, &mut out);
            }
            Some(Awaiting::Query(query)) => {
                let what = if matches!(query, Query::SetTime(_)) {
                    "ACK"
                } else {
                    "reply"
                };
                let why = format!("no {} within {} ms", what, REQUEST_TIMEOUT_MS);
                query_result(query, false, None, why, &mut out);
            }
            Some(Awaiting::Production) | Some(Awaiting::Operational) => {
                let what = if self.production.is_none() && !self.production_erased {
                    "the production configuration"
                } else {
                    "the operational configuration"
                };
                let why = format!(
                    "request timeout: no reply to the read of {} within {} ms",
                    what, REQUEST_TIMEOUT_MS
                );
                self.fail(Cause::Timeout, why, &mut out);
            }
        }
        out
    }

    /// The link went, not at the session's asking.
    pub fn link_lost(&mut self, now: u64) -> Output {
        let _ = now;
        let mut out = Output::default();
        if matches!(self.state, State::Disconnected | State::Failed) {
            return out;
        }
        let bootstrapping = self.state == State::Bootstrapping;
        self.assembler.reset();
        self.end_pending("the link was lost", &mut out);
        if bootstrapping {
            self.fail(
                Cause::LinkLost,
                "the link was lost during the bootstrap".into(),
                &mut out,
            );
            return out;
        }
        self.deadline = None;
        self.set_state(State::Disconnected, &mut out);
        out
    }

    /// Starts the stream, from READY: its ACK makes it STREAMING.
    pub fn start_streaming(&mut self, now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("start_streaming", out);
        }
        self.ask(
            message::start_streaming(),
            Awaiting::StreamStart,
            now,
            &mut out,
        );
        self.deadline = Some(now + SENSORS_START_TIMEOUT_MS);
        out
    }

    /// Stops the stream: written with response, and READY at once, its ACK not waited for.
    pub fn stop_streaming(&mut self, now: u64) -> Output {
        let _ = now;
        let mut out = Output::default();
        if self.state != State::Streaming {
            return self.misuse("stop_streaming", out);
        }
        out.writes.push(Write {
            bytes: message::stop_streaming(),
            with_response: true,
        });
        self.set_state(State::Ready, &mut out);
        let done = "the stream stopped; its ACK is not waited for";
        self.result(Request::StopStreaming, true, done, &mut out);
        out
    }

    /// Writes an operational configuration, from READY: the comms interlock and the Bluetooth-off
    /// guard applied to its bytes first, the device's version read first if it would turn
    /// Bluetooth off and none is known.
    pub fn write_operational_config(&mut self, config: &[u8], now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("write_operational_config", out);
        }
        let mut bytes = config.to_vec();
        let notes: Vec<String> = enforce_comms_interlock(&mut bytes).into_iter().collect();
        if !bluetooth_enabled(&bytes) && self.production.is_none() && !self.production_erased {
            let then = Awaiting::VersionFor(bytes, notes);
            self.ask(message::read_production_config(), then, now, &mut out);
            return out;
        }
        let firmware = self.firmware();
        self.write_config(bytes, notes, firmware, false, now, &mut out);
        out
    }

    /// Runs the factory test report, from READY: a suite, `factory_test::FACTORY_TEST_MAIN` to
    /// `FACTORY_TEST_LED_STATES`, for the board whose hardware version is given, the device's own
    /// as its production configuration reports it (`message::write_factory_test_report` says why).
    /// The report's text comes as `OperationEvent::FactoryTestReportText` while it runs; an
    /// `OperationEvent::FactoryTestReport` with all of it, then the result, end it. It is given up
    /// when nothing has come for `quiet_ms` since the last bytes received
    /// (`factory_test_run::REPORT_QUIET_MS` is the period to give unless the host has another; at
    /// least `REPORT_QUIET_MIN_MS`), and the device is then told to stop. Not sent, the result
    /// saying why, for a suite the firmware has none of.
    pub fn run_factory_test_report(
        &mut self,
        hardware: super::HardwareVersion,
        hardware_internal: u16,
        suite: u8,
        quiet_ms: u64,
        now: u64,
    ) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("run_factory_test_report", out);
        }
        match message::write_factory_test_report(hardware, hardware_internal, suite) {
            Ok(start) => {
                let stop = message::write_test_mode_exit(hardware, hardware_internal);
                self.report = Some(ReportRun::new(stop, quiet_ms));
                self.ask(start, Awaiting::FactoryTestReport, now, &mut out);
            }
            Err(why) => {
                let why = format!("not sent: {}", why);
                operation_result(Operation::FactoryTestReport, false, why, &mut out);
            }
        }
        out
    }

    /// Transfers the logged data, from READY: each data response handed over as it passes its CRC.
    pub fn sync(&mut self, now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("sync", out);
        }
        self.transfer = Some(Transfer {
            last_index: None,
            payloads: 0,
            nacks: 0,
            replied: false,
        });
        self.set_state(State::Syncing, &mut out);
        out.writes.push(plain(message::read_logged_data()));
        self.deadline = Some(now + DATA_TIMEOUT_MS);
        out
    }

    /// Reads the calibration blob, from READY: an `OperationEvent::Calibration`, then the result.
    pub fn read_calibration(&mut self, now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("read_calibration", out);
        }
        out.writes.push(plain(message::read_calibration()));
        self.awaiting = Some(Awaiting::CalibrationRead);
        self.deadline = Some(now + CALIBRATION_READ_TIMEOUT_MS);
        out
    }

    /// Writes a calibration blob (`CalibrationBlob::bytes`, or the bytes a read gave), from READY:
    /// a chunk at a time, each once the one before is ACKed. Not sent, the result saying why, where
    /// `message::write_calibration` refuses it.
    pub fn write_calibration(&mut self, blob: &[u8], now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("write_calibration", out);
        }
        let firmware = self.firmware();
        if !firmware.is_some_and(calibration::firmware_takes_blob_write) {
            let version = match firmware {
                Some(f) => format!(
                    "the device reports v{}.{:02}.{:03}",
                    f.major, f.minor, f.internal
                ),
                None => "the device's firmware version is not known".to_string(),
            };
            let why = format!(
                "not sent: {}; firmware before v2.00.006 does not support writing the \
                 calibration blob",
                version
            );
            operation_result(Operation::WriteCalibration, false, why, &mut out);
            return out;
        }
        match message::write_calibration(blob) {
            Ok(chunks) => {
                out.writes.push(plain(chunks[0].clone()));
                self.awaiting = Some(Awaiting::CalibrationWrite(chunks, 0));
                self.deadline = Some(now + REQUEST_TIMEOUT_MS);
            }
            Err(why) => {
                let why = format!("not sent: {}", why);
                operation_result(Operation::WriteCalibration, false, why, &mut out);
            }
        }
        out
    }

    /// Starts the MAX86xxx PPG LED test (`start`), which lights the PPG's LEDs, or stops it, from
    /// READY: the result complete on the device's ACK, else an `OperationEvent::PpgLedTestFailed`
    /// first.
    pub fn max86xxx_led_test(&mut self, start: bool, now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("max86xxx_led_test", out);
        }
        out.writes
            .push(plain(message::write_max86xxx_led_test(start)));
        self.awaiting = Some(Awaiting::PpgLedTest(start));
        self.deadline = Some(now + REQUEST_TIMEOUT_MS);
        out
    }

    /// Sends a debug command, from READY: the result complete on its ACK, or for one the device
    /// answers (`DebugCommand::is_answered`), on its reply, an `OperationEvent::DebugReply` first.
    pub fn debug_command(&mut self, command: DebugCommand, now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("debug_command", out);
        }
        out.writes.push(plain(command.request()));
        self.awaiting = Some(Awaiting::Debug(command));
        self.deadline = Some(now + REQUEST_TIMEOUT_MS);
        out
    }

    /// Sends a query, from READY: a `QueryResult` in `Output::queries` ends it, complete on its
    /// reply. Not sent, the result saying why, where its request is refused (the BLE link's two
    /// before firmware v1.04.023 or with none known, a clock before 1970).
    pub fn query(&mut self, query: Query, now: u64) -> Output {
        let mut out = Output::default();
        if self.state != State::Ready || self.awaiting.is_some() {
            return self.misuse("query", out);
        }
        match query.request(self.firmware()) {
            Ok(request) => self.ask(request, Awaiting::Query(query), now, &mut out),
            Err(why) => query_result(query, false, None, format!("not sent: {}", why), &mut out),
        }
        out
    }

    // --- Internals ---------------------------------------------------------------------------

    fn ask(&mut self, request: Vec<u8>, awaiting: Awaiting, now: u64, out: &mut Output) {
        out.writes.push(plain(request));
        self.awaiting = Some(awaiting);
        self.deadline = Some(now + REQUEST_TIMEOUT_MS);
    }

    fn on_message(&mut self, m: Message, now: u64, out: &mut Output) {
        if self.transfer.is_some() && m.property() == Some(Property::Data) {
            self.on_data(m, now, out);
            return;
        }
        if m.header == STREAM {
            if self.state == State::Streaming {
                out.events.push(Event::StreamPayload(m.payload));
            } else {
                discard(out, "a stream payload while not streaming".into());
            }
            return;
        }
        if self.report.is_some() {
            self.on_report_reply(&m, now, out);
            return;
        }
        let Some(awaiting) = self.awaiting.take() else {
            discard(
                out,
                format!("a message not asked for (header 0x{:02X})", m.header),
            );
            return;
        };
        let nack = matches!(
            m.command(),
            Some(
                Command::NackGeneric
                    | Command::NackBadHeaderCommand
                    | Command::NackBadHeaderProperty
            )
        );
        match awaiting {
            Awaiting::Production | Awaiting::VersionFor(..) if m.header == PRODUCTION => {
                self.deadline = None;
                // Erased: its first byte 0xFF, as a unit never provisioned. Not read (too short, or
                // not valid): no version known, to be read again before a write that needs one.
                self.production_erased = m.payload.first().is_none_or(|&b| b == 0xFF);
                match ProductionConfig::parse(&m.payload) {
                    Ok(p) => self.production = Some(p),
                    Err(why) => {
                        self.production = None;
                        if !self.production_erased {
                            let what =
                                format!("the production configuration could not be read: {}", why);
                            discard(out, what);
                        }
                    }
                }
                match awaiting {
                    Awaiting::VersionFor(bytes, notes) => {
                        let firmware = self.firmware();
                        self.write_config(bytes, notes, firmware, false, now, out);
                    }
                    _ => self.ask(
                        message::read_operational_config(),
                        Awaiting::Operational,
                        now,
                        out,
                    ),
                }
            }
            Awaiting::Operational if m.header == OPERATIONAL => {
                self.deadline = None;
                if m.payload.first() == Some(&VALID_CONFIG_BYTE) {
                    self.operational = Some(m.payload);
                } else if self.production_erased {
                    // A unit never provisioned: its operational configuration is erased too.
                    self.operational = None;
                } else {
                    let why = "the device's operational configuration is not valid".to_string();
                    self.fail(Cause::Refused, why, out);
                    return;
                }
                self.set_state(State::Ready, out);
                out.events.push(Event::Ready {
                    production: self.production.clone(),
                    operational: self.operational.clone(),
                });
            }
            Awaiting::StreamStart if m.header == STREAM_ACK => {
                self.deadline = None;
                self.set_state(State::Streaming, out);
                self.result(Request::StartStreaming, true, "streaming", out);
            }
            Awaiting::StreamStart if nack && m.property() == Some(Property::Streaming) => {
                self.deadline = None;
                let why = "the device refused the stream's start";
                self.result(Request::StartStreaming, false, why, out);
            }
            Awaiting::ConfigWrite(bytes, notes) if m.header == OPERATIONAL_ACK => {
                self.deadline = None;
                self.operational = Some(bytes);
                let mut message = "the operational configuration written".to_string();
                for n in notes {
                    message.push_str("; ");
                    message.push_str(&n);
                }
                self.result(Request::WriteOperationalConfig, true, &message, out);
            }
            Awaiting::ConfigWrite(..) if nack && m.property() == Some(Property::ConfigOper) => {
                self.deadline = None;
                let why = "the device refused the operational configuration";
                self.result(Request::WriteOperationalConfig, false, why, out);
            }
            Awaiting::CalibrationRead if m.header == CALIBRATION => {
                self.deadline = None;
                let (blob, complete, message) = match CalibrationBlob::parse(&m.payload) {
                    Ok(blob) => {
                        let message = format!(
                            "the calibration read: {} bytes, {} blocks",
                            m.payload.len(),
                            blob.blocks.len()
                        );
                        (Some(blob), true, message)
                    }
                    Err(why) => (
                        None,
                        false,
                        format!("the calibration could not be read: {}", why),
                    ),
                };
                out.operations.push(OperationEvent::Calibration {
                    bytes: m.payload,
                    blob,
                });
                operation_result(Operation::ReadCalibration, complete, message, out);
            }
            Awaiting::CalibrationRead if nack && m.property() == Some(Property::Calibration) => {
                self.deadline = None;
                let why = "the device refused the calibration's read (firmware before v2.00.004 \
                           has no calibration blob)";
                operation_result(Operation::ReadCalibration, false, why.into(), out);
            }
            Awaiting::CalibrationWrite(chunks, at) if m.header == CALIBRATION_ACK => {
                if at + 1 < chunks.len() {
                    out.writes.push(plain(chunks[at + 1].clone()));
                    self.awaiting = Some(Awaiting::CalibrationWrite(chunks, at + 1));
                    self.deadline = Some(now + REQUEST_TIMEOUT_MS);
                } else {
                    self.deadline = None;
                    let bytes: usize = chunks.iter().map(|c| c.len() - 5).sum();
                    let message = format!(
                        "the calibration written: {} bytes in {} chunks",
                        bytes,
                        chunks.len()
                    );
                    operation_result(Operation::WriteCalibration, true, message, out);
                }
            }
            Awaiting::CalibrationWrite(chunks, at)
                if nack && m.property() == Some(Property::Calibration) =>
            {
                self.deadline = None;
                let why = format!(
                    "the device refused chunk {} of {}; it holds a part-written blob until it is \
                     written again or restarts",
                    at + 1,
                    chunks.len()
                );
                operation_result(Operation::WriteCalibration, false, why, out);
            }
            Awaiting::PpgLedTest(start) if m.header == DEBUG_ACK => {
                self.deadline = None;
                let (operation, message) = led_test_operation(start);
                operation_result(operation, true, message.into(), out);
            }
            Awaiting::Debug(command) if !command.is_answered() && m.header == DEBUG_ACK => {
                self.deadline = None;
                operation_result(Operation::Debug(command), true, command.done().into(), out);
            }
            Awaiting::Debug(command) if command.is_answered() && m.header == DEBUG_RESPONSE => {
                self.deadline = None;
                let (complete, message) = if command == DebugCommand::CheckPayloadCrcErrors {
                    match payload_crc_error_bank_indexes(&m.payload) {
                        Ok(bank_indexes) => {
                            let n = bank_indexes.len();
                            out.operations.push(OperationEvent::DebugReply {
                                command,
                                payload: m.payload,
                            });
                            out.operations
                                .push(OperationEvent::PayloadCrcErrors { bank_indexes });
                            let message = if n >= PAYLOAD_CRC_CHECK_MOST {
                                format!(
                                    "at least {} payloads fail their CRC: the firmware lists no \
                                     more than {}",
                                    n, PAYLOAD_CRC_CHECK_MOST
                                )
                            } else {
                                format!("{} payloads fail their CRC", n)
                            };
                            (true, message)
                        }
                        Err(why) => {
                            out.operations.push(OperationEvent::DebugReply {
                                command,
                                payload: m.payload,
                            });
                            (false, format!("the reply could not be read: {}", why))
                        }
                    }
                } else {
                    out.operations.push(OperationEvent::DebugReply {
                        command,
                        payload: m.payload,
                    });
                    (true, command.done().to_string())
                };
                operation_result(Operation::Debug(command), complete, message, out);
            }
            Awaiting::Debug(command) if nack && m.property() == Some(Property::FwDebug) => {
                self.deadline = None;
                let why = format!("the device refused it ({})", command.refused());
                operation_result(Operation::Debug(command), false, why, out);
            }
            Awaiting::Query(query) if m.header == query.reply() => {
                self.deadline = None;
                query_answered(query, m.payload, out);
            }
            Awaiting::Query(query) if nack && m.property() == Some(query.property()) => {
                self.deadline = None;
                let why = match query {
                    Query::BleLinkParameters | Query::BleLinkOptimisation => {
                        "the device refused it (firmware without the BLE link's debug reads, or a \
                         link that is not BLE)"
                    }
                    _ => "the device refused it",
                };
                query_result(query, false, None, why.into(), out);
            }
            Awaiting::PpgLedTest(start) if nack && m.property() == Some(Property::FwDebug) => {
                self.deadline = None;
                let support = ppg_led_test::hardware_ppg_support(self.production.as_ref());
                let failure = ppg_led_test::classify_refusal(support);
                let detail = if failure == PpgLedTestFailure::Unknown {
                    "the device refused it, and the board is not known (a board without a \
                     MAX86xxx, a PPG that does not answer and firmware without the test are \
                     refused alike; read the production configuration to tell)"
                } else {
                    "the device refused it"
                };
                self.led_test_failed(start, failure, detail, out);
            }
            other => {
                if self.state == State::Bootstrapping {
                    let why = format!(
                        "unexpected response property: header 0x{:02X} during the bootstrap",
                        m.header
                    );
                    self.fail(Cause::UnexpectedReply, why, out);
                } else {
                    self.awaiting = Some(other);
                    discard(
                        out,
                        format!("a message not asked for (header 0x{:02X})", m.header),
                    );
                }
            }
        }
    }

    /// A message while a factory test report's ACK is awaited: the ACK, after which the device's
    /// bytes are the report's, or a NACK, the firmware's while any sensor is recording or
    /// streaming.
    fn on_report_reply(&mut self, m: &Message, now: u64, out: &mut Output) {
        let Some(run) = self.report.as_mut() else { return };
        if m.header == TEST_ACK {
            run.acknowledged(now);
            self.deadline = run.deadline();
        } else if m.header == header(Command::NackGeneric, Property::FwTest) {
            let why = "the device refused the factory test report: the firmware runs none while \
                       a sensor is recording or streaming";
            self.end_report(Some((FactoryTestOutcome::Refused, why.into())), out);
        } else {
            discard(
                out,
                format!("a message not asked for (header 0x{:02X})", m.header),
            );
        }
    }

    /// Bytes of a factory test report past its ACK: its text, or what a report given up still
    /// sends. How many were the report's: all, unless it ended among them.
    fn on_report_bytes(&mut self, bytes: &[u8], now: u64, out: &mut Output) -> usize {
        let Some(run) = self.report.as_mut() else { return 0 };
        let draining = run.phase == Phase::Draining;
        let taken = run.receive(bytes, now);
        self.deadline = run.deadline();
        if !taken.text.is_empty() {
            out.operations
                .push(OperationEvent::FactoryTestReportText(taken.text));
        }
        if taken.too_long {
            // Given up as a quiet report is; the rest of these bytes are swallowed with what
            // still comes.
            let why = format!(
                "not finished: the report passed {} bytes with no TEST END line; the device was \
                 told to stop",
                REPORT_MAX_BYTES
            );
            self.stop_report(FactoryTestOutcome::Incomplete, why, now, out);
            return bytes.len();
        }
        let Some(n) = taken.ended else { return bytes.len() };
        let end = if draining {
            None
        } else {
            Some((
                FactoryTestOutcome::Complete,
                "the factory test report complete".to_string(),
            ))
        };
        self.end_report(end, out);
        n
    }

    /// A factory test report given up: the device told to stop (TEST_EXIT, which it does not
    /// answer), and what it still sends swallowed before the result is given.
    fn stop_report(
        &mut self,
        outcome: FactoryTestOutcome,
        message: String,
        now: u64,
        out: &mut Output,
    ) {
        let Some(run) = self.report.as_mut() else {
            return;
        };
        out.writes.push(plain(run.stop.clone()));
        run.drain(outcome, message, now);
        self.deadline = run.deadline();
    }

    /// A factory test report's end: the report as far as it came, then its result, `end`'s or
    /// the one held since it was given up.
    fn end_report(&mut self, end: Option<(FactoryTestOutcome, String)>, out: &mut Output) {
        let Some(mut run) = self.report.take() else { return };
        self.awaiting = None;
        self.deadline = None;
        let Some((outcome, message)) = end.or_else(|| run.held()) else { return };
        out.operations.push(OperationEvent::FactoryTestReport {
            outcome,
            text: run.text(),
        });
        let complete = outcome == FactoryTestOutcome::Complete;
        operation_result(Operation::FactoryTestReport, complete, message, out);
    }

    /// The guard applied, then the write. `unread`: the version could not be read.
    fn write_config(
        &mut self,
        mut bytes: Vec<u8>,
        mut notes: Vec<String>,
        firmware: Option<FirmwareVersion>,
        unread: bool,
        now: u64,
        out: &mut Output,
    ) {
        if let Some(note) = enforce_bluetooth_off_guard(&mut bytes, firmware) {
            let version = match firmware {
                Some(f) => format!(
                    "the device reports v{}.{:02}.{:03}",
                    f.major, f.minor, f.internal
                ),
                None if unread => "the device's version could not be read".to_string(),
                None => "the device reports no version".to_string(),
            };
            notes.push(format!("{} ({})", note, version));
        }
        match message::write_operational_config(&bytes) {
            Ok(w) => {
                out.writes.push(plain(w));
                self.awaiting = Some(Awaiting::ConfigWrite(bytes, notes));
                self.deadline = Some(now + SENSORS_START_TIMEOUT_MS);
            }
            Err(why) => {
                self.deadline = None;
                self.result(
                    Request::WriteOperationalConfig,
                    false,
                    &format!("not sent: {}", why),
                    out,
                );
            }
        }
    }

    fn on_data(&mut self, m: Message, now: u64, out: &mut Output) {
        let Some(t) = self.transfer.as_mut() else {
            return;
        };
        t.replied = true;
        if m.header == header(Command::Ack, Property::Data) {
            let payloads = t.payloads;
            self.end_transfer(
                true,
                format!("the logged data transferred: {} payloads", payloads),
                out,
            );
            return;
        }
        if m.header != header(Command::Response, Property::Data) {
            discard(
                out,
                format!("a data message not asked for (header 0x{:02X})", m.header),
            );
            return;
        }
        if !message::crc_check(&m.payload) {
            self.refuse("a data response failed its CRC", now, out);
            return;
        }
        let index = m.payload_index().unwrap_or(0);
        t.nacks = 0;
        if t.last_index != Some(index) {
            t.last_index = Some(index);
            t.payloads += 1;
            out.events.push(Event::SyncPayload {
                index,
                payload: m.payload,
            });
        }
        out.writes.push(plain(message::write_logged_data_ack()));
        self.deadline = Some(now + DATA_TIMEOUT_MS);
    }

    /// A data response refused: NACK, or the transfer's end after five in a row.
    fn refuse(&mut self, why: &str, now: u64, out: &mut Output) {
        let Some(t) = self.transfer.as_mut() else {
            return;
        };
        if t.nacks >= NACKS_IN_A_ROW {
            let message = format!(
                "not finished: {} refusals in a row; the last, {}",
                t.nacks, why
            );
            self.end_transfer(false, message, out);
            return;
        }
        t.nacks += 1;
        discard(
            out,
            format!("{}: refused ({} of {})", why, t.nacks, NACKS_IN_A_ROW),
        );
        out.writes.push(plain(message::write_logged_data_nack()));
        self.deadline = Some(now + DATA_TIMEOUT_MS);
    }

    fn end_transfer(&mut self, complete: bool, message: String, out: &mut Output) {
        let Some(t) = self.transfer.take() else {
            return;
        };
        self.deadline = None;
        out.events.push(Event::SyncResult {
            complete,
            payloads: t.payloads,
            message,
        });
        self.set_state(State::Ready, out);
    }

    /// A request under way ends, not complete, saying why.
    fn end_pending(&mut self, why: &str, out: &mut Output) {
        if self.report.is_some() {
            // No stop: the firmware ends a report itself when its link drops.
            self.end_report(Some((FactoryTestOutcome::LinkLost, why.to_string())), out);
        }
        if let Some(t) = self.transfer.take() {
            out.events.push(Event::SyncResult {
                complete: false,
                payloads: t.payloads,
                message: format!("not finished: {}", why),
            });
        }
        match self.awaiting.take() {
            Some(Awaiting::StreamStart) => self.result(Request::StartStreaming, false, why, out),
            Some(Awaiting::VersionFor(..)) | Some(Awaiting::ConfigWrite(..)) => {
                self.result(Request::WriteOperationalConfig, false, why, out)
            }
            Some(Awaiting::CalibrationRead) => {
                operation_result(Operation::ReadCalibration, false, why.into(), out)
            }
            Some(Awaiting::CalibrationWrite(..)) => {
                let why = format!(
                    "{}; the device may hold a part-written blob until it is written again or \
                     restarts",
                    why
                );
                operation_result(Operation::WriteCalibration, false, why, out)
            }
            Some(Awaiting::PpgLedTest(start)) => {
                self.led_test_failed(start, PpgLedTestFailure::Unknown, why, out)
            }
            Some(Awaiting::Debug(command)) => {
                operation_result(Operation::Debug(command), false, why.into(), out)
            }
            Some(Awaiting::Query(query)) => query_result(query, false, None, why.into(), out),
            _ => {}
        }
    }

    /// The LED test's end, not passed: its failure, then its result in words.
    fn led_test_failed(
        &mut self,
        start: bool,
        failure: PpgLedTestFailure,
        detail: &str,
        out: &mut Output,
    ) {
        let support = ppg_led_test::hardware_ppg_support(self.production.as_ref());
        out.operations.push(OperationEvent::PpgLedTestFailed {
            failure,
            hardware_ppg_support: support,
        });
        let message = ppg_led_test::failure_message(failure, detail);
        operation_result(led_test_operation(start).0, false, message, out);
    }

    fn result(&mut self, request: Request, complete: bool, message: &str, out: &mut Output) {
        out.events.push(Event::Result {
            request,
            complete,
            message: message.to_string(),
        });
    }

    fn fail(&mut self, cause: Cause, message: String, out: &mut Output) {
        self.deadline = None;
        self.awaiting = None;
        self.report = None;
        out.events.push(Event::Error { cause, message });
        self.set_state(State::Failed, out);
    }

    fn misuse(&mut self, call: &str, mut out: Output) -> Output {
        let why = format!("{}() called in state {:?}", call, self.state);
        self.fail(Cause::Refused, why, &mut out);
        out
    }

    fn set_state(&mut self, state: State, out: &mut Output) {
        if self.state != state {
            self.state = state;
            out.events.push(Event::State(state));
        }
    }
}

fn operation_result(operation: Operation, complete: bool, message: String, out: &mut Output) {
    out.operations.push(OperationEvent::Result {
        operation,
        complete,
        message,
    });
}

fn query_result(
    query: Query,
    complete: bool,
    payload: Option<Vec<u8>>,
    message: String,
    out: &mut Output,
) {
    out.queries.push(QueryResult {
        query,
        complete,
        payload,
        message,
    });
}

/// A query's reply: complete when its payload reads as what was asked for, the result saying what
/// it read; the payload given either way.
fn query_answered(query: Query, payload: Vec<u8>, out: &mut Output) {
    let read = match query {
        Query::SetTime(_) => Ok("the clock set".to_string()),
        Query::Status | Query::Status2 => StatusPayload::parse(&payload).map(|s| {
            let when = if query == Query::Status2 {
                "measured afresh"
            } else {
                "as measured this connection"
            };
            format!(
                "the status read: the battery {} mV, {}% ({})",
                s.battery_level_millivolts, s.battery_percentage, when
            )
        }),
        Query::Time => TimePayload::parse(&payload).map(|t| {
            format!(
                "the clock read: {} minutes and {} ticks since 1970",
                t.minutes, t.ticks
            )
        }),
        Query::BleLinkParameters | Query::BleLinkOptimisation => {
            BleLinkParameters::parse(&payload).map(|p| ble_link_message(query, &p))
        }
    };
    let payload = (!matches!(query, Query::SetTime(_))).then_some(payload);
    match read {
        Ok(message) => query_result(query, true, payload, message, out),
        Err(why) => {
            let why = format!("the reply could not be read: {}", why);
            query_result(query, false, payload, why, out)
        }
    }
}

/// What a BLE link query read: the link, and for the optimisation, what it asked for.
fn ble_link_message(query: Query, p: &BleLinkParameters) -> String {
    let asked = if query == Query::BleLinkOptimisation {
        format!(
            "the optimisation asked for (result 0x{:02X}); ",
            p.optimisation_result
        )
    } else {
        String::new()
    };
    format!(
        "{}the BLE link: ATT MTU {}, data length {}, interval {} ms, PHY {} and {}",
        asked,
        p.att_mtu,
        p.max_data_length,
        p.connection_interval_ms(),
        p.tx_phy,
        p.rx_phy
    )
}

/// The LED test's operation, and what its ACK means.
fn led_test_operation(start: bool) -> (Operation, &'static str) {
    if start {
        (
            Operation::StartPpgLedTest,
            "the PPG LED test started: its LEDs lit",
        )
    } else {
        (
            Operation::StopPpgLedTest,
            "the PPG LED test stopped: its LEDs off",
        )
    }
}

fn plain(bytes: Vec<u8>) -> Write {
    Write {
        bytes,
        with_response: false,
    }
}

/// Why a connect attempt ended, as `ConnectRetry` weighs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptEnd {
    /// The session failed for this cause.
    Failed(Cause),
    /// Anything else (the link did not open, Bluetooth is off): not retried.
    Other,
}

/// What to do after a connect attempt that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Retry {
    /// Try again: the attempt about to be made (from 1), of how many retries, and why.
    Again {
        retry: u32,
        of: u32,
        reason: &'static str,
    },
    /// The host's own disconnect came while the attempt ran: no more.
    Cancelled,
    /// Not worth another, or none left.
    GiveUp,
}

/// Whether a host tries a Verisense connection again: after a timeout, a link lost or an
/// unexpected reply during the bootstrap, `CONNECT_RETRIES` times; never once the host itself has
/// disconnected while an attempt ran. A disconnect from before the attempts began (a previous
/// session's) cancels nothing: `begin` starts afresh.
#[derive(Debug, Clone)]
pub struct ConnectRetry {
    retries: u32,
    retried: u32,
    cancelled: bool,
}

impl ConnectRetry {
    pub fn new(retries: u32) -> Self {
        ConnectRetry {
            retries,
            retried: 0,
            cancelled: false,
        }
    }

    /// A fresh round of attempts: what came before is forgotten.
    pub fn begin(&mut self) {
        self.retried = 0;
        self.cancelled = false;
    }

    /// The host disconnected: the attempt under way is the last.
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    /// The attempt failed: what to do.
    pub fn failed(&mut self, end: AttemptEnd) -> Retry {
        if self.cancelled {
            return Retry::Cancelled;
        }
        let reason = match end {
            AttemptEnd::Failed(Cause::Timeout) => "request-timeout",
            AttemptEnd::Failed(Cause::LinkLost) => "gatt-disconnected",
            AttemptEnd::Failed(Cause::UnexpectedReply) => "unexpected-response-property",
            AttemptEnd::Failed(Cause::Refused) | AttemptEnd::Other => return Retry::GiveUp,
        };
        if self.retried >= self.retries {
            return Retry::GiveUp;
        }
        self.retried += 1;
        Retry::Again {
            retry: self.retried,
            of: self.retries,
            reason,
        }
    }
}

fn discard(out: &mut Output, what: String) {
    out.events.push(Event::Discarded(what));
}
