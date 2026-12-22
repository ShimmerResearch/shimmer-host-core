//! The dock protocol as an I/O-free state machine, beside the Bluetooth one (`protocol`): what a
//! Shimmer3R speaks over its USB-C port, and a docked Shimmer3 over its dock's UART. It is a
//! different protocol from the Bluetooth one, with its own framing, requests and errors (the
//! firmware's "WP uart 3.0": log-and-stream-common `Comms/shimmer_dock_usart.{h,c}`, specified in
//! `docs/SHIMMER3_DOCK_PROTOCOL.md`). The Java driver's `com.shimmerresearch.comms.wiredProtocol`
//! is the reference (`CommsProtocolWiredShimmerViaDock`, `AbstractCommsProtocolWired`,
//! `UartPacketDetails`, `ErrorCodesWiredProtocol`), and the firmware where the driver is silent
//! or wrong; each such choice is in its item's documentation.
//!
//! Every frame is `$`, a command, a length, a component and a property, a payload, and a CRC-16
//! over all of it, LSB first: the same CRC as the Bluetooth link's (`crc`), always on. The host
//! sends a READ (the firmware's GET) or a WRITE (its SET); the device answers a READ with a
//! DATA_RESPONSE carrying the same component and property, a WRITE with an ACK, and either with an
//! error instead (`DockOutcome`). The device takes one request at a time, so this object sends
//! one, waits for its reply or for `REPLY_TIMEOUT_MS`, then sends the next: calls a host makes
//! meanwhile wait their turn, and each ends with exactly one result.
//!
//! The host owns the port and the clocks, as for the Bluetooth protocol: it calls `connect` once
//! the port is open, passes every chunk it receives to `receive`, calls `tick` when
//! `next_deadline` is due, and writes each entry of `DockOutput::writes` as one write (the
//! firmware abandons a frame whose bytes arrive more than 100 ms apart). Nothing here blocks,
//! sleeps or calls back into the host. One object serves one connection: after `link_lost` it
//! stays DISCONNECTED.
//!
//! What it reuses: the device model (`DeviceModel`: the identity, and the configuration bytes,
//! which `configure::Configuration::of` edits as it edits a Bluetooth device's), the battery's
//! reading (`BatteryStatus`), the clock's encoding (`protocol::rtc_bytes`,
//! `calibration::rtc_ms_from_ticks`) and the factory test's report (`factory_test`). The dock has
//! no streaming and no LED. Its calibration dump is not the Bluetooth one's: firmware with
//! UART_PROP_CALIB_DUMP (DEV-1826) gives the image in RAM, with the flag that says undocking will
//! write it over the card's calibration file (`read_calibration_dump`).

use crate::common::frame::{
    front, request_frame, DockOutcome, Frame, Front, ACK_RESPONSE, COMPONENT_BAT,
    COMPONENT_DAUGHTER_CARD, COMPONENT_MAIN_PROCESSOR, DATA_RESPONSE, PROPERTY_BAT_VALUE,
    PROPERTY_CALIB_DUMP, PROPERTY_CARD_ID, PROPERTY_CURR_LOCAL_TIME, PROPERTY_ENTER_BOOTLOADER,
    PROPERTY_INFOMEM, PROPERTY_MAC, PROPERTY_RTC_CFG_TIME, PROPERTY_VER, READ, REPLY_TIMEOUT_MS,
    WRITE,
};
use std::collections::VecDeque;
use std::ops::Range;

use crate::common::battery::BatteryStatus;
use crate::common::factory_test::FactoryTestOutcome;
use crate::common::state::State;
use crate::common::time::rtc_ms_from_ticks;
use crate::common::time::{rtc_bytes, Time};
use crate::logandstream::expansion_board;
use crate::logandstream::factory_test::{Due, FactoryTest, FactoryTestReport};
use crate::logandstream::model::{DeviceModel, SHIMMER_3, SHIMMER_3R};
use crate::logandstream::protocol::java_utf8;

/// The dock takes a Shimmer3 from LogAndStream v1.01.003: earlier releases' dock handlers are not
/// ported, though the Bluetooth protocol and SD data files take those releases. Why a Shimmer3 is
/// older, or None.
fn older_than_the_dock_floor(m: &DeviceModel) -> Option<String> {
    (m.hardware_version == SHIMMER_3 && m.firmware_version < (1, 1, 3)).then(|| {
        format!(
            "Shimmer3 firmware {} is older than LogAndStream v1.01.003; update the firmware",
            m.firmware_version_text()
        )
    })
}

pub const COMPONENT_RADIO_BLUETOOTH: u8 = 0x0A;
/// The factory self-test, whose property is the suite (`factory_test`).
pub const COMPONENT_TEST: u8 = 0x0B;

/// The expansion board's EEPROM past its identity page (host offsets 0-2031): `[length][offset
/// LSB][offset MSB]`, and the bytes to write.
pub const PROPERTY_CARD_MEM: u8 = 0x03;
/// The Bluetooth module's version, as the firmware read it from the module: as many bytes as it
/// has, none if it has none.
pub const PROPERTY_BT_FW_VER: u8 = 0x03;

/// The most memory one request reads or writes, configuration or expansion board, as the
/// firmware bounds both and the Java dock cuts both (BasicDock.internalReadInfoMemByUart).
pub const MEMORY_CHUNK: usize = 128;
/// The expansion board memory CARD_MEM reaches: host offsets 0-2031, the EEPROM's bytes 16-2047.
pub const EXPANSION_BOARD_MEMORY_SIZE: usize = 2032;
/// The identity page CARD_ID reads in full, of which the first three bytes are the board.
const CARD_ID_SIZE: usize = 16;
/// The calibration flags' bit 0 (UART_CALIB_RAM_NEWER): the calibration image in RAM is newer
/// than the card's calibration file, and undocking will write it there. The other bits are 0.
pub const CALIBRATION_RAM_NEWER: u8 = 0x01;
/// The calibration image the unit holds in RAM, at most (SHIMMER_CALIB_RAM_MAX, on both
/// platforms): CALIB_DUMP reads no further.
pub const CALIBRATION_RAM_SIZE: usize = 1024;
/// How many times `read_calibration_dump` reads the image before it gives up on one that keeps
/// changing, as the bench rig reads it (log-and-stream-common `Test/hil/rig/dock.py`,
/// read_calib_dump).
pub const CALIBRATION_DUMP_READS: u8 = 3;
/// What each call asks the device for; each code is fixed, for the C ABI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockRequest {
    ReadBattery = 0,
    ReadRealTimeClock = 1,
    SetRealTimeClock = 2,
    ReadConfiguration = 3,
    WriteConfiguration = 4,
    ReadExpansionBoardMemory = 5,
    WriteExpansionBoardMemory = 6,
    ReadBluetoothModuleVersion = 7,
    ReadClockSetTime = 8,
    WriteExpansionBoardId = 9,
    EnterBootloader = 10,
    ReadCalibrationFlags = 11,
    ReadCalibrationDump = 12,
    ClearCalibrationFlag = 13,
}

impl DockRequest {
    /// What a result's text calls it.
    fn what(self) -> &'static str {
        match self {
            DockRequest::ReadBattery => "battery read",
            DockRequest::ReadRealTimeClock => "clock read",
            DockRequest::SetRealTimeClock => "clock set",
            DockRequest::ReadConfiguration => "configuration read",
            DockRequest::WriteConfiguration => "configuration write",
            DockRequest::ReadExpansionBoardMemory => "expansion board memory read",
            DockRequest::WriteExpansionBoardMemory => "expansion board memory write",
            DockRequest::ReadBluetoothModuleVersion => "Bluetooth module version read",
            DockRequest::ReadClockSetTime => "clock set time read",
            DockRequest::WriteExpansionBoardId => "expansion board identity write",
            DockRequest::EnterBootloader => "bootloader entry",
            DockRequest::ReadCalibrationFlags => "calibration flags read",
            DockRequest::ReadCalibrationDump => "calibration dump read",
            DockRequest::ClearCalibrationFlag => "calibration flag clear",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DockEvent {
    StateChanged(State),
    /// The device was identified (MAC, versions, expansion board) and its configuration read:
    /// READY from then on. The text names the device.
    Initialised(String),
    /// The protocol failed: the connection could not identify a device the library supports, or
    /// a call was made in a state or with an argument it does not take.
    Error(String),
    /// Bytes were dropped, or something was ignored; for information.
    Discarded(String),
    /// The host reported that the link to the device was lost.
    LinkLost(String),
    /// The battery, from `read_battery`, just before its result.
    Battery(BatteryStatus),
    /// The device's clock, from `read_real_time_clock`, just before its result: milliseconds since
    /// 1970 as the Java driver converts its ticks (readCurrentTime).
    RealTimeClock(i64),
    /// The bytes `read_expansion_board_memory` read, whole, at their host offset, just before its
    /// result.
    ExpansionBoardMemory {
        offset: u16,
        bytes: Vec<u8>,
    },
    /// What `read_calibration_flags` or `read_calibration_dump` read, just before its result:
    /// the flags (`CALIBRATION_RAM_NEWER`), the change count, and for the dump the calibration
    /// image in RAM, its two length bytes and as many bytes as they say (none for the flags).
    CalibrationDump {
        flags: u8,
        count: u8,
        bytes: Vec<u8>,
    },
    /// How a call ended; every call but `connect` and `start_factory_test` ends with exactly one,
    /// in the order they were made. The text is the module's version for a complete
    /// `read_bluetooth_module_version`, and otherwise says what was done, or why not.
    RequestResult {
        request: DockRequest,
        outcome: DockOutcome,
        text: String,
    },
    /// How `start_factory_test` ended, and the report the device printed; each test ends with
    /// exactly one.
    FactoryTestResult(FactoryTestReport),
}

/// What one call produced: the bytes to write, one entry per write, and the events.
#[derive(Debug, Default)]
pub struct DockOutput {
    pub writes: Vec<Vec<u8>>,
    pub events: Vec<DockEvent>,
}

impl DockOutput {
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.events.is_empty()
    }
}

/// Why an identity write's read-back (the whole page) is not what was written at `offset`, or
/// None if it is. A board that differs is named in SR numbers; other bytes, by their count.
fn identity_not_read_back(offset: usize, written: &[u8], page: &[u8]) -> Option<String> {
    let read = page.get(offset..offset + written.len())?;
    if read == written {
        return None;
    }
    if offset == 0 && written.len() >= 3 {
        let board = |b: &[u8]| [b[0], b[1], b[2]];
        if let Some(why) = expansion_board::read_back_mismatch(board(written), board(read)) {
            return Some(why);
        }
    }
    Some(format!(
        "did not read back: {} byte(s) written at offset {} read back as others",
        written.len(),
        offset
    ))
}

/// What the calibration flags say, for a result's text.
fn calibration_flags_text(flags: u8, count: u8) -> String {
    if flags & CALIBRATION_RAM_NEWER != 0 {
        format!(
            "the flag is set: undocking writes the calibration image in RAM over the card's \
             calibration file (change count {})",
            count
        )
    } else {
        format!(
            "the flag is clear: undocking loads the card's calibration file (change count {})",
            count
        )
    }
}

/// A memory request's payload: the length, then the offset, LSB first, then any bytes to write
/// (AbstractCommsProtocolWired.shimmerUartGetMemCommand and shimmerUartSetMemCommand). The
/// identity page's offset is one byte.
fn memory_payload(property_is_card_id: bool, offset: usize, length: usize, data: &[u8]) -> Vec<u8> {
    let mut payload = vec![length as u8, (offset & 0xFF) as u8];
    if !property_is_card_id {
        payload.push(((offset >> 8) & 0xFF) as u8);
    }
    payload.extend_from_slice(data);
    payload
}

/// One request frame, and the reply it waits for: an ACK to a WRITE, a DATA_RESPONSE with the
/// same component and property to a READ.
#[derive(Debug, Clone)]
struct Exchange {
    command: u8,
    component: u8,
    property: u8,
    payload: Vec<u8>,
    /// If it fails, how many times more it is sent before the call fails with it.
    retries: u8,
}

impl Exchange {
    fn read(component: u8, property: u8, payload: Vec<u8>) -> Self {
        Exchange {
            command: READ,
            component,
            property,
            payload,
            retries: 0,
        }
    }

    fn write(component: u8, property: u8, payload: Vec<u8>) -> Self {
        Exchange {
            command: WRITE,
            ..Exchange::read(component, property, payload)
        }
    }

    /// A memory read or write of `length` bytes at `offset`.
    fn memory(command: u8, property: u8, offset: usize, length: usize, data: &[u8]) -> Self {
        let component = if property == PROPERTY_INFOMEM {
            COMPONENT_MAIN_PROCESSOR
        } else {
            COMPONENT_DAUGHTER_CARD
        };
        let card_id = component == COMPONENT_DAUGHTER_CARD && property == PROPERTY_CARD_ID;
        Exchange {
            command,
            ..Exchange::read(
                component,
                property,
                memory_payload(card_id, offset, length, data),
            )
        }
    }

    /// A read of `length` bytes of the calibration image in RAM at `offset`: `[length][offset
    /// LSB][offset MSB]`, as INFOMEM's. Length 0 reads the flags and the change count alone.
    fn calibration_page(offset: usize, length: usize) -> Self {
        Exchange::read(
            COMPONENT_MAIN_PROCESSOR,
            PROPERTY_CALIB_DUMP,
            memory_payload(false, offset, length, &[]),
        )
    }

    /// For a calibration image read, its offset and length; its reply holds two bytes more.
    fn calibration_range(&self) -> Option<(usize, usize)> {
        (self.command == READ
            && self.component == COMPONENT_MAIN_PROCESSOR
            && self.property == PROPERTY_CALIB_DUMP)
            .then(|| {
                (
                    u16::from_le_bytes([self.payload[1], self.payload[2]]) as usize,
                    self.payload[0] as usize,
                )
            })
    }

    /// For a memory request, its offset and length.
    fn memory_range(&self) -> Option<(usize, usize)> {
        match (self.component, self.property) {
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM)
            | (COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_MEM) => Some((
                u16::from_le_bytes([self.payload[1], self.payload[2]]) as usize,
                self.payload[0] as usize,
            )),
            (COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => {
                Some((self.payload[1] as usize, self.payload[0] as usize))
            }
            _ => None,
        }
    }

    /// E.g. "READ MAIN_PROCESSOR MAC", "WRITE MAIN_PROCESSOR INFOMEM@128".
    fn name(&self) -> String {
        let command = if self.command == READ {
            "READ"
        } else {
            "WRITE"
        };
        let (component, property) = match (self.component, self.property) {
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC) => ("MAIN_PROCESSOR", "MAC".to_string()),
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => ("MAIN_PROCESSOR", "VER".to_string()),
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => {
                ("MAIN_PROCESSOR", "RTC_CFG_TIME".to_string())
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_CURR_LOCAL_TIME) => {
                ("MAIN_PROCESSOR", "CURR_LOCAL_TIME".to_string())
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_INFOMEM) => {
                ("MAIN_PROCESSOR", "INFOMEM".to_string())
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_ENTER_BOOTLOADER) => {
                ("MAIN_PROCESSOR", "ENTER_BOOTLOADER".to_string())
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_CALIB_DUMP) => match self.calibration_range() {
                Some((offset, length)) => (
                    "MAIN_PROCESSOR",
                    format!("CALIB_DUMP {}@{}", length, offset),
                ),
                None => ("MAIN_PROCESSOR", "CALIB_DUMP".to_string()),
            },
            (COMPONENT_BAT, PROPERTY_BAT_VALUE) => ("BAT", "VALUE".to_string()),
            (COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => ("DAUGHTER_CARD", "CARD_ID".to_string()),
            (COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_MEM) => {
                ("DAUGHTER_CARD", "CARD_MEM".to_string())
            }
            (COMPONENT_RADIO_BLUETOOTH, PROPERTY_BT_FW_VER) => {
                ("RADIO_BLUETOOTH", "BT_FW_VER".to_string())
            }
            (COMPONENT_TEST, suite) => ("TEST", format!("suite {}", suite)),
            (component, property) => ("component", format!("{:#04X}/{:#04X}", component, property)),
        };
        match self.memory_range() {
            Some((offset, _)) => format!("{} {} {}@{}", command, component, property, offset),
            None => format!("{} {} {}", command, component, property),
        }
    }
}

/// What a queued call does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Job {
    /// Identifies the device and reads its configuration.
    Connect,
    Request(DockRequest),
    /// Runs this factory test suite.
    FactoryTest(u8),
}

/// A call, from when it is made until its result.
struct Call {
    job: Job,
    /// Its frames still to send; planned when its turn comes (`plan`), so that a configuration
    /// write is compared with what the device holds then.
    exchanges: VecDeque<Exchange>,
    planned: bool,
    /// The bytes a configuration or expansion board memory write sends, or the memory a read
    /// asks for (offset, length).
    bytes: Vec<u8>,
    offset: usize,
    length: usize,
    /// What its reads gathered, in order.
    read: Vec<u8>,
    /// The configuration chunks a write sends, and how many the device acknowledged.
    chunks: Vec<Range<usize>>,
    acknowledged: usize,
    /// Whether a configuration write sets the clock first (`clock_with_configuration` when it was
    /// queued), and whether the device acknowledged the clock.
    set_clock: bool,
    clock_set: bool,
    /// The calibration flags and change count a calibration read last took, and how many times
    /// a calibration dump read started again because the count moved.
    calibration: Option<(u8, u8)>,
    restarts: u8,
    /// The first failure, which ends it (or, for a configuration write, its writes).
    failure: Option<(DockOutcome, String)>,
    /// What a complete call reports.
    text: String,
}

impl Call {
    fn new(job: Job) -> Self {
        Call {
            job,
            exchanges: VecDeque::new(),
            planned: false,
            bytes: Vec::new(),
            offset: 0,
            length: 0,
            read: Vec::new(),
            chunks: Vec::new(),
            acknowledged: 0,
            set_clock: false,
            clock_set: false,
            calibration: None,
            restarts: 0,
            failure: None,
            text: String::new(),
        }
    }
}

pub struct DockProtocol {
    model: DeviceModel,
    mac: Option<String>,
    state: State,
    /// The calls made and not yet ended, the one being served first.
    calls: VecDeque<Call>,
    /// When the frame in flight times out; None while none is.
    deadline: Option<u64>,
    rx: Vec<u8>,
    dropped: usize,
    /// A frame whose CRC failed came while a reply was awaited.
    damaged: bool,
    /// A factory test, from its command until the link is handed back.
    factory_test: Option<FactoryTest>,
    link_lost: bool,
    /// When the device's clock was last set, as `read_clock_set_time` last read it.
    clock_set_time: Option<i64>,
    /// Whether a configuration write sets the device's clock first
    /// (`set_clock_with_configuration`).
    clock_with_configuration: bool,
}

impl Default for DockProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl DockProtocol {
    pub fn new() -> Self {
        DockProtocol {
            model: DeviceModel::new(),
            mac: None,
            state: State::Disconnected,
            calls: VecDeque::new(),
            deadline: None,
            rx: Vec::new(),
            dropped: 0,
            damaged: false,
            factory_test: None,
            link_lost: false,
            clock_set_time: None,
            clock_with_configuration: true,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The device as `connect` identified it, with the configuration bytes it holds as last read
    /// (`DeviceModel::config`); `configure::Configuration::of` edits them. Complete once READY.
    pub fn model(&self) -> &DeviceModel {
        &self.model
    }

    /// The device's Bluetooth MAC, as it answered READ MAC: 12 upper-case hex digits in the order
    /// it sent them (CommsProtocolWiredShimmerViaDock.readMacId, UtilShimmer.bytesToHexString).
    /// None until then.
    pub fn mac_address(&self) -> Option<&str> {
        self.mac.as_deref()
    }

    /// The time the device's clock was last set to, in milliseconds since 1970, as
    /// `read_clock_set_time` last read it; None before.
    pub fn clock_set_time(&self) -> Option<i64> {
        self.clock_set_time
    }

    /// Whether a configuration write sets the device's clock first
    /// (`set_clock_with_configuration`); true unless a host turned it off.
    pub fn clock_with_configuration(&self) -> bool {
        self.clock_with_configuration
    }

    /// Whether a configuration write sets the device's clock to the wall clock first (C ABI 31),
    /// as Consensys writes a docked device's configuration (BasicDock.CallableWriteConfig: the
    /// clock from the PC's time, writeRealWorldClockFromPcTime, then the configuration). On by
    /// default. The clock goes first, stamped when sent as `set_real_time_clock`'s is, and even
    /// when no chunk differs; if the device does not acknowledge it, no chunk is sent, as
    /// Consensys does not write the configuration once the clock fails, and the result says so.
    /// Off, a configuration write leaves the clock alone. A write takes the setting as it is when
    /// the write is called; it can be changed at any time, and sends nothing.
    pub fn set_clock_with_configuration(&mut self, on: bool) {
        self.clock_with_configuration = on;
    }

    /// When the host should next call `tick`, on the monotonic clock, or None if nothing is
    /// pending: the reply awaited, or the factory test's report.
    pub fn next_deadline(&self) -> Option<u64> {
        match self.factory_test.as_ref() {
            Some(test) if test.is_running() => test.deadline(),
            _ => self.deadline,
        }
    }

    // --- Calls from the host -------------------------------------------------------------------

    /// Call once the port is open: identifies the device, as the Java dock does when a device is
    /// docked (AbstractDock.readMacId, readHwFwVersion, readDaughterCardId, then the
    /// configuration): READ MAC, sent once more if it fails (READ_MAC_RETRY_ATTEMPTS); READ VER,
    /// which must name a Shimmer3 or Shimmer3R on firmware the library supports; the expansion
    /// board's identity page; and the configuration, in three chunks of 128 from offset 0
    /// (BasicDock.internalReadInfoMemByUart). Then INITIALISED and READY; if any of them fails,
    /// an ERROR and FAILED.
    pub fn connect(&mut self, now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if self.link_lost {
            out.events.push(DockEvent::Error(
                "this link was lost; use a new DockProtocol for a new connection".into(),
            ));
            return out;
        }
        if self.state != State::Disconnected {
            let why = format!("connect() called in state {:?}", self.state);
            self.failed(why, &mut out);
            return out;
        }
        self.set_state(State::Connecting, &mut out);
        self.calls.push_back(Call::new(Job::Connect));
        self.send_next(now, &mut out);
        out
    }

    /// The host lost the link. DISCONNECTED for good: every call not yet ended ends unfinished,
    /// and later bytes, ticks and calls are ignored.
    pub fn link_lost(&mut self, reason: &str, _now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if self.link_lost {
            return out;
        }
        self.end_all("the link was lost", FactoryTestOutcome::LinkLost, &mut out);
        self.link_lost = true;
        self.rx.clear();
        out.events.push(DockEvent::LinkLost(reason.into()));
        self.set_state(State::Disconnected, &mut out);
        out
    }

    /// Reads the battery, as the Java driver's readBattStatus: READ BAT VALUE, read as
    /// `BatteryStatus::from_reply` reads the Bluetooth reply's same three bytes. A BATTERY, then
    /// its result.
    pub fn read_battery(&mut self, now: Time) -> DockOutput {
        let read = Exchange::read(COMPONENT_BAT, PROPERTY_BAT_VALUE, Vec::new());
        self.request("read_battery", DockRequest::ReadBattery, read, now)
    }

    /// Reads the device's clock, as the Java driver's readCurrentTime: READ CURR_LOCAL_TIME. A
    /// REAL_TIME_CLOCK, then its result.
    pub fn read_real_time_clock(&mut self, now: Time) -> DockOutput {
        let read = Exchange::read(
            COMPONENT_MAIN_PROCESSOR,
            PROPERTY_CURR_LOCAL_TIME,
            Vec::new(),
        );
        self.request(
            "read_real_time_clock",
            DockRequest::ReadRealTimeClock,
            read,
            now,
        )
    }

    /// Sets the device's clock to the wall clock, as the Java driver's
    /// writeRealWorldClockFromPcTime: WRITE RTC_CFG_TIME, stamped with `now.wall_ms` when it is
    /// sent (`protocol::rtc_bytes`, as SET_RWC over Bluetooth).
    pub fn set_real_time_clock(&mut self, now: Time) -> DockOutput {
        let write = Exchange::write(COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME, Vec::new());
        self.request(
            "set_real_time_clock",
            DockRequest::SetRealTimeClock,
            write,
            now,
        )
    }

    /// Reads the time the device's clock was last set to, as the Java driver's
    /// readRealWorldClockConfigTime: READ RTC_CFG_TIME, whose 8 bytes are the ticks it was set to
    /// (ShimRtc_getRwcConfigTime), converted as `read_real_time_clock` converts the clock. It is
    /// `clock_set_time` from then on, and the result's text gives it.
    pub fn read_clock_set_time(&mut self, now: Time) -> DockOutput {
        let read = Exchange::read(COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME, Vec::new());
        self.request("read_clock_set_time", DockRequest::ReadClockSetTime, read, now)
    }

    /// Writes bytes into the expansion board's identity page at `offset`, as the Java driver's
    /// writeDaughterCardId: WRITE CARD_ID, `[length][offset][bytes]`, the page the EEPROM's first
    /// 16 bytes (the board's ID, revision and special revision first). Then the page is read back
    /// (READ CARD_ID, 16 bytes from 0) and the board it names taken into the model, as `connect`
    /// takes it, since the board decides the sensors; the result's text names it. The firmware
    /// takes a length up to 16 at an offset below 16 and writes past the page if the two run over
    /// it (ShimDock_processCmd), so a range outside the page, or of no bytes, fails the protocol
    /// and is not sent. The read-back is the proof the write landed: if its bytes at `offset` are
    /// not the bytes written (an EEPROM write that failed), the result's outcome is
    /// `MalformedReply`, and its text says what was written and what read back.
    pub fn write_expansion_board_id(&mut self, offset: u8, bytes: &[u8], now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        let call = "write_expansion_board_id";
        if !self.accepts(call, &mut out) {
            return out;
        }
        if bytes.is_empty() || offset as usize + bytes.len() > CARD_ID_SIZE {
            let why = format!(
                "{}() given {} byte(s) at offset {}; the identity page is offsets 0 to {}",
                call,
                bytes.len(),
                offset,
                CARD_ID_SIZE - 1
            );
            self.failed(why, &mut out);
            return out;
        }
        let mut queued = Call::new(Job::Request(DockRequest::WriteExpansionBoardId));
        queued.offset = offset as usize;
        queued.bytes = bytes.to_vec();
        queued.exchanges.push_back(Exchange::memory(
            WRITE,
            PROPERTY_CARD_ID,
            offset as usize,
            bytes.len(),
            bytes,
        ));
        queued.exchanges.push_back(Exchange::memory(
            READ,
            PROPERTY_CARD_ID,
            0,
            CARD_ID_SIZE,
            &[],
        ));
        queued.planned = true;
        self.queue(queued, now, out)
    }

    /// Programs the board's identity, its SR number, as Consensys's factory build does with
    /// "Program Exp. Board ID" (DockManager.writeExpansionBoardId, then
    /// CommsProtocolWiredShimmerViaDock.writeDaughterCardId): `board` is the ID, revision and
    /// special revision, written as the whole 16-byte identity page at offset 0
    /// (`expansion_board::id_page`, `[id, revision, special revision, 0xFF × 13]`) by
    /// `write_expansion_board_id`, and read back as that reads it. An ID of 0 or 255, the "no
    /// board" patterns, is refused at once: its result's outcome is `BadArgument`, as the firmware
    /// answers an argument it does not take, and nothing is sent. The device keeps what it decided
    /// from the old board at boot until it restarts.
    pub fn write_expansion_board(&mut self, board: [u8; 3], now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.accepts("write_expansion_board", &mut out) {
            return out;
        }
        match expansion_board::id_page_of(board) {
            Ok(page) => self.write_expansion_board_id(0, &page, now),
            Err(why) => {
                let request = DockRequest::WriteExpansionBoardId;
                out.events.push(DockEvent::RequestResult {
                    request,
                    outcome: DockOutcome::BadArgument,
                    text: format!("{}: not sent; {}", request.what(), why),
                });
                out
            }
        }
    }

    /// Has a Shimmer3R reboot into its bootloader `seconds` from now, for a firmware update over
    /// the cable, as the Java driver's writeJumpToBootloaderMode: WRITE ENTER_BOOTLOADER with the
    /// one byte; 0 cancels a reboot armed before (ShimDock_processCmd: RTC_setAlarmRebootToBootloader).
    /// The device acknowledges it and goes on until then, and the link then drops. Only a
    /// Shimmer3R from LogAndStream v1.00.027 has it (log-and-stream-common, with the
    /// reboot-to-bootloader alarm); a Shimmer3, and an earlier Shimmer3R, answer BAD_CMD, so on
    /// them it is not sent, and its result says so with that outcome.
    pub fn enter_bootloader(&mut self, seconds: u8, now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.accepts("enter_bootloader", &mut out) {
            return out;
        }
        let m = &self.model;
        let refusal = if m.hardware_version != SHIMMER_3R {
            Some("a Shimmer3 has no bootloader entry over the dock".to_string())
        } else if m.firmware_version < (1, 0, 27) {
            Some(format!(
                "{} has no bootloader entry over the dock; it came with v1.00.027",
                m.firmware_version_text()
            ))
        } else {
            None
        };
        if let Some(why) = refusal {
            let request = DockRequest::EnterBootloader;
            out.events.push(DockEvent::RequestResult {
                request,
                outcome: DockOutcome::BadCommand,
                text: format!("{}: not sent; {}", request.what(), why),
            });
            return out;
        }
        let write = Exchange::write(COMPONENT_MAIN_PROCESSOR, PROPERTY_ENTER_BOOTLOADER, vec![seconds]);
        let mut queued = Call::new(Job::Request(DockRequest::EnterBootloader));
        queued.exchanges.push_back(write);
        queued.planned = true;
        queued.length = seconds as usize;
        self.queue(queued, now, out)
    }

    /// Reads the configuration bytes again (`connect` read them), in three chunks of 128 from
    /// offset 0, as the Java dock reads them (BasicDock.internalReadInfoMemByUart), into
    /// `model`.
    pub fn read_configuration(&mut self, now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.accepts("read_configuration", &mut out) {
            return out;
        }
        let call = Call::new(Job::Request(DockRequest::ReadConfiguration));
        self.queue(call, now, out)
    }

    /// Writes configuration bytes the host built (`configure::Configuration`), as the Java dock
    /// writes them (BasicDock.internalWriteShimmerInfoMemByUartFromCallable): in chunks of 128
    /// from offset 0, each acknowledged before the next. As over Bluetooth
    /// (`LogAndStreamProtocol::write_configuration`), only the chunks that differ from what the
    /// device holds when the write's turn comes are sent, so that nothing else moves; then the
    /// configuration is read back into `model`, because the firmware corrects what it is sent
    /// (ShimConfig_checkAndCorrectConfig) and owns the MAC (bytes 224-229) and its configuration
    /// file's flag (byte 230, bit 0). The result counts the other bytes it stored otherwise. If a
    /// chunk fails, the chunks after it are not sent, and what the device holds is still read
    /// back. Each ExG chip's CONFIG2 is written with VREF_4V clear, the 2.42 V reference
    /// (`exg::CONFIG2_VREF_4V`). Bytes of another length than the device's configuration fail the
    /// protocol, as a call in the wrong state does. Unless a host turned it off
    /// (`set_clock_with_configuration`), the device's clock is set to the wall clock first, as
    /// Consensys does, and if it is not, no chunk is sent.
    pub fn write_configuration(&mut self, bytes: &[u8], now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.accepts("write_configuration", &mut out) {
            return out;
        }
        let held = self.model.config_byte_length();
        if bytes.len() != held {
            let why = format!(
                "write_configuration() given {} bytes; the device's configuration is {}",
                bytes.len(),
                held
            );
            self.failed(why, &mut out);
            return out;
        }
        let mut call = Call::new(Job::Request(DockRequest::WriteConfiguration));
        call.bytes = bytes.to_vec();
        // Never the 4.033 V ExG reference (`exg::CONFIG2_VREF_4V`).
        crate::logandstream::exg::config_reference_at_2v42(&mut call.bytes);
        call.set_clock = self.clock_with_configuration;
        self.queue(call, now, out)
    }

    /// Reads `length` bytes of the expansion board's memory from host `offset` (READ CARD_MEM,
    /// the EEPROM's bytes from `offset` + 16), in chunks of 128, as the Java driver's
    /// readDaughterCardMemory reads one. An EXPANSION_BOARD_MEMORY with them all, then its result.
    /// A range outside the memory (`EXPANSION_BOARD_MEMORY_SIZE`), or of no bytes, fails the
    /// protocol, as an argument a call does not take does.
    pub fn read_expansion_board_memory(
        &mut self,
        offset: u16,
        length: usize,
        now: Time,
    ) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.memory_range_taken("read_expansion_board_memory", offset, length, &mut out) {
            return out;
        }
        let mut call = Call::new(Job::Request(DockRequest::ReadExpansionBoardMemory));
        call.offset = offset as usize;
        call.length = length;
        self.queue(call, now, out)
    }

    /// Writes bytes to the expansion board's memory at host `offset` (WRITE CARD_MEM), in chunks
    /// of 128, each acknowledged before the next, as the Java driver's writeDaughterCardMemory
    /// writes one. The name record (`names`) is in this memory. A range outside it fails the
    /// protocol, as for a read.
    pub fn write_expansion_board_memory(
        &mut self,
        offset: u16,
        bytes: &[u8],
        now: Time,
    ) -> DockOutput {
        let mut out = DockOutput::default();
        let call_name = "write_expansion_board_memory";
        if !self.memory_range_taken(call_name, offset, bytes.len(), &mut out) {
            return out;
        }
        let mut call = Call::new(Job::Request(DockRequest::WriteExpansionBoardMemory));
        call.offset = offset as usize;
        call.bytes = bytes.to_vec();
        self.queue(call, now, out)
    }

    /// Reads the Bluetooth module's version, as the Java driver's readBtFwVersion: READ
    /// RADIO_BLUETOOTH BT_FW_VER, whose payload is the text the firmware read from its module, an
    /// RN4678's or RN42's banner on a Shimmer3 and the IF820's on a Shimmer3R. The result's text
    /// is it, whole, as the driver keeps it (BluetoothModuleVersionDetails.parseBtModuleVerBytes)
    /// and as `LogAndStreamProtocol::read_bluetooth_module_version` gives it. An empty payload is
    /// a complete result with an empty text: the firmware has none when the module has not been
    /// asked since it started, which the driver reports as an error.
    pub fn read_bluetooth_module_version(&mut self, now: Time) -> DockOutput {
        let read = Exchange::read(COMPONENT_RADIO_BLUETOOTH, PROPERTY_BT_FW_VER, Vec::new());
        let request = DockRequest::ReadBluetoothModuleVersion;
        self.request("read_bluetooth_module_version", request, read, now)
    }

    /// Reads the docked unit's calibration flags: READ CALIB_DUMP with length 0 (log-and-stream-
    /// common DEV-1826, `docs/SHIMMER3_DOCK_PROTOCOL.md` §4.5; the Java driver has no such
    /// request). A CALIBRATION_DUMP with the flags and the change count and no bytes, then its
    /// result, whose text says what the flag means.
    ///
    /// While a unit is docked, the card is the host's, so a calibration written over Bluetooth
    /// cannot reach the card's calibration file. The firmware keeps it in RAM and sets the flag
    /// (`CALIBRATION_RAM_NEWER`) instead, and undocking writes the image in RAM over the file.
    /// Clear, undocking loads the card's file. Set, `read_calibration_dump` reads the image the
    /// file is about to be replaced by.
    ///
    /// A Shimmer3R on a USB-C cable, in no dock or base, does not count itself docked, though the
    /// host has its card. It writes the card's file at once, through a mount of its own, and the
    /// flag stays clear. So there a clear flag does not mean that the file the host reads is up
    /// to date; the count still moves with each write (`bindings/HOST.md`).
    ///
    /// Firmware without the property answers BAD_CMD: the result's outcome is `BadCommand`, and
    /// its text says this firmware cannot be asked. Nothing else changes; the protocol stays
    /// READY.
    pub fn read_calibration_flags(&mut self, now: Time) -> DockOutput {
        let read = Exchange::calibration_page(0, 0);
        let request = DockRequest::ReadCalibrationFlags;
        self.request("read_calibration_flags", request, read, now)
    }

    /// Reads the docked unit's calibration image in RAM, whole: READ CALIB_DUMP in pages of 128
    /// from offset 0, for as long as its first two bytes say (they do not count themselves), as
    /// the Bluetooth link's GET_CALIB_DUMP is read. Every reply carries the flags and the change
    /// count. The count moves whenever the image changes, so if it differs from the first page's,
    /// a Bluetooth write landed between the pages, and the image is read again from offset 0, with
    /// a DISCARDED saying so. After `CALIBRATION_DUMP_READS` reads that each changed, the result's
    /// outcome is `ChangedDuringRead`.
    ///
    /// Read whole, a CALIBRATION_DUMP with the last page's flags and count and the image, then
    /// its result. The image is a calibration dump, as the card's file holds one. A length that
    /// reads more than `CALIBRATION_RAM_SIZE` ends the read `MalformedReply`. Firmware without the
    /// property answers BAD_CMD, as for `read_calibration_flags`.
    pub fn read_calibration_dump(&mut self, now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.accepts("read_calibration_dump", &mut out) {
            return out;
        }
        let call = Call::new(Job::Request(DockRequest::ReadCalibrationDump));
        self.queue(call, now, out)
    }

    /// Clears the docked unit's calibration flag: WRITE CALIB_DUMP with the one byte 0. At undock
    /// the unit then loads the card's calibration file and rebuilds its configuration from it,
    /// rather than writing its image in RAM over the file. So a host clears it only once it has
    /// written the file it wants the unit to take: a host that clears it without writing the file
    /// gives up a calibration written over Bluetooth while docked. Firmware without the property
    /// answers BAD_CMD, as for `read_calibration_flags`.
    pub fn clear_calibration_flag(&mut self, now: Time) -> DockOutput {
        let write = Exchange::write(COMPONENT_MAIN_PROCESSOR, PROPERTY_CALIB_DUMP, vec![0]);
        let request = DockRequest::ClearCalibrationFlag;
        self.request("clear_calibration_flag", request, write, now)
    }

    /// Runs the firmware's factory self-test (`factory_test`: 0 everything, 1 the LEDs, 2 the
    /// chips, 3 the LEDs in the device's operating states), as the Java driver's readMainTest:
    /// WRITE to the TEST component, the suite as its property, no payload. The device
    /// acknowledges it and then prints the same report it prints over Bluetooth, as plain text on
    /// this link, which is read as `LogAndStreamProtocol::start_factory_test` reads it, with the
    /// same time for each suite (the Java driver gives every suite 60 s, which the LED states'
    /// fifteen steps of 5 s outrun). The state is FACTORY_TESTING from its command until the
    /// report ends, and calls made meanwhile wait, since the firmware's main loop is blocked. It
    /// ends with one FACTORY_TEST_RESULT: complete; refused (an error reply); unanswered (no ACK
    /// within `REPLY_TIMEOUT_MS`, or a damaged one); incomplete; or the link lost. A docked
    /// Shimmer3 does not test its ExG chips when it prints to the dock, and its report says so with
    /// a FAIL line (shimmer3-firmware `hal_FactoryTest.c`, SPI_test). A suite the firmware does not
    /// run (`DeviceModel::runs_factory_test_suite`), which it answers BAD_CMD, fails the protocol
    /// and is not sent, as over Bluetooth.
    pub fn start_factory_test(&mut self, suite: u8, now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.accepts("start_factory_test", &mut out) {
            return out;
        }
        if !self.model.runs_factory_test_suite(suite) {
            let why = format!(
                "start_factory_test() given suite {}, which {} does not run",
                suite,
                self.model.firmware_version_text()
            );
            self.failed(why, &mut out);
            return out;
        }
        let mut call = Call::new(Job::FactoryTest(suite));
        call.exchanges
            .push_back(Exchange::write(COMPONENT_TEST, suite, Vec::new()));
        call.planned = true;
        self.queue(call, now, out)
    }

    /// Bytes received from the device, in the order they arrived.
    pub fn receive(&mut self, data: &[u8], now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        self.rx.extend_from_slice(data);
        // Read from `at`, and what was read taken off once at the end: dropping a byte at a time
        // from the front would move the rest each time.
        let mut at = 0;
        while at < self.rx.len() && self.state != State::Failed {
            if let Some(test) = self.factory_test.as_mut().filter(|t| t.is_running()) {
                // Every byte is the report's, up to the end of its TEST END line.
                match test.receive(&self.rx[at..], now.monotonic_ms) {
                    None => at = self.rx.len(),
                    Some(end) => {
                        at += end;
                        self.finish_factory_test(FactoryTestOutcome::Complete, now, &mut out);
                    }
                }
                continue;
            }
            match front(&self.rx[at..]) {
                Front::Partial => break,
                Front::Junk => {
                    at += 1;
                    self.dropped += 1;
                }
                Front::Damaged => {
                    at += 1;
                    self.dropped += 1;
                    self.damaged |= self.deadline.is_some();
                }
                Front::Frame(frame, size) => {
                    at += size;
                    if !self.take_reply(frame, now, &mut out) {
                        self.dropped += size;
                    }
                }
            }
        }
        self.rx.drain(..at.min(self.rx.len()));
        if self.damaged && self.deadline.is_some() {
            self.exchange_failed(DockOutcome::DamagedReply, now, &mut out);
        }
        self.report_dropped(&mut out);
        out
    }

    /// Ends a request whose reply has not come in time, and moves the factory test on.
    pub fn tick(&mut self, now: Time) -> DockOutput {
        let mut out = DockOutput::default();
        if self.link_lost || self.state == State::Failed {
            return out;
        }
        if let Some(test) = self.factory_test.as_mut().filter(|t| t.is_running()) {
            match test.due(now.monotonic_ms) {
                Some(Due::Incomplete { hand_back: false }) => {
                    // The firmware cannot be stopped: its report is still coming, and is swallowed.
                    let report = test.report(FactoryTestOutcome::Incomplete);
                    test.drain(now.monotonic_ms);
                    self.dropped += test.dropped().0;
                    self.report_dropped(&mut out);
                    out.events.push(DockEvent::FactoryTestResult(report));
                }
                Some(_) => self.finish_factory_test(FactoryTestOutcome::Incomplete, now, &mut out),
                None => {}
            }
            return out;
        }
        if self.deadline.is_some_and(|d| now.monotonic_ms >= d) {
            self.exchange_failed(DockOutcome::Unanswered, now, &mut out);
        }
        out
    }

    // --- Calls and their frames ----------------------------------------------------------------

    /// Whether a call is taken: from READY, or while a factory test runs (it waits for the test's
    /// end). Before the device is identified, or after the protocol failed, the call fails the
    /// protocol; after the link was lost, it is ignored.
    fn accepts(&mut self, call: &str, out: &mut DockOutput) -> bool {
        if self.link_lost {
            return false;
        }
        match self.state {
            State::Ready | State::FactoryTesting => true,
            state => {
                self.failed(format!("{}() called in state {:?}", call, state), out);
                false
            }
        }
    }

    fn memory_range_taken(
        &mut self,
        call: &str,
        offset: u16,
        length: usize,
        out: &mut DockOutput,
    ) -> bool {
        if !self.accepts(call, out) {
            return false;
        }
        if length == 0 || offset as usize + length > EXPANSION_BOARD_MEMORY_SIZE {
            let why = format!(
                "{}() given {} byte(s) at offset {}; the expansion board memory is offsets 0 to {}",
                call,
                length,
                offset,
                EXPANSION_BOARD_MEMORY_SIZE - 1
            );
            self.failed(why, out);
            return false;
        }
        true
    }

    /// A call of one frame.
    fn request(
        &mut self,
        call: &str,
        request: DockRequest,
        exchange: Exchange,
        now: Time,
    ) -> DockOutput {
        let mut out = DockOutput::default();
        if !self.accepts(call, &mut out) {
            return out;
        }
        let mut queued = Call::new(Job::Request(request));
        queued.exchanges.push_back(exchange);
        queued.planned = true;
        self.queue(queued, now, out)
    }

    fn queue(&mut self, call: Call, now: Time, mut out: DockOutput) -> DockOutput {
        self.calls.push_back(call);
        self.send_next(now, &mut out);
        out
    }

    /// The configuration's reads: chunks of 128 from its start (offset 0).
    fn configuration_reads(&self) -> Vec<Exchange> {
        let start = self.model.config_byte_start_address();
        let length = self.model.config_byte_length();
        (0..length)
            .step_by(MEMORY_CHUNK)
            .map(|at| {
                let size = MEMORY_CHUNK.min(length - at);
                Exchange::memory(READ, PROPERTY_INFOMEM, start + at, size, &[])
            })
            .collect()
    }

    /// The frames of a call whose turn has come.
    fn plan(&self, call: &mut Call) {
        call.planned = true;
        match call.job {
            Job::Connect => {
                let mut mac = Exchange::read(COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC, Vec::new());
                mac.retries = 1;
                call.exchanges.push_back(mac);
                call.exchanges.push_back(Exchange::read(
                    COMPONENT_MAIN_PROCESSOR,
                    PROPERTY_VER,
                    Vec::new(),
                ));
                // The rest once the versions say the device is one the library supports.
            }
            Job::Request(DockRequest::ReadConfiguration) => {
                call.exchanges.extend(self.configuration_reads())
            }
            Job::Request(DockRequest::WriteConfiguration) => {
                if call.set_clock {
                    // The clock first, stamped when sent (`send_next`), as Consensys sets it
                    // before it writes the configuration.
                    call.exchanges.push_back(Exchange::write(
                        COMPONENT_MAIN_PROCESSOR,
                        PROPERTY_RTC_CFG_TIME,
                        Vec::new(),
                    ));
                }
                let held = &self.model.config;
                let start = self.model.config_byte_start_address();
                for at in (0..call.bytes.len()).step_by(MEMORY_CHUNK) {
                    let end = (at + MEMORY_CHUNK).min(call.bytes.len());
                    if held.get(at..end) != Some(&call.bytes[at..end]) {
                        call.chunks.push(at..end);
                        let data = &call.bytes[at..end];
                        call.exchanges.push_back(Exchange::memory(
                            WRITE,
                            PROPERTY_INFOMEM,
                            start + at,
                            data.len(),
                            data,
                        ));
                    }
                }
                if !call.chunks.is_empty() {
                    call.exchanges.extend(self.configuration_reads());
                }
            }
            Job::Request(DockRequest::ReadExpansionBoardMemory) => {
                for at in (call.offset..call.offset + call.length).step_by(MEMORY_CHUNK) {
                    let size = MEMORY_CHUNK.min(call.offset + call.length - at);
                    call.exchanges.push_back(Exchange::memory(
                        READ,
                        PROPERTY_CARD_MEM,
                        at,
                        size,
                        &[],
                    ));
                }
            }
            Job::Request(DockRequest::ReadCalibrationDump) => {
                // The first page; it says how many more there are (`take_calibration_page`).
                call.exchanges
                    .push_back(Exchange::calibration_page(0, MEMORY_CHUNK));
            }
            Job::Request(DockRequest::WriteExpansionBoardMemory) => {
                for (i, data) in call.bytes.chunks(MEMORY_CHUNK).enumerate() {
                    let at = call.offset + i * MEMORY_CHUNK;
                    call.exchanges.push_back(Exchange::memory(
                        WRITE,
                        PROPERTY_CARD_MEM,
                        at,
                        data.len(),
                        data,
                    ));
                }
            }
            Job::Request(_) | Job::FactoryTest(_) => {}
        }
    }

    /// Sends the next frame, if none is in flight and the link is free: the served call's next,
    /// or, once it has none left, its result and the next call's first.
    fn send_next(&mut self, now: Time, out: &mut DockOutput) {
        loop {
            if self.deadline.is_some()
                || self.factory_test.is_some()
                || matches!(self.state, State::Failed | State::Disconnected)
            {
                return;
            }
            let Some(mut call) = self.calls.pop_front() else {
                return;
            };
            if !call.planned {
                self.plan(&mut call);
            }
            let Some(exchange) = call.exchanges.front() else {
                self.finish(call, out);
                continue;
            };
            let mut payload = exchange.payload.clone();
            if exchange.command == WRITE && exchange.property == PROPERTY_RTC_CFG_TIME {
                // Stamped when sent, not when queued.
                payload = rtc_bytes(now.wall_ms).to_vec();
            }
            let frame = request_frame(
                exchange.command,
                exchange.component,
                exchange.property,
                &payload,
            );
            if let Job::FactoryTest(suite) = call.job {
                let mut test = FactoryTest::new(suite);
                test.sent(now.monotonic_ms);
                self.factory_test = Some(test);
                self.set_state(State::FactoryTesting, out);
            }
            self.calls.push_front(call);
            self.deadline = Some(now.monotonic_ms + REPLY_TIMEOUT_MS);
            self.damaged = false;
            out.writes.push(frame);
            return;
        }
    }

    /// A frame from the device: the reply awaited, an error ending it, or neither (false), which
    /// is dropped. As AbstractCommsProtocolWired.checkIfListContainsResponse matches them: an ACK
    /// answers a WRITE, and a DATA_RESPONSE answers a READ of its component and property; an
    /// error answers either (processUnexpectedResponse).
    fn take_reply(&mut self, frame: Frame, now: Time, out: &mut DockOutput) -> bool {
        if self.deadline.is_none() {
            return false;
        }
        let Some(exchange) = self.calls.front().and_then(|c| c.exchanges.front()) else {
            return false;
        };
        if let Some(outcome) = DockOutcome::of_error_reply(frame.command) {
            self.exchange_failed(outcome, now, out);
            return true;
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
            self.exchange_done(&frame.payload, now, out);
        }
        answers
    }

    /// The frame in flight was answered: its reply taken in, and the next frame sent.
    fn exchange_done(&mut self, payload: &[u8], now: Time, out: &mut DockOutput) {
        self.deadline = None;
        self.damaged = false;
        let mut call = self.calls.pop_front().expect("a call being served");
        let exchange = call.exchanges.pop_front().expect("a frame in flight");
        if let Err(why) = self.take_in(&mut call, &exchange, payload, out) {
            let why = format!("the reply to {}: {}", exchange.name(), why);
            call.exchanges.push_front(exchange);
            self.calls.push_front(call);
            self.fail_exchange(DockOutcome::MalformedReply, why, now, out);
            return;
        }
        if self.state == State::Failed {
            return;
        }
        if matches!(call.job, Job::FactoryTest(_)) {
            // The firmware runs the test, and prints its report, once this ACK is queued: the
            // bytes from here on are the report's.
            if let Some(test) = self.factory_test.as_mut() {
                test.acknowledged(now.monotonic_ms);
            }
            return;
        }
        self.calls.push_front(call);
        self.send_next(now, out);
    }

    /// Takes in a reply's payload; Err says why it does not hold what its property holds.
    fn take_in(
        &mut self,
        call: &mut Call,
        exchange: &Exchange,
        payload: &[u8],
        out: &mut DockOutput,
    ) -> Result<(), String> {
        let at_least = |n: usize| {
            if payload.len() >= n {
                Ok(())
            } else {
                Err(format!("{} byte(s); it holds {}", payload.len(), n))
            }
        };
        if exchange.command == WRITE {
            if exchange.property == PROPERTY_RTC_CFG_TIME {
                call.clock_set = true;
            } else {
                call.acknowledged += 1;
            }
            return Ok(());
        }
        if let Some((_, length)) = exchange.memory_range() {
            if payload.len() != length {
                return Err(format!(
                    "{} byte(s); {} were asked for",
                    payload.len(),
                    length
                ));
            }
        }
        match (exchange.component, exchange.property) {
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_MAC) => {
                at_least(6)?;
                self.mac = Some(payload[..6].iter().map(|b| format!("{:02X}", b)).collect());
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_VER) => {
                // ShimmerVerObject.parseVersionByteArray: a one-byte hardware version in 7
                // bytes, a two-byte one in 8. The firmware sends 7.
                let (hardware, six) = match payload.len() {
                    7 => (u16::from(payload[0]), &payload[1..7]),
                    8 => (u16::from_le_bytes([payload[0], payload[1]]), &payload[2..8]),
                    n => return Err(format!("{} byte(s); it holds 7 or 8", n)),
                };
                self.model
                    .apply_hardware_version(u8::try_from(hardware).unwrap_or(0));
                self.model.apply_firmware_version(six);
                let unsupported = if !self.model.is_supported_hardware() {
                    Some(format!(
                        "device reports hardware version {}, not a Shimmer3 or Shimmer3R",
                        hardware
                    ))
                } else {
                    self.model
                        .unsupported_firmware()
                        .or_else(|| older_than_the_dock_floor(&self.model))
                };
                if let Some(why) = unsupported {
                    self.failed(why, out);
                    return Ok(());
                }
                call.exchanges.push_back(Exchange::memory(
                    READ,
                    PROPERTY_CARD_ID,
                    0,
                    CARD_ID_SIZE,
                    &[],
                ));
                call.exchanges.extend(self.configuration_reads());
            }
            (COMPONENT_DAUGHTER_CARD, PROPERTY_CARD_ID) => {
                // ExpansionBoardDetails: the board's ID, revision and special revision.
                self.model.apply_expansion_board(&payload[..3]);
                if call.job == Job::Request(DockRequest::WriteExpansionBoardId) {
                    if let Some(why) = identity_not_read_back(call.offset, &call.bytes, payload) {
                        call.failure
                            .get_or_insert((DockOutcome::MalformedReply, why));
                    }
                }
            }
            (COMPONENT_BAT, PROPERTY_BAT_VALUE) => {
                at_least(3)?;
                let battery = BatteryStatus::from_reply(&payload[..3]);
                call.text = battery.summary();
                out.events.push(DockEvent::Battery(battery));
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_RTC_CFG_TIME) => {
                at_least(8)?;
                let ms = rtc_ms_from_ticks(payload[..8].try_into().expect("8 bytes"));
                self.clock_set_time = Some(ms);
                call.text = format!("{} ms since 1970", ms);
            }
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_CURR_LOCAL_TIME) => {
                at_least(8)?;
                let ms = rtc_ms_from_ticks(payload[..8].try_into().expect("8 bytes"));
                call.text = format!("{} ms since 1970", ms);
                out.events.push(DockEvent::RealTimeClock(ms));
            }
            (COMPONENT_RADIO_BLUETOOTH, PROPERTY_BT_FW_VER) => call.text = java_utf8(payload),
            (COMPONENT_MAIN_PROCESSOR, PROPERTY_CALIB_DUMP) => {
                let (offset, length) = exchange.calibration_range().expect("a calibration read");
                if payload.len() != 2 + length {
                    return Err(format!(
                        "{} byte(s); the flags, the change count and {} byte(s) were asked for",
                        payload.len(),
                        length
                    ));
                }
                let (flags, count, image) = (payload[0], payload[1], &payload[2..]);
                if call.job == Job::Request(DockRequest::ReadCalibrationDump) {
                    Self::take_calibration_page(call, offset, flags, count, image, out)?;
                } else {
                    call.calibration = Some((flags, count));
                }
            }
            _ => call.read.extend_from_slice(payload),
        }
        if call.job == Job::Connect && call.exchanges.is_empty() {
            self.model.apply_config_bytes(&call.read);
            self.set_state(State::Ready, out);
            out.events.push(DockEvent::Initialised(format!(
                "{}, {}, MAC {}",
                self.model.hardware_text(),
                self.model.firmware_version_text(),
                self.mac.as_deref().unwrap_or("unknown")
            )));
        }
        Ok(())
    }

    /// Takes in a page of the calibration image. The first page (offset 0) gives the image's
    /// length, and the pages after it are planned from that; each later page's change count must
    /// be the first's, or the image changed between them and is read again from offset 0.
    fn take_calibration_page(
        call: &mut Call,
        offset: usize,
        flags: u8,
        count: u8,
        image: &[u8],
        out: &mut DockOutput,
    ) -> Result<(), String> {
        if offset == 0 {
            // The image starts with its own length, which does not count those two bytes.
            let length = u16::from_le_bytes([image[0], image[1]]) as usize + 2;
            if length > CALIBRATION_RAM_SIZE {
                return Err(format!(
                    "the image's length reads {} byte(s), more than the {} the unit holds",
                    length, CALIBRATION_RAM_SIZE
                ));
            }
            call.calibration = Some((flags, count));
            call.length = length;
            call.read.clear();
            call.read
                .extend_from_slice(&image[..image.len().min(length)]);
            for at in (MEMORY_CHUNK..length).step_by(MEMORY_CHUNK) {
                let size = MEMORY_CHUNK.min(length - at);
                call.exchanges
                    .push_back(Exchange::calibration_page(at, size));
            }
            return Ok(());
        }
        let first = call.calibration.map_or(count, |(_, c)| c);
        if count == first {
            call.calibration = Some((flags, count));
            call.read.extend_from_slice(image);
            return Ok(());
        }
        call.exchanges.clear();
        call.restarts += 1;
        if call.restarts >= CALIBRATION_DUMP_READS {
            call.failure.get_or_insert((
                DockOutcome::ChangedDuringRead,
                format!(
                    "the image changed while it was read, each of {} times (its change count \
                     moved between its pages)",
                    CALIBRATION_DUMP_READS
                ),
            ));
            return Ok(());
        }
        out.events.push(DockEvent::Discarded(format!(
            "the calibration image changed while it was read (its change count went from {} to \
             {} at offset {}); reading it again",
            first, count, offset
        )));
        call.exchanges
            .push_back(Exchange::calibration_page(0, MEMORY_CHUNK));
        Ok(())
    }

    /// The frame in flight was refused, damaged or unanswered.
    fn exchange_failed(&mut self, outcome: DockOutcome, now: Time, out: &mut DockOutput) {
        let Some(exchange) = self.calls.front().and_then(|c| c.exchanges.front()) else {
            return;
        };
        let why = match outcome {
            DockOutcome::Unanswered => format!(
                "no reply to {} within {} ms",
                exchange.name(),
                REPLY_TIMEOUT_MS
            ),
            _ => format!("{}: {}", exchange.name(), outcome.text()),
        };
        self.fail_exchange(outcome, why, now, out);
    }

    /// The frame in flight failed: sent again if it has retries left, else its call fails.
    fn fail_exchange(
        &mut self,
        outcome: DockOutcome,
        why: String,
        now: Time,
        out: &mut DockOutput,
    ) {
        self.deadline = None;
        self.damaged = false;
        let Some(exchange) = self.calls.front_mut().and_then(|c| c.exchanges.front_mut()) else {
            return;
        };
        if exchange.retries > 0 {
            exchange.retries -= 1;
            out.events
                .push(DockEvent::Discarded(format!("{}; asking again", why)));
            self.send_next(now, out);
            return;
        }
        self.call_failed(outcome, why, now, out);
    }

    /// The served call failed. A connection fails the protocol; a factory test ends refused or
    /// unanswered; a configuration write sends none of its chunks left but still reads the
    /// configuration back; any other call ends.
    fn call_failed(&mut self, outcome: DockOutcome, why: String, now: Time, out: &mut DockOutput) {
        let Some(call) = self.calls.front_mut() else {
            return;
        };
        match call.job {
            Job::Connect => {
                self.failed(format!("connect: {}", why), out);
                return;
            }
            Job::FactoryTest(_) => {
                self.calls.pop_front();
                let outcome = match outcome {
                    DockOutcome::BadCommand | DockOutcome::BadArgument | DockOutcome::BadCrc => {
                        FactoryTestOutcome::Refused
                    }
                    _ => FactoryTestOutcome::Unanswered,
                };
                out.events
                    .push(DockEvent::Discarded(format!("factory test: {}", why)));
                self.finish_factory_test(outcome, now, out);
                return;
            }
            Job::Request(DockRequest::WriteConfiguration) => {
                call.exchanges.retain(|e| e.command == READ);
            }
            Job::Request(_) => call.exchanges.clear(),
        }
        call.failure.get_or_insert((outcome, why));
        self.send_next(now, out);
    }

    /// A call has no frames left: its result.
    fn finish(&mut self, call: Call, out: &mut DockOutput) {
        let Job::Request(request) = call.job else {
            return;
        };
        let what = request.what();
        let config_read_back = call.read.len() == self.model.config_byte_length();
        let text = match request {
            DockRequest::ReadConfiguration if call.failure.is_none() => {
                self.model.apply_config_bytes(&call.read);
                format!("{} bytes read", call.read.len())
            }
            DockRequest::WriteConfiguration => {
                if config_read_back {
                    self.model.apply_config_bytes(&call.read);
                }
                self.configuration_written(&call, config_read_back)
            }
            DockRequest::SetRealTimeClock => "set to the wall clock".to_string(),
            DockRequest::ReadExpansionBoardMemory if call.failure.is_none() => {
                out.events.push(DockEvent::ExpansionBoardMemory {
                    offset: call.offset as u16,
                    bytes: call.read.clone(),
                });
                format!("{} byte(s) read at offset {}", call.read.len(), call.offset)
            }
            DockRequest::WriteExpansionBoardId => {
                let b = self.model.expansion_board;
                format!(
                    "{} byte(s) written at offset {}; the board reads back as SR{}-{}.{}",
                    call.bytes.len(),
                    call.offset,
                    b[0],
                    b[1],
                    b[2]
                )
            }
            DockRequest::EnterBootloader if call.length == 0 => {
                "cancelled; the device stays in its application".to_string()
            }
            DockRequest::EnterBootloader => format!(
                "armed; the device reboots into its bootloader in {} s",
                call.length
            ),
            DockRequest::WriteExpansionBoardMemory => format!(
                "{} byte(s) written at offset {}",
                call.bytes.len(),
                call.offset
            ),
            DockRequest::ReadCalibrationFlags | DockRequest::ReadCalibrationDump
                if call.failure.is_none() =>
            {
                let (flags, count) = call.calibration.unwrap_or_default();
                let bytes = if request == DockRequest::ReadCalibrationDump {
                    call.read.clone()
                } else {
                    Vec::new()
                };
                let read = match request {
                    DockRequest::ReadCalibrationDump => {
                        format!(
                            "{} byte(s) of the calibration image in RAM read; ",
                            bytes.len()
                        )
                    }
                    _ => String::new(),
                };
                out.events.push(DockEvent::CalibrationDump {
                    flags,
                    count,
                    bytes,
                });
                format!("{}{}", read, calibration_flags_text(flags, count))
            }
            DockRequest::ClearCalibrationFlag => {
                "cleared: at undock the unit loads the card's calibration file".to_string()
            }
            _ => call.text.clone(),
        };
        let calibration = matches!(
            request,
            DockRequest::ReadCalibrationFlags
                | DockRequest::ReadCalibrationDump
                | DockRequest::ClearCalibrationFlag
        );
        let (outcome, text) = match call.failure {
            None => (DockOutcome::Complete, text),
            // Firmware before DEV-1826 has no CALIB_DUMP: not supported, rather than a fault.
            Some((DockOutcome::BadCommand, _)) if calibration => (
                DockOutcome::BadCommand,
                format!(
                    "{}: not supported; this firmware answers BAD_CMD, so it cannot say whether \
                     undocking will write its calibration over the card's file",
                    what
                ),
            ),
            Some((outcome, why)) if request == DockRequest::WriteConfiguration => {
                (outcome, format!("{}: {}; {}", what, why, text))
            }
            Some((outcome, why)) => (outcome, format!("{}: {}", what, why)),
        };
        out.events.push(DockEvent::RequestResult {
            request,
            outcome,
            text,
        });
    }

    /// What a configuration write did, as `LogAndStreamProtocol` says it: the chunks written, and
    /// whether the device stored any byte other than written, leaving out those the firmware
    /// owns, the MAC (224-229) and its configuration file's flag (byte 230, bit 0).
    fn configuration_written(&self, call: &Call, read_back: bool) -> String {
        let clock = match (call.set_clock, call.clock_set) {
            (false, _) => "",
            (true, true) => "the clock set to the wall clock, then ",
            (true, false) => "the clock not set, so ",
        };
        if call.chunks.is_empty() {
            return format!("{}already the device's; nothing written", clock);
        }
        let mut text = format!(
            "{}{} of {} configuration chunk(s) written",
            clock,
            call.acknowledged,
            call.chunks.len()
        );
        if !read_back {
            text.push_str("; not read back");
            return text;
        }
        text.push_str(" and read back");
        let stored = &self.model.config;
        let otherwise = call
            .chunks
            .iter()
            .take(call.acknowledged)
            .flat_map(|range| range.clone())
            .filter(|&i| !(224..=229).contains(&i))
            .filter(|&i| {
                let mask = if i == 230 { 0xFE } else { 0xFF };
                stored
                    .get(i)
                    .is_some_and(|&s| (s ^ call.bytes[i]) & mask != 0)
            })
            .count();
        if otherwise > 0 {
            text.push_str(&format!(
                "; the device stored {} byte(s) other than written",
                otherwise
            ));
        }
        text
    }

    /// The test is over: its result, unless a report given up gave it already, READY, and the next
    /// call.
    fn finish_factory_test(
        &mut self,
        outcome: FactoryTestOutcome,
        now: Time,
        out: &mut DockOutput,
    ) {
        let Some(mut test) = self.factory_test.take() else {
            return;
        };
        let (dropped, drained) = test.dropped();
        if test.reported {
            if drained > 0 {
                out.events.push(DockEvent::Discarded(format!(
                    "{} byte(s) of the factory test's report dropped after its result",
                    drained
                )));
            }
        } else {
            self.dropped += dropped;
            self.report_dropped(out);
            out.events
                .push(DockEvent::FactoryTestResult(test.report(outcome)));
        }
        self.set_state(State::Ready, out);
        self.send_next(now, out);
    }

    /// Every call not yet ended ends, in the order made: a request unfinished, a factory test
    /// with `test_outcome` (one not yet sent with no report).
    fn end_all(&mut self, why: &str, test_outcome: FactoryTestOutcome, out: &mut DockOutput) {
        self.deadline = None;
        if let Some(mut test) = self.factory_test.take() {
            if !test.reported {
                out.events
                    .push(DockEvent::FactoryTestResult(test.report(test_outcome)));
            }
            // Its call ended with its ACK, unless the ACK is still awaited.
            if test.phase == crate::logandstream::factory_test::Phase::Starting {
                self.calls.pop_front();
            }
        }
        for call in std::mem::take(&mut self.calls) {
            match call.job {
                Job::Connect => {}
                Job::FactoryTest(suite) => out.events.push(DockEvent::FactoryTestResult(
                    FactoryTest::new(suite).report(test_outcome),
                )),
                Job::Request(request) => out.events.push(DockEvent::RequestResult {
                    request,
                    outcome: DockOutcome::Unfinished,
                    text: format!("{}: not finished; {}", request.what(), why),
                }),
            }
        }
    }

    fn report_dropped(&mut self, out: &mut DockOutput) {
        if self.dropped > 0 {
            out.events.push(DockEvent::Discarded(format!(
                "{} unexpected byte(s) dropped",
                self.dropped
            )));
            self.dropped = 0;
        }
    }

    fn set_state(&mut self, state: State, out: &mut DockOutput) {
        if self.state != state {
            self.state = state;
            out.events.push(DockEvent::StateChanged(state));
        }
    }

    /// The protocol failed: every call not yet ended ends, then the ERROR, and FAILED.
    fn failed(&mut self, why: String, out: &mut DockOutput) {
        self.end_all(&why, FactoryTestOutcome::Incomplete, out);
        out.events.push(DockEvent::Error(why));
        self.set_state(State::Failed, out);
    }
}
